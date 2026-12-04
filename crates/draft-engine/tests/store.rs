//! Saving/loading the trained model (the App loads it from `.cache/`) and
//! training straight from a `MatchSource`.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{GameRecord, GameRef, MatchSource, Timeline};
use draft_engine::{DraftModel, ModelError, Weights, DRAFT_MODEL_FILE, MODEL_FORMAT};
use std::path::PathBuf;
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

/// A fresh, empty directory under the system temp dir.
fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("draft-engine-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Debug, thiserror::Error)]
#[error("broken source")]
struct Broken;

struct Source {
    games: Vec<GameRecord>,
    fail: bool,
}

impl MatchSource for Source {
    type Error = Broken;

    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Broken>> + '_> {
        if self.fail {
            Box::new(std::iter::once(Err(Broken)))
        } else {
            Box::new(self.games.iter().cloned().map(Ok))
        }
    }

    fn timeline(&self, _game: &GameRef) -> Result<Timeline, Broken> {
        Err(Broken)
    }
}

#[test]
fn save_then_load_round_trips_into_nested_dirs() {
    let dir = scratch("roundtrip");
    let model = DraftModel::train(&games(120, 3, &meta()), &base()).with_weights(Weights {
        response: 0.1,
        ..Weights::default()
    });
    let path = dir.join(DRAFT_MODEL_FILE);
    model.save(&path).unwrap();
    assert_eq!(DraftModel::load(&path).unwrap(), model);
    // No temp file is left next to it.
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[test]
fn missing_file_is_an_io_error_naming_the_path() {
    let dir = scratch("missing");
    let path = dir.join(DRAFT_MODEL_FILE);
    match DraftModel::load(&path) {
        Err(e @ ModelError::Io { .. }) => {
            assert!(e.to_string().contains("draft.json"), "{e}")
        }
        other => panic!("expected Io, got {other:?}"),
    }
}

#[test]
fn garbage_is_a_json_error() {
    let dir = scratch("garbage");
    let path = dir.join("draft.json");
    std::fs::write(&path, "not json").unwrap();
    assert!(matches!(
        DraftModel::load(&path),
        Err(ModelError::Json { .. })
    ));
}

#[test]
fn stale_format_asks_for_a_rebuild() {
    let dir = scratch("stale");
    let path = dir.join("draft.json");
    let model = DraftModel::train(&games(50, 4, &meta()), &base());
    model.save(&path).unwrap();
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["format"] = serde_json::json!(MODEL_FORMAT + 1);
    std::fs::write(&path, v.to_string()).unwrap();
    match DraftModel::load(&path) {
        Err(ModelError::Format { found, expected }) => {
            assert_eq!(found, MODEL_FORMAT + 1);
            assert_eq!(expected, MODEL_FORMAT);
        }
        other => panic!("expected Format, got {other:?}"),
    }
}

#[test]
fn train_from_source_matches_train_on_the_same_games() {
    let g = games(150, 5, &meta());
    let source = Source {
        games: g.clone(),
        fail: false,
    };
    assert_eq!(
        DraftModel::train_from(&source, &base()).unwrap(),
        DraftModel::train(&g, &base())
    );
}

#[test]
fn train_from_source_reports_source_errors() {
    let source = Source {
        games: Vec::new(),
        fail: true,
    };
    match DraftModel::train_from(&source, &base()) {
        Err(ModelError::Source(msg)) => assert!(msg.contains("broken source"), "{msg}"),
        other => panic!("expected Source, got {other:?}"),
    }
}
