//! End-to-end item training (what `--bin train` runs) on synthetic games.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{GameRecord, GameRef, MatchSource, Timeline};
use itemization::{
    fit, is_test_game, is_validation_series, train_and_report, ItemModel, ItemReport, ModelError,
    OutputPaths, MODEL_FORMAT, SITUATIONAL_MAX,
};
use std::path::{Path, PathBuf};
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("itemization-train-{name}-{}", std::process::id()));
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
    fn timeline(&self, game: &GameRef) -> Result<Timeline, Broken> {
        let games = self.0.as_ref().ok_or(Broken)?;
        games
            .iter()
            .find(|g| &g.game == game)
            .map(timeline)
            .ok_or(Broken)
    }
}

/// Training series (some fall in the validation slice) plus test series.
fn dataset_with_test() -> Vec<GameRecord> {
    let mut g = dataset(60, 60);
    for (i, s) in test_series(12).iter().enumerate() {
        g.push(if i % 2 == 0 {
            game(s, 1, MAGIC_COMP, &[MERCS, SUNFIRE, KAENIC, THORNMAIL])
        } else {
            game(
                s,
                1,
                PHYSICAL_COMP,
                &[STEELCAPS, SUNFIRE, RANDUIN, THORNMAIL],
            )
        });
    }
    g
}

fn tl_of(games: &[GameRecord]) -> impl Fn(&GameRef) -> Option<Timeline> + '_ {
    move |r| games.iter().find(|g| &g.game == r).map(timeline)
}

#[test]
fn output_paths_are_the_files_the_app_loads() {
    let out = OutputPaths::under(Path::new("cache"));
    assert_eq!(
        out.model,
        Path::new("cache").join("models").join("items.bin")
    );
    assert_eq!(
        out.metrics,
        Path::new("cache").join("metrics").join("items.json")
    );
}

#[test]
fn train_and_report_writes_a_loadable_model_and_metrics() {
    let dir = scratch("e2e");
    let out = OutputPaths::under(&dir);
    let g = dataset_with_test();
    assert!(g.iter().any(|x| is_validation_series(&x.game.series_id)));
    let report = train_and_report(&Source(Some(g.clone())), &base(), &out).unwrap();

    let (expected, expected_report) = fit(&g, &tl_of(&g), &base());
    assert_eq!(report, expected_report);
    let loaded = ItemModel::load(&out.model).unwrap();
    assert_eq!(loaded, expected);
    assert_eq!(loaded.params.situational_max, SITUATIONAL_MAX);
    let written: ItemReport =
        serde_json::from_slice(&std::fs::read(&out.metrics).unwrap()).unwrap();
    assert_eq!(written, report);

    assert_eq!(report.format, MODEL_FORMAT);
    assert!(report.validation.items > 0);
    assert!(report.role_coverage > 0.99 && report.timeline_coverage > 0.99);
    assert_eq!(
        report.test.players as usize,
        g.iter().filter(|x| is_test_game(x)).count()
    );
    assert!(report.beats_baseline(), "{report:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fitting_never_reads_test_series() {
    let g = dataset_with_test();
    let without: Vec<GameRecord> = g.iter().filter(|x| !is_test_game(x)).cloned().collect();
    assert_eq!(
        fit(&g, &tl_of(&g), &base()).0,
        fit(&without, &tl_of(&without), &base()).0
    );
}

#[test]
fn source_errors_are_reported_and_nothing_is_written() {
    let dir = scratch("broken");
    let out = OutputPaths::under(&dir);
    assert!(matches!(
        train_and_report(&Source(None), &base(), &out),
        Err(ModelError::Source(_))
    ));
    assert!(!out.model.exists());
}
