//! The tag catalog the Review screen reads: one entry per tag code, stable keys.
#![allow(clippy::unwrap_used)]

use moments::tags::{self, Severity, TagInfo};

#[test]
fn catalog_has_one_entry_per_tag_in_order() {
    let codes: Vec<String> = tags::catalog().into_iter().map(|i| i.code).collect();
    assert_eq!(codes, tags::ALL.map(String::from).to_vec());
}

#[test]
fn every_entry_has_a_label_and_a_description() {
    for i in tags::catalog() {
        assert!(!i.label.is_empty(), "{}", i.code);
        assert!(!i.about.is_empty(), "{}", i.code);
        assert_ne!(i.label, i.code, "label should be words, not the code");
    }
}

#[test]
fn cross_map_trade_is_the_only_neutral_tag() {
    for i in tags::catalog() {
        let expected = if i.code == tags::CROSS_MAP_TRADE {
            Severity::Neutral
        } else {
            Severity::Mistake
        };
        assert_eq!(i.severity, expected, "{}", i.code);
    }
}

#[test]
fn info_finds_known_codes_only() {
    assert_eq!(
        tags::info("ISOLATED_DEATH").unwrap().label,
        "Isolated death"
    );
    assert!(tags::info("NOT_A_TAG").is_none());
}

#[test]
fn serialized_keys_are_stable() {
    let json = serde_json::to_value(tags::info(tags::CROSS_MAP_TRADE).unwrap()).unwrap();
    assert_eq!(json["code"], "CROSS_MAP_TRADE");
    assert_eq!(json["severity"], "neutral");
    assert!(json["label"].is_string());
    assert!(json["about"].is_string());
    let back: TagInfo = serde_json::from_value(json).unwrap();
    assert_eq!(back, tags::info(tags::CROSS_MAP_TRADE).unwrap());
}

#[test]
fn descriptions_quote_the_default_thresholds() {
    let about = |code| tags::info(code).unwrap().about;
    // ISOLATED_DEATH needs `isolated_min_attackers` (2) enemies: a 1v1 is a lost duel.
    assert!(about(tags::ISOLATED_DEATH).contains("two or more enemies"));
    assert!(about(tags::ISOLATED_DEATH).contains("4,000"));
    // CROSS_MAP_TRADE ignores two objectives in one place (`cross_map_min_distance`).
    assert!(about(tags::CROSS_MAP_TRADE).contains("different place"));
}
