//! Saving and loading the trained item model, and training from a `MatchSource`.
//!
//! The App loads the model from `.cache/` at startup; a missing, corrupt or
//! stale file is an error it can show ("rebuild the model"), never a crash.

use crate::model::ItemModel;
use champions::Champions;
use core_model::{GameRecord, MatchSource};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Where the model lives, relative to the cache directory (`.cache/`).
pub const ITEM_MODEL_FILE: &str = "models/items.json";
/// Bumped whenever the serialized model changes shape; older files must be rebuilt.
pub const MODEL_FORMAT: u32 = 1;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: not an item model: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("model file format {found}, this build reads {expected}: rebuild the model")]
    Format { found: u32, expected: u32 },
    #[error("reading games: {0}")]
    Source(String),
}

#[derive(Deserialize)]
struct Header {
    format: u32,
}

#[derive(Serialize)]
struct EnvelopeOut<'a> {
    format: u32,
    model: &'a ItemModel,
}

#[derive(Deserialize)]
struct EnvelopeIn {
    model: ItemModel,
}

impl ItemModel {
    /// Writes the model as JSON, creating parent directories. The file is
    /// written next to `path` first and renamed, so readers never see half a file.
    pub fn save(&self, path: &Path) -> Result<(), ModelError> {
        let io = |source| ModelError::Io {
            path: path.to_path_buf(),
            source,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let json = serde_json::to_vec(&EnvelopeOut {
            format: MODEL_FORMAT,
            model: self,
        })
        .map_err(|source| ModelError::Json {
            path: path.to_path_buf(),
            source,
        })?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, json).map_err(io)?;
        std::fs::rename(&tmp, path).map_err(io)
    }

    /// Reads a model written by [`ItemModel::save`].
    pub fn load(path: &Path) -> Result<Self, ModelError> {
        let text = std::fs::read_to_string(path).map_err(|source| ModelError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let json = |source| ModelError::Json {
            path: path.to_path_buf(),
            source,
        };
        let header: Header = serde_json::from_str(&text).map_err(json)?;
        if header.format != MODEL_FORMAT {
            return Err(ModelError::Format {
                found: header.format,
                expected: MODEL_FORMAT,
            });
        }
        let env: EnvelopeIn = serde_json::from_str(&text).map_err(json)?;
        Ok(env.model)
    }

    /// [`ItemModel::train`] on every game of `source`. A timeline the source
    /// can't read only costs that game its purchase times.
    pub fn train_from<S: MatchSource>(
        source: &S,
        champions: &Champions,
    ) -> Result<Self, ModelError> {
        let games: Vec<GameRecord> = source
            .games()
            .collect::<Result<_, _>>()
            .map_err(|e| ModelError::Source(e.to_string()))?;
        Ok(ItemModel::train(
            &games,
            &|g| source.timeline(g).ok(),
            champions,
        ))
    }
}
