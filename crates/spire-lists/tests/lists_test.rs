//! Tests for .spirelist parsing, export, merge, hosts import.

use spire_core::models::{Action, RuleKind};
use spire_lists::*;

const SAMPLE: &str = r#"{
  "format": "spirelist",
  "version": 1,
  "name": "Test List",
  "description": "desc",
  "author": "tester",
  "rules": [
    { "type": "domain", "value": "Example.COM", "action": "block" },
    { "type": "wildcard", "value": "*.ads.example.net", "action": "block" },
    { "type": "tld", "value": ".xyz", "action": "block" },
    { "type": "domain", "value": "ok.example", "action": "allow" },
    { "type": "domain", "value": "bad domain!!", "action": "block" },
    { "type": "domain", "value": "example.com", "action": "block" }
  ]
}"#;

#[test]
fn parses_valid_list() {
    let p = parse_spirelist(SAMPLE).unwrap();
    assert_eq!(p.list.meta.name, "Test List");
    // 6 rules in, 1 invalid, 1 duplicate → 4 valid unique.
    assert_eq!(p.list.rules.len(), 4);
    assert_eq!(p.errors.len(), 1);
    assert_eq!(p.duplicates_skipped, 1);
}

#[test]
fn normalizes_domains() {
    let p = parse_spirelist(SAMPLE).unwrap();
    let domain_rule = p
        .list
        .rules
        .iter()
        .find(|r| matches!(&r.kind, RuleKind::Domain { value } if value == "example.com"))
        .expect("normalized example.com present");
    assert_eq!(domain_rule.action, Action::Block);
}

#[test]
fn rejects_bad_format() {
    assert!(parse_spirelist("{}").is_err());
    assert!(parse_spirelist(r#"{"format":"other","version":1,"name":"x","rules":[]}"#).is_err());
    assert!(
        parse_spirelist(r#"{"format":"spirelist","version":99,"name":"x","rules":[]}"#).is_err()
    );
    assert!(parse_spirelist("not json").is_err());
}

#[test]
fn rejects_oversized() {
    let big = format!(
        "{{\"format\":\"spirelist\",\"version\":1,\"name\":\"x\",\"rules\":[],\"pad\":\"{}\"}}",
        "x".repeat(MAX_IMPORT_BYTES)
    );
    assert!(parse_spirelist(&big).is_err());
}

#[test]
fn export_roundtrip() {
    let p = parse_spirelist(SAMPLE).unwrap();
    let text = export_spirelist(&p.list).unwrap();
    let p2 = parse_spirelist(&text).unwrap();
    assert_eq!(p2.list.meta.name, "Test List");
    assert_eq!(p2.list.rules.len(), p.list.rules.len());
}

#[test]
fn hosts_file_parsing() {
    let hosts = r#"
# comment
0.0.0.0 ads.example.com tracker.example.com
127.0.0.1 localhost
malformed line here!!
0.0.0.0   spaced.example.org   # inline comment
"#;
    let (domains, errors) = parse_hosts_file(hosts);
    assert!(domains.contains(&"ads.example.com".to_string()));
    assert!(domains.contains(&"tracker.example.com".to_string()));
    assert!(domains.contains(&"spaced.example.org".to_string()));
    assert!(domains.contains(&"localhost".to_string()));
    assert!(!errors.is_empty());
}

#[test]
fn merge_dedupes() {
    let p = parse_spirelist(SAMPLE).unwrap();
    let existing = p.list.rules.clone();
    let mut incoming = p.list.rules.clone();
    // Add one genuinely new rule.
    incoming.push(spire_core::models::Rule {
        id: "new".into(),
        list_id: None,
        kind: RuleKind::Domain {
            value: "new.example".into(),
        },
        action: Action::Block,
        enabled: true,
        priority: 0,
        created_at: chrono::Utc::now(),
        source: spire_core::models::RuleSource::Manual,
    });
    let (merged, added, dupes) = merge_rules(&existing, &incoming);
    assert_eq!(added, 1);
    assert_eq!(dupes, existing.len());
    assert_eq!(merged.len(), existing.len() + 1);
}

#[test]
fn parse_downloaded_detects_hosts() {
    let hosts = b"0.0.0.0 bad.example.com\n127.0.0.1 localhost\n";
    let p = parse_downloaded(hosts, "hosts import").unwrap();
    assert!(p
        .list
        .rules
        .iter()
        .any(|r| matches!(&r.kind, RuleKind::Domain { value } if value == "bad.example.com")));
}
