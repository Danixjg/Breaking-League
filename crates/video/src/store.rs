//! Saved syncs: one JSON file per (video file, game) in the app data dir.

use crate::geometry::NormRect;
use crate::probe::SNIFF_BYTES;
use crate::sync::VideoSync;
use core_model::split::fnv1a64;
use core_model::GameId;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("can't read or write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("saved sync {path} is damaged: {source}")]
    Corrupt {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// Identifies a recording by content, so renaming or moving it keeps its sync.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(transparent)]
pub struct VideoId(pub String);

/// FNV-1a 64 over the file size and its first and last [`SNIFF_BYTES`]. Not a
/// cryptographic hash: it only has to tell a user's recordings apart, quickly, even
/// for multi-GB files.
pub fn fingerprint(path: &Path) -> io::Result<VideoId> {
    let (head, tail, len) = read_ends(path)?;
    let mut bytes = Vec::with_capacity(8 + head.len() + tail.len());
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(&head);
    bytes.extend_from_slice(&tail);
    Ok(VideoId(format!("{:016x}", fnv1a64(&bytes))))
}

/// Up to [`SNIFF_BYTES`] from each end of the file (overlapping for small files),
/// plus the file length.
pub fn read_ends(path: &Path) -> io::Result<(Vec<u8>, Vec<u8>, u64)> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let n = SNIFF_BYTES as u64;
    let mut head = Vec::new();
    (&mut file).take(n).read_to_end(&mut head)?;
    let mut tail = Vec::new();
    if len > n {
        file.seek(SeekFrom::Start(len - n))?;
        file.take(n).read_to_end(&mut tail)?;
    }
    Ok((head, tail, len))
}

/// Everything saved for one recording of one game.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncRecord {
    pub video: VideoId,
    pub game: GameId,
    pub sync: VideoSync,
    /// The video's own minimap, drawn once by the user.
    pub minimap: Option<NormRect>,
}

impl SyncRecord {
    pub fn new(video: VideoId, game: GameId) -> Self {
        SyncRecord {
            video,
            game,
            sync: VideoSync::default(),
            minimap: None,
        }
    }
}

pub struct SyncStore {
    dir: PathBuf,
}

impl SyncStore {
    /// `dir` is e.g. `<app data dir>/sync`; created on first save.
    pub fn new(dir: PathBuf) -> Self {
        SyncStore { dir }
    }

    /// Always a direct child of the store dir, whatever the ids contain.
    pub fn path_for(&self, video: &VideoId, game: &GameId) -> PathBuf {
        let clean = |s: &str| -> String {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(64)
                .collect()
        };
        let key = format!("{}\u{0}{}", video.0, game.0);
        let name = format!(
            "{}_{}_{:08x}.json",
            clean(&video.0),
            clean(&game.0),
            fnv1a64(key.as_bytes()) & 0xffff_ffff
        );
        self.dir.join(name)
    }

    pub fn load(&self, video: &VideoId, game: &GameId) -> Result<Option<SyncRecord>, StoreError> {
        let path = self.path_for(video, game);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(StoreError::Io { path, source }),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|source| StoreError::Corrupt { path, source })
    }

    /// Written to a temporary file first, so a crash never leaves half a file.
    pub fn save(&self, record: &SyncRecord) -> Result<(), StoreError> {
        let path = self.path_for(&record.video, &record.game);
        let io_err = |path: &Path| {
            let path = path.to_path_buf();
            move |source| StoreError::Io { path, source }
        };
        std::fs::create_dir_all(&self.dir).map_err(io_err(&self.dir))?;
        let json = serde_json::to_string_pretty(record).map_err(|source| StoreError::Corrupt {
            path: path.clone(),
            source,
        })?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(io_err(&tmp))?;
        std::fs::rename(&tmp, &path).map_err(io_err(&path))
    }
}
