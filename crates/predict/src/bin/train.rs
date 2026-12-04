//! `cargo run --release -p predict --bin train -- [--synthetic N | --data DIR] [...]`
//!
//! Trains the next-minute macro model on every valid game outside the test
//! split and writes `.cache/models/predict.bin` and `.cache/metrics/predict.json`
//! (GRID-derived: never commit them). `--help` lists the options.

use predict::cli::{parse, summary, CliError, FirstSeries, SourceArg, SyntheticSource};
use predict::predictor::{train_and_report, OutputPaths, PredictError};
use predict::zones::Bounds;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let args = match parse(std::env::args().skip(1), threads) {
        Ok(a) => a,
        Err(CliError::Help) => {
            println!("{}", predict::cli::USAGE);
            return Ok(());
        }
        Err(e) => {
            eprintln!("{e}\n\n{}", predict::cli::USAGE);
            std::process::exit(2);
        }
    };
    let root = workspace_root();
    let out = OutputPaths::under(args.out_root.as_deref().unwrap_or(&root));
    let start = Instant::now();
    let progress = |done: usize, total: usize| {
        if done.is_multiple_of(50) || done == total {
            eprintln!(
                "  {done}/{total} games ({:.0} s)",
                start.elapsed().as_secs_f32()
            );
        }
    };
    let result = match &args.source {
        SourceArg::Synthetic(n) => {
            eprintln!("training on {n} synthetic games");
            let src = SyntheticSource::new(*n);
            let src = FirstSeries {
                inner: &src,
                max: args.max_series,
            };
            train_and_report(&src, &args.params, Bounds::default(), &out, &progress)
        }
        SourceArg::Grid(dir) => {
            let dir = match dir {
                Some(d) => d.clone(),
                None => champions::stl_data_dir(std::env::var_os("STL_DATA_DIR").as_deref(), &root),
            };
            eprintln!("training on GRID data in {}", dir.display());
            let src = grid_adapter::GridSource::new(dir)?;
            let src = FirstSeries {
                inner: &src,
                max: args.max_series,
            };
            train_and_report(&src, &args.params, Bounds::default(), &out, &progress)
        }
    };
    let metrics = match result {
        Err(PredictError::NoTrainingData) => {
            eprintln!(
                "no training samples: every game was invalid, in the test split, or its timeline failed to load"
            );
            std::process::exit(1);
        }
        r => r?,
    };
    print!("{}", summary(&metrics));
    for n in &metrics.notes {
        println!("note: {n}");
    }
    println!(
        "wrote {} and {} in {:.0} s",
        out.model.display(),
        out.metrics.display(),
        start.elapsed().as_secs_f32()
    );
    Ok(())
}
