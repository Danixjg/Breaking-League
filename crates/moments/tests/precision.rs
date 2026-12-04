//! Tag precision: scoring logic on synthetic moments, and the real-game report.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use core_model::{GameId, GameRecord, Moment, Side, Tag, Timeline};
use moments::precision::{GameLabels, Label, Labels, Report};
use moments::{detect, tags, ReviewConfig};
use std::path::PathBuf;

fn moment(t: u32, codes: &[&str]) -> Moment {
    Moment {
        game: game_ref(),
        t,
        window: (t.saturating_sub(45), t + 15),
        trigger: kill(t, "b1", "r1", v(0.0, 0.0)),
        tags: codes
            .iter()
            .map(|c| Tag {
                code: c.to_string(),
                side: Side::Red,
                players: vec![],
                detail: String::new(),
            })
            .collect(),
        focus: vec![],
    }
}

fn label(t: u32, codes: &[&str]) -> Label {
    Label {
        t,
        tags: codes.iter().map(|c| c.to_string()).collect(),
        note: None,
    }
}

#[test]
fn scores_tags_on_labelled_moments_only() {
    let moments = vec![
        moment(300, &[tags::ISOLATED_DEATH]),
        moment(900, &[tags::OUTNUMBERED_FIGHT, tags::LATE_ROTATION]),
        moment(1500, &[tags::ISOLATED_DEATH]), // not labelled: not scored
    ];
    let labels = GameLabels {
        game_id: GameId("g-test".into()),
        moments: vec![
            label(310, &[tags::ISOLATED_DEATH]),
            label(890, &[tags::OUTNUMBERED_FIGHT]),
            label(895, &[]),  // same moment, scored once
            label(2000, &[]), // nothing detected there
        ],
    };
    let mut r = Report::default();
    r.add_game(&moments, &labels);

    let iso = r.per_tag[tags::ISOLATED_DEATH];
    assert_eq!((iso.true_pos, iso.false_pos), (1, 0));
    let out = r.per_tag[tags::OUTNUMBERED_FIGHT];
    assert_eq!((out.true_pos, out.false_pos), (1, 0));
    let late = r.per_tag[tags::LATE_ROTATION];
    assert_eq!((late.true_pos, late.false_pos), (0, 1));
    assert_eq!(r.overall().precision(), Some(2.0 / 3.0));
    assert_eq!((r.matched_labels, r.unmatched_labels), (3, 1));
    assert!(r.table().contains("OVERALL"));
}

#[test]
fn labels_file_format_round_trips() {
    let json = r#"{"games":[{"game_id":"g1","moments":[{"t":1218,"tags":["DIED_BEFORE_OBJECTIVE"],"note":"jungler dead at baron"}]}]}"#;
    let l: Labels = serde_json::from_str(json).unwrap();
    assert_eq!(l.games[0].moments[0].t, 1218);
    assert_eq!(
        serde_json::from_str::<Labels>(&serde_json::to_string(&l).unwrap()).unwrap(),
        l
    );
}

/// `{ "record": GameRecord, "timeline": Timeline }`, one file per labelled game.
#[derive(serde::Deserialize)]
struct LabelledGame {
    record: GameRecord,
    timeline: Timeline,
}

fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".cache")
        .join("fixtures")
}

/// Local only. Needs `.cache/fixtures/moments_labels.json` (hand labels) and, per game,
/// `.cache/fixtures/moments/{game_id}.json` written from the grid-adapter output.
/// Run: `cargo test -p moments --test precision -- --ignored --nocapture`
#[test]
#[ignore = "needs hand labels and real games in .cache/ (licensed data)"]
fn precision_on_labelled_games() {
    let dir = cache_dir();
    let labels: Labels = serde_json::from_str(
        &std::fs::read_to_string(dir.join("moments_labels.json")).expect("moments_labels.json"),
    )
    .expect("labels parse");
    let cfg = ReviewConfig::default();
    let mut report = Report::default();
    for game in &labels.games {
        let path = dir.join("moments").join(format!("{}.json", game.game_id));
        let g: LabelledGame = serde_json::from_str(
            &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
        .expect("game parse");
        report.add_game(&detect(&g.timeline, &g.record, &cfg), game);
    }
    println!("{}", report.table());
    let overall = report.overall().precision().unwrap_or(0.0);
    for (code, c) in &report.per_tag {
        if let Some(p) = c.precision() {
            assert!(
                p >= 0.6,
                "{code} precision {p:.2} < 0.6: fix or drop the tag"
            );
        }
    }
    assert!(overall >= 0.8, "overall precision {overall:.2} < 0.8");
}
