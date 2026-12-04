//! Saving and loading the trained model, and training from a `MatchSource`.
//!
//! The App loads the model from `.cache/` at startup; a missing, corrupt or
//! stale file is an error it can show ("rebuild the model"), never a crash.
//!
//! File layout: [`MODEL_MAGIC`] (8 bytes), [`MODEL_FORMAT`] (u32, little
//! endian), then the model in bincode (serde, standard config).

use crate::model::ItemModel;
use champions::Champions;
use core_model::{GameRecord, MatchSource};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Where the model lives, relative to the cache directory (`.cache/`).
pub const ITEM_MODEL_FILE: &str = "models/items.bin";
/// Where `train` writes its held-out metrics, relative to the cache directory.
pub const ITEM_METRICS_FILE: &str = "metrics/items.json";
/// First bytes of every item model file.
pub const MODEL_MAGIC: &[u8; 8] = b"BLITEMS\0";
/// Bumped whenever the serialized model changes shape; older files must be rebuilt.
pub const MODEL_FORMAT: u32 = 2;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: not an item model file: rebuild the model")]
    NotAModel { path: PathBuf },
    #[error("{path}: corrupt item model: {source}")]
    Decode {
        path: PathBuf,
        source: bincode::error::DecodeError,
    },
    #[error("{path}: {source}")]
    Encode {
        path: PathBuf,
        source: bincode::error::EncodeError,
    },
    #[error("{path}: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("model file format {found}, this build reads {expected}: rebuild the model")]
    Format { found: u32, expected: u32 },
    #[error("reading games: {0}")]
    Source(String),
}

/// Writes `bytes` next to `path` first and renames, creating parent directories,
/// so readers never see half a file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ModelError> {
    let io = |source| ModelError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

impl ItemModel {
    /// The model as file bytes (see the module docs).
    pub fn to_bytes(&self) -> Result<Vec<u8>, bincode::error::EncodeError> {
        let mut out = MODEL_MAGIC.to_vec();
        out.extend_from_slice(&MODEL_FORMAT.to_le_bytes());
        out.extend(bincode::serde::encode_to_vec(
            self,
            bincode::config::standard(),
        )?);
        Ok(out)
    }

    /// Writes the model, creating parent directories, atomically.
    pub fn save(&self, path: &Path) -> Result<(), ModelError> {
        let bytes = self.to_bytes().map_err(|source| ModelError::Encode {
            path: path.to_path_buf(),
            source,
        })?;
        write_atomic(path, &bytes)
    }

    /// Reads a model written by [`ItemModel::save`].
    pub fn load(path: &Path) -> Result<Self, ModelError> {
        let bytes = std::fs::read(path).map_err(|source| ModelError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let not_a_model = || ModelError::NotAModel {
            path: path.to_path_buf(),
        };
        let rest = bytes.strip_prefix(MODEL_MAGIC).ok_or_else(not_a_model)?;
        let (format, body) = rest.split_first_chunk::<4>().ok_or_else(not_a_model)?;
        let found = u32::from_le_bytes(*format);
        if found != MODEL_FORMAT {
            return Err(ModelError::Format {
                found,
                expected: MODEL_FORMAT,
            });
        }
        let (model, read) = bincode::serde::decode_from_slice(body, bincode::config::standard())
            .map_err(|source| ModelError::Decode {
                path: path.to_path_buf(),
                source,
            })?;
        if read != body.len() {
            return Err(not_a_model());
        }
        Ok(model)
    }

    /// [`ItemModel::train`] on every game of `source`. A timeline the source
    /// can't read only costs that game its purchase times.
    pub fn train_from<S: MatchSource>(
        source: &S,
        champions: &Champions,
    ) -> Result<Self, ModelError> {
        Ok(ItemModel::train(
            &collect_games(source)?,
            &|g| source.timeline(g).ok(),
            champions,
        ))
    }
}

/// Every game of `source`, or the first error.
pub fn collect_games<S: MatchSource>(source: &S) -> Result<Vec<GameRecord>, ModelError> {
    source
        .games()
        .collect::<Result<_, _>>()
        .map_err(|e| ModelError::Source(e.to_string()))
}
