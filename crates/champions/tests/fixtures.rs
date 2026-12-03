//! Cross-checks against the golden fixtures in `.cache/fixtures/expected/`, written by
//! `tools/fixtures/make_expected.py` (an independent Python reference). The fixtures are
//! extracts of licensed GRID data, so they are generated locally and never committed:
//!
//!     STL_DATA_DIR=../stl-hackathon-2026-grid-starter python tools/fixtures/make_expected.py
//!     cargo test -p champions --test fixtures -- --ignored
#![allow(clippy::expect_used, clippy::unwrap_used)]

use champions::Champions;
use serde_json::Value;
use std::path::PathBuf;

fn fixtures() -> Vec<Value> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/fixtures/expected");
    let mut out: Vec<Value> = std::fs::read_dir(&dir)
        .expect("run tools/fixtures/make_expected.py first")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| serde_json::from_str(&std::fs::read_to_string(&p).expect("read")).expect("json"))
        .collect();
    out.sort_by_key(|v| v["series_id"].as_str().unwrap_or_default().to_string());
    assert_eq!(out.len(), 3, "expected the three fixture series");
    out
}

fn games(fixture: &Value) -> impl Iterator<Item = &Value> {
    fixture["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["games"].as_array().unwrap())
}

#[test]
#[ignore = "needs locally generated fixtures"]
fn rust_and_python_resolve_champions_the_same_way() {
    let c = Champions::load_bundled().unwrap();
    for f in fixtures() {
        for g in games(&f) {
            let named = g["draft"]
                .as_array()
                .unwrap()
                .iter()
                .chain(g["participants"].as_array().unwrap());
            for entry in named {
                let Some(name) = entry["champion_name"].as_str() else {
                    continue;
                };
                let rust = c.resolve_name(name).map(|x| x.id.0.as_str());
                assert_eq!(
                    rust,
                    entry["champion"].as_str(),
                    "{name:?} in {}",
                    f["series_id"]
                );
            }
        }
    }
}

#[test]
#[ignore = "needs locally generated fixtures"]
fn every_final_item_name_resolves() {
    let c = Champions::load_bundled().unwrap();
    let mut missing = Vec::new();
    let mut seen = 0;
    for f in fixtures() {
        for g in games(&f) {
            for items in g["final_items"].as_object().unwrap().values() {
                for name in items.as_array().unwrap() {
                    let name = name.as_str().unwrap();
                    seen += 1;
                    if c.resolve_item_name(name).is_none() {
                        missing.push(name.to_string());
                    }
                }
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(seen > 300, "only {seen} item names in fixtures");
    assert!(missing.is_empty(), "unresolved item names: {missing:?}");
}

#[test]
#[ignore = "needs locally generated fixtures"]
fn fixtures_have_the_shape_other_agents_rely_on() {
    let all = fixtures();
    let by_id = |id: &str| all.iter().find(|f| f["series_id"] == id).unwrap();

    let bo3 = by_id("2980509");
    let bo3_games: Vec<_> = games(bo3).collect();
    assert_eq!(bo3_games.len(), 3);
    for g in &bo3_games {
        assert_eq!(g["draft"].as_array().unwrap().len(), 20);
        assert_eq!(g["participants"].as_array().unwrap().len(), 10);
        assert_eq!(g["first_kills"].as_array().unwrap().len(), 3);
        assert_eq!(
            g["frames"].as_u64().unwrap(),
            g["duration_s"].as_u64().unwrap() / 60 + 1
        );
    }

    let two = by_id("2885343");
    let sessions = two["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0]["valid"], true);
    assert_eq!(sessions[1]["valid"], false);
    assert_eq!(sessions[0]["games"].as_array().unwrap().len(), 2);

    let invalid = by_id("2754536");
    assert_eq!(invalid["sessions"][0]["valid"], false);
    assert_eq!(invalid["sessions"][0]["games"][0]["finished"], true);
}
