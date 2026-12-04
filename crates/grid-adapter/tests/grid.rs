//! Checks against the real GRID data and the golden fixtures in
//! `.cache/fixtures/expected/` (licensed extracts, generated locally, never committed):
//!
//!     STL_DATA_DIR=../stl-hackathon-2026-grid-starter python tools/fixtures/make_expected.py
//!     cargo test --release -p grid-adapter --test grid -- --ignored
#![allow(clippy::expect_used, clippy::unwrap_used)]

use core_model::{GameEvent, MatchSource, Objective, SeriesId, Side};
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
                let tl = src.timeline(&g.game).unwrap();
                assert_eq!(
                    fg["frames"].as_u64(),
                    g.duration_s.map(|_| tl.frames.len() as u64),
                    "{ctx} frames"
                );
                let kills: Vec<(u64, String, String)> = tl
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        GameEvent::Kill {
                            t,
                            killer: Some(k),
                            victim,
                            ..
                        } => Some((u64::from(*t), k.0.clone(), victim.0.clone())),
                        _ => None,
                    })
                    .take(3)
                    .collect();
                let expected_kills: Vec<(u64, String, String)> = fg["first_kills"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|k| {
                        (
                            k["t"].as_u64().unwrap(),
                            k["killer_id"].as_str().unwrap().to_string(),
                            k["victim_id"].as_str().unwrap().to_string(),
                        )
                    })
                    .collect();
                assert_eq!(kills, expected_kills, "{ctx} first kills");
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

#[test]
#[ignore = "needs GRID data; run with --release"]
fn full_corpus_timelines_hold_their_invariants() {
    let start = Instant::now();
    let src = source();
    let (mut games, mut frames, mut kills, mut objectives) = (0usize, 0usize, 0usize, 0usize);
    let (mut dragons, mut plates, mut towers, mut nexus, mut pauses) = (0, 0, 0, 0, 0);
    let mut stale = 0usize;
    let (mut purchases, mut undos) = (0usize, 0usize);
    let mut positions = 0usize;
    for e in &src.index().entries {
        let s = src.series(&e.series_id).unwrap();
        let refs: Vec<_> = s.games().map(|g| g.game.clone()).collect();
        let tls = src.timelines(&refs).unwrap();
        for (g, tl) in s.games().zip(&tls) {
            games += 1;
            frames += tl.frames.len();
            if let Some(d) = g.duration_s {
                assert_eq!(tl.frames.len() as u32, d / 60 + 1, "{}", g.game.game_id);
            }
            for (i, f) in tl.frames.iter().enumerate() {
                assert_eq!(f.t, 60 * i as u32, "{}", g.game.game_id);
                assert!(f.players.len() <= 10, "{}", g.game.game_id);
                for p in &f.players {
                    if let Some(v) = p.position {
                        positions += 1;
                        // Union of the two `map.bounds` seen in the corpus.
                        assert!((0.0..=16000.0).contains(&v.x), "{v:?}");
                        assert!((-300.0..=16000.0).contains(&v.y), "{v:?}");
                        if p.position_age_s.is_some_and(|a| a > 10) {
                            stale += 1;
                        }
                    }
                }
            }
            assert!(tl.events.windows(2).all(|w| w[0].t() <= w[1].t()));
            for ev in &tl.events {
                match ev {
                    GameEvent::Kill { .. } => kills += 1,
                    GameEvent::Objective { kind, .. } => {
                        objectives += 1;
                        match kind {
                            Objective::Dragon(_) => dragons += 1,
                            Objective::TurretPlate => plates += 1,
                            Objective::Tower => towers += 1,
                            Objective::Nexus => nexus += 1,
                            _ => {}
                        }
                    }
                    GameEvent::Paused { .. } => pauses += 1,
                    GameEvent::ItemPurchased { .. } => purchases += 1,
                    GameEvent::ItemUndone { .. } => undos += 1,
                    _ => {}
                }
            }
        }
    }
    let elapsed = start.elapsed();
    eprintln!(
        "games {games}, frames {frames}, kills {kills}, objectives {objectives} \
         (dragons {dragons}, plates {plates}, towers {towers}, nexus {nexus}), pauses {pauses}, items purchased {purchases} undone {undos}, \
         positions older than 10 s: {stale} of {positions}, {elapsed:?}"
    );
    assert_eq!(games, 1741);
    assert!(elapsed < Duration::from_secs(120), "took {elapsed:?}");
}

/// Pros almost never change role, so a player-game whose inferred role differs
/// from that player's most frequent one is (nearly always) an inference error.
#[test]
#[ignore = "needs GRID data; run with --release"]
fn inferred_roles_are_consistent_per_player() {
    use core_model::Role;
    use std::collections::HashMap;
    const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];
    let src = source();
    let mut by_player: HashMap<String, Vec<(Role, f32, String)>> = HashMap::new();
    for e in &src.index().entries {
        let s = src.series(&e.series_id).unwrap();
        for session in &s.sessions {
            for g in &session.games {
                for side in [Side::Blue, Side::Red] {
                    let team: Vec<_> = g.participants.iter().filter(|p| p.side == side).collect();
                    if team.len() != 5 {
                        continue;
                    }
                    let mut roles: Vec<Role> = team.iter().map(|p| p.role.unwrap()).collect();
                    roles.sort_by_key(|r| ROLES.iter().position(|x| x == r));
                    assert_eq!(roles, ROLES, "{} {side:?}", g.game.game_id);
                    let conf = session
                        .role_confidence
                        .iter()
                        .find(|c| c.game == g.game.game_id && c.side == side)
                        .unwrap()
                        .confidence;
                    for p in team {
                        by_player.entry(p.player.0.clone()).or_default().push((
                            p.role.unwrap(),
                            conf,
                            format!("{} {} {}", g.game.game_id, p.name, p.champion.0),
                        ));
                    }
                }
            }
        }
    }
    let mut confusion: HashMap<(Role, Role), usize> = HashMap::new();
    let (mut total, mut off, mut off_low_conf) = (0usize, 0usize, 0usize);
    let mut examples = Vec::new();
    for games in by_player.values() {
        let main = ROLES
            .iter()
            .max_by_key(|r| games.iter().filter(|g| g.0 == **r).count())
            .copied()
            .unwrap();
        for (role, conf, what) in games {
            total += 1;
            if *role != main {
                off += 1;
                if *conf < 0.3 {
                    off_low_conf += 1;
                }
                *confusion.entry((main, *role)).or_default() += 1;
                if examples.len() < 15 {
                    examples.push(format!("{what}: main {main:?}, got {role:?} ({conf:.2})"));
                }
            }
        }
    }
    let mut c: Vec<_> = confusion.into_iter().collect();
    c.sort_by_key(|x| std::cmp::Reverse(x.1));
    eprintln!(
        "player-games {total}, off main role {off} ({:.2} %), of which confidence < 0.3: {off_low_conf}\n\
         confusions (main -> inferred): {c:?}\n{}",
        100.0 * off as f64 / total as f64,
        examples.join("\n")
    );
    assert!(off as f64 / total as f64 <= 0.01, "{off} of {total}");
}

/// `.cache/fixtures/roles.json`: roles of the fixture players, labelled by hand
/// (by in-game name; GRID-derived, so local only).
#[test]
#[ignore = "needs GRID data and the local hand labels"]
fn fixture_roles_match_hand_labels() {
    let src = source();
    let labels: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join(".cache/fixtures/roles.json"))
            .expect("write .cache/fixtures/roles.json"),
    )
    .unwrap();
    let mut checked = 0;
    for sid in ["2754536", "2885343", "2980509"] {
        let s = src.series(&SeriesId(sid.into())).unwrap();
        for g in s.games() {
            for p in &g.participants {
                let want = labels[&p.name]
                    .as_str()
                    .unwrap_or_else(|| panic!("label {}", p.name));
                assert_eq!(
                    format!("{:?}", p.role.unwrap()),
                    want,
                    "{sid} {} {} ({})",
                    g.game.game_id,
                    p.name,
                    p.champion
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 60, "six games with champions");
}

/// Series 2877305 rolls its first game back (`series-!started-game`, then every
/// draft action undone) and replays it under a new id.
#[test]
#[ignore = "needs GRID data"]
fn rolled_back_game_2877305_is_dropped() {
    let s = source().series(&SeriesId("2877305".into())).unwrap();
    let ids: Vec<&str> = s.games().map(|g| g.game.game_id.0.as_str()).collect();
    assert!(
        !ids.contains(&"43f99b78-de6d-463b-bcc4-83a4f9408902"),
        "{ids:?}"
    );
    let first = s.games().next().unwrap();
    assert_eq!(first.game.game_number, 1);
    assert_eq!(first.draft.actions.len(), 20);
}
