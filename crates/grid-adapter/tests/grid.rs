//! Checks against the real GRID data and the golden fixtures in
//! `.cache/fixtures/expected/` (licensed extracts, generated locally, never committed):
//!
//!     STL_DATA_DIR=../stl-hackathon-2026-grid-starter python tools/fixtures/make_expected.py
//!     cargo test --release -p grid-adapter --test grid -- --ignored
#![allow(clippy::expect_used, clippy::unwrap_used)]

use core_model::{MatchSource, SeriesId, Side};
use grid_adapter::meta::Meta;
use grid_adapter::GridSource;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source() -> GridSource {
    let dir = std::env::var_os("STL_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("../stl-hackathon-2026-grid-starter"));
    GridSource::new(dir).expect("GRID data (set STL_DATA_DIR)")
}

fn side(v: &Value) -> Option<Side> {
    match v.as_str()? {
        "Blue" => Some(Side::Blue),
        "Red" => Some(Side::Red),
        _ => None,
    }
}

#[test]
#[ignore = "needs GRID data and locally generated fixtures"]
fn matches_golden_fixtures() {
    let src = source();
    let dir = root().join(".cache/fixtures/expected");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).expect("run tools/fixtures/make_expected.py first") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let fx: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let sid = fx["series_id"].as_str().unwrap();
        let ours = src.series(&SeriesId(sid.into())).unwrap();
        let sessions = fx["sessions"].as_array().unwrap();
        assert_eq!(ours.sessions.len(), sessions.len(), "{sid} sessions");
        for (s, fs) in ours.sessions.iter().zip(sessions) {
            assert_eq!(s.valid, fs["valid"].as_bool().unwrap(), "{sid} valid");
            let games = fs["games"].as_array().unwrap();
            assert_eq!(s.games.len(), games.len(), "{sid} games");
            for (g, fg) in s.games.iter().zip(games) {
                n += 1;
                let ctx = format!("{sid}/{}/{}", s.session, g.game.game_id);
                assert_eq!(g.game.game_id.0, fg["game_id"].as_str().unwrap(), "{ctx}");
                assert_eq!(
                    u64::from(g.game.game_number),
                    fg["game_number"].as_u64().unwrap()
                );
                assert_eq!(g.winner, side(&fg["winner_side"]), "{ctx} winner");
                assert_eq!(
                    g.duration_s.map(u64::from),
                    fg["duration_s"].as_u64(),
                    "{ctx} duration"
                );
                let draft: Vec<(u64, Option<Side>, String, String, String)> = fg["draft"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| {
                        (
                            a["seq"].as_u64().unwrap(),
                            side(&a["side"]),
                            a["kind"].as_str().unwrap().to_string(),
                            a["team_id"].as_str().unwrap().to_string(),
                            a["champion"].as_str().unwrap_or_default().to_string(),
                        )
                    })
                    .collect();
                let mine: Vec<_> = g
                    .draft
                    .actions
                    .iter()
                    .map(|a| {
                        (
                            u64::from(a.seq),
                            Some(a.side),
                            format!("{:?}", a.kind),
                            a.team.as_ref().unwrap().0.clone(),
                            a.champion.0.clone(),
                        )
                    })
                    .collect();
                assert_eq!(mine, draft, "{ctx} draft");
                let mut expected: Vec<(String, String, String, String)> = fg["participants"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|p| p["champion"].is_string())
                    .map(|p| {
                        (
                            p["player_id"].as_str().unwrap().to_string(),
                            p["champion"].as_str().unwrap().to_string(),
                            format!("{:?}", side(&p["side"])),
                            p["team_id"].as_str().unwrap().to_string(),
                        )
                    })
                    .collect();
                let mut got: Vec<_> = g
                    .participants
                    .iter()
                    .map(|p| {
                        (
                            p.player.0.clone(),
                            p.champion.0.clone(),
                            format!("{:?}", Some(p.side)),
                            p.team.0.clone(),
                        )
                    })
                    .collect();
                expected.sort();
                got.sort();
                assert_eq!(got, expected, "{ctx} participants");
                for (player, items) in &g.final_items {
                    let names: Vec<&str> = fg["final_items"][&player.0]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap())
                        .collect();
                    let resolved: Vec<_> = names
                        .iter()
                        .filter_map(|n| src.champions().resolve_item_name(n).map(|i| i.id))
                        .collect();
                    assert_eq!(items, &resolved, "{ctx} items of {player}");
                }
            }
        }
    }
    assert_eq!(n, 7, "fixture games");
}

#[test]
#[ignore = "needs GRID data"]
fn series_2885343_has_two_sessions_and_only_the_first_is_valid() {
    let s = source().series(&SeriesId("2885343".into())).unwrap();
    assert_eq!(s.sessions.len(), 2);
    assert!(s.sessions[0].valid);
    assert!(!s.sessions[1].valid);
    let first = &s.sessions[0].games;
    assert_eq!(first.len(), 2, "the 2-0");
    let winners: Vec<_> = first
        .iter()
        .map(|g| {
            let side = g.winner.unwrap();
            g.teams.iter().find(|t| t.2 == side).unwrap().0.clone()
        })
        .collect();
    assert_eq!(winners[0], winners[1], "same team won both");
}

#[test]
#[ignore = "needs GRID data; run with --release"]
fn full_corpus_parses_and_agrees_with_meta() {
    let start = Instant::now();
    let src = source();
    let meta = Meta::load(src.data_dir()).unwrap();
    let mut series = 0;
    let mut games = 0;
    let mut problems = Vec::new();
    let (mut no_draft, mut short_bans) = (0, 0);
    for e in &src.index().entries {
        let s = src.series(&e.series_id).unwrap();
        series += 1;
        games += s.games().count();
        problems.extend(meta.cross_check(&s, src.champions()));
        assert!(
            s.unresolved_champions.is_empty(),
            "{:?}",
            s.unresolved_champions
        );
        for g in s.games().filter(|g| g.winner.is_some()) {
            let picks = g
                .draft
                .actions
                .iter()
                .filter(|a| a.kind == core_model::ActionKind::Pick)
                .count();
            let bans = g.draft.actions.len() - picks;
            match (picks, bans) {
                (10, 10) => {}
                (0, 0) => no_draft += 1,
                (10, 8..=9) => short_bans += 1,
                other => panic!("{}: picks/bans {other:?}", g.game.game_id),
            }
        }
    }
    let elapsed = start.elapsed();
    assert_eq!(series, 745);
    assert_eq!(games, 1741);
    assert!(
        problems.is_empty(),
        "{} problems: {:#?}",
        problems.len(),
        &problems[..problems.len().min(20)]
    );
    // Measured, not assumed: 3 finished games have no draft events at all, and 18 have
    // 8–9 bans (skipped bans are recorded as missing events). Everything else is 10/10.
    assert_eq!((no_draft, short_bans), (3, 18));
    // Through the trait too (cheap sanity: first game).
    assert!(src.games().next().unwrap().is_ok());
    assert!(elapsed < Duration::from_secs(120), "took {elapsed:?}");
}
