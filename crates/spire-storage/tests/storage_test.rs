//! Integration tests for spire-storage.

use chrono::Utc;
use spire_core::models::*;
use spire_core::settings::Retention;
use spire_storage::Storage;
use uuid::Uuid;

fn mk_list(id: &str, name: &str) -> ListMeta {
    let now = Utc::now();
    ListMeta {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        author: String::new(),
        version: "1.0.0".into(),
        homepage: None,
        license: None,
        source_url: None,
        builtin: false,
        essential: false,
        enabled: true,
        rule_count: 0,
        created_at: now,
        updated_at: now,
        last_update_check: None,
        content_hash: None,
    }
}

fn mk_rule(id: &str, list_id: Option<&str>, value: &str) -> Rule {
    Rule {
        id: id.into(),
        list_id: list_id.map(|s| s.to_string()),
        kind: RuleKind::Domain {
            value: value.into(),
        },
        action: Action::Block,
        enabled: true,
        priority: 0,
        created_at: Utc::now(),
        source: RuleSource::Manual,
    }
}

#[test]
fn list_and_rule_crud() {
    let s = Storage::in_memory().unwrap();
    s.upsert_list(&mk_list("l1", "Test")).unwrap();
    let lists = s.list_lists().unwrap();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].name, "Test");

    s.add_rule(&mk_rule("r1", Some("l1"), "example.com"))
        .unwrap();
    s.add_rule(&mk_rule("r2", Some("l1"), "ads.example.com"))
        .unwrap();
    assert_eq!(s.count_rules_for_list("l1").unwrap(), 2);

    let rules = s.list_rules(Some("l1")).unwrap();
    assert_eq!(rules.len(), 2);

    s.set_rule_enabled("r1", false).unwrap();
    let r = s.get_rule("r1").unwrap().unwrap();
    assert!(!r.enabled);

    s.delete_rule("r2").unwrap();
    assert!(s.get_rule("r2").unwrap().is_none());

    s.delete_list("l1").unwrap();
    assert!(s.list_rules(Some("l1")).unwrap().is_empty());
}

#[test]
fn active_rules_excludes_disabled_list() {
    let s = Storage::in_memory().unwrap();
    s.upsert_list(&mk_list("l1", "On")).unwrap();
    let mut l2 = mk_list("l2", "Off");
    l2.enabled = false;
    s.upsert_list(&l2).unwrap();
    s.add_rule(&mk_rule("r1", Some("l1"), "a.com")).unwrap();
    s.add_rule(&mk_rule("r2", Some("l2"), "b.com")).unwrap();
    s.add_rule(&mk_rule("r3", None, "c.com")).unwrap();

    let active = s.active_rules().unwrap();
    let values: Vec<String> = active
        .iter()
        .map(|r| match &r.kind {
            RuleKind::Domain { value } => value.clone(),
            _ => String::new(),
        })
        .collect();
    assert!(values.contains(&"a.com".to_string()));
    assert!(values.contains(&"c.com".to_string()));
    assert!(!values.contains(&"b.com".to_string()));
}

#[test]
fn activity_record_and_prune() {
    let s = Storage::in_memory().unwrap();
    s.record_activity(&ActivityEvent {
        id: 0,
        domain: "blocked.example".into(),
        query_type: QueryType::A,
        action: Action::Block,
        rule_id: Some("r1".into()),
        rule_value: Some("example".into()),
        list_id: None,
        list_name: Some("Test".into()),
        timestamp: Utc::now(),
    })
    .unwrap();
    s.record_activity(&ActivityEvent {
        id: 0,
        domain: "ok.example".into(),
        query_type: QueryType::Aaaa,
        action: Action::Allow,
        rule_id: None,
        rule_value: None,
        list_id: None,
        list_name: None,
        timestamp: Utc::now(),
    })
    .unwrap();

    let all = s.list_activity(100, 0, None, None).unwrap();
    assert_eq!(all.len(), 2);

    let blocked = s.list_activity(100, 0, Some(Action::Block), None).unwrap();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].domain, "blocked.example");

    let searched = s.list_activity(100, 0, None, Some("blocked")).unwrap();
    assert_eq!(searched.len(), 1);

    // Retention pruning.
    let removed = s.prune_activity(Retention::Disabled).unwrap();
    assert_eq!(removed, 0);
    s.clear_activity().unwrap();
    assert!(s.list_activity(100, 0, None, None).unwrap().is_empty());
}

#[test]
fn bypass_lifecycle() {
    let s = Storage::in_memory().unwrap();
    let d = spire_core::domain::Domain::parse("www.example.com").unwrap();
    let b = s.add_bypass(&d, Some(3600), "test").unwrap();
    assert!(s.find_bypass(&d).unwrap().is_some());
    // Parent suffix bypass also matches child queries.
    let child = spire_core::domain::Domain::parse("a.www.example.com").unwrap();
    assert!(s.find_bypass(&child).unwrap().is_some());
    // Sibling does not match.
    let sib = spire_core::domain::Domain::parse("other.example.com").unwrap();
    assert!(s.find_bypass(&sib).unwrap().is_none());

    s.remove_bypass(&b.id).unwrap();
    assert!(s.find_bypass(&d).unwrap().is_none());
}

#[test]
fn expired_bypass_ignored() {
    let s = Storage::in_memory().unwrap();
    let d = spire_core::domain::Domain::parse("example.com").unwrap();
    // ttl_secs=0 → expires immediately (now + 0s; expires_at > now check fails)
    s.add_bypass(&d, Some(0), "test").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert!(s.find_bypass(&d).unwrap().is_none());
}

#[test]
fn stats_aggregation() {
    let s = Storage::in_memory().unwrap();
    for i in 0..5 {
        s.record_activity(&ActivityEvent {
            id: 0,
            domain: format!("bad{i}.example"),
            query_type: QueryType::A,
            action: Action::Block,
            rule_id: None,
            rule_value: None,
            list_id: None,
            list_name: Some("L".into()),
            timestamp: Utc::now(),
        })
        .unwrap();
    }
    s.record_activity(&ActivityEvent {
        id: 0,
        domain: "good.example".into(),
        query_type: QueryType::A,
        action: Action::Allow,
        rule_id: None,
        rule_value: None,
        list_id: None,
        list_name: None,
        timestamp: Utc::now(),
    })
    .unwrap();

    let stats = s.stats(Utc::now() - chrono::Duration::hours(1)).unwrap();
    assert_eq!(stats.total_blocked, 5);
    assert_eq!(stats.total_allowed, 1);
    assert_eq!(stats.top_blocked.len(), 5);
    assert_eq!(stats.per_list.len(), 1);
}

#[test]
fn duplicate_detection() {
    let s = Storage::in_memory().unwrap();
    s.add_rule(&mk_rule("r1", None, "dup.com")).unwrap();
    s.add_rule(&mk_rule(&Uuid::new_v4().to_string(), None, "dup.com"))
        .unwrap();
    let dups = s.duplicate_rule_values().unwrap();
    assert_eq!(dups.len(), 1);
    assert_eq!(dups[0].1, 2);
}

#[test]
fn settings_roundtrip() {
    let s = Storage::in_memory().unwrap();
    let settings = spire_core::settings::Settings {
        dns_port: 5353,
        activity_retention: Retention::Days30,
        ..Default::default()
    };
    s.set_settings(&settings).unwrap();
    let loaded = s.get_settings().unwrap();
    assert_eq!(loaded.dns_port, 5353);
    assert_eq!(loaded.activity_retention, Retention::Days30);
}

#[test]
fn pairing_code_single_use() {
    let s = Storage::in_memory().unwrap();
    let code = s.create_pairing_code(300).unwrap();
    assert!(s.redeem_pairing_code(&code, "token123").unwrap());
    // Second redemption fails.
    assert!(!s.redeem_pairing_code(&code, "token456").unwrap());
    assert!(s.extension_token_hash().unwrap().is_some());
}
