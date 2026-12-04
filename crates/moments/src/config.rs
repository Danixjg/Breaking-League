//! Every threshold the rules use, with the defaults from `specs/04-review.md`.

use core_model::Objective;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ReviewConfig {
    /// Moment window starts this many seconds before the trigger.
    pub window_before_s: u32,
    /// Moment window ends this many seconds after the trigger (after the last kill for fights).
    pub window_after_s: u32,

    /// Kills join a fight if within this many seconds of the fight's last kill...
    pub fight_gap_s: u32,
    /// ...and within this many units of one of its kills.
    pub fight_radius: f32,
    /// Minimum kills for a fight.
    pub fight_min_kills: usize,
    /// A death is "solo" when no other kill happens within this many seconds.
    pub solo_isolation_s: u32,

    /// Positions older than this are unknown (never guess).
    pub max_position_age_s: u32,
    /// Upper bound on how far a champion moves per second (units/s), for positions
    /// observed a few seconds away from the asked time.
    pub max_move_speed: f32,
    /// Lower bound of the respawn timer per level (index 0 = level 1), in seconds.
    /// Used only to prove a player is still dead; the real timer is never shorter.
    pub min_respawn_s: [u32; 18],

    /// DIED_BEFORE_OBJECTIVE: look back this far for deaths.
    pub died_before_objective_s: u32,
    /// OUTNUMBERED_FIGHT: radius around the fight centre.
    pub outnumbered_radius: f32,
    /// OUTNUMBERED_FIGHT: how many fewer players the loser must have.
    pub outnumbered_margin: u32,
    /// NO_SETUP_OBJECTIVE: radius around the pit.
    pub setup_radius: f32,
    /// NO_SETUP_OBJECTIVE: look-back window.
    pub setup_window_s: u32,
    /// CROSS_MAP_TRADE: max time between the two objectives.
    pub cross_map_window_s: u32,
    /// CROSS_MAP_TRADE: objectives closer than this (both positions known) are one
    /// place, e.g. both teams splitting Void Grubs from one pit: not a trade.
    pub cross_map_min_distance: f32,
    /// THROW_AFTER_LEAD: minimum team gold lead before the fight.
    pub throw_lead_gold: u32,
    /// THROW_AFTER_LEAD: minimum drop in that lead.
    pub throw_swing_gold: u32,
    /// ISOLATED_DEATH: every living teammate is further than this.
    pub isolated_radius: f32,
    /// ISOLATED_DEATH: enemies credited with the kill (killer + assists), at least.
    /// One is a lost duel, not being caught alone.
    pub isolated_min_attackers: usize,
    /// LATE_ROTATION: radius around the fight centre.
    pub rotation_radius: f32,

    /// Approximate team gold each objective is worth (CROSS_MAP_TRADE detail).
    pub objective_gold: ObjectiveGold,
}

/// Approximate gold value to the team that takes it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ObjectiveGold {
    pub dragon: u32,
    pub elder: u32,
    pub baron: u32,
    pub herald: u32,
    pub void_grub: u32,
    pub atakhan: u32,
    pub tower: u32,
    pub inhibitor: u32,
    pub nexus: u32,
}

impl ObjectiveGold {
    pub fn value(&self, kind: &Objective) -> u32 {
        match kind {
            Objective::Dragon(_) => self.dragon,
            Objective::ElderDragon => self.elder,
            Objective::Baron => self.baron,
            Objective::RiftHerald => self.herald,
            Objective::VoidGrub => self.void_grub,
            Objective::Atakhan(_) => self.atakhan,
            Objective::Tower => self.tower,
            Objective::Inhibitor => self.inhibitor,
            Objective::Nexus => self.nexus,
            Objective::Scuttle | Objective::TurretPlate => 0,
        }
    }
}

impl Default for ObjectiveGold {
    fn default() -> Self {
        ObjectiveGold {
            dragon: 250,
            elder: 1250,
            baron: 1500,
            herald: 400,
            void_grub: 100,
            atakhan: 500,
            tower: 650,
            inhibitor: 250,
            nexus: 0,
        }
    }
}

impl Default for ReviewConfig {
    fn default() -> Self {
        ReviewConfig {
            window_before_s: 45,
            window_after_s: 15,
            fight_gap_s: 15,
            fight_radius: 2000.0,
            fight_min_kills: 2,
            solo_isolation_s: 10,
            max_position_age_s: 10,
            max_move_speed: 400.0,
            // Base respawn timers, rounded down; late-game scaling only makes them longer.
            min_respawn_s: [
                6, 6, 8, 8, 10, 12, 16, 21, 26, 32, 35, 37, 40, 42, 45, 47, 50, 52,
            ],
            died_before_objective_s: 60,
            outnumbered_radius: 2500.0,
            outnumbered_margin: 2,
            setup_radius: 3000.0,
            setup_window_s: 30,
            cross_map_window_s: 30,
            cross_map_min_distance: 3000.0,
            throw_lead_gold: 2000,
            throw_swing_gold: 1500,
            isolated_radius: 4000.0,
            isolated_min_attackers: 2,
            rotation_radius: 2500.0,
            objective_gold: ObjectiveGold::default(),
        }
    }
}
