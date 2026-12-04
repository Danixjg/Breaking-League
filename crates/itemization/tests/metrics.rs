//! Held-out item metric on GRID data. Needs the data clone (STL_DATA_DIR);
//! writes `.cache/metrics/items.json` and the model the App loads to
//! `.cache/models/items.json`. Run in release:
//! `cargo test -p itemization --release --test metrics -- --ignored --nocapture`
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../../draft-engine/tests/support/grid_lite.rs"]
mod grid_lite;

use champions::Champions;
use core_model::split::{fnv1a64, is_test};
use core_model::{GameRecord, GameRef, Timeline};
use itemization::{is_test_game, ItemModel, ItemParams, ITEM_MODEL_FILE, SITUATIONAL_MAX};
use std::collections::HashMap;
use std::path::PathBuf;

/// Validation series for tuning: a slice of the *training* series (never test).
fn is_validation(g: &GameRecord) -> bool {
    !is_test(&g.game.series_id) && fnv1a64(g.game.series_id.0.as_bytes()) % 5 == 1
}

#[test]
#[ignore = "needs GRID data (STL_DATA_DIR)"]
fn comp_aware_core_beats_overall_top_items_on_held_out_series() {
    let champions = Champions::load_bundled().unwrap();
    let loaded = grid_lite::load_all(&champions).unwrap();
    let timelines: HashMap<GameRef, Timeline> = loaded
        .iter()
        .map(|g| (g.record.game.clone(), g.timeline.clone()))
        .collect();
    let games: Vec<GameRecord> = loaded.into_iter().map(|g| g.record).collect();
    let tl = |r: &GameRef| timelines.get(r).cloned();

    // 1. Tune on train-only: fit without the validation series, score on them.
    let fit: Vec<GameRecord> = games
        .iter()
        .filter(|g| !is_validation(g))
        .cloned()
        .collect();
    let val: Vec<&GameRecord> = games
        .iter()
        .filter(|g| g.game.valid && is_validation(g))
        .collect();
    let partial = ItemModel::train(&fit, &tl, &champions);
    let mut best: Option<(f32, ItemParams)> = None;
    for shrink in [10.0, 30.0, 100.0, 200.0, 400.0] {
        for core_size in [3, 4] {
            for situational_max in [1, 2, 3] {
                for min_lift in [1.1, 1.2, 1.5] {
                    let p = ItemParams {
                        shrink,
                        core_size,
                        situational_max,
                        min_lift,
                        ..ItemParams::default()
                    };
                    let m = partial.clone().with_params(p).evaluate(val.iter().copied());
                    let gain = m.model_rate() - m.baseline_rate();
                    if best.is_none_or(|(b, _)| gain > b) {
                        best = Some((gain, p));
                    }
                }
            }
        }
    }
    let (val_gain, params) = best.unwrap();
    println!("validation gain {val_gain:.4} with {params:?}");

    // 2. Train on every training series with those params; score on test.
    let model = ItemModel::train(&games, &tl, &champions).with_params(params);
    let m = model.evaluate(games.iter().filter(|g| is_test_game(g)));
    println!(
        "held-out: {} players, {} items | comp-aware {:.3} vs overall top {:.3} | boots {:.3}",
        m.players,
        m.items,
        m.model_rate(),
        m.baseline_rate(),
        m.boots_rate()
    );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/metrics");
    std::fs::create_dir_all(&out).unwrap();
    let report = serde_json::json!({ "params": params, "validation_gain": val_gain, "test": m });
    std::fs::write(
        out.join("items.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    // The model the App loads: the fitted params, but the UI's full situational list.
    let app_params = ItemParams {
        situational_max: SITUATIONAL_MAX,
        ..params
    };
    model
        .with_params(app_params)
        .save(&out.join("..").join(ITEM_MODEL_FILE))
        .unwrap();
    assert!(m.model_rate() > m.baseline_rate());
}
