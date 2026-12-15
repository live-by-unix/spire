//! Spire rule engine.
//!
//! Matching semantics (documented in docs/RULES.md):
//!
//! - `example.com` / host rules match the hostname itself and all subdomains.
//! - `*.example.com` matches any proper subdomain of `example.com`.
//! - `.xyz` (TLD) matches any hostname whose dot-separated label suffix
//!   equals the rule value; `.co.uk` therefore matches `*.co.uk`.
//! - Allow rules and block rules are compared by *specificity*: the rule
//!   whose pattern has more labels wins. On equal specificity an Allow wins
//!   over a Block (allowlist exception). Remaining ties break on lower
//!   `priority` value, then on creation time (newest first).

use spire_core::domain::{normalize_domain, Domain};
use spire_core::models::{Action, MatchResult, Rule, RuleKind, RuleSource};
use std::collections::HashMap;
use tracing::debug;

/// Parsed, indexed form of a rule.
#[derive(Debug, Clone)]
struct IndexedRule {
    rule: Rule,
    /// For Domain/Host/Wildcard: the normalized base domain.
    base: Option<Domain>,
    /// For Wildcard rules only.
    wildcard: bool,
    /// Specificity score — higher wins. Pattern label count * 100, plus 50
    /// for wildcards so `*.example.com` outranks a plain `com`-style TLD but
    /// stays below a deeper domain rule.
    specificity: u32,
}

/// The rule engine. [`RuleEngine::matching`] produces an immutable snapshot
/// used by the DNS hot path without locks.
#[derive(Debug, Default)]
pub struct RuleEngine {
    rules: Vec<IndexedRule>,
}

impl RuleEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace all rules (e.g. on startup or after list changes).
    pub fn rebuild(&mut self, rules: Vec<Rule>) {
        self.rules = rules
            .into_iter()
            .filter_map(|r| IndexedRule::compile(r).ok())
            .collect();
        debug!("rule engine rebuilt with {} rules", self.rules.len());
    }

    /// Add a single rule.
    pub fn add(&mut self, rule: Rule) {
        if let Ok(indexed) = IndexedRule::compile(rule) {
            self.rules.push(indexed);
        }
    }

    /// Remove a rule by id.
    pub fn remove(&mut self, id: &str) {
        self.rules.retain(|r| r.rule.id != id);
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Snapshot the indexed rules for lock-free matching.
    pub fn matching(&self) -> RuleSnapshot {
        RuleSnapshot::build(&self.rules)
    }

    /// Evaluate a hostname. Returns the winning rule's action, or Allow if
    /// nothing matches.
    pub fn evaluate(&self, domain: &Domain) -> MatchResult {
        self.matching().evaluate(domain)
    }
}

/// Immutable, indexed snapshot for the DNS hot path.
#[derive(Debug, Default, Clone)]
pub struct RuleSnapshot {
    /// Domain/host/wildcard rules keyed by normalized base domain.
    domains: HashMap<String, Vec<IndexedRule>>,
    /// TLD rules keyed by dot-joined label suffix ("co.uk", "xyz").
    tlds: HashMap<String, Vec<IndexedRule>>,
}

/// A candidate match with its score.
struct Candidate {
    rule: Rule,
    score: u32,
    list_name: Option<String>,
}

impl RuleSnapshot {
    fn build(rules: &[IndexedRule]) -> Self {
        let mut domains: HashMap<String, Vec<IndexedRule>> = HashMap::new();
        let mut tlds: HashMap<String, Vec<IndexedRule>> = HashMap::new();
        for r in rules {
            if let Some(base) = &r.base {
                domains
                    .entry(base.as_str().to_string())
                    .or_default()
                    .push(r.clone());
            }
            if let RuleKind::Tld { value } = &r.rule.kind {
                let key = value.trim_start_matches('.').to_lowercase();
                tlds.entry(key).or_default().push(r.clone());
            }
        }
        Self { domains, tlds }
    }

    pub fn is_empty(&self) -> bool {
        self.domains.is_empty() && self.tlds.is_empty()
    }

    pub fn rule_count(&self) -> usize {
        self.domains.values().map(Vec::len).sum::<usize>()
            + self.tlds.values().map(Vec::len).sum::<usize>()
    }

    /// Evaluate a hostname against all rules.
    pub fn evaluate(&self, domain: &Domain) -> MatchResult {
        let host = domain.as_str();
        let labels: Vec<&str> = host.split('.').collect();

        let mut best: Option<Candidate> = None;

        // Enumerate every dot-suffix of the hostname:
        // "a.b.example.com" -> "a.b.example.com", "b.example.com",
        // "example.com", "com"
        for i in 0..labels.len() {
            let suffix = labels[i..].join(".");
            let suffix_labels = (labels.len() - i) as u32;

            if let Some(rules) = self.domains.get(&suffix) {
                for r in rules {
                    // Lookup guarantees `suffix` equals the rule's base domain
                    // on a label boundary, so the host is the base itself or a
                    // subdomain of it. Wildcards require a *proper* subdomain.
                    let matches = if r.wildcard {
                        host.len() > suffix.len()
                    } else {
                        true
                    };
                    if matches {
                        consider(&mut best, r, suffix_labels);
                    }
                }
            }

            if let Some(rules) = self.tlds.get(&suffix) {
                for r in rules {
                    // TLD rule ".co.uk" matches suffix "co.uk" of any depth.
                    consider(&mut best, r, suffix_labels);
                }
            }
        }

        match best {
            Some(c) => MatchResult {
                action: c.rule.action,
                list_name: c.list_name,
                reason: reason_for(&c.rule, host),
                rule: Some(c.rule),
            },
            None => MatchResult {
                action: Action::Allow,
                rule: None,
                list_name: None,
                reason: "no matching rule".into(),
            },
        }
    }
}

/// Compare candidates: higher specificity wins; tie -> Allow beats Block;
/// then lower priority value; then newer rule.
fn consider(best: &mut Option<Candidate>, r: &IndexedRule, matched_labels: u32) {
    // Effective score: pattern specificity scaled by how deep the match is.
    // A block on "example.com" matching "a.b.example.com" scores by the
    // matched suffix length so deeper queries rank consistently.
    let score = r.specificity + matched_labels;
    let cand = Candidate {
        rule: r.rule.clone(),
        score,
        list_name: list_name_of(&r.rule),
    };
    match best {
        None => *best = Some(cand),
        Some(b) => {
            if cand.score != b.score {
                if cand.score > b.score {
                    *best = Some(cand);
                }
                return;
            }
            // Equal score: Allow beats Block (allowlist exception).
            match (cand.rule.action, b.rule.action) {
                (Action::Allow, Action::Block) => {
                    *best = Some(cand);
                    return;
                }
                (Action::Block, Action::Allow) => return,
                _ => {}
            }
            // Same action family: lower priority value wins, then newer.
            if cand.rule.priority != b.rule.priority {
                if cand.rule.priority < b.rule.priority {
                    *best = Some(cand);
                }
            } else if cand.rule.created_at > b.rule.created_at {
                *best = Some(cand);
            }
        }
    }
}

impl IndexedRule {
    fn compile(rule: Rule) -> Result<Self, spire_core::SpireError> {
        let (base, wildcard, specificity) = match &rule.kind {
            RuleKind::Domain { value } | RuleKind::Host { value } => {
                let d = normalize_domain(value).ok_or_else(|| {
                    spire_core::SpireError::InvalidInput(format!("bad domain {value}"))
                })?;
                let spec = d.labels().len() as u32 * 100;
                (Some(d), false, spec)
            }
            RuleKind::Wildcard { value } => {
                let raw = value.trim_start_matches("*.").trim_start_matches('*');
                let d = normalize_domain(raw).ok_or_else(|| {
                    spire_core::SpireError::InvalidInput(format!("bad wildcard {value}"))
                })?;
                if d.labels().len() < 2 {
                    return Err(spire_core::SpireError::InvalidInput(
                        "wildcard requires a base domain".into(),
                    ));
                }
                let spec = d.labels().len() as u32 * 100 + 50;
                (Some(d), true, spec)
            }
            RuleKind::Tld { value } => {
                let v = value.trim_start_matches('.').to_lowercase();
                let labels: Vec<&str> = v.split('.').collect();
                if labels.is_empty()
                    || labels.iter().any(|l| {
                        l.is_empty()
                            || l.len() > 63
                            || !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    })
                {
                    return Err(spire_core::SpireError::InvalidInput(format!(
                        "bad tld {value}"
                    )));
                }
                // TLD rules are keyed separately in the tlds map; base stays
                // None so they are not indexed as domain rules.
                let spec = labels.len() as u32 * 100;
                (None, false, spec)
            }
        };
        Ok(IndexedRule {
            rule,
            base,
            wildcard,
            specificity,
        })
    }
}

fn list_name_of(rule: &Rule) -> Option<String> {
    match &rule.source {
        RuleSource::Builtin { list_name } | RuleSource::List { list_name, .. } => {
            Some(list_name.clone())
        }
        _ => None,
    }
}

fn reason_for(rule: &Rule, host: &str) -> String {
    let value = match &rule.kind {
        RuleKind::Domain { value }
        | RuleKind::Host { value }
        | RuleKind::Wildcard { value }
        | RuleKind::Tld { value } => value.clone(),
    };
    let action = match rule.action {
        Action::Block => "blocked",
        Action::Allow => "allowed",
    };
    format!("{host} {action} by rule '{value}'")
}

/// Parse a user-facing rule string into a RuleKind.
///
/// - `*.example.com` → Wildcard
/// - `.xyz` or `xyz` (single alpha label) → Tld
/// - anything else containing a dot → Domain
pub fn parse_rule_value(input: &str) -> Result<RuleKind, spire_core::SpireError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(spire_core::SpireError::InvalidInput("empty rule".into()));
    }
    if let Some(rest) = s.strip_prefix("*.") {
        if !rest.contains('.') {
            return Err(spire_core::SpireError::InvalidInput(
                "wildcard requires a base domain".into(),
            ));
        }
        return Ok(RuleKind::Wildcard {
            value: format!("*.{}", rest),
        });
    }
    if s.starts_with('.') {
        return Ok(RuleKind::Tld {
            value: s.to_string(),
        });
    }
    if s.contains('.') {
        return Ok(RuleKind::Domain { value: s.into() });
    }
    if s.chars().all(|c| c.is_ascii_alphabetic()) && s.len() >= 2 {
        return Ok(RuleKind::Tld {
            value: format!(".{s}"),
        });
    }
    Err(spire_core::SpireError::InvalidInput(format!(
        "cannot parse rule value: {s}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn rule(id: &str, kind: RuleKind, action: Action, priority: i32) -> Rule {
        Rule {
            id: id.into(),
            list_id: None,
            kind,
            action,
            enabled: true,
            priority,
            created_at: Utc::now(),
            source: RuleSource::Manual,
        }
    }

    fn dom(s: &str) -> Domain {
        Domain::parse(s).unwrap()
    }

    #[test]
    fn exact_domain_blocks_subdomains() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Domain {
                value: "example.com".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("www.example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("a.b.example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("notexample.com")).action, Action::Allow);
        assert_eq!(snap.evaluate(&dom("example.org")).action, Action::Allow);
    }

    #[test]
    fn subdomain_rule_does_not_block_parent() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Domain {
                value: "ads.example.com".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("ads.example.com")).action, Action::Block);
        assert_eq!(
            snap.evaluate(&dom("x.ads.example.com")).action,
            Action::Block
        );
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Allow);
        assert_eq!(
            snap.evaluate(&dom("other.example.com")).action,
            Action::Allow
        );
    }

    #[test]
    fn wildcard_matches_subdomains_only() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Wildcard {
                value: "*.example.com".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("a.example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("x.y.example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Allow);
    }

    #[test]
    fn tld_blocks_suffix() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Tld {
                value: ".xyz".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("foo.xyz")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("bar.foo.xyz")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("foo.com")).action, Action::Allow);
        assert_eq!(snap.evaluate(&dom("notxyz.com")).action, Action::Allow);
    }

    #[test]
    fn multi_label_tld() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Tld {
                value: ".co.uk".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("example.co.uk")).action, Action::Block);
        assert_eq!(
            snap.evaluate(&dom("www.example.co.uk")).action,
            Action::Block
        );
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Allow);
    }

    #[test]
    fn allow_beats_block_at_equal_specificity() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "b",
            RuleKind::Domain {
                value: "example.com".into(),
            },
            Action::Block,
            0,
        ));
        e.add(rule(
            "a",
            RuleKind::Domain {
                value: "example.com".into(),
            },
            Action::Allow,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Allow);
        assert_eq!(snap.evaluate(&dom("www.example.com")).action, Action::Allow);
    }

    #[test]
    fn more_specific_block_beats_general_allow() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "a",
            RuleKind::Domain {
                value: "example.com".into(),
            },
            Action::Allow,
            0,
        ));
        e.add(rule(
            "b",
            RuleKind::Domain {
                value: "ads.example.com".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("example.com")).action, Action::Allow);
        assert_eq!(snap.evaluate(&dom("ads.example.com")).action, Action::Block);
        assert_eq!(snap.evaluate(&dom("www.example.com")).action, Action::Allow);
    }

    #[test]
    fn case_and_trailing_dot_normalized() {
        let mut e = RuleEngine::new();
        e.add(rule(
            "1",
            RuleKind::Domain {
                value: "Example.COM".into(),
            },
            Action::Block,
            0,
        ));
        let snap = e.matching();
        assert_eq!(snap.evaluate(&dom("WWW.EXAMPLE.COM")).action, Action::Block);
    }

    #[test]
    fn parse_rule_value_kinds() {
        assert!(matches!(
            parse_rule_value("example.com").unwrap(),
            RuleKind::Domain { .. }
        ));
        assert!(matches!(
            parse_rule_value("*.example.com").unwrap(),
            RuleKind::Wildcard { .. }
        ));
        assert!(matches!(
            parse_rule_value(".xyz").unwrap(),
            RuleKind::Tld { .. }
        ));
        assert!(parse_rule_value("*.com").is_err());
    }
}
