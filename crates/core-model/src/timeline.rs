//! Per-minute game state and timestamped events. Time `t` is game time in
//! seconds (`game.clock.currentSeconds`), so pauses don't shift it.

use crate::game::GameRef;
use crate::ids::{ItemId, PlayerId, Side};
use serde::{Deserialize, Serialize};

/// Summoner's Rift units. Bounds come from `game.map.bounds`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlayerFrame {
    pub player: PlayerId,
    pub alive: bool,
    /// Last known position, carried forward.
    pub position: Option<Vec2>,
    /// Seconds since `position` was last updated. Rules should skip stale (> 10 s) positions.
    pub position_age_s: Option<u32>,
    pub level: u8,
    pub xp: u32,
    pub net_worth: u32,
    pub cs: u32,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub vision_score: f32,
    pub damage_dealt: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ObjectiveTimers {
    pub dragon_spawn_t: Option<u32>,
    pub baron_spawn_t: Option<u32>,
    pub herald_or_grubs_spawn_t: Option<u32>,
}

/// Snapshot at game time `t` (a multiple of 60).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Frame {
    pub t: u32,
    pub players: Vec<PlayerFrame>,
    /// `[blue, red]`.
    pub team_gold: [u32; 2],
    pub objectives: ObjectiveTimers,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Objective {
    /// Drake type, e.g. `"Ocean"`, `"Hextech"`.
    Dragon(String),
    ElderDragon,
    Baron,
    RiftHerald,
    VoidGrub,
    /// Atakhan variant, e.g. `"Ruinous"`, `"Voracious"`.
    Atakhan(String),
    Scuttle,
    Tower,
    TurretPlate,
    Inhibitor,
    Nexus,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum GameEvent {
    Kill {
        t: u32,
        killer: Option<PlayerId>,
        victim: PlayerId,
        assists: Vec<PlayerId>,
        at: Option<Vec2>,
    },
    Objective {
        t: u32,
        kind: Objective,
        side: Side,
        player: Option<PlayerId>,
        at: Option<Vec2>,
    },
    ItemPurchased {
        t: u32,
        player: PlayerId,
        item: ItemId,
    },
    /// `player-!purchased-item` or a sale.
    ItemUndone {
        t: u32,
        player: PlayerId,
        item: ItemId,
    },
    Paused {
        t: u32,
    },
    Resumed {
        t: u32,
    },
}

impl GameEvent {
    /// Game time of the event.
    pub fn t(&self) -> u32 {
        match self {
            GameEvent::Kill { t, .. }
            | GameEvent::Objective { t, .. }
            | GameEvent::ItemPurchased { t, .. }
            | GameEvent::ItemUndone { t, .. }
            | GameEvent::Paused { t }
            | GameEvent::Resumed { t } => *t,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Timeline {
    pub game: GameRef,
    /// One frame every 60 s from `t = 0`.
    pub frames: Vec<Frame>,
    /// Sorted by `t`.
    pub events: Vec<GameEvent>,
}
