//! What the Tauri commands do, as plain Rust so it's tested without a window.

use crate::geometry::NormRect;
use crate::probe::{playability, sniff, Playability, Probe};
use crate::store::{fingerprint, read_ends, StoreError, SyncRecord, SyncStore, VideoId};
use crate::sync::{Residual, Segment, SyncError};
use core_model::GameId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error(transparent)]
    Sync(#[from] SyncError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("can't open {path}: {source}")]
    Open {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("internal state was poisoned by an earlier crash; restart the app")]
    Poisoned,
}

/// A recording the user chose.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct VideoInfo {
    pub video_id: VideoId,
    /// Absolute path, for `convertFileSrc`.
    pub path: String,
    pub file_name: String,
    pub probe: Probe,
    pub playability: Playability,
}

/// Everything the calibration UI shows for one (video, game).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncState {
    pub video_id: VideoId,
    pub game_id: GameId,
    pub anchors: Vec<(f64, u32)>,
    pub residuals: Vec<Residual>,
    /// For evaluating video → game time every frame in the UI.
    pub segments: Vec<Segment>,
    pub minimap: Option<NormRect>,
}

impl SyncState {
    fn of(record: &SyncRecord) -> Self {
        SyncState {
            video_id: record.video.clone(),
            game_id: record.game.clone(),
            anchors: record.sync.anchors().to_vec(),
            residuals: record.sync.residuals(),
            segments: record.sync.segments(),
            minimap: record.minimap,
        }
    }
}

type Key = (VideoId, GameId);

pub struct VideoService {
    store: SyncStore,
    records: Mutex<HashMap<Key, SyncRecord>>,
}

impl VideoService {
    /// `sync_dir`: where syncs are saved, e.g. `<app data dir>/sync`.
    pub fn new(sync_dir: PathBuf) -> Self {
        VideoService {
            store: SyncStore::new(sync_dir),
            records: Mutex::new(HashMap::new()),
        }
    }

    pub fn open(&self, path: &Path) -> Result<VideoInfo, ServiceError> {
        let open_err = |source| ServiceError::Open {
            path: path.to_path_buf(),
            source,
        };
        let video_id = fingerprint(path).map_err(open_err)?;
        let (head, tail, _) = read_ends(path).map_err(open_err)?;
        let probe = sniff(&head, &tail);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(VideoInfo {
            video_id,
            path: path.to_string_lossy().into_owned(),
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            probe,
            playability: playability(&probe, &ext),
        })
    }

    pub fn state(&self, video: &VideoId, game: &GameId) -> Result<SyncState, ServiceError> {
        self.with_record(video, game, |_| Ok(false))
    }

    pub fn add_anchor(
        &self,
        video: &VideoId,
        game: &GameId,
        video_s: f64,
        game_t: u32,
    ) -> Result<SyncState, ServiceError> {
        self.with_record(video, game, |r| {
            r.sync.add_anchor(video_s, game_t)?;
            Ok(true)
        })
    }

    pub fn remove_anchor(
        &self,
        video: &VideoId,
        game: &GameId,
        index: usize,
    ) -> Result<SyncState, ServiceError> {
        self.with_record(video, game, |r| {
            r.sync.remove_anchor(index)?;
            Ok(true)
        })
    }

    pub fn set_minimap(
        &self,
        video: &VideoId,
        game: &GameId,
        rect: Option<NormRect>,
    ) -> Result<SyncState, ServiceError> {
        self.with_record(video, game, |r| {
            r.minimap = rect;
            Ok(true)
        })
    }

    pub fn game_to_video(
        &self,
        video: &VideoId,
        game: &GameId,
        game_t: f64,
    ) -> Result<f64, ServiceError> {
        let mut out = 0.0;
        self.with_record(video, game, |r| {
            out = r.sync.game_to_video_f(game_t)?;
            Ok(false)
        })?;
        Ok(out)
    }

    pub fn video_to_game(
        &self,
        video: &VideoId,
        game: &GameId,
        video_s: f64,
    ) -> Result<f64, ServiceError> {
        let mut out = 0.0;
        self.with_record(video, game, |r| {
            out = r.sync.video_to_game_f(video_s)?;
            Ok(false)
        })?;
        Ok(out)
    }

    /// Runs `f` on a copy of the record (loaded on first use); if it returns
    /// `Ok(true)` the copy is saved and kept. On error nothing changes.
    fn with_record(
        &self,
        video: &VideoId,
        game: &GameId,
        f: impl FnOnce(&mut SyncRecord) -> Result<bool, ServiceError>,
    ) -> Result<SyncState, ServiceError> {
        let mut records = self.records.lock().map_err(|_| ServiceError::Poisoned)?;
        let key = (video.clone(), game.clone());
        let mut record = match records.get(&key) {
            Some(r) => r.clone(),
            None => self
                .store
                .load(video, game)?
                .unwrap_or_else(|| SyncRecord::new(video.clone(), game.clone())),
        };
        let changed = f(&mut record)?;
        if changed {
            self.store.save(&record)?;
        }
        let state = SyncState::of(&record);
        records.insert(key, record);
        Ok(state)
    }
}
