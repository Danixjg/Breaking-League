//! Settings screen: the user's path overrides (saved as JSON in the app's config
//! folder) and what the screen shows about paths, models and champion data.

use crate::models::ModelStatus;
use crate::paths::{PathSource, ResolvedPaths};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// File name inside the app's config directory.
pub const SETTINGS_FILE: &str = "settings.json";

/// What the user set on the Settings screen. Empty means "not set".
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    #[serde(default)]
    pub data_dir: Option<String>,
    #[serde(default)]
    pub cache_dir: Option<String>,
}

impl Settings {
    /// Read the saved settings; a missing or unreadable file means defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Blank strings are "not set"; paths are trimmed.
    pub fn normalized(self) -> Self {
        let clean = |p: Option<String>| p.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        Self {
            data_dir: clean(self.data_dir),
            cache_dir: clean(self.cache_dir),
        }
    }

    pub fn data_path(&self) -> Option<PathBuf> {
        self.data_dir.as_ref().map(PathBuf::from)
    }

    pub fn cache_path(&self) -> Option<PathBuf> {
        self.cache_dir.as_ref().map(PathBuf::from)
    }
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PathView {
    /// Empty when not found.
    pub path: String,
    pub source: PathSource,
    /// "From your setting", "From STL_DATA_DIR", …
    pub explain: String,
    /// The GRID data clone has a `lol/` folder; the cache folder exists.
    pub ok: bool,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ChampionData {
    /// Data Dragon patch bundled with this build.
    pub patch: String,
    pub champions: u32,
    pub sheets_cached: u32,
    pub sheets_missing: u32,
    /// How to update the bundled data to a newer patch (a developer step).
    pub snapshot_command: String,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SettingsView {
    pub saved: Settings,
    pub data_dir: PathView,
    pub cache_dir: PathView,
    pub models: Vec<ModelStatus>,
    pub champion_data: ChampionData,
}

const SNAPSHOT: &str = "cargo run -p champions --features refresh --bin refresh -- --snapshot";

fn explain(source: PathSource, var: &str) -> String {
    match source {
        PathSource::Setting => "From your setting".into(),
        PathSource::Environment => format!("From {var}"),
        PathSource::Workspace => "Next to the source checkout".into(),
        PathSource::AppData => "App data folder (default for installed builds)".into(),
        PathSource::Missing => "Not found: set it here or with the environment variable".into(),
    }
}

pub fn path_views(p: &ResolvedPaths) -> (PathView, PathView) {
    let data = PathView {
        path: p
            .data_dir
            .as_ref()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default(),
        source: p.data_source,
        explain: explain(p.data_source, "STL_DATA_DIR"),
        ok: p.data_dir.as_ref().is_some_and(|d| d.join("lol").is_dir()),
    };
    let cache = PathView {
        path: p.cache_dir.to_string_lossy().into_owned(),
        source: p.cache_source,
        explain: explain(p.cache_source, "BL_CACHE_DIR"),
        ok: p.cache_dir.is_dir(),
    };
    (data, cache)
}

pub fn champion_data(
    base: &champions::Champions,
    sheets: &crate::icons::IconSheets,
) -> ChampionData {
    let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    ChampionData {
        patch: base.version().to_string(),
        champions: n(base.all().count()),
        sheets_cached: n(sheets.sheets.len()),
        sheets_missing: n(sheets.missing.len()),
        snapshot_command: SNAPSHOT.into(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    #[test]
    fn settings_round_trip_and_default_when_missing() {
        let dir = temp_dir("settings");
        let path = dir.join("cfg").join(SETTINGS_FILE);
        assert_eq!(Settings::load(&path), Settings::default());
        let s = Settings {
            data_dir: Some("D:\\grid".into()),
            cache_dir: None,
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn applying_settings_moves_the_cache_and_reloads_the_models() {
        let root = temp_dir("settings-apply");
        let state = crate::AppState::new(
            champions::Champions::load_bundled().unwrap(),
            crate::paths::PathInputs {
                app_data_dir: Some(root.join("appdata")),
                ..Default::default()
            },
            root.join("cfg").join(SETTINGS_FILE),
        );
        assert_eq!(
            state.cache_dir().unwrap(),
            root.join("appdata").join("cache")
        );
        let cache = root.join("my-cache");
        let resolved = state
            .apply_settings(Settings {
                data_dir: Some(" ".into()),
                cache_dir: Some(cache.to_string_lossy().into_owned()),
            })
            .unwrap();
        assert_eq!(resolved.cache_dir, cache);
        assert_eq!(resolved.cache_source, PathSource::Setting);
        assert_eq!(state.cache_dir().unwrap(), cache);
        assert!(state.models().unwrap().status[0]
            .path
            .starts_with(&*cache.to_string_lossy()));
        // Saved (normalized) for the next start.
        assert_eq!(state.settings().data_dir, None);
        assert_eq!(state.settings().cache_path(), Some(cache));
    }

    #[test]
    fn blank_paths_mean_not_set() {
        let s = Settings {
            data_dir: Some("  ".into()),
            cache_dir: Some(" C:\\cache ".into()),
        }
        .normalized();
        assert_eq!(s.data_dir, None);
        assert_eq!(s.cache_dir.as_deref(), Some("C:\\cache"));
        assert_eq!(s.cache_path(), Some(PathBuf::from("C:\\cache")));
    }

    #[test]
    fn path_views_explain_their_source_and_check_the_folders() {
        let root = temp_dir("settings-paths");
        std::fs::create_dir_all(root.join("grid").join("lol")).unwrap();
        let p = ResolvedPaths {
            data_dir: Some(root.join("grid")),
            data_source: PathSource::Environment,
            cache_dir: root.join("no-cache-yet"),
            cache_source: PathSource::Setting,
        };
        let (data, cache) = path_views(&p);
        assert!(data.ok);
        assert_eq!(data.explain, "From STL_DATA_DIR");
        assert!(!cache.ok);
        assert_eq!(cache.explain, "From your setting");

        let missing = ResolvedPaths {
            data_dir: None,
            data_source: PathSource::Missing,
            ..p
        };
        let (data, _) = path_views(&missing);
        assert!(!data.ok && data.path.is_empty());
        assert!(data.explain.starts_with("Not found"));
    }
}
