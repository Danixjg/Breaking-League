//! `cargo run --release -p grid-adapter --bin census`
//!
//! Parses every series in `$STL_DATA_DIR/lol/series.csv`, cross-checks it with
//! `meta/`, and writes `.cache/census.json` (GRID-derived: never commit it).

use grid_adapter::census::Census;
use grid_adapter::meta::Meta;
use grid_adapter::GridSource;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let source = GridSource::from_env()?;
    let meta = Meta::load(source.data_dir())?;
    let entries = &source.index().entries;
    let census = Mutex::new(Census::default());
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(entry) = entries.get(i) else { break };
                let result = source.series(&entry.series_id);
                let mut c = census.lock().unwrap_or_else(|e| e.into_inner());
                match result {
                    Ok(s) => {
                        let problems = meta.cross_check(&s, source.champions());
                        c.add(&s, problems);
                    }
                    Err(e) => c.errors.push(format!("{}: {e}", entry.series_id)),
                }
            });
        }
    });
    let mut census = census.into_inner().unwrap_or_else(|e| e.into_inner());
    census.multi_session_series.sort();
    census.incomplete_drafts.sort();
    census.incomplete_drafts_finished.sort();
    census.meta_mismatches.sort();
    census.errors.sort();
    census.finish();
    census.elapsed_s = start.elapsed().as_secs_f64();

    let out = PathBuf::from(".cache").join("census.json");
    std::fs::create_dir_all(".cache")?;
    std::fs::write(&out, serde_json::to_string_pretty(&census)?)?;
    println!("{}", census.summary());
    println!("wrote {}", out.display());
    Ok(())
}
