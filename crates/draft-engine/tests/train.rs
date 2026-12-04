//! End-to-end training (what `--bin train` runs) on synthetic games.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{GameRecord, GameRef, MatchSource, Timeline};
use draft_engine::{
    fit, is_test_draft, train_and_report, DraftModel, DraftReport, ModelError, OutputPaths,
    METRIC_K, MODEL_FORMAT,
};
use std::path::{Path, PathBuf};
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("draft-engine-train-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[derive(Debug, thiserror::Error)]
#[error("broken source")]
struct Broken;

struct Source(Option<Vec<GameRecord>>);

impl MatchSource for Source {
    type Error = Broken;
    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Broken>> + '_> {
        match &self.0 {
            Some(g) => Box::new(g.iter().cloned().map(Ok)),
            None => Box::new(std::iter::once(Err(Broken))),
        }
    }
    fn timeline(&self, _game: &GameRef) -> Result<Timeline, Broken> {
        Err(Broken)
    }
}

/// Training series plus held-out test series.
fn dataset() -> Vec<GameRecord> {
    let mut rng = Rng::new(11);
    let mut g = games(80, 6, &meta());
    g.extend(
        test_series(20)
            .iter()
            .map(|s| game(s, 1, true, &meta(), &mut rng)),
    );
    g
}

#[test]
fn output_paths_are_the_files_the_app_loads() {
    let out = OutputPaths::under(Path::new("cache"));
    assert_eq!(
        out.model,
        Path::new("cache").join("models").join("draft.bin")
    );
    assert_eq!(
        out.metrics,
        Path::new("cache").join("metrics").join("draft.json")
    );
}

#[test]
fn train_and_report_writes_a_loadable_model_and_metrics() {
    let dir = scratch("e2e");
    let out = OutputPaths::under(&dir);
    let g = dataset();
    let report = train_and_report(&Source(Some(g.clone())), &base(), &out).unwrap();

    let (expected, expected_report) = fit(&g, &base());
    assert_eq!(report, expected_report);
    assert_eq!(DraftModel::load(&out.model).unwrap(), expected);
    let written: DraftReport =
        serde_json::from_slice(&std::fs::read(&out.metrics).unwrap()).unwrap();
    assert_eq!(written, report);

    assert_eq!(report.format, MODEL_FORMAT);
    assert_eq!(report.k, METRIC_K);
    assert_eq!(report.weights, expected.weights);
    assert_eq!(
        report.test.games as usize,
        g.iter().filter(|x| is_test_draft(x)).count()
    );
    assert!(report.validation.games > 0);
    assert!(report.role_coverage > 0.99, "{}", report.role_coverage);
    // Synthetic bans follow presence exactly, so only picks can beat the baseline here.
    assert!(report.test.pick_model.rate() > report.test.pick_baseline.rate());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fitting_never_reads_test_series() {
    let g = dataset();
    let without_test: Vec<GameRecord> = g.iter().filter(|x| !is_test_draft(x)).cloned().collect();
    assert_eq!(fit(&g, &base()).0, fit(&without_test, &base()).0);
}

#[test]
fn source_errors_are_reported_and_nothing_is_written() {
    let dir = scratch("broken");
    let out = OutputPaths::under(&dir);
    match train_and_report(&Source(None), &base(), &out) {
        Err(ModelError::Source(msg)) => assert!(msg.contains("broken source"), "{msg}"),
        other => panic!("expected Source, got {other:?}"),
    }
    assert!(!out.model.exists() && !out.metrics.exists());
}
