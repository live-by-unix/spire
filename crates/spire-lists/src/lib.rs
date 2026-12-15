//! Protection list management: `.spirelist` format, hosts-file import,
//! merge/dedupe, and remote list updates over HTTPS.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use spire_core::domain::normalize_domain;
use spire_core::error::{SpireError, SpireResult};
use spire_core::models::{Action, ListMeta, ProtectionList, Rule, RuleInput, RuleKind, RuleSource};
use spire_rules::parse_rule_value;
use std::collections::HashSet;
use uuid::Uuid;

/// Current `.spirelist` format version.
pub const SPIRELIST_VERSION: u32 = 1;
/// Maximum accepted `.spirelist` file size (10 MiB).
pub const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;
/// Maximum rules per imported list.
pub const MAX_IMPORT_RULES: usize = 500_000;

/// On-disk `.spirelist` format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpireListFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// Optional URL of a maintained upstream list to update from.
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub rules: Vec<SpireListRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpireListRule {
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    #[serde(default = "default_block")]
    pub action: Action,
}

fn default_block() -> Action {
    Action::Block
}

/// Result of parsing an import, including per-line errors.
#[derive(Debug)]
pub struct ParsedImport {
    pub list: ProtectionList,
    pub errors: Vec<String>,
    /// Number of rules skipped as duplicates within the file.
    pub duplicates_skipped: usize,
}

/// Parse a `.spirelist` JSON document.
pub fn parse_spirelist(text: &str) -> SpireResult<ParsedImport> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err(SpireError::ListFormat(format!(
            "file too large ({} bytes > {} max)",
            text.len(),
            MAX_IMPORT_BYTES
        )));
    }
    let file: SpireListFile =
        serde_json::from_str(text).map_err(|e| SpireError::ListFormat(e.to_string()))?;
    if file.format != "spirelist" {
        return Err(SpireError::ListFormat(format!(
            "unknown format '{}', expected 'spirelist'",
            file.format
        )));
    }
    if file.version > SPIRELIST_VERSION {
        return Err(SpireError::ListFormat(format!(
            "unsupported version {} (max supported {})",
            file.version, SPIRELIST_VERSION
        )));
    }
    if file.name.trim().is_empty() {
        return Err(SpireError::ListFormat("missing list name".into()));
    }
    if file.rules.len() > MAX_IMPORT_RULES {
        return Err(SpireError::ListFormat(format!(
            "too many rules ({} > {})",
            file.rules.len(),
            MAX_IMPORT_RULES
        )));
    }

    let list_id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let mut rules = Vec::new();
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    let mut dupes = 0usize;

    for (i, r) in file.rules.iter().enumerate() {
        match rule_from_input(&r.kind, &r.value, r.action, &list_id, &file.name) {
            Ok(rule) => {
                // Dedupe within the file on (kind, normalized value, action).
                let key = format!(
                    "{}:{}:{:?}",
                    kind_key(&rule.kind),
                    norm_value(&rule.kind),
                    r.action
                );
                if seen.insert(key) {
                    rules.push(rule);
                } else {
                    dupes += 1;
                }
            }
            Err(e) => errors.push(format!("rule {}: {e}", i + 1)),
        }
    }

    let meta = ListMeta {
        id: list_id.clone(),
        name: file.name,
        description: file.description,
        author: file.author,
        version: "1.0.0".into(),
        homepage: file.homepage,
        license: file.license,
        source_url: file.source_url,
        builtin: false,
        essential: false,
        enabled: true,
        rule_count: rules.len() as u64,
        created_at: now,
        updated_at: now,
        last_update_check: None,
        content_hash: None,
    };

    Ok(ParsedImport {
        list: ProtectionList { meta, rules },
        errors,
        duplicates_skipped: dupes,
    })
}

fn rule_from_input(
    kind: &str,
    value: &str,
    action: Action,
    list_id: &str,
    list_name: &str,
) -> SpireResult<Rule> {
    let rk = match kind.to_lowercase().as_str() {
        "domain" | "host" => {
            let v = normalize_domain(value)
                .ok_or_else(|| SpireError::InvalidInput(format!("bad domain '{value}'")))?;
            if kind.eq_ignore_ascii_case("host") {
                RuleKind::Host {
                    value: v.to_string(),
                }
            } else {
                RuleKind::Domain {
                    value: v.to_string(),
                }
            }
        }
        "wildcard" => {
            let parsed = parse_rule_value(&format!("*.{}", value.trim_start_matches("*.")))?;
            match parsed {
                RuleKind::Wildcard { value } => RuleKind::Wildcard { value },
                other => {
                    return Err(SpireError::InvalidInput(format!(
                        "not a wildcard: {other:?}"
                    )))
                }
            }
        }
        "tld" => RuleKind::Tld {
            value: format!(".{}", value.trim_start_matches('.')),
        },
        other => {
            return Err(SpireError::InvalidInput(format!(
                "unknown rule type '{other}'"
            )))
        }
    };
    // Validate the parsed kind compiles.
    spire_rules::RuleEngine::new(); // touch to keep dep
    validate_kind(&rk)?;
    Ok(Rule {
        id: Uuid::new_v4().to_string(),
        list_id: Some(list_id.to_string()),
        kind: rk,
        action,
        enabled: true,
        priority: 0,
        created_at: Utc::now(),
        source: RuleSource::List {
            list_id: list_id.to_string(),
            list_name: list_name.to_string(),
        },
    })
}

fn validate_kind(kind: &RuleKind) -> SpireResult<()> {
    // Reuse engine compilation as validation.
    let mut engine = spire_rules::RuleEngine::new();
    let probe = Rule {
        id: "probe".into(),
        list_id: None,
        kind: kind.clone(),
        action: Action::Block,
        enabled: true,
        priority: 0,
        created_at: Utc::now(),
        source: RuleSource::Manual,
    };
    engine.add(probe);
    if engine.rule_count() == 0 {
        return Err(SpireError::InvalidInput("rule failed validation".into()));
    }
    Ok(())
}

fn kind_key(k: &RuleKind) -> &'static str {
    match k {
        RuleKind::Domain { .. } => "domain",
        RuleKind::Host { .. } => "host",
        RuleKind::Wildcard { .. } => "wildcard",
        RuleKind::Tld { .. } => "tld",
    }
}

fn norm_value(k: &RuleKind) -> String {
    match k {
        RuleKind::Domain { value }
        | RuleKind::Host { value }
        | RuleKind::Wildcard { value }
        | RuleKind::Tld { value } => value.to_lowercase(),
    }
}

/// Serialize a list to the `.spirelist` format.
pub fn export_spirelist(list: &ProtectionList) -> SpireResult<String> {
    let file = SpireListFile {
        format: "spirelist".into(),
        version: SPIRELIST_VERSION,
        name: list.meta.name.clone(),
        description: list.meta.description.clone(),
        author: list.meta.author.clone(),
        homepage: list.meta.homepage.clone(),
        license: list.meta.license.clone(),
        source_url: list.meta.source_url.clone(),
        rules: list
            .rules
            .iter()
            .map(|r| {
                let (kind, value) = match &r.kind {
                    RuleKind::Domain { value } => ("domain".to_string(), value.clone()),
                    RuleKind::Host { value } => ("host".to_string(), value.clone()),
                    RuleKind::Wildcard { value } => ("wildcard".to_string(), value.clone()),
                    RuleKind::Tld { value } => ("tld".to_string(), value.clone()),
                };
                SpireListRule {
                    kind,
                    value,
                    action: r.action,
                }
            })
            .collect(),
    };
    Ok(serde_json::to_string_pretty(&file)?)
}

/// Parse a hosts-file style block ("0.0.0.0 example.com" or "127.0.0.1 example.com").
/// Returns (domain, was_block) pairs; `was_block` is always true for hosts
/// entries (they are blocking entries by convention).
pub fn parse_hosts_file(text: &str) -> (Vec<String>, Vec<String>) {
    let mut domains = Vec::new();
    let mut errors = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        if tokens.is_empty() {
            continue;
        }
        // Hosts format: first token is an IP literal. Bare-domain lists
        // (e.g. Disconnect) have exactly one domain per line.
        if tokens[0].parse::<std::net::IpAddr>().is_ok() {
            for host in &tokens[1..] {
                match normalize_domain(host) {
                    Some(d) => domains.push(d.to_string()),
                    None => errors.push(format!("line {}: invalid host '{host}'", i + 1)),
                }
            }
        } else if tokens.len() == 1 {
            match normalize_domain(tokens[0]) {
                Some(d) => domains.push(d.to_string()),
                None => errors.push(format!("line {}: invalid host '{}'", i + 1, tokens[0])),
            }
        } else {
            errors.push(format!("line {}: unrecognized format", i + 1));
        }
    }
    (domains, errors)
}

/// Convert parsed hosts domains into rules for a list.
pub fn hosts_rules(domains: &[String], list_id: &str, list_name: &str) -> Vec<Rule> {
    let mut seen = HashSet::new();
    domains
        .iter()
        .filter(|d| seen.insert((*d).clone()))
        .map(|d| Rule {
            id: Uuid::new_v4().to_string(),
            list_id: Some(list_id.to_string()),
            kind: RuleKind::Domain { value: d.clone() },
            action: Action::Block,
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
            source: RuleSource::List {
                list_id: list_id.to_string(),
                list_name: list_name.to_string(),
            },
        })
        .collect()
}

/// Merge `incoming` rules into `existing`, deduplicating on
/// (kind, normalized value, action). Existing rules keep their ids;
/// new rules get fresh ids. Returns (merged_rules, added_count, dupes).
pub fn merge_rules(existing: &[Rule], incoming: &[Rule]) -> (Vec<Rule>, usize, usize) {
    let mut out: Vec<Rule> = existing.to_vec();
    let mut seen: HashSet<String> = existing.iter().map(rule_key).collect();
    let mut added = 0;
    let mut dupes = 0;
    for r in incoming {
        let key = rule_key(r);
        if seen.insert(key) {
            let mut nr = r.clone();
            nr.id = Uuid::new_v4().to_string();
            out.push(nr);
            added += 1;
        } else {
            dupes += 1;
        }
    }
    (out, added, dupes)
}

fn rule_key(r: &Rule) -> String {
    format!(
        "{}:{}:{:?}",
        kind_key(&r.kind),
        norm_value(&r.kind),
        r.action
    )
}

/// Fetch a remote `.spirelist` (or hosts file) over HTTPS and parse it.
/// `content_hash` is the expected SHA-256 hex digest if provided.
pub async fn fetch_remote_list(
    url: &str,
    expected_hash: Option<&str>,
) -> SpireResult<(Vec<u8>, String)> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Spire/1.0 (+https://github.com/live-by-unix/spire)")
        .build()
        .map_err(|e| SpireError::Network(e.to_string()))?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| SpireError::Network(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(SpireError::Network(format!(
            "HTTP {} from {url}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| SpireError::Network(e.to_string()))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(SpireError::ListFormat("remote list too large".into()));
    }
    let hash = sha256_hex_bytes(&bytes);
    if let Some(expected) = expected_hash {
        if !expected.eq_ignore_ascii_case(&hash) {
            return Err(SpireError::ListFormat(
                "remote list integrity check failed (hash mismatch)".into(),
            ));
        }
    }
    Ok((bytes.to_vec(), hash))
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

/// Guess whether downloaded content is a `.spirelist` (JSON) or hosts file.
pub fn detect_format(bytes: &[u8]) -> ListFormat {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        ListFormat::SpireList
    } else {
        ListFormat::Hosts
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFormat {
    SpireList,
    Hosts,
}

/// Parse downloaded bytes into a ProtectionList, auto-detecting format.
pub fn parse_downloaded(bytes: &[u8], fallback_name: &str) -> SpireResult<ParsedImport> {
    match detect_format(bytes) {
        ListFormat::SpireList => {
            let text = String::from_utf8(bytes.to_vec())
                .map_err(|_| SpireError::ListFormat("file is not valid UTF-8".into()))?;
            parse_spirelist(&text)
        }
        ListFormat::Hosts => {
            let text = String::from_utf8_lossy(bytes);
            let (domains, errors) = parse_hosts_file(&text);
            if domains.is_empty() {
                return Err(SpireError::ListFormat(format!(
                    "no valid domains found{}",
                    if errors.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", errors.join("; "))
                    }
                )));
            }
            let list_id = Uuid::new_v4().to_string();
            let now = Utc::now();
            let rules = hosts_rules(&domains, &list_id, fallback_name);
            let meta = ListMeta {
                id: list_id.clone(),
                name: fallback_name.to_string(),
                description: "Imported from hosts file".into(),
                author: String::new(),
                version: "1.0.0".into(),
                homepage: None,
                license: None,
                source_url: None,
                builtin: false,
                essential: false,
                enabled: true,
                rule_count: rules.len() as u64,
                created_at: now,
                updated_at: now,
                last_update_check: None,
                content_hash: None,
            };
            Ok(ParsedImport {
                list: ProtectionList { meta, rules },
                errors,
                duplicates_skipped: 0,
            })
        }
    }
}

/// Convert a list of RuleInputs (API shape) into rules for a new list.
pub fn rules_from_inputs(
    inputs: &[RuleInput],
    list_id: &str,
    list_name: &str,
) -> SpireResult<Vec<Rule>> {
    let mut out = Vec::new();
    for (i, inp) in inputs.iter().enumerate() {
        let kind = match inp.kind.to_lowercase().as_str() {
            "domain" | "host" | "wildcard" | "tld" => {
                parse_rule_value_typed(&inp.kind, &inp.value)?
            }
            other => {
                return Err(SpireError::InvalidInput(format!(
                    "rule {}: unknown type '{other}'",
                    i + 1
                )))
            }
        };
        out.push(Rule {
            id: Uuid::new_v4().to_string(),
            list_id: Some(list_id.to_string()),
            kind,
            action: inp.action,
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
            source: RuleSource::List {
                list_id: list_id.to_string(),
                list_name: list_name.to_string(),
            },
        });
    }
    Ok(out)
}

fn parse_rule_value_typed(kind: &str, value: &str) -> SpireResult<RuleKind> {
    match kind.to_lowercase().as_str() {
        "domain" => Ok(RuleKind::Domain {
            value: normalize_domain(value)
                .ok_or_else(|| SpireError::InvalidInput(format!("bad domain '{value}'")))?
                .to_string(),
        }),
        "host" => Ok(RuleKind::Host {
            value: normalize_domain(value)
                .ok_or_else(|| SpireError::InvalidInput(format!("bad host '{value}'")))?
                .to_string(),
        }),
        "wildcard" => match parse_rule_value(&format!("*.{}", value.trim_start_matches("*.")))? {
            RuleKind::Wildcard { value } => Ok(RuleKind::Wildcard { value }),
            _ => Err(SpireError::InvalidInput("not a wildcard".into())),
        },
        "tld" => Ok(RuleKind::Tld {
            value: format!(".{}", value.trim_start_matches('.')),
        }),
        _ => Err(SpireError::InvalidInput("unknown rule type".into())),
    }
}
