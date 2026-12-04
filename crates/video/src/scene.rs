//! What the synced side minimap shows at a game time: every champion at its
//! position in the nearest `Frame`.

use core_model::{ChampionId, Frame, GameRecord, PlayerId, Side, Timeline, Vec2};
use serde::{Deserialize, Serialize};

/// Positions older than this are drawn faded: the player may be elsewhere by now.
pub const STALE_POSITION_S: u32 = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Portrait {
    pub player: PlayerId,
    pub champion: ChampionId,
    pub side: Side,
    pub at: Vec2,
    pub alive: bool,
    pub stale: bool,
    /// The player the lesson or review is about (drawn larger, with a ring).
    pub focus: bool,
}

/// The frame closest to `t` (ties go to the earlier one).
pub fn nearest_frame(tl: &Timeline, t: u32) -> Option<&Frame> {
    tl.frames.iter().min_by_key(|f| (f.t.abs_diff(t), f.t))
}

/// Champions with a known position in the frame nearest `t`. Players without a
/// position are left out rather than guessed.
pub fn portraits_at(tl: &Timeline, rec: &GameRecord, t: u32, focus: &PlayerId) -> Vec<Portrait> {
    let Some(frame) = nearest_frame(tl, t) else {
        return Vec::new();
    };
    frame
        .players
        .iter()
        .filter_map(|pf| {
            let part = rec.participants.iter().find(|p| p.player == pf.player)?;
            Some(Portrait {
                player: pf.player.clone(),
                champion: part.champion.clone(),
                side: part.side,
                at: pf.position?,
                alive: pf.alive,
                stale: pf.position_age_s.is_some_and(|a| a > STALE_POSITION_S),
                focus: &pf.player == focus,
            })
        })
        .collect()
}
