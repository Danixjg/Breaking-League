//! Held-out item metric on GRID data, read with the test-only `grid_lite`
//! reader (inferred roles, item timelines). `--bin train` does the same through
//! grid-adapter once Data lands roles and timelines. Needs the data clone
//! (STL_DATA_DIR); writes `.cache/metrics/items.json` and `.cache/models/items.bin`.
//! Run in release:
//! `cargo test -p itemization --release --test metrics -- --ignored --nocapture`
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../../draft-engine/tests/support/grid_lite.rs"]
mod grid_lite;

use champions::Champions;
use core_model::{GameRecord, GameRef, Timeline};
use itemization::{fit, OutputPaths};
use std::collections::HashMap;
use std::path::PathBuf;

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
    let (model, report) = fit(&games, &|r| timelines.get(r).cloned(), &champions);
    let m = &report.test;
    println!(
        "validation gain {:.4} with {:?}",
        report.validation_gain, report.params
    );
    println!(
        "held-out: {} players, {} items | comp-aware {:.3} vs overall top {:.3} | boots {:.3} | roles {:.3}, timelines {:.3}",
        m.players,
        m.items,
        m.model_rate(),
        m.baseline_rate(),
        m.boots_rate(),
        report.role_coverage,
        report.timeline_coverage,
    );
    let out = OutputPaths::under(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache"));
    std::fs::create_dir_all(out.metrics.parent().unwrap()).unwrap();
    std::fs::write(&out.metrics, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    model.save(&out.model).unwrap();
    assert!(report.beats_baseline());
}
