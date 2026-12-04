//! Training end to end: games from a `MatchSource` → tuned model + held-out
//! metrics, written under the cache directory. Used by `--bin train`.

use crate::metrics::{is_test_draft, DraftMetrics};
use crate::model::{is_training_draft, DraftModel, Weights};
use crate::store::{
    collect_games, write_atomic, ModelError, DRAFT_METRICS_FILE, DRAFT_MODEL_FILE, MODEL_FORMAT,
};
use champions::Champions;
use core_model::{GameRecord, MatchSource};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Suggestions per turn that the metrics count as a hit.
pub const METRIC_K: usize = 5;

/// Where training writes its outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputPaths {
    pub model: PathBuf,
    pub metrics: PathBuf,
}

impl OutputPaths {
    /// `<cache>/models/draft.bin` and `<cache>/metrics/draft.json`.
    pub fn under(cache: &Path) -> Self {
        OutputPaths {
            model: cache.join(DRAFT_MODEL_FILE),
            metrics: cache.join(DRAFT_METRICS_FILE),
        }
    }
}

/// What `train` reports (written to `metrics/draft.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DraftReport {
    /// Model file format the model was saved in.
    pub format: u32,
    pub k: usize,
    pub weights: Weights,
    /// Training games behind the saved model's statistics (valid game 1, not test).
    pub train_games: u32,
    /// Share of training participants with a known role (0 until roles are inferred).
    pub role_coverage: f32,
    /// Metrics of the chosen weights on the validation slice of the training series.
    pub validation: DraftMetrics,
    /// Metrics on held-out test series.
    pub test: DraftMetrics,
}

impl DraftReport {
    /// Model beats the global-presence baseline on held-out bans and picks.
    pub fn beats_baseline(&self) -> bool {
        self.test.ban_model.rate() > self.test.ban_baseline.rate()
            && self.test.pick_model.rate() > self.test.pick_baseline.rate()
    }
}

/// Share of participants in training drafts with a role.
fn role_coverage(games: &[GameRecord]) -> f32 {
    let (mut known, mut all) = (0u32, 0u32);
    for g in games.iter().filter(|g| is_training_draft(g)) {
        for p in &g.participants {
            all += 1;
            known += u32::from(p.role.is_some());
        }
    }
    if all == 0 {
        0.0
    } else {
        known as f32 / all as f32
    }
}

/// Trains on the training series, tunes the weights on their validation slice
/// and scores the result on the test series. Never reads a test game for fitting.
pub fn fit(games: &[GameRecord], champions: &Champions) -> (DraftModel, DraftReport) {
    let mut model = DraftModel::train(games, champions);
    let validation = model.tune(games, champions, METRIC_K);
    let test = model.evaluate(games.iter().filter(|g| is_test_draft(g)), METRIC_K);
    let report = DraftReport {
        format: MODEL_FORMAT,
        k: METRIC_K,
        weights: model.weights,
        train_games: model.games(),
        role_coverage: role_coverage(games),
        validation,
        test,
    };
    (model, report)
}

/// [`fit`] on every game of `source`, then saves the model and the report.
pub fn train_and_report<S: MatchSource>(
    source: &S,
    champions: &Champions,
    out: &OutputPaths,
) -> Result<DraftReport, ModelError> {
    let games = collect_games(source)?;
    let (model, report) = fit(&games, champions);
    model.save(&out.model)?;
    let json = serde_json::to_vec_pretty(&report).map_err(|source| ModelError::Json {
        path: out.metrics.clone(),
        source,
    })?;
    write_atomic(&out.metrics, &json)?;
    Ok(report)
}
