//! Guided lesson builder (Video agent, specs/07-video.md).
//!
//! Turns a game's analysis into a walkthrough: for each key moment involving the
//! focus player, play the lead-in, pause, ask what they'd do, then reveal what
//! happened, what pros did in that spot and what the tags say. No LLM: every
//! sentence is a template filled with tag and prediction details. Predicted actions
//! are "what pros did here", never "the right answer".
//!
//! [`build_lesson`] builds a [`Lesson`]; [`LessonRun`] is the state machine the UI
//! drives through it. Both are serde types so the App can save progress.

mod run;
mod text;

#[cfg(feature = "tauri")]
pub mod commands;

pub use run::{Cue, LessonRun, Phase, RunError, RunEvent, Score};
pub use text::{action_phrase, tag_title};

use core_model::{
    split::fnv1a64, GameRecord, GameRef, MacroAction, Moment, PlayerId, Prediction, Tag, Timeline,
    Vec2,
};
use serde::{Deserialize, Serialize};
use video::scene::{nearest_frame, portraits_at, Portrait};

/// Seconds of play before each moment.
pub const DEFAULT_LEAD_IN_S: u32 = 20;
pub const DEFAULT_MAX_STEPS: usize = 6;

/// Where lessons get "what pros did" and "what actually happened" from.
///
/// `predict::Predictor` implements this once the Predict crate lands; until then
/// tests use fakes, and [`NoPredictions`] builds tag-only lessons.
pub trait PredictSource {
    fn predict(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<Prediction>;
    fn actual(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<(MacroAction, Option<Vec2>)>;
}

/// No model available: steps reveal tags only and ask no question.
pub struct NoPredictions;

impl PredictSource for NoPredictions {
    fn predict(&self, _: &Timeline, _: &GameRecord, _: &PlayerId, _: u32) -> Option<Prediction> {
        None
    }
    fn actual(
        &self,
        _: &Timeline,
        _: &GameRecord,
        _: &PlayerId,
        _: u32,
    ) -> Option<(MacroAction, Option<Vec2>)> {
        None
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Lesson {
    pub game: GameRef,
    pub focus: PlayerId,
    pub steps: Vec<Step>,
}

impl Lesson {
    /// Identifies the lesson a saved [`LessonRun`] belongs to: game, session, focus
    /// player and each step's moment. Stable across builds of the same lesson.
    pub fn id(&self) -> String {
        let mut key = format!("{}:{}:{}", self.game.game_id, self.game.session, self.focus);
        for s in &self.steps {
            key.push_str(&format!(";{}-{}", s.play_from(), s.moment.t));
        }
        format!("{:016x}", fnv1a64(key.as_bytes()))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Step {
    pub moment: Moment,
    /// Play from `moment.t - lead_in_s` (shorter near the start of the game).
    pub lead_in_s: u32,
    /// Asked while paused at `moment.t`. `None` when there's nothing to compare an
    /// answer with (no model).
    pub question: Option<Question>,
    pub reveal: Reveal,
}

impl Step {
    /// Game second the step starts playing from.
    pub fn play_from(&self) -> u32 {
        self.moment.t.saturating_sub(self.lead_in_s)
    }

    /// What an answer is compared with: the actual action, else the top prediction.
    pub fn expected(&self) -> Option<MacroAction> {
        self.reveal.actual.map(|(a, _)| a).or_else(|| {
            self.reveal
                .predicted
                .as_ref()
                .and_then(|p| top_actions(p).first().copied())
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Question {
    pub prompt: String,
    /// 3–4 distinct actions, always including the actual one when it's known.
    pub choices: Vec<MacroAction>,
}

/// A tag as a card: title plus the numbers behind it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TagCard {
    pub code: String,
    pub title: String,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Reveal {
    /// What the focus player did in the next minute, and where (solid arrow).
    pub actual: Option<(MacroAction, Option<Vec2>)>,
    /// What pros did in this spot (dashed arrow to `target`).
    pub predicted: Option<Prediction>,
    pub tags: Vec<Tag>,
    pub cards: Vec<TagCard>,
    pub text: String,
    /// Where the focus player stood at `moment.t`: both arrows start here.
    pub focus_at: Option<Vec2>,
    /// Everyone on the side minimap at `moment.t`.
    pub portraits: Vec<Portrait>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LessonConfig {
    pub lead_in_s: u32,
    pub max_steps: usize,
}

impl Default for LessonConfig {
    fn default() -> Self {
        LessonConfig {
            lead_in_s: DEFAULT_LEAD_IN_S,
            max_steps: DEFAULT_MAX_STEPS,
        }
    }
}

/// [`build_lesson_with`] with the default 20 s lead-in.
pub fn build_lesson<P: PredictSource + ?Sized>(
    moments: &[Moment],
    predictor: &P,
    tl: &Timeline,
    rec: &GameRecord,
    focus: &PlayerId,
    max_steps: usize,
) -> Lesson {
    let cfg = LessonConfig {
        max_steps,
        ..LessonConfig::default()
    };
    build_lesson_with(moments, predictor, tl, rec, focus, &cfg)
}

/// Moments where `focus` is in `Moment.focus` or named by a tag, ranked by tag
/// severity then gold swing; the top `max_steps`, in time order.
pub fn build_lesson_with<P: PredictSource + ?Sized>(
    moments: &[Moment],
    predictor: &P,
    tl: &Timeline,
    rec: &GameRecord,
    focus: &PlayerId,
    cfg: &LessonConfig,
) -> Lesson {
    let mut ranked: Vec<(u32, u32, &Moment)> = moments
        .iter()
        .filter(|m| involves(m, focus))
        .map(|m| (tag_score(m, focus), gold_swing(tl, m), m))
        .collect();
    // Heaviest first; ties go to the earlier moment so the result is stable.
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.t.cmp(&b.2.t)));
    ranked.truncate(cfg.max_steps);
    ranked.sort_by_key(|r| r.2.t);

    let steps = ranked
        .into_iter()
        .map(|(_, _, m)| build_step(m, predictor, tl, rec, focus, cfg))
        .collect();
    Lesson {
        game: rec.game.clone(),
        focus: focus.clone(),
        steps,
    }
}

fn involves(m: &Moment, focus: &PlayerId) -> bool {
    m.focus.contains(focus) || m.tags.iter().any(|t| t.players.contains(focus))
}

/// How much a tag weighs when choosing which moments to teach.
pub fn severity(code: &str) -> u32 {
    match code {
        "DIED_BEFORE_OBJECTIVE" | "THROW_AFTER_LEAD" => 5,
        "OUTNUMBERED_FIGHT" | "NO_SETUP_OBJECTIVE" => 4,
        "ISOLATED_DEATH" | "LATE_ROTATION" => 3,
        "CROSS_MAP_TRADE" => 2,
        _ => 1,
    }
}

/// Sum of tag severities; tags that name the focus player count double.
fn tag_score(m: &Moment, focus: &PlayerId) -> u32 {
    m.tags
        .iter()
        .map(|t| severity(&t.code) * if t.players.contains(focus) { 2 } else { 1 })
        .sum()
}

/// Change in the Blue − Red gold difference across the moment's window.
fn gold_swing(tl: &Timeline, m: &Moment) -> u32 {
    let diff = |t: u32| {
        nearest_frame(tl, t).map(|f| i64::from(f.team_gold[0]) - i64::from(f.team_gold[1]))
    };
    match (diff(m.window.0), diff(m.window.1)) {
        (Some(a), Some(b)) => u32::try_from((b - a).unsigned_abs()).unwrap_or(u32::MAX),
        _ => 0,
    }
}

fn top_actions(p: &Prediction) -> Vec<MacroAction> {
    let mut probs = p.probs.clone();
    probs.sort_by(|a, b| b.1.total_cmp(&a.1));
    probs.into_iter().map(|(a, _)| a).collect()
}

/// Filler when the model offers fewer than four actions. `Poke` last: the Predict
/// spec may drop it.
const FILLER: [MacroAction; 6] = [
    MacroAction::Fight,
    MacroAction::Objective,
    MacroAction::Farm,
    MacroAction::Rotate,
    MacroAction::Vision,
    MacroAction::Poke,
];

fn choices(
    actual: Option<MacroAction>,
    predicted: Option<&Prediction>,
    seed: u64,
) -> Vec<MacroAction> {
    let mut out: Vec<MacroAction> = Vec::with_capacity(4);
    let candidates = actual
        .into_iter()
        .chain(predicted.map(top_actions).unwrap_or_default())
        .chain(FILLER);
    for a in candidates {
        if out.len() == 4 {
            break;
        }
        if !out.contains(&a) {
            out.push(a);
        }
    }
    // Rotate so the actual action isn't always first; seeded, so lessons are stable.
    let n = out.len();
    if n > 0 {
        out.rotate_left((seed % n as u64) as usize);
    }
    out
}

fn build_step<P: PredictSource + ?Sized>(
    m: &Moment,
    predictor: &P,
    tl: &Timeline,
    rec: &GameRecord,
    focus: &PlayerId,
    cfg: &LessonConfig,
) -> Step {
    let predicted = predictor.predict(tl, rec, focus, m.t);
    let actual = predictor.actual(tl, rec, focus, m.t);
    let question = (actual.is_some() || predicted.is_some()).then(|| {
        let seed = fnv1a64(format!("{}:{}:{}", rec.game.game_id, focus, m.t).as_bytes());
        Question {
            prompt: text::prompt(m, rec, focus),
            choices: choices(actual.map(|(a, _)| a), predicted.as_ref(), seed),
        }
    });
    let focus_at = nearest_frame(tl, m.t)
        .and_then(|f| f.players.iter().find(|p| &p.player == focus))
        .and_then(|p| p.position);
    let cards = m
        .tags
        .iter()
        .map(|t| TagCard {
            code: t.code.clone(),
            title: tag_title(&t.code),
            detail: t.detail.clone(),
        })
        .collect();
    let text = text::reveal(rec, focus, actual, predicted.as_ref(), &m.tags);
    Step {
        moment: m.clone(),
        lead_in_s: cfg.lead_in_s.min(m.t),
        question,
        reveal: Reveal {
            actual,
            predicted,
            tags: m.tags.clone(),
            cards,
            text,
            focus_at,
            portraits: portraits_at(tl, rec, m.t, focus),
        },
    }
}
