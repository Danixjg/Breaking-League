//! State tracker: merging partial `seriesState` by ID (synthetic values).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use grid_adapter::state::{merge, StateTracker};
use grid_adapter::Event;
use serde_json::{json, Value};

#[test]
fn merge_updates_scalars_and_keeps_untouched_fields() {
    let mut base = json!({"id": "s", "valid": true, "started": true});
    merge(&mut base, &json!({"id": "s", "valid": false}));
    assert_eq!(base, json!({"id": "s", "valid": false, "started": true}));
}

#[test]
fn merge_matches_array_items_by_id_recursively() {
    let mut base = json!({"games": [
        {"id": "g1", "clock": {"currentSeconds": 10}, "teams": [
            {"id": "t1", "kills": 0, "players": [{"id": "p1", "kills": 0, "name": "A"}]},
            {"id": "t2", "kills": 0}
        ]}
    ]});
    let partial = json!({"games": [
        {"id": "g1", "clock": {"currentSeconds": 70}, "teams": [
            {"id": "t1", "kills": 1, "players": [{"id": "p1", "kills": 1}]}
        ]},
        {"id": "g2"}
    ]});
    merge(&mut base, &partial);
    let g1 = &base["games"][0];
    assert_eq!(g1["clock"]["currentSeconds"], 70);
    assert_eq!(g1["teams"][0]["kills"], 1);
    assert_eq!(
        g1["teams"][0]["players"][0],
        json!({"id": "p1", "kills": 1, "name": "A"})
    );
    assert_eq!(g1["teams"][1]["kills"], 0, "untouched team stays");
    assert_eq!(base["games"][1]["id"], "g2", "new game appended");
}

#[test]
fn merge_replaces_arrays_without_ids() {
    let mut base = json!({"roles": ["a", "b"]});
    merge(&mut base, &json!({"roles": ["c"]}));
    assert_eq!(base["roles"], json!(["c"]));
}

fn ev(kind: &str, target_id: &str, full: bool, state: Option<Value>) -> Event {
    let parts: Vec<&str> = kind.splitn(3, '-').collect();
    let mut e = json!({
        "id": "e", "type": kind, "action": parts[1],
        "actor": {"type": parts[0], "id": "a"},
        "target": {"type": parts[2], "id": target_id},
        "includesFullState": full,
    });
    if let Some(s) = state {
        e["seriesState"] = s;
    }
    serde_json::from_value(e).unwrap()
}

#[test]
fn tracker_replaces_on_full_state_merges_partials_and_applies_rollbacks() {
    let mut t = StateTracker::default();
    assert!(t.state().is_none());
    t.apply(&ev(
        "series-started-game",
        "g1",
        true,
        Some(json!({"id": "s", "games": [{"id": "g1", "clock": {"currentSeconds": 0}}]})),
    ))
    .unwrap();
    t.apply(&ev(
        "series-started-game",
        "g2",
        false,
        Some(json!({"games": [{"id": "g2"}]})),
    ))
    .unwrap();
    assert_eq!(t.state().unwrap()["games"].as_array().unwrap().len(), 2);
    t.apply(&ev("series-!started-game", "g2", false, None))
        .unwrap();
    let games = t.state().unwrap()["games"].as_array().unwrap().clone();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0]["id"], "g1");
    t.apply(&ev(
        "tournament-ended-series",
        "s",
        true,
        Some(json!({"id": "s", "games": []})),
    ))
    .unwrap();
    assert_eq!(t.state().unwrap()["games"], json!([]));
}
