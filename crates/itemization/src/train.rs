//! Training end to end: games (and timelines) from a `MatchSource` → tuned item
//! model + held-out metrics, written under the cache directory. Used by `--bin train`.

use crate::metrics::{is_test_game, ItemMetrics};
use crate::model::{is_training_game, ItemModel, ItemParams, SITUATIONAL_MAX};
use crate::store::{
    collect_games, write_atomic, ModelError, ITEM_METRICS_FILE, ITEM_MODEL_FILE, MODEL_FORMAT,
};
use champions::Champions;
use core_model::split::{fnv1a64, is_test};
use core_model::{GameEvent, GameRecord, GameRef, MatchSource, SeriesId, Timeline};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where training writes its outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputPaths {
    pub model: PathBuf,
    pub metrics: PathBuf,
}

impl OutputPaths {
    /// `<cache>/models/items.bin` and `<cache>/metrics/items.json`.
    pub fn under(cache: &Path) -> Self {
        OutputPaths {
            model: cache.join(ITEM_MODEL_FILE),
            metrics: cache.join(ITEM_METRICS_FILE),
        }
    }
}

/// Training series set aside to choose `ItemParams` (never test series).
pub fn is_validation_series(series: &SeriesId) -> bool {
    !is_test(series) && fnv1a64(series.0.as_bytes()) % 5 == 1
}

/// What `train` reports (written to `metrics/items.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ItemReport {
    pub format: u32,
    /// Params chosen on the validation slice (what `test` is scored with).
    pub params: ItemParams,
    /// Params of the saved model: the same, with the UI's full situational list.
    pub app_params: ItemParams,
    /// Training games (valid, not test).
    pub train_games: u32,
    /// Share of training participants with a known role.
    pub role_coverage: f32,
    /// Share of training games with a readable timeline (purchase times).
    pub timeline_coverage: f32,
    /// Comp-aware minus overall-top hit rate on the validation slice.
    pub validation_gain: f32,
    pub validation: ItemMetrics,
    /// Held-out test series, scored with `params`.
    pub test: ItemMetrics,
}

impl ItemReport {
    pub fn beats_baseline(&self) -> bool {
        self.test.items > 0 && self.test.model_rate() > self.test.baseline_rate()
    }
}

/// Grid of `ItemParams` tried on the validation slice.
fn param_grid() -> Vec<ItemParams> {
    let mut out = Vec::new();
    for shrink in [10.0, 30.0, 100.0, 200.0, 400.0] {
        for core_size in [3, 4] {
            for situational_max in [1, 2, 3] {
                for min_lift in [1.1, 1.2, 1.5] {
                    out.push(ItemParams {
                        shrink,
                        core_size,
                        situational_max,
                        min_lift,
                        ..ItemParams::default()
                    });
                }
            }
        }
    }
    out
}

impl ItemModel {
    /// Chooses `ItemParams` on training series only: statistics from the training
    /// series minus a validation slice, params maximising (comp-aware − overall-top)
    /// hit rate on that slice. Returns the params, their gain and validation metrics;
    /// defaults when there is nothing to validate on.
    pub fn tune(
        games: &[GameRecord],
        timelines: &dyn Fn(&GameRef) -> Option<Timeline>,
        champions: &Champions,
    ) -> (ItemParams, f32, ItemMetrics) {
        let fit: Vec<GameRecord> = games
            .iter()
            .filter(|g| !is_validation_series(&g.game.series_id))
            .cloned()
            .collect();
        let val: Vec<&GameRecord> = games
            .iter()
            .filter(|g| g.game.valid && is_validation_series(&g.game.series_id))
            .collect();
        let partial = ItemModel::train(&fit, timelines, champions);
        let mut best: Option<(f32, ItemParams, ItemMetrics)> = None;
        for p in param_grid() {
            let m = partial.clone().with_params(p).evaluate(val.iter().copied());
            if m.items == 0 {
                continue;
            }
            let gain = m.model_rate() - m.baseline_rate();
            if best.as_ref().is_none_or(|b| gain > b.0) {
                best = Some((gain, p, m));
            }
        }
        match best {
            Some((gain, p, m)) => (p, gain, m),
            None => (ItemParams::default(), 0.0, ItemMetrics::default()),
        }
    }
}

fn share(known: u32, all: u32) -> f32 {
    if all == 0 {
        0.0
    } else {
        known as f32 / all as f32
    }
}

/// Trains on the training series, tunes on their validation slice, scores on the
/// test series. Returns the model to save (with `app_params`) and the report.
pub fn fit(
    games: &[GameRecord],
    timelines: &dyn Fn(&GameRef) -> Option<Timeline>,
    champions: &Champions,
) -> (ItemModel, ItemReport) {
    let (params, validation_gain, validation) = ItemModel::tune(games, timelines, champions);
    let model = ItemModel::train(games, timelines, champions).with_params(params);
    let test = model.evaluate(games.iter().filter(|g| is_test_game(g)));
    let app_params = ItemParams {
        situational_max: SITUATIONAL_MAX,
        ..params
    };
    let train: Vec<&GameRecord> = games.iter().filter(|g| is_training_game(g)).collect();
    let players = train.iter().map(|g| g.participants.len() as u32).sum();
    let with_role = train
        .iter()
        .flat_map(|g| &g.participants)
        .filter(|p| p.role.is_some())
        .count() as u32;
    let with_tl = train
        .iter()
        .filter(|g| timelines(&g.game).is_some())
        .count() as u32;
    let report = ItemReport {
        format: MODEL_FORMAT,
        params,
        app_params,
        train_games: train.len() as u32,
        role_coverage: share(with_role, players),
        timeline_coverage: share(with_tl, train.len() as u32),
        validation_gain,
        validation,
        test,
    };
    (model.with_params(app_params), report)
}

/// Keeps only what item training reads from a timeline (purchases and undos).
fn purchases_only(tl: Timeline) -> Timeline {
    Timeline {
        game: tl.game,
        frames: Vec::new(),
        events: tl
            .events
            .into_iter()
            .filter(|e| {
                matches!(
                    e,
                    GameEvent::ItemPurchased { .. } | GameEvent::ItemUndone { .. }
                )
            })
            .collect(),
    }
}

/// [`fit`] on every game of `source` (each timeline read once), then saves the
/// model and the report.
pub fn train_and_report<S: MatchSource>(
    source: &S,
    champions: &Champions,
    out: &OutputPaths,
) -> Result<ItemReport, ModelError> {
    let games = collect_games(source)?;
    let timelines: HashMap<GameRef, Timeline> = games
        .iter()
        .filter(|g| g.game.valid)
        .filter_map(|g| {
            Some((
                g.game.clone(),
                purchases_only(source.timeline(&g.game).ok()?),
            ))
        })
        .collect();
    let (model, report) = fit(&games, &|g| timelines.get(g).cloned(), champions);
    model.save(&out.model)?;
    let json = serde_json::to_vec_pretty(&report).map_err(|source| ModelError::Json {
        path: out.metrics.clone(),
        source,
    })?;
    write_atomic(&out.metrics, &json)?;
    Ok(report)
}
