//! Trained models loaded at startup from the cache (`<cache>/models/…`).
//!
//! A missing, corrupt or outdated model never stops the app: the Draft screen
//! falls back to an untrained draft model (statistics-free suggestions), Builds
//! and Review show what's missing, and Settings lists each model with the
//! command that builds it.

use crate::metrics;
use champions::Champions;
use draft_engine::{DraftModel, DRAFT_MODEL_FILE};
use itemization::{ItemModel, ITEM_MODEL_FILE};
use predict::Predictor;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Where `predict`'s training writes its model, relative to the cache dir
/// (`predict::predictor::OutputPaths`).
pub const PREDICT_MODEL_FILE: &str = "models/predict.bin";

/// One model as Settings and the "models missing" banner show it.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct ModelStatus {
    /// "Draft", "Items" or "Predict".
    pub name: String,
    pub path: String,
    pub loaded: bool,
    /// Why it isn't loaded (missing, corrupt, outdated); empty when loaded.
    pub problem: String,
    /// How to build it (shown when it isn't loaded).
    pub build: String,
    /// Headline test-set numbers from the training metrics, when present.
    pub metrics: Vec<String>,
}

/// The models the screens use.
pub struct Models {
    /// Always present: an untrained model when the file is missing.
    pub draft: DraftModel,
    pub draft_trained: bool,
    pub items: Option<ItemModel>,
    pub predictor: Option<Predictor>,
    pub status: Vec<ModelStatus>,
}

/// The build commands, by model. The `train` binaries come from the Draft and
/// Predict agents (specs/03, specs/05); every one reads `STL_DATA_DIR` and writes
/// under `.cache/models/`.
const BUILD_DRAFT: &str = "cargo run --release -p draft-engine --bin train";
const BUILD_ITEMS: &str = "cargo run --release -p itemization --bin train";
const BUILD_PREDICT: &str = "cargo run --release -p predict --bin train";

fn status<T, E: std::fmt::Display>(
    name: &str,
    path: &Path,
    build: &str,
    result: &Result<T, E>,
    metrics: Vec<String>,
) -> ModelStatus {
    let problem = match result {
        Ok(_) => String::new(),
        Err(_) if !path.exists() => "not built yet".into(),
        Err(e) => e.to_string(),
    };
    ModelStatus {
        name: name.into(),
        path: path.to_string_lossy().into_owned(),
        loaded: result.is_ok(),
        problem,
        build: build.into(),
        metrics,
    }
}

/// Load every model from `cache_dir`, never failing.
pub fn load_models(cache_dir: &Path, champions: &Champions) -> Models {
    let draft_path = cache_dir.join(DRAFT_MODEL_FILE);
    let items_path = cache_dir.join(ITEM_MODEL_FILE);
    let predict_path = cache_dir.join(PREDICT_MODEL_FILE);

    let draft = DraftModel::load(&draft_path);
    let items = ItemModel::load(&items_path);
    let predictor = Predictor::load(&predict_path);
    let lines = |file: &str, f| metrics::read_lines(&cache_dir.join(file), f);
    let status = vec![
        status(
            "Draft",
            &draft_path,
            BUILD_DRAFT,
            &draft,
            lines(metrics::DRAFT_METRICS_FILE, metrics::draft_lines),
        ),
        status(
            "Items",
            &items_path,
            BUILD_ITEMS,
            &items,
            lines(metrics::ITEMS_METRICS_FILE, metrics::items_lines),
        ),
        status(
            "Predict",
            &predict_path,
            BUILD_PREDICT,
            &predictor,
            lines(metrics::PREDICT_METRICS_FILE, metrics::predict_lines),
        ),
    ];
    let draft_trained = draft.is_ok();
    Models {
        draft: draft.unwrap_or_else(|_| DraftModel::train(&[], champions)),
        draft_trained,
        items: items.ok(),
        predictor: predictor.ok(),
        status,
    }
}

/// What `models_status` returns.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct ModelsReport {
    pub models: Vec<ModelStatus>,
    /// One line for the app's banner; `None` when every model is loaded.
    pub banner: Option<String>,
}

pub fn report(status: &[ModelStatus]) -> ModelsReport {
    ModelsReport {
        models: status.to_vec(),
        banner: missing_banner(status),
    }
}

/// One line for the startup banner, or `None` when every model is loaded.
pub fn missing_banner(status: &[ModelStatus]) -> Option<String> {
    let missing: Vec<&str> = status
        .iter()
        .filter(|s| !s.loaded)
        .map(|s| s.name.as_str())
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "Models not loaded: {}. Suggestions run without statistics until they're built (see Settings).",
        missing.join(", ")
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;
    use core_model::{DraftFormat, Side};
    use draft_engine::DraftState;

    fn champs() -> Champions {
        Champions::load_bundled().unwrap()
    }

    #[test]
    fn missing_models_fall_back_and_say_how_to_build_them() {
        let c = champs();
        let cache = temp_dir("models-missing");
        let m = load_models(&cache, &c);
        assert!(!m.draft_trained);
        assert!(m.items.is_none() && m.predictor.is_none());
        assert_eq!(m.status.len(), 3);
        for s in &m.status {
            assert!(!s.loaded);
            assert_eq!(s.problem, "not built yet");
            assert!(s.build.starts_with("cargo run"), "{s:?}");
        }
        assert!(m.status[0].path.ends_with("draft.bin"));
        assert!(m.status.iter().all(|s| s.metrics.is_empty()));
        // The untrained draft model still suggests (every champion, no stats).
        let s = DraftState::new(DraftFormat::Tournament, Side::Blue);
        assert_eq!(m.draft.suggest_bans(&s, 5).len(), 5);
        assert_eq!(
            missing_banner(&m.status).unwrap(),
            "Models not loaded: Draft, Items, Predict. Suggestions run without statistics until they're built (see Settings)."
        );
    }

    #[test]
    fn a_saved_draft_model_is_loaded() {
        let c = champs();
        let cache = temp_dir("models-draft");
        DraftModel::train(&[], &c)
            .save(&cache.join(DRAFT_MODEL_FILE))
            .unwrap();
        let m = load_models(&cache, &c);
        assert!(m.draft_trained);
        assert!(m.status[0].loaded && m.status[0].problem.is_empty());
        assert!(!m.status[1].loaded);
    }

    #[test]
    fn training_metrics_are_shown_with_their_model() {
        let c = champs();
        let cache = temp_dir("models-metrics");
        let file = cache.join(crate::metrics::PREDICT_METRICS_FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            r#"{"overall":{"model":{"n":10,"accuracy":0.5,"macro_f1":0.4}}}"#,
        )
        .unwrap();
        let m = load_models(&cache, &c);
        assert_eq!(
            m.status[2].metrics,
            vec!["Next action: 50.0% accuracy, macro-F1 0.40 on 10 test frames"]
        );
        assert!(m.status[0].metrics.is_empty());
    }

    #[test]
    fn a_corrupt_model_reports_why() {
        let c = champs();
        let cache = temp_dir("models-corrupt");
        let path = cache.join(DRAFT_MODEL_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"not a model").unwrap();
        let m = load_models(&cache, &c);
        assert!(!m.draft_trained);
        assert!(!m.status[0].problem.is_empty());
        assert_ne!(m.status[0].problem, "not built yet");
    }

    #[test]
    fn no_banner_when_everything_is_loaded() {
        let ok = ModelStatus {
            name: "Draft".into(),
            path: String::new(),
            loaded: true,
            problem: String::new(),
            build: String::new(),
            metrics: vec![],
        };
        assert_eq!(missing_banner(&[ok]), None);
    }
}
