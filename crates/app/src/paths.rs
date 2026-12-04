//! Where the app reads GRID data and keeps its cache.
//!
//! Precedence for each path: user setting (Settings screen) → environment variable →
//! development workspace (a clone of this repo above the working directory or the
//! executable) → per-user app data directory. Pure functions; the caller supplies the
//! environment so this is testable without touching the real one.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Sibling clone of Cloud9's data repo (see AGENTS.md).
pub const DATA_REPO_DIR: &str = "stl-hackathon-2026-grid-starter";

/// Where each resolved path came from, so Settings can explain it.
#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathSource {
    Setting,
    Environment,
    Workspace,
    AppData,
    Missing,
}

/// Inputs for [`resolve`]: everything outside the process that affects the paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathInputs {
    /// `STL_DATA_DIR`.
    pub env_data_dir: Option<PathBuf>,
    /// `BL_CACHE_DIR` (same variable the `champions` refresh binary reads).
    pub env_cache_dir: Option<PathBuf>,
    pub setting_data_dir: Option<PathBuf>,
    pub setting_cache_dir: Option<PathBuf>,
    /// Directories to search upwards for the repo's workspace root (cwd, exe dir).
    pub search_from: Vec<PathBuf>,
    /// Per-user local data dir from Tauri, used by installed builds.
    pub app_data_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPaths {
    pub data_dir: Option<PathBuf>,
    pub data_source: PathSource,
    pub cache_dir: PathBuf,
    pub cache_source: PathSource,
}

/// The repo root: the first ancestor whose `Cargo.toml` declares a `[workspace]`
/// and that has a `crates/app` folder (so another Rust project doesn't match).
pub fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        (manifest.contains("[workspace]") && dir.join("crates").join("app").is_dir())
            .then(|| dir.to_path_buf())
    })
}

fn non_empty(p: &Option<PathBuf>) -> Option<PathBuf> {
    p.as_ref().filter(|p| !p.as_os_str().is_empty()).cloned()
}

pub fn resolve(inputs: &PathInputs) -> ResolvedPaths {
    let workspace = inputs
        .search_from
        .iter()
        .find_map(|start| find_workspace_root(start));

    let (data_dir, data_source) = if let Some(p) = non_empty(&inputs.setting_data_dir) {
        (Some(p), PathSource::Setting)
    } else if let Some(p) = non_empty(&inputs.env_data_dir) {
        (Some(p), PathSource::Environment)
    } else if let Some(root) = &workspace {
        let sibling = root.parent().map(|parent| parent.join(DATA_REPO_DIR));
        match sibling {
            Some(p) if p.is_dir() => (Some(p), PathSource::Workspace),
            _ => (None, PathSource::Missing),
        }
    } else {
        (None, PathSource::Missing)
    };

    let (cache_dir, cache_source) = if let Some(p) = non_empty(&inputs.setting_cache_dir) {
        (p, PathSource::Setting)
    } else if let Some(p) = non_empty(&inputs.env_cache_dir) {
        (p, PathSource::Environment)
    } else if let Some(root) = &workspace {
        (root.join(".cache"), PathSource::Workspace)
    } else if let Some(app) = &inputs.app_data_dir {
        (app.join("cache"), PathSource::AppData)
    } else {
        (PathBuf::from(".cache"), PathSource::Missing)
    };

    ResolvedPaths {
        data_dir,
        data_source,
        cache_dir,
        cache_source,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// A fake repo + data clone in the system temp dir (never in the source tree).
    fn sandbox(name: &str, with_data: bool) -> PathBuf {
        let root = crate::test_support::temp_dir(name);
        let repo = root.join("Breaking-League");
        std::fs::create_dir_all(repo.join("crates").join("app").join("src")).unwrap();
        std::fs::write(
            repo.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("crates").join("app").join("Cargo.toml"),
            "[package]\n",
        )
        .unwrap();
        if with_data {
            std::fs::create_dir_all(root.join(DATA_REPO_DIR).join("lol")).unwrap();
        }
        repo
    }

    #[test]
    fn workspace_root_is_found_from_a_member_crate_and_from_target() {
        let repo = sandbox("root", false);
        let member = repo.join("crates").join("app").join("src");
        assert_eq!(find_workspace_root(&member), Some(repo.clone()));
        let target = repo.join("target").join("debug");
        std::fs::create_dir_all(&target).unwrap();
        assert_eq!(find_workspace_root(&target), Some(repo));
    }

    #[test]
    fn dev_workspace_uses_repo_cache_and_sibling_data_clone() {
        let repo = sandbox("dev", true);
        let r = resolve(&PathInputs {
            search_from: vec![repo.join("crates").join("app")],
            app_data_dir: Some(PathBuf::from("appdata")),
            ..Default::default()
        });
        assert_eq!(r.cache_dir, repo.join(".cache"));
        assert_eq!(r.cache_source, PathSource::Workspace);
        assert_eq!(r.data_dir, Some(repo.parent().unwrap().join(DATA_REPO_DIR)));
        assert_eq!(r.data_source, PathSource::Workspace);
    }

    #[test]
    fn missing_sibling_clone_reports_missing_data() {
        let repo = sandbox("nodata", false);
        let r = resolve(&PathInputs {
            search_from: vec![repo.clone()],
            ..Default::default()
        });
        assert_eq!(r.data_dir, None);
        assert_eq!(r.data_source, PathSource::Missing);
    }

    #[test]
    fn environment_beats_workspace_and_settings_beat_environment() {
        let repo = sandbox("precedence", true);
        let mut inputs = PathInputs {
            env_data_dir: Some(PathBuf::from("env-data")),
            env_cache_dir: Some(PathBuf::from("env-cache")),
            search_from: vec![repo],
            ..Default::default()
        };
        let r = resolve(&inputs);
        assert_eq!(r.data_dir, Some(PathBuf::from("env-data")));
        assert_eq!(r.data_source, PathSource::Environment);
        assert_eq!(r.cache_dir, PathBuf::from("env-cache"));

        inputs.setting_data_dir = Some(PathBuf::from("set-data"));
        inputs.setting_cache_dir = Some(PathBuf::from("set-cache"));
        let r = resolve(&inputs);
        assert_eq!(r.data_dir, Some(PathBuf::from("set-data")));
        assert_eq!(r.data_source, PathSource::Setting);
        assert_eq!(r.cache_dir, PathBuf::from("set-cache"));
        assert_eq!(r.cache_source, PathSource::Setting);
    }

    #[test]
    fn installed_build_falls_back_to_app_data_and_ignores_empty_values() {
        let r = resolve(&PathInputs {
            env_cache_dir: Some(PathBuf::new()),
            app_data_dir: Some(PathBuf::from("appdata")),
            ..Default::default()
        });
        assert_eq!(r.cache_dir, PathBuf::from("appdata").join("cache"));
        assert_eq!(r.cache_source, PathSource::AppData);
        assert_eq!(r.data_source, PathSource::Missing);
    }
}
