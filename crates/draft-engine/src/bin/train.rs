//! Trains the draft model on the GRID data and writes it where the App looks.
//!
//! `cargo run --release -p draft-engine --bin train [-- --cache <dir>]`
//!
//! Reads `STL_DATA_DIR` (default: `stl-hackathon-2026-grid-starter` next to the
//! workspace). Writes `<cache>/models/draft.bin` and `<cache>/metrics/draft.json`
//! (default cache: the workspace's `.cache/`, which is git-ignored).

use draft_engine::{train_and_report, OutputPaths};
use grid_adapter::GridSource;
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
        "trained on {} games, weights {:?}",
        r.train_games, r.weights
    );
    println!(
        "held-out ({} games, top-{}): bans {:.3} vs presence {:.3} | picks {:.3} vs presence {:.3} (role-filtered presence {:.3})",
        t.games,
        r.k,
        t.ban_model.rate(),
        t.ban_baseline.rate(),
        t.pick_model.rate(),
        t.pick_baseline.rate(),
        t.pick_baseline_role.rate(),
    );
    if r.role_coverage == 0.0 {
        eprintln!("warning: the data has no roles yet; role fit and role filters are off");
    }
    if !r.beats_baseline() {
        eprintln!("warning: the model does not beat the presence baseline on held-out games");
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
