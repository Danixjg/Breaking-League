//! `lol/series.csv`: which series exist and where their feeds are.

use crate::error::GridError;
use core_model::SeriesId;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SeriesEntry {
    pub series_id: SeriesId,
    pub event: String,
    pub stage: String,
    pub scheduled_start: String,
    /// `"Team A vs Team B"` as broadcast.
    pub teams: String,
    /// Feed path relative to the data dir, `/`-separated (e.g. `lol/events_1_grid.jsonl.zst`).
    pub file: String,
}

impl SeriesEntry {
    /// The feed's path under `data_dir`, built with `std::path`.
    pub fn path(&self, data_dir: &Path) -> PathBuf {
        self.file
            .split('/')
            .filter(|p| !p.is_empty())
            .fold(data_dir.to_path_buf(), |acc, part| acc.join(part))
    }
}

#[derive(Clone, Debug, Default)]
pub struct SeriesIndex {
    /// In file order (by scheduled start).
    pub entries: Vec<SeriesEntry>,
}

impl SeriesIndex {
    pub fn load(data_dir: &Path) -> Result<Self, GridError> {
        let path = data_dir.join("lol").join("series.csv");
        let file = std::fs::File::open(&path).map_err(|source| GridError::Open {
            path: path.clone(),
            source,
        })?;
        Self::from_reader(file).map_err(|e| match e {
            GridError::Csv { source, .. } => GridError::Csv { path, source },
            other => other,
        })
    }

    pub fn from_reader<R: std::io::Read>(reader: R) -> Result<Self, GridError> {
        let entries = csv::Reader::from_reader(reader)
            .deserialize()
            .collect::<Result<Vec<SeriesEntry>, _>>()
            .map_err(|source| GridError::Csv {
                path: PathBuf::from("series.csv"),
                source,
            })?;
        Ok(Self { entries })
    }

    pub fn get(&self, id: &SeriesId) -> Option<&SeriesEntry> {
        self.entries.iter().find(|e| &e.series_id == id)
    }
}
