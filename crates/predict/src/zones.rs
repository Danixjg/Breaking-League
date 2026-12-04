//! Map zones of Summoner's Rift, defined in coordinates normalised to
//! `map.bounds` so nothing depends on absolute units.
//!
//! Normalised `(u, v)`: `u = (x - min.x) / width`, `v = (y - min.y) / height`.
//! Blue base is the `(0, 0)` corner, red base the `(1, 1)` corner. The map is
//! symmetric about the anti-diagonal `u + v = 1` (`(u, v) -> (1 - v, 1 - u)`),
//! which swaps the two sides but keeps top lane top and bot lane bot.
//!
//! Every zone has its own membership predicate ([`Zones::contains`]); the
//! predicates are mutually exclusive and cover the whole map (tested on a grid).

use core_model::{Side, Vec2};
use serde::{Deserialize, Serialize};

/// Playable area, from `game.map.bounds`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl Bounds {
    /// Bounds seen in every GRID League game: min (0, −300), max (15000, 14700).
    /// `Timeline` doesn't carry `map.bounds` yet, so this is the default.
    pub const SUMMONERS_RIFT: Bounds = Bounds {
        min: Vec2 { x: 0.0, y: -300.0 },
        max: Vec2 {
            x: 15000.0,
            y: 14700.0,
        },
    };

    fn width(&self) -> f32 {
        (self.max.x - self.min.x).max(1.0)
    }

    fn height(&self) -> f32 {
        (self.max.y - self.min.y).max(1.0)
    }
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds::SUMMONERS_RIFT
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    BlueBase,
    RedBase,
    TopLane,
    MidLane,
    BotLane,
    /// River half on the Baron side.
    TopRiver,
    /// River half on the Dragon side.
    BotRiver,
    BlueTopJungle,
    BlueBotJungle,
    RedTopJungle,
    RedBotJungle,
}

impl Zone {
    pub const ALL: [Zone; 11] = [
        Zone::BlueBase,
        Zone::RedBase,
        Zone::TopLane,
        Zone::MidLane,
        Zone::BotLane,
        Zone::TopRiver,
        Zone::BotRiver,
        Zone::BlueTopJungle,
        Zone::BlueBotJungle,
        Zone::RedTopJungle,
        Zone::RedBotJungle,
    ];

    /// The zone you get by reflecting the map across the anti-diagonal (swaps sides).
    pub fn mirrored(self) -> Zone {
        match self {
            Zone::BlueBase => Zone::RedBase,
            Zone::RedBase => Zone::BlueBase,
            Zone::BlueTopJungle => Zone::RedTopJungle,
            Zone::RedTopJungle => Zone::BlueTopJungle,
            Zone::BlueBotJungle => Zone::RedBotJungle,
            Zone::RedBotJungle => Zone::BlueBotJungle,
            z => z,
        }
    }

    /// This zone seen from `side`: for Red, mirrored so that "own base" and
    /// "own jungle" mean the same thing for both teams.
    pub fn relative_to(self, side: Side) -> Zone {
        match side {
            Side::Blue => self,
            Side::Red => self.mirrored(),
        }
    }

    pub fn is_base_of(self, side: Side) -> bool {
        matches!(
            (self, side),
            (Zone::BlueBase, Side::Blue) | (Zone::RedBase, Side::Red)
        )
    }

    pub fn index(self) -> usize {
        Zone::ALL.iter().position(|z| *z == self).unwrap_or(0)
    }
}

// Shape constants, in normalised units.
const BASE_EDGE: f32 = 0.30;
const BASE_DIAG: f32 = 0.52;
const LANE_EDGE: f32 = 0.13;
const MID_HALF_WIDTH: f32 = 0.075;
const RIVER_HALF_WIDTH: f32 = 0.075;

// Pit centres (normalised), from the standard Summoner's Rift layout.
const DRAGON_PIT: (f32, f32) = (0.658, 0.314);
const BARON_PIT: (f32, f32) = (0.334, 0.718);

/// Zone geometry for one map.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Zones {
    pub bounds: Bounds,
}

impl Zones {
    pub fn new(bounds: Bounds) -> Self {
        Zones { bounds }
    }

    /// Normalised `(u, v)`; points outside the bounds are clamped onto them.
    pub fn normalise(&self, p: Vec2) -> (f32, f32) {
        let u = (p.x - self.bounds.min.x) / self.bounds.width();
        let v = (p.y - self.bounds.min.y) / self.bounds.height();
        (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
    }

    pub fn denormalise(&self, (u, v): (f32, f32)) -> Vec2 {
        Vec2 {
            x: self.bounds.min.x + u * self.bounds.width(),
            y: self.bounds.min.y + v * self.bounds.height(),
        }
    }

    /// `p` reflected across the anti-diagonal (the point "in the same place" for the other side).
    pub fn mirror(&self, p: Vec2) -> Vec2 {
        let (u, v) = self.normalise(p);
        self.denormalise((1.0 - v, 1.0 - u))
    }

    /// Membership predicate of a single zone.
    pub fn contains(&self, zone: Zone, p: Vec2) -> bool {
        let (u, v) = self.normalise(p);
        let blue_base = u < BASE_EDGE && v < BASE_EDGE && u + v < BASE_DIAG;
        let red_base = u > 1.0 - BASE_EDGE && v > 1.0 - BASE_EDGE && u + v > 2.0 - BASE_DIAG;
        let base = blue_base || red_base;
        let top_strip = u < LANE_EDGE || v > 1.0 - LANE_EDGE;
        let bot_strip = v < LANE_EDGE || u > 1.0 - LANE_EDGE;
        let top_lane = !base && top_strip;
        let bot_lane = !base && bot_strip && !top_lane;
        let lane_edge = top_lane || bot_lane;
        let mid_lane = !base && !lane_edge && (u - v).abs() < MID_HALF_WIDTH;
        let lane = lane_edge || mid_lane;
        let river = !base && !lane && (u + v - 1.0).abs() < RIVER_HALF_WIDTH;
        let jungle = !base && !lane && !river;
        let blue_half = u + v < 1.0;
        let top_half = v > u;
        match zone {
            Zone::BlueBase => blue_base,
            Zone::RedBase => red_base,
            Zone::TopLane => top_lane,
            Zone::BotLane => bot_lane,
            Zone::MidLane => mid_lane,
            Zone::TopRiver => river && top_half,
            Zone::BotRiver => river && !top_half,
            Zone::BlueTopJungle => jungle && blue_half && top_half,
            Zone::BlueBotJungle => jungle && blue_half && !top_half,
            Zone::RedTopJungle => jungle && !blue_half && top_half,
            Zone::RedBotJungle => jungle && !blue_half && !top_half,
        }
    }

    /// The zone containing `p`.
    pub fn zone_of(&self, p: Vec2) -> Zone {
        Zone::ALL
            .iter()
            .copied()
            .find(|z| self.contains(*z, p))
            // Unreachable: the predicates cover the map (see tests).
            .unwrap_or(Zone::MidLane)
    }

    /// A representative point inside the zone (where to draw an arrow to).
    pub fn anchor(&self, zone: Zone) -> Vec2 {
        let uv = match zone {
            Zone::BlueBase => (0.06, 0.06),
            Zone::RedBase => (0.94, 0.94),
            Zone::TopLane => (0.08, 0.92),
            Zone::MidLane => (0.5, 0.5),
            Zone::BotLane => (0.92, 0.08),
            Zone::TopRiver => (0.30, 0.70),
            Zone::BotRiver => (0.70, 0.30),
            Zone::BlueTopJungle => (0.25, 0.50),
            Zone::BlueBotJungle => (0.52, 0.25),
            Zone::RedTopJungle => (0.48, 0.75),
            Zone::RedBotJungle => (0.75, 0.50),
        };
        self.denormalise(uv)
    }

    pub fn dragon_pit(&self) -> Vec2 {
        self.denormalise(DRAGON_PIT)
    }

    /// Baron, Rift Herald and Void Grubs share this pit.
    pub fn baron_pit(&self) -> Vec2 {
        self.denormalise(BARON_PIT)
    }

    /// Fountain of `side` (inside its base).
    pub fn fountain(&self, side: Side) -> Vec2 {
        match side {
            Side::Blue => self.denormalise((0.03, 0.04)),
            Side::Red => self.denormalise((0.97, 0.96)),
        }
    }
}

pub fn distance(a: Vec2, b: Vec2) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Vec2 {
        Vec2 { x, y }
    }

    fn rift() -> Zones {
        Zones::new(Bounds::SUMMONERS_RIFT)
    }

    #[test]
    fn known_spots() {
        let z = rift();
        // Fountains and nexuses (game units).
        assert_eq!(z.zone_of(p(400.0, 400.0)), Zone::BlueBase);
        assert_eq!(z.zone_of(p(1748.0, 2270.0)), Zone::BlueBase);
        assert_eq!(z.zone_of(p(14340.0, 14390.0)), Zone::RedBase);
        assert_eq!(z.zone_of(p(13052.0, 12612.0)), Zone::RedBase);
        // Pits.
        assert_eq!(z.zone_of(p(5007.0, 10471.0)), Zone::TopRiver);
        assert_eq!(z.zone_of(p(9866.0, 4414.0)), Zone::BotRiver);
        // Outer towers.
        assert_eq!(z.zone_of(p(981.0, 10441.0)), Zone::TopLane);
        assert_eq!(z.zone_of(p(4318.0, 13875.0)), Zone::TopLane);
        assert_eq!(z.zone_of(p(10504.0, 1029.0)), Zone::BotLane);
        assert_eq!(z.zone_of(p(13866.0, 4505.0)), Zone::BotLane);
        assert_eq!(z.zone_of(p(5846.0, 6396.0)), Zone::MidLane);
        assert_eq!(z.zone_of(p(8955.0, 8510.0)), Zone::MidLane);
        // Lane corners.
        assert_eq!(z.zone_of(p(1000.0, 13900.0)), Zone::TopLane);
        assert_eq!(z.zone_of(p(13900.0, 800.0)), Zone::BotLane);
        // Buffs: blue side blue buff (top half), blue side red buff (bot half).
        assert_eq!(z.zone_of(p(3800.0, 7900.0)), Zone::BlueTopJungle);
        assert_eq!(z.zone_of(p(7800.0, 4000.0)), Zone::BlueBotJungle);
        assert_eq!(z.zone_of(p(11100.0, 6900.0)), Zone::RedBotJungle);
        assert_eq!(z.zone_of(p(7100.0, 10900.0)), Zone::RedTopJungle);
    }

    #[test]
    fn pits_are_in_their_river_half() {
        let z = rift();
        assert_eq!(z.zone_of(z.dragon_pit()), Zone::BotRiver);
        assert_eq!(z.zone_of(z.baron_pit()), Zone::TopRiver);
    }

    #[test]
    fn anchors_and_fountains_lie_in_their_zone() {
        let z = rift();
        for zone in Zone::ALL {
            assert_eq!(z.zone_of(z.anchor(zone)), zone, "{zone:?}");
        }
        assert_eq!(z.zone_of(z.fountain(Side::Blue)), Zone::BlueBase);
        assert_eq!(z.zone_of(z.fountain(Side::Red)), Zone::RedBase);
    }

    fn grid(z: &Zones, n: usize) -> impl Iterator<Item = Vec2> + '_ {
        let b = z.bounds;
        (0..=n).flat_map(move |i| {
            (0..=n).map(move |j| {
                let fx = i as f32 / n as f32;
                let fy = j as f32 / n as f32;
                p(
                    b.min.x + fx * (b.max.x - b.min.x),
                    b.min.y + fy * (b.max.y - b.min.y),
                )
            })
        })
    }

    #[test]
    fn zones_tile_the_map_without_overlap() {
        let z = rift();
        let mut seen = [0usize; 11];
        for pt in grid(&z, 300) {
            let hits: Vec<Zone> = Zone::ALL
                .iter()
                .copied()
                .filter(|zone| z.contains(*zone, pt))
                .collect();
            assert_eq!(hits.len(), 1, "{pt:?} is in {hits:?}");
            seen[hits[0].index()] += 1;
        }
        assert!(
            seen.iter().all(|n| *n > 0),
            "every zone is non-empty: {seen:?}"
        );
    }

    #[test]
    fn map_is_symmetric_across_the_anti_diagonal() {
        let z = rift();
        let mut mismatches = 0;
        // Off-grid samples, so no point sits exactly on a boundary.
        for i in 0..150 {
            for j in 0..150 {
                let uv = ((i as f32 + 0.37) / 150.0, (j as f32 + 0.61) / 150.0);
                let pt = z.denormalise(uv);
                if z.zone_of(z.mirror(pt)) != z.zone_of(pt).mirrored() {
                    mismatches += 1;
                }
            }
        }
        assert_eq!(mismatches, 0);
    }

    #[test]
    fn works_with_other_bounds() {
        let z = Zones::new(Bounds {
            min: p(-1000.0, -1000.0),
            max: p(1000.0, 1000.0),
        });
        assert_eq!(z.zone_of(p(-950.0, -950.0)), Zone::BlueBase);
        assert_eq!(z.zone_of(p(950.0, 950.0)), Zone::RedBase);
        assert_eq!(z.zone_of(p(0.0, 0.0)), Zone::MidLane);
        // Out of bounds clamps to the edge.
        assert_eq!(z.zone_of(p(-5000.0, 5000.0)), Zone::TopLane);
    }

    #[test]
    fn base_and_relative_zones() {
        assert!(Zone::BlueBase.is_base_of(Side::Blue));
        assert!(!Zone::BlueBase.is_base_of(Side::Red));
        assert_eq!(
            Zone::RedTopJungle.relative_to(Side::Red),
            Zone::BlueTopJungle
        );
        assert_eq!(Zone::TopLane.relative_to(Side::Red), Zone::TopLane);
    }
}
