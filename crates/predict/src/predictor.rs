//! The trained model, its file format, and [`Predictor`] for the app.

use crate::dataset::Sample;
use crate::features::{features, FEATURE_NAMES};
use crate::forest::{Forest, ForestError, ForestParams};
use crate::labels::{label, CLASSES};
use crate::metrics::{evaluate, Metrics};
use crate::view::{player_frame, Roster, View};
use crate::zones::{distance, Bounds, Zones};
use core_model::{GameRecord, MacroAction, PlayerId, Prediction, Timeline, Vec2};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Bump when features or labels change: older model files are refused.
pub const MODEL_VERSION: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum PredictError {
    #[error("reading or writing {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("decoding model: {0}")]
    Decode(#[from] bincode::error::DecodeError),
    #[error("encoding model: {0}")]
    Encode(#[from] bincode::error::EncodeError),
    #[error("model version {found} doesn't match this build ({expected}); retrain")]
    Version { found: u32, expected: u32 },
    #[error("model was trained on different features; retrain")]
    Features,
    #[error("training: {0}")]
    Forest(#[from] ForestError),
    #[error("no training samples")]
    NoTrainingData,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Model {
    pub version: u32,
    pub feature_names: Vec<String>,
    pub classes: Vec<MacroAction>,
    pub bounds: Bounds,
    pub forest: Forest,
}

impl Model {
    pub fn to_bytes(&self) -> Result<Vec<u8>, PredictError> {
        Ok(bincode::serde::encode_to_vec(
            self,
            bincode::config::standard(),
        )?)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Model, PredictError> {
        let (m, _): (Model, usize) =
            bincode::serde::decode_from_slice(bytes, bincode::config::standard())?;
        if m.version != MODEL_VERSION {
            return Err(PredictError::Version {
                found: m.version,
                expected: MODEL_VERSION,
            });
        }
        if m.feature_names != FEATURE_NAMES
            || m.classes != CLASSES
            || m.forest.n_features != FEATURE_NAMES.len()
        {
            return Err(PredictError::Features);
        }
        Ok(m)
    }

    pub fn save(&self, path: &Path) -> Result<(), PredictError> {
        let io = |source| PredictError::Io {
            path: path.display().to_string(),
            source,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        std::fs::write(path, self.to_bytes()?).map_err(io)
    }
}

/// Fit a model on the samples whose series is **not** held out.
pub fn train(
    samples: &[Sample],
    params: &ForestParams,
    bounds: Bounds,
) -> Result<Model, PredictError> {
    let train: Vec<&Sample> = samples.iter().filter(|s| !s.test).collect();
    if train.is_empty() {
        return Err(PredictError::NoTrainingData);
    }
    let x: Vec<Vec<f32>> = train.iter().map(|s| s.x.clone()).collect();
    let y: Vec<usize> = train.iter().map(|s| s.y).collect();
    let forest = Forest::fit(&x, &y, CLASSES.len(), params)?;
    Ok(Model {
        version: MODEL_VERSION,
        feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
        classes: CLASSES.to_vec(),
        bounds,
        forest,
    })
}

/// Score `model` on the held-out samples, against both baselines.
pub fn evaluate_model(model: &Model, samples: &[Sample], notes: Vec<String>) -> Metrics {
    let train: Vec<&Sample> = samples.iter().filter(|s| !s.test).collect();
    let test: Vec<&Sample> = samples.iter().filter(|s| s.test).collect();
    let predicted: Vec<usize> = test.iter().map(|s| model.forest.predict(&s.x)).collect();
    evaluate(&train, &test, &predicted, notes)
}

/// Loaded model + zone geometry.
#[derive(Clone, Debug)]
pub struct Predictor {
    model: Model,
    zones: Zones,
}

impl Predictor {
    pub fn load(path: &Path) -> Result<Self, PredictError> {
        let bytes = std::fs::read(path).map_err(|source| PredictError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(Predictor::from_model(Model::from_bytes(&bytes)?))
    }

    pub fn from_model(model: Model) -> Self {
        let zones = Zones::new(model.bounds);
        Predictor { model, zones }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// What pros did in this spot, for `player` at game time `t` (rounded down
    /// to the frame). Probabilities are sorted, most likely first; they're empty
    /// (and `target` is `None`) if there's no frame at `t` or the player isn't in it.
    /// Uses nothing after `t`.
    pub fn predict(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Prediction {
        let t = t - t % 60;
        let mut out = Prediction {
            player: player.clone(),
            t,
            probs: vec![],
            target: None,
        };
        let Some(x) = features(tl, rec, &self.zones, player, t) else {
            return out;
        };
        let p = self.model.forest.predict_proba(&x);
        let mut probs: Vec<(MacroAction, f32)> =
            self.model.classes.iter().copied().zip(p).collect();
        probs.sort_by(|a, b| b.1.total_cmp(&a.1));
        out.target = probs
            .first()
            .and_then(|(a, _)| self.predicted_target(tl, rec, player, t, *a));
        out.probs = probs;
        out
    }

    /// What the player actually did in `(t, t + 60]`, and where (reads the future by design).
    pub fn actual(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<(MacroAction, Option<Vec2>)> {
        let t = t - t % 60;
        label(&View::full(tl), &Roster::new(rec), &self.zones, player, t)
            .map(|l| (l.action, l.target))
    }

    /// Where to draw the predicted arrow, from the state at `t` only:
    /// Objective → the pit spawning next; Fight → nearby enemies; Rotate →
    /// where the allies are (or the next pit); Farm/Vision → current zone.
    fn predicted_target(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
        action: MacroAction,
    ) -> Option<Vec2> {
        let z = &self.zones;
        let view = View::until(tl, t);
        let frame = view.frame_at(t)?;
        let me = player_frame(frame, player)?.position?;
        let roster = Roster::new(rec);
        let side = roster.side(player)?;
        let positions = |ally: bool| -> Vec<Vec2> {
            frame
                .players
                .iter()
                .filter(|p| &p.player != player && p.alive)
                .filter(|p| roster.is_ally(side, &p.player) == ally)
                .filter_map(|p| p.position)
                .collect()
        };
        let next_pit = || {
            let o = &frame.objectives;
            let wait = |s: Option<u32>| s.map(|s| s.saturating_sub(t)).unwrap_or(u32::MAX);
            let dragon = (wait(o.dragon_spawn_t), z.dragon_pit());
            let baron = (
                wait(o.baron_spawn_t).min(wait(o.herald_or_grubs_spawn_t)),
                z.baron_pit(),
            );
            if dragon.0 == baron.0 {
                if distance(me, dragon.1) <= distance(me, baron.1) {
                    dragon.1
                } else {
                    baron.1
                }
            } else if dragon.0 < baron.0 {
                dragon.1
            } else {
                baron.1
            }
        };
        match action {
            MacroAction::Objective => Some(next_pit()),
            MacroAction::Fight => {
                let enemies = positions(false);
                let near: Vec<Vec2> = enemies
                    .iter()
                    .copied()
                    .filter(|e| distance(me, *e) <= 3000.0)
                    .collect();
                crate::view::mean(&near).or_else(|| {
                    enemies
                        .into_iter()
                        .min_by(|a, b| distance(me, *a).total_cmp(&distance(me, *b)))
                })
            }
            MacroAction::Rotate => {
                let allies = crate::view::mean(&positions(true));
                match allies {
                    Some(a) if z.zone_of(a) != z.zone_of(me) => Some(a),
                    _ => Some(next_pit()),
                }
            }
            MacroAction::Farm | MacroAction::Vision | MacroAction::Poke => {
                Some(z.anchor(z.zone_of(me)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::game_samples;
    use crate::synth::{self, pid};

    fn tiny() -> ForestParams {
        ForestParams {
            n_trees: 10,
            min_samples_leaf: 3,
            threads: 2,
            ..ForestParams::default()
        }
    }

    fn samples() -> Vec<Sample> {
        let z = Zones::default();
        (0..6)
            .flat_map(|i| {
                let s = format!("series-{i}");
                let tl = synth::busy_timeline(&s, 25, i);
                let rec = synth::record(&s);
                game_samples(&tl, &rec, &z).into_iter().map(move |mut x| {
                    // Make the split explicit: series 0 is test.
                    x.test = i == 0;
                    x
                })
            })
            .collect()
    }

    #[test]
    fn training_is_deterministic_and_round_trips() {
        let s = samples();
        let a = train(&s, &tiny(), Bounds::default()).unwrap();
        let b = train(&s, &tiny(), Bounds::default()).unwrap();
        assert_eq!(a, b);
        let bytes = a.to_bytes().unwrap();
        assert_eq!(Model::from_bytes(&bytes).unwrap(), a);
        assert_eq!(a.to_bytes().unwrap(), b.to_bytes().unwrap());
    }

    #[test]
    fn save_and_load() {
        let s = samples();
        let m = train(&s, &tiny(), Bounds::default()).unwrap();
        let dir = std::env::temp_dir().join(format!("predict-test-{}", std::process::id()));
        let path = dir.join("predict.bin");
        m.save(&path).unwrap();
        let p = Predictor::load(&path).unwrap();
        assert_eq!(p.model(), &m);
        std::fs::remove_dir_all(&dir).ok();
        assert!(matches!(
            Predictor::load(&path),
            Err(PredictError::Io { .. })
        ));
    }

    #[test]
    fn stale_models_are_refused() {
        let s = samples();
        let mut m = train(&s, &tiny(), Bounds::default()).unwrap();
        m.version = MODEL_VERSION + 1;
        assert!(matches!(
            Model::from_bytes(&m.to_bytes().unwrap()),
            Err(PredictError::Version { .. })
        ));
        m.version = MODEL_VERSION;
        m.feature_names.pop();
        assert!(matches!(
            Model::from_bytes(&m.to_bytes().unwrap()),
            Err(PredictError::Features)
        ));
        assert!(Model::from_bytes(b"junk").is_err());
    }

    #[test]
    fn trains_only_on_non_test_series() {
        let s = samples();
        let only_test: Vec<Sample> = s.iter().filter(|x| x.test).cloned().collect();
        assert!(matches!(
            train(&only_test, &tiny(), Bounds::default()),
            Err(PredictError::NoTrainingData)
        ));
    }

    #[test]
    fn predict_and_actual() {
        let s = samples();
        let p = Predictor::from_model(train(&s, &tiny(), Bounds::default()).unwrap());
        let tl = synth::busy_timeline("series-0", 25, 0);
        let rec = synth::record("series-0");
        let pred = p.predict(&tl, &rec, &pid("b4"), 610);
        assert_eq!(pred.t, 600);
        assert_eq!(pred.probs.len(), CLASSES.len());
        let total: f32 = pred.probs.iter().map(|x| x.1).sum();
        assert!((total - 1.0).abs() < 1e-3);
        assert!(pred.probs.windows(2).all(|w| w[0].1 >= w[1].1));
        assert!(pred.target.is_some());

        // b4 kills at 580 and so fights in (540, 600].
        let actual = p.actual(&tl, &rec, &pid("b4"), 540);
        assert_eq!(actual.map(|a| a.0), Some(MacroAction::Fight));
        assert_eq!(
            actual.and_then(|a| a.1),
            Some(Zones::default().dragon_pit())
        );

        // Unknown player / time: empty prediction, no actual.
        let none = p.predict(&tl, &rec, &pid("nobody"), 600);
        assert!(none.probs.is_empty() && none.target.is_none());
        assert_eq!(p.actual(&tl, &rec, &pid("b4"), 100_000), None);
    }

    #[test]
    fn model_beats_baselines_on_structured_synthetic_games() {
        let s = samples();
        let m = train(&s, &tiny(), Bounds::default()).unwrap();
        let metrics = evaluate_model(&m, &s, vec![]);
        let o = &metrics.overall;
        assert!(metrics.n_test > 0);
        assert!(o.model.accuracy > o.majority.accuracy, "{:?}", o);
        assert!(o.model.macro_f1 > o.majority.macro_f1);
        assert!(o.model.macro_f1 > o.last_minute.macro_f1);
    }
}

/// Where training writes its outputs (all under the ignored `.cache/`).
pub struct OutputPaths {
    pub model: std::path::PathBuf,
    pub metrics: std::path::PathBuf,
}

impl OutputPaths {
    /// `<root>/.cache/models/predict.bin` and `<root>/.cache/metrics/predict.json`.
    pub fn under(root: &Path) -> Self {
        let cache = root.join(".cache");
        OutputPaths {
            model: cache.join("models").join("predict.bin"),
            metrics: cache.join("metrics").join("predict.json"),
        }
    }
}

/// Collect samples from `src`, train on the non-test series, score on the
/// held-out ones, and write the model and metrics.
pub fn train_and_report<S: core_model::MatchSource + Sync>(
    src: &S,
    params: &ForestParams,
    bounds: Bounds,
    out: &OutputPaths,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Metrics, PredictError> {
    let zones = Zones::new(bounds);
    let (samples, stats) = crate::dataset::collect_par(src, &zones, params.threads, progress);
    let model = train(&samples, params, bounds)?;
    model.save(&out.model)?;
    let notes = vec![
        format!(
            "games seen {}, used {}, invalid skipped {}, failed {}",
            stats.games_seen, stats.games_used, stats.skipped_invalid, stats.failed
        ),
        "Poke is never labelled: GRID damageDealtTargets is always empty".into(),
        format!("params: {params:?}"),
    ];
    let metrics = evaluate_model(&model, &samples, notes);
    write_json(&out.metrics, &metrics)?;
    Ok(metrics)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), PredictError> {
    let io = |source| PredictError::Io {
        path: path.display().to_string(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(|e| io(std::io::Error::other(e)))?;
    std::fs::write(path, json).map_err(io)
}

#[cfg(test)]
mod pipeline_tests {
    use super::*;
    use crate::synth;
    use core_model::{GameRef, MatchSource};

    struct Fake(Vec<(GameRecord, Timeline)>);

    #[derive(Debug, thiserror::Error)]
    #[error("missing")]
    struct Missing;

    impl MatchSource for Fake {
        type Error = Missing;
        fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Missing>> + '_> {
            Box::new(self.0.iter().map(|(r, _)| Ok(r.clone())))
        }
        fn timeline(&self, game: &GameRef) -> Result<Timeline, Missing> {
            self.0
                .iter()
                .find(|(r, _)| &r.game == game)
                .map(|(_, t)| t.clone())
                .ok_or(Missing)
        }
    }

    #[test]
    fn end_to_end_on_a_fake_source_writes_model_and_metrics() {
        // Find series ids on both sides of the split.
        let ids: Vec<String> = (0..40).map(|i| format!("{}", 2_700_000 + i)).collect();
        let test_id = ids
            .iter()
            .find(|s| core_model::split::is_test(&core_model::SeriesId((*s).clone())));
        let Some(test_id) = test_id else {
            panic!("no test id");
        };
        let mut games: Vec<(GameRecord, Timeline)> = ids
            .iter()
            .filter(|s| !core_model::split::is_test(&core_model::SeriesId((*s).clone())))
            .take(4)
            .chain(std::iter::once(test_id))
            .enumerate()
            .map(|(i, s)| (synth::record(s), synth::busy_timeline(s, 22, i as u64)))
            .collect();
        // An invalid game is skipped.
        let mut bad = synth::record("2799999");
        bad.game.valid = false;
        games.push((bad.clone(), synth::timeline("2799999", 10)));

        let dir = std::env::temp_dir().join(format!("predict-e2e-{}", std::process::id()));
        let out = OutputPaths::under(&dir);
        let params = ForestParams {
            n_trees: 8,
            min_samples_leaf: 3,
            ..ForestParams::default()
        };
        let m =
            train_and_report(&Fake(games), &params, Bounds::default(), &out, &|_, _| {}).unwrap();
        assert!(m.n_test > 0 && m.n_train > 0);
        assert!(m.notes[0].contains("invalid skipped 1"));
        assert!(Predictor::load(&out.model).is_ok());
        let json = std::fs::read_to_string(&out.metrics).unwrap();
        assert!(json.contains("macro_f1") && json.contains("last_minute"));
        assert!(m.by_phase.contains_key("00-14") && m.by_role.contains_key("Support"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
