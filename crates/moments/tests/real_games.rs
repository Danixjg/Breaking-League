//! Invariants of `detect` on every real game dumped to `.cache/fixtures/moments/`
//! (licensed data, local only; write them with
//! `cargo run -p moments --example real_games -- dump <series_id>...`).
//! Run: `cargo test -p moments --test real_games -- --ignored --nocapture`
#![allow(clippy::expect_used, clippy::unwrap_used)]

use core_model::{GameRecord, Timeline};
use moments::{detect, for_player, tags, ReviewConfig};
use std::path::PathBuf;

#[derive(serde::Deserialize)]
struct Game {
    record: GameRecord,
    timeline: Timeline,
}

fn games() -> Vec<(String, Game)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/fixtures/moments");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let g: Game = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            out.push((path.display().to_string(), g));
        }
    }
    assert!(!out.is_empty(), "no games in {}", dir.display());
    out
}

#[test]
#[ignore = "needs real games in .cache/fixtures/moments (licensed data)"]
fn moments_on_real_games_are_well_formed() {
    let cfg = ReviewConfig::default();
    let mut total = 0;
    for (path, g) in games() {
        let ms = detect(&g.timeline, &g.record, &cfg);
        assert!(!ms.is_empty(), "{path}: no moments");
        total += ms.len();
        for pair in ms.windows(2) {
            assert!(
                pair[0].window.1 <= pair[1].window.0,
                "{path}: overlapping windows {:?} {:?}",
                pair[0].window,
                pair[1].window
            );
        }
        for m in &ms {
            assert_eq!(m.game, g.timeline.game, "{path}");
            assert!(
                m.window.0 <= m.t && m.t <= m.window.1,
                "{path}: t outside window"
            );
            for t in &m.tags {
                assert!(tags::ALL.contains(&t.code.as_str()), "{path}: {}", t.code);
                assert!(
                    t.detail.chars().any(|c| c.is_ascii_digit()),
                    "{path}: {}",
                    t.detail
                );
            }
        }
        for p in &g.record.participants {
            assert!(for_player(&ms, &p.player).len() <= ms.len());
        }
        let focused: usize = g
            .record
            .participants
            .iter()
            .map(|p| for_player(&ms, &p.player).len())
            .sum();
        assert!(focused > 0, "{path}: no player is in any moment");
    }
    println!("{total} moments checked");
}
