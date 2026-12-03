//! Champion select.

use crate::ids::{ChampionId, Side, TeamId};
use serde::{Deserialize, Serialize};

/// Which draft rules apply.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum DraftFormat {
    /// Ranked Solo/Duo: 10 bans revealed together, then picks B1, R1 R2, B2 B3, R3 R4, B4 B5, R5.
    RankedSolo,
    /// Pro draft: bans B R B R B R, picks B R R B B R, bans R B R B, picks R B B R.
    Tournament,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ActionKind {
    Ban,
    Pick,
}

/// One ban or pick, in draft order (`seq` 0..=19).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DraftAction {
    pub seq: u8,
    pub side: Side,
    pub kind: ActionKind,
    pub champion: ChampionId,
    pub team: Option<TeamId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Draft {
    pub format: DraftFormat,
    pub actions: Vec<DraftAction>,
}
