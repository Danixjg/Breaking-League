//! Role inference (GRID's `roles` is always empty).
//!
//! Evidence per player, gathered while reading the feed:
//! - **Jungle:** a jungle companion (`Scorchclaw Pup`, `Gustwalker Hatchling`,
//!   `Mosstomper Seedling`) in any inventory GRID reports during the game, and the
//!   player's share of the team's `neutralMinion` kills at the end. GRID has no
//!   summoner spells, so Smite can't be read directly.
//! - **Support:** a World Atlas-line item (`World Atlas`, `Runic Compass`,
//!   `Bounty of Worlds` and its upgrades) in any inventory, and a low share of the
//!   team's `minion` kills.
//! - **Mid / side lanes:** the mean distance from the player's positions between
//!   2:00 and 8:00 to each lane, on a 15,000-unit map normalised to 0..1 (blue base
//!   at the origin: top = left and top edges, bot = bottom and right edges, mid =
//!   the diagonal).
//! - **Bot vs Top:** pro teams often swap lanes early (the duo starts top), so the
//!   lane a side laner stands in doesn't say which role they play: 7.8 % of
//!   player-games flipped Top/Bot when it did. The bot laner is the side laner who
//!   stays closest to the support from 2:00 to 8:00 (the [`apart`] matrix); the
//!   geometric lane only breaks ties.
//!
//! The five players get the five roles that minimise the summed cost, by brute
//! force over the 120 permutations. **Confidence** = (second-best total − best
//! total) / 0.5, clamped to 0..1: 0 means two assignments tie, 1 means the next
//! best costs at least half a lane-width more.

use core_model::Role;

/// Jungle companion items (one per jungler, bought at the start).
pub const JUNGLE_ITEMS: [&str; 3] = [
    "Scorchclaw Pup",
    "Gustwalker Hatchling",
    "Mosstomper Seedling",
];

/// The support item line (World Atlas and everything it upgrades into).
pub const SUPPORT_ITEMS: [&str; 8] = [
    "World Atlas",
    "Runic Compass",
    "Bounty of Worlds",
    "Celestial Opposition",
    "Dream Maker",
    "Zaz'Zak's Realmspike",
    "Solstice Sleigh",
    "Bloodsong",
];

/// Game-time window (seconds) whose positions count as laning.
pub const LANING_WINDOW: std::ops::RangeInclusive<u32> = 120..=480;

/// Map size used to normalise positions.
const MAP: f64 = 15000.0;

/// Lane polylines in normalised map units: top, mid, bot.
const LANES: [&[(f64, f64)]; 3] = [
    &[(0.07, 0.25), (0.07, 0.93), (0.75, 0.93)],
    &[(0.2, 0.2), (0.8, 0.8)],
    &[(0.25, 0.07), (0.93, 0.07), (0.93, 0.75)],
];

/// Weight of the bot laner's distance to the support.
const DUO: f64 = 1.0;
/// Weight of the geometric top/bot lane (tie-breaker only).
const GEOMETRY: f64 = 0.05;

/// Lane cost when a player has no position in the laning window.
const NO_POSITION: f64 = 0.25;
/// Cost of a role that contradicts a jungle or support item.
const ITEM_CONFLICT: f64 = 1.0;
/// Cost of jungle or support without the matching item.
const MISSING_ITEM: f64 = 0.6;

fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let s = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (cx, cy) = (a.0 + s * dx, a.1 + s * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// Normalised distance from a map position to the top, mid and bot lanes.
pub fn lane_distances(x: f64, y: f64) -> [f64; 3] {
    let p = (x / MAP, y / MAP);
    LANES.map(|lane| {
        lane.windows(2)
            .map(|w| segment_distance(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min)
    })
}

/// What the feed says about one player's role.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoleEvidence {
    pub jungle_item: bool,
    pub support_item: bool,
    /// Summed [`lane_distances`] of the laning-window positions.
    pub lane_dist_sum: [f64; 3],
    pub samples: u32,
    /// Share of the team's `neutralMinion` kills at the end (0..1).
    pub neutral_share: f64,
    /// Share of the team's `minion` kills at the end (0..1).
    pub minion_share: f64,
}

impl RoleEvidence {
    pub fn add_position(&mut self, x: f64, y: f64) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        for (sum, d) in self.lane_dist_sum.iter_mut().zip(lane_distances(x, y)) {
            *sum += d;
        }
        self.samples += 1;
    }

    pub fn add_item(&mut self, name: &str) {
        if JUNGLE_ITEMS.contains(&name) {
            self.jungle_item = true;
        }
        if SUPPORT_ITEMS.contains(&name) {
            self.support_item = true;
        }
    }

    fn lane(&self, i: usize) -> f64 {
        if self.samples == 0 {
            NO_POSITION
        } else {
            self.lane_dist_sum[i] / f64::from(self.samples)
        }
    }

    /// Cost of playing `role` (lower is more likely).
    pub fn cost(&self, role: Role) -> f64 {
        let jungle_conflict = if self.jungle_item { ITEM_CONFLICT } else { 0.0 };
        let support_conflict = if self.support_item {
            ITEM_CONFLICT
        } else {
            0.0
        };
        let side_lane = self.lane(0).min(self.lane(2));
        match role {
            Role::Top => side_lane + GEOMETRY * self.lane(0) + jungle_conflict + support_conflict,
            Role::Mid => self.lane(1) + jungle_conflict + support_conflict,
            Role::Bot => side_lane + GEOMETRY * self.lane(2) + jungle_conflict + support_conflict,
            Role::Support => {
                let missing = if self.support_item { 0.0 } else { MISSING_ITEM };
                self.lane(2) + jungle_conflict + missing + 0.5 * self.minion_share
            }
            Role::Jungle => {
                let missing = if self.jungle_item { 0.0 } else { MISSING_ITEM };
                0.5 * (1.0 - self.neutral_share.clamp(0.0, 1.0)) + missing + support_conflict
            }
        }
    }
}

/// The inferred roles of one team, in the order the evidence was given.
#[derive(Clone, Debug, PartialEq)]
pub struct Assignment {
    pub roles: [Role; 5],
    /// 0..1, see the module docs.
    pub confidence: f32,
}

const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

fn permutations(k: usize, items: &mut [usize; 5], out: &mut Vec<[usize; 5]>) {
    if k == items.len() {
        out.push(*items);
        return;
    }
    for i in k..items.len() {
        items.swap(k, i);
        permutations(k + 1, items, out);
        items.swap(k, i);
    }
}

/// Mean normalised distance between each pair of players over position
/// snapshots (one per event in the laning window, players in team order).
/// Pairs never seen together get the `NO_POSITION` cost.
pub fn apart(snapshots: &[[Option<(f64, f64)>; 5]]) -> [[f64; 5]; 5] {
    let mut sum = [[0.0; 5]; 5];
    let mut count = [[0u32; 5]; 5];
    for snap in snapshots {
        for i in 0..5 {
            for j in 0..5 {
                if let (Some(a), Some(b)) = (snap[i], snap[j]) {
                    sum[i][j] += ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() / MAP;
                    count[i][j] += 1;
                }
            }
        }
    }
    let mut out = [[NO_POSITION; 5]; 5];
    for i in 0..5 {
        for j in 0..5 {
            if count[i][j] > 0 {
                out[i][j] = sum[i][j] / f64::from(count[i][j]);
            }
        }
    }
    out
}

/// Assigns five distinct roles to exactly five players; `None` otherwise.
/// `apart` comes from [`apart`], players in the same order as `team`.
pub fn assign(team: &[RoleEvidence], apart: &[[f64; 5]; 5]) -> Option<Assignment> {
    let team: &[RoleEvidence; 5] = team.try_into().ok()?;
    let cost: Vec<[f64; 5]> = team.iter().map(|e| ROLES.map(|r| e.cost(r))).collect();
    let mut perms = Vec::with_capacity(120);
    permutations(0, &mut [0, 1, 2, 3, 4], &mut perms);
    let mut best: Option<([usize; 5], f64)> = None;
    let mut second = f64::INFINITY;
    for p in perms {
        // p[i] = role index of player i; ROLES[3] = Bot, ROLES[4] = Support.
        let bot = p.iter().position(|&r| r == 3).unwrap_or(0);
        let support = p.iter().position(|&r| r == 4).unwrap_or(0);
        let total: f64 =
            p.iter().enumerate().map(|(i, &r)| cost[i][r]).sum::<f64>() + DUO * apart[bot][support];
        match best {
            Some((_, b)) if total >= b => second = second.min(total),
            _ => {
                if let Some((_, b)) = best {
                    second = second.min(b);
                }
                best = Some((p, total));
            }
        }
    }
    let (perm, total) = best?;
    let confidence = ((second - total) / 0.5).clamp(0.0, 1.0) as f32;
    Some(Assignment {
        roles: perm.map(|r| ROLES[r]),
        confidence,
    })
}
