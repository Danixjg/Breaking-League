//! Review output (moments, tags) and next-minute predictions.

use crate::game::GameRef;
use crate::ids::{PlayerId, Side};
use crate::timeline::{GameEvent, Vec2};
use serde::{Deserialize, Serialize};

/// What a player does in the next 60 s.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum MacroAction {
    Farm,
    Objective,
    Fight,
    Poke,
    Rotate,
    Vision,
}

/// A rule-based finding on a moment.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Tag {
    /// Stable code, e.g. `"DIED_BEFORE_OBJECTIVE"`. `String` (not `&'static str`) so it deserializes.
    pub code: String,
    pub side: Side,
    pub players: Vec<PlayerId>,
    /// The numbers that triggered it, in plain words.
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Moment {
    pub game: GameRef,
    pub t: u32,
    /// `(start, end)` in game seconds.
    pub window: (u32, u32),
    pub trigger: GameEvent,
    pub tags: Vec<Tag>,
    pub focus: Vec<PlayerId>,
}

/// "What pros did here" for one player at game time `t`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Prediction {
    pub player: PlayerId,
    pub t: u32,
    pub probs: Vec<(MacroAction, f32)>,
    /// Where to draw the arrow to.
    pub target: Option<Vec2>,
}
