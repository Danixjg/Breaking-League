//! Held-out draft metrics on GRID data. Needs the data clone (STL_DATA_DIR);
//! writes `.cache/metrics/draft.json` and the model the App loads to
//! `.cache/models/draft.json`. Run in release:
//! `cargo test -p draft-engine --release --test metrics -- --ignored --nocapture`
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "support/grid_lite.rs"]
mod grid_lite;

use champions::Champions;
use core_model::GameRecord;
use draft_engine::{is_test_draft, DraftModel, DRAFT_MODEL_FILE};
use std::path::PathBuf;

#[test]
#[ignore = "needs GRID data (STL_DATA_DIR)"]
fn draft_top5_beats_global_presence_on_held_out_series() {
    let champions = Champions::load_bundled().unwrap();
    let games: Vec<GameRecord> = grid_lite::load_all(&champions)
        .unwrap()
        .into_iter()
        .map(|g| g.record)
        .collect();
    let mut model = DraftModel::train(&games, &champions);
    let train = model.tune(&games, 5);
    let test = model.evaluate(games.iter().filter(|g| is_test_draft(g)), 5);
    println!("weights: {:?}", model.weights);
    println!("train (in-sample): {train:?}");
    println!(
        "held-out: {} games | bans {:.3} vs presence {:.3} | picks {:.3} vs presence {:.3} (role-filtered presence {:.3})",
        test.games,
        test.ban_model.rate(),
        test.ban_baseline.rate(),
        test.pick_model.rate(),
        test.pick_baseline.rate(),
        test.pick_baseline_role.rate()
    );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/metrics");
    std::fs::create_dir_all(&out).unwrap();
    let report = serde_json::json!({
        "weights": model.weights,
        "train_games": model.games(),
        "test": test,
    });
    std::fs::write(
        out.join("draft.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    model.save(&out.join("..").join(DRAFT_MODEL_FILE)).unwrap();
    assert!(test.ban_model.rate() > test.ban_baseline.rate());
    assert!(test.pick_model.rate() > test.pick_baseline.rate());
}
