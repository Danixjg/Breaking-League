//! One game (map) and its outcome.

use crate::draft::Draft;
use crate::ids::{ChampionId, GameId, ItemId, PlayerId, Role, SeriesId, Side, TeamId};
use serde::{Deserialize, Serialize};

/// Points at one game inside one feed session of a series.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GameRef {
    pub series_id: SeriesId,
    pub game_id: GameId,
    pub game_number: u8,
    /// 1 normally; 2 for the second feed session in the few files that have two.
    pub session: u8,
    /// GRID's `valid` flag at the end of the session. Skip invalid ones in stats and training.
    pub valid: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Participant {
    pub player: PlayerId,
    /// In-game nickname as GRID records it.
    pub name: String,
    pub team: TeamId,
    pub side: Side,
    pub champion: ChampionId,
    /// Inferred (GRID's `roles` is always empty).
    pub role: Option<Role>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GameRecord {
    pub game: GameRef,
    pub patch: Option<String>,
    /// `(team, name as broadcast, side)` for both teams.
    pub teams: [(TeamId, String, Side); 2],
    pub draft: Draft,
    pub participants: Vec<Participant>,
    pub winner: Option<Side>,
    /// Each player's inventory at the end of the game.
    pub final_items: Vec<(PlayerId, Vec<ItemId>)>,
    pub duration_s: Option<u32>,
}
