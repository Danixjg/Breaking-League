//! Held-out draft metrics on GRID data, read with the test-only `grid_lite`
//! reader (it infers roles; `--bin train` reads through grid-adapter and gets
//! roles once Data lands them). Needs the data clone (STL_DATA_DIR); writes
//! `.cache/metrics/draft.json` and `.cache/models/draft.bin`. Run in release:
//! `cargo test -p draft-engine --release --test metrics -- --ignored --nocapture`
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "support/grid_lite.rs"]
mod grid_lite;

use champions::Champions;
use core_model::GameRecord;
use draft_engine::{fit, OutputPaths};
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
    let (model, report) = fit(&games, &champions);
    let t = &report.test;
    println!("weights: {:?}", report.weights);
    println!("validation: {:?}", report.validation);
    println!(
        "held-out: {} games | bans {:.3} vs presence {:.3} | picks {:.3} vs presence {:.3} (role-filtered presence {:.3}) | role coverage {:.3}",
        t.games,
        t.ban_model.rate(),
        t.ban_baseline.rate(),
        t.pick_model.rate(),
        t.pick_baseline.rate(),
        t.pick_baseline_role.rate(),
        report.role_coverage,
    );
    let out = OutputPaths::under(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache"));
    std::fs::create_dir_all(out.metrics.parent().unwrap()).unwrap();
    std::fs::write(&out.metrics, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    model.save(&out.model).unwrap();
    assert!(report.beats_baseline());
}
