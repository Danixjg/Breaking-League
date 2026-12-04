//! Trains the item model on the GRID data and writes it where the App looks.
//!
//! `cargo run --release -p itemization --bin train [-- --cache <dir>]`
//!
//! Reads `STL_DATA_DIR` (default: `stl-hackathon-2026-grid-starter` next to the
//! workspace). Writes `<cache>/models/items.bin` and `<cache>/metrics/items.json`
//! (default cache: the workspace's `.cache/`, which is git-ignored).

use grid_adapter::GridSource;
use itemization::{train_and_report, OutputPaths};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn cache_dir() -> Result<PathBuf, String> {
    let mut args = std::env::args().skip(1);
    let mut cache = workspace().join(".cache");
    while let Some(a) = args.next() {
        match a.as_str() {
            "--cache" => cache = args.next().ok_or("--cache needs a directory")?.into(),
            other => return Err(format!("unknown argument {other:?} (try --cache <dir>)")),
        }
    }
    Ok(cache)
}

fn data_dir() -> PathBuf {
    std::env::var_os("STL_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            workspace()
                .join("..")
                .join("stl-hackathon-2026-grid-starter")
        })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let out = OutputPaths::under(&cache_dir()?);
    let data = data_dir();
    eprintln!("reading GRID data from {}", data.display());
    let source = GridSource::new(&data)?;
    let r = train_and_report(&source, source.champions(), &out)?;
    let t = &r.test;
    println!(
        "trained on {} games, params {:?} (saved with {:?})",
        r.train_games, r.params, r.app_params
    );
    println!(
        "held-out ({} players, {} items): comp-aware {:.3} vs overall top {:.3} | boots {:.3}",
        t.players,
        t.items,
        t.model_rate(),
        t.baseline_rate(),
        t.boots_rate(),
    );
    if r.role_coverage == 0.0 {
        eprintln!("warning: the data has no roles yet; plans use all-role stats and the metric has no players");
    }
    if r.timeline_coverage == 0.0 {
        eprintln!("warning: no timelines yet; plans have no purchase times or pro examples");
    }
    if !r.beats_baseline() {
        eprintln!("warning: the plan does not beat the overall-top baseline on held-out games");
    }
    println!("model:   {}", out.model.display());
    println!("metrics: {}", out.metrics.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("train: {e}");
            ExitCode::FAILURE
        }
    }
}
