//! Saving/loading the item model (the App loads it from `.cache/`) and
//! training straight from a `MatchSource`.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{GameRecord, GameRef, MatchSource, Timeline};
use itemization::{ItemModel, ItemParams, ModelError, ITEM_MODEL_FILE, MODEL_FORMAT, MODEL_MAGIC};
use std::path::PathBuf;
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("itemization-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn train(games: &[GameRecord]) -> ItemModel {
    let tl =
        |r: &GameRef| -> Option<Timeline> { games.iter().find(|g| &g.game == r).map(timeline) };
    ItemModel::train(games, &tl, &base())
}

#[derive(Debug, thiserror::Error)]
#[error("broken source")]
struct Broken;

struct Source {
    games: Vec<GameRecord>,
    fail_games: bool,
    /// Timelines fail for every game: training goes on without purchase times.
    fail_timelines: bool,
}

impl MatchSource for Source {
    type Error = Broken;

    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Broken>> + '_> {
        if self.fail_games {
            Box::new(std::iter::once(Err(Broken)))
        } else {
            Box::new(self.games.iter().cloned().map(Ok))
        }
    }

    fn timeline(&self, game: &GameRef) -> Result<Timeline, Broken> {
        if self.fail_timelines {
            return Err(Broken);
        }
        self.games
            .iter()
            .find(|g| &g.game == game)
            .map(timeline)
            .ok_or(Broken)
    }
}

#[test]
fn save_then_load_round_trips() {
    let dir = scratch("roundtrip");
    let model = train(&dataset(25, 25)).with_params(ItemParams {
        situational_max: 1,
        ..ItemParams::default()
    });
    let path = dir.join(ITEM_MODEL_FILE);
    model.save(&path).unwrap();
    assert_eq!(ItemModel::load(&path).unwrap(), model);
}

#[test]
fn load_errors_are_typed() {
    let dir = scratch("errors");
    let path = dir.join("items.bin");
    match ItemModel::load(&path) {
        Err(e @ ModelError::Io { .. }) => assert!(e.to_string().contains("items.bin"), "{e}"),
        other => panic!("expected Io, got {other:?}"),
    }
    std::fs::write(&path, "{").unwrap();
    assert!(matches!(
        ItemModel::load(&path),
        Err(ModelError::NotAModel { .. })
    ));
    let bytes = train(&dataset(5, 5)).to_bytes().unwrap();
    assert!(bytes.starts_with(MODEL_MAGIC));
    std::fs::write(&path, &bytes[..bytes.len() - 2]).unwrap();
    assert!(matches!(
        ItemModel::load(&path),
        Err(ModelError::Decode { .. })
    ));
    let mut stale = bytes.clone();
    stale[8..12].copy_from_slice(&(MODEL_FORMAT + 7).to_le_bytes());
    std::fs::write(&path, stale).unwrap();
    assert!(matches!(
        ItemModel::load(&path),
        Err(ModelError::Format { found, .. }) if found == MODEL_FORMAT + 7
    ));
}

#[test]
fn train_from_source_matches_train_with_timelines() {
    let g = dataset(25, 25);
    let source = Source {
        games: g.clone(),
        fail_games: false,
        fail_timelines: false,
    };
    assert_eq!(ItemModel::train_from(&source, &base()).unwrap(), train(&g));
}

#[test]
fn missing_timelines_still_train_without_purchase_times() {
    let g = dataset(25, 25);
    let source = Source {
        games: g.clone(),
        fail_games: false,
        fail_timelines: true,
    };
    let none = |_: &GameRef| -> Option<Timeline> { None };
    assert_eq!(
        ItemModel::train_from(&source, &base()).unwrap(),
        ItemModel::train(&g, &none, &base())
    );
}

#[test]
fn train_from_source_reports_game_errors() {
    let source = Source {
        games: Vec::new(),
        fail_games: true,
        fail_timelines: false,
    };
    assert!(matches!(
        ItemModel::train_from(&source, &base()),
        Err(ModelError::Source(_))
    ));
}
