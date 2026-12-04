//! What the rules may know about a game at a given second, built once per game.
//!
//! Positions come from three sources, each with the time it was observed:
//! frame positions (`frame.t - position_age_s`), kill victims (`at` of the kill)
//! and objective takers (`at` of the objective). A position is only used when
//! an observation lies within `max_position_age_s` of the asked time.
//!
//! Alive/dead state is only claimed with evidence (see [`GameContext::life_at`]).

use crate::config::ReviewConfig;
use core_model::{Frame, GameEvent, GameRecord, PlayerId, Side, Timeline, Vec2};
use std::collections::HashMap;

/// Alive state at a given second, or `Unknown` when the data can't tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    Alive,
    Dead,
    Unknown,
}

pub struct GameContext<'a> {
    pub timeline: &'a Timeline,
    pub record: &'a GameRecord,
    side: HashMap<PlayerId, Side>,
    names: HashMap<PlayerId, String>,
    /// Sorted by time.
    obs: HashMap<PlayerId, Vec<(u32, Vec2)>>,
    /// Sorted death times.
    deaths: HashMap<PlayerId, Vec<u32>>,
    /// Times a player acted (killed, assisted, took an objective): proof they were alive.
    acted: HashMap<PlayerId, Vec<u32>>,
}

pub fn distance(a: Vec2, b: Vec2) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

impl<'a> GameContext<'a> {
    pub fn new(timeline: &'a Timeline, record: &'a GameRecord) -> Self {
        let side = record
            .participants
            .iter()
            .map(|p| (p.player.clone(), p.side))
            .collect();
        let names = record
            .participants
            .iter()
            .map(|p| (p.player.clone(), p.name.clone()))
            .collect();

        let mut obs: HashMap<PlayerId, Vec<(u32, Vec2)>> = HashMap::new();
        let mut deaths: HashMap<PlayerId, Vec<u32>> = HashMap::new();
        let mut acted: HashMap<PlayerId, Vec<u32>> = HashMap::new();

        for frame in &timeline.frames {
            for p in &frame.players {
                if let (Some(pos), Some(age)) = (p.position, p.position_age_s) {
                    obs.entry(p.player.clone())
                        .or_default()
                        .push((frame.t.saturating_sub(age), pos));
                }
            }
        }
        for e in &timeline.events {
            match e {
                GameEvent::Kill {
                    t,
                    killer,
                    victim,
                    assists,
                    at,
                } => {
                    if let Some(at) = at {
                        obs.entry(victim.clone()).or_default().push((*t, *at));
                    }
                    deaths.entry(victim.clone()).or_default().push(*t);
                    for p in killer.iter().chain(assists.iter()) {
                        acted.entry(p.clone()).or_default().push(*t);
                    }
                }
                GameEvent::Objective {
                    t,
                    player: Some(p),
                    at,
                    ..
                } => {
                    if let Some(at) = at {
                        obs.entry(p.clone()).or_default().push((*t, *at));
                    }
                    acted.entry(p.clone()).or_default().push(*t);
                }
                _ => {}
            }
        }
        for v in obs.values_mut() {
            v.sort_by_key(|(t, _)| *t);
        }
        for v in deaths.values_mut().chain(acted.values_mut()) {
            v.sort_unstable();
        }

        GameContext {
            timeline,
            record,
            side,
            names,
            obs,
            deaths,
            acted,
        }
    }

    pub fn side_of(&self, p: &PlayerId) -> Option<Side> {
        self.side.get(p).copied()
    }

    /// Players of one side, in roster order.
    pub fn team(&self, side: Side) -> Vec<&PlayerId> {
        self.record
            .participants
            .iter()
            .filter(|p| p.side == side)
            .map(|p| &p.player)
            .collect()
    }

    /// In-game name, or the id if the roster doesn't know the player.
    pub fn name<'b>(&'b self, p: &'b PlayerId) -> &'b str {
        self.names
            .get(p)
            .map(String::as_str)
            .unwrap_or(p.0.as_str())
    }

    /// Position observed closest to `t`, if one is within `max_age` seconds.
    pub fn position_at(&self, p: &PlayerId, t: u32, max_age: u32) -> Option<Vec2> {
        self.sighting_at(p, t, max_age).map(|(_, pos)| pos)
    }

    /// Like [`GameContext::position_at`], with the time the position was observed.
    pub fn sighting_at(&self, p: &PlayerId, t: u32, max_age: u32) -> Option<(u32, Vec2)> {
        self.obs
            .get(p)?
            .iter()
            .filter(|(ot, _)| ot.abs_diff(t) <= max_age)
            .min_by_key(|(ot, _)| ot.abs_diff(t))
            .copied()
    }

    /// All positions observed in `[from, to]`.
    pub fn observations(&self, p: &PlayerId, from: u32, to: u32) -> Vec<(u32, Vec2)> {
        self.obs
            .get(p)
            .map(|v| {
                v.iter()
                    .filter(|(t, _)| *t >= from && *t <= to)
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Death times in `[from, to]`.
    pub fn deaths_between(&self, p: &PlayerId, from: u32, to: u32) -> Vec<u32> {
        self.deaths
            .get(p)
            .map(|v| {
                v.iter()
                    .filter(|t| **t >= from && **t <= to)
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Last death strictly before `t` (dying at `t` means alive until `t`).
    pub fn last_death_before(&self, p: &PlayerId, t: u32) -> Option<u32> {
        self.deaths.get(p)?.iter().rev().find(|d| **d < t).copied()
    }

    fn frame_player(frame: &Frame, p: &PlayerId) -> Option<bool> {
        frame
            .players
            .iter()
            .find(|f| &f.player == p)
            .map(|f| f.alive)
    }

    fn level_at(&self, p: &PlayerId, t: u32) -> u8 {
        self.timeline
            .frames
            .iter()
            .rev()
            .find(|f| f.t <= t)
            .and_then(|f| f.players.iter().find(|pf| &pf.player == p))
            .map(|pf| pf.level)
            .unwrap_or(1)
    }

    /// Alive state just before `t`, only from evidence:
    /// - never died → alive;
    /// - acted, or a frame says alive, after the last death → alive;
    /// - less time since the death than the minimum respawn timer → dead;
    /// - the next frame says dead and there was no other death in between → dead;
    /// - otherwise unknown.
    pub fn life_at(&self, p: &PlayerId, t: u32, cfg: &ReviewConfig) -> Life {
        let Some(died) = self.last_death_before(p, t) else {
            return Life::Alive;
        };
        let acted_since = self
            .acted
            .get(p)
            .is_some_and(|v| v.iter().any(|a| *a > died && *a <= t));
        let frame_alive_since = self
            .timeline
            .frames
            .iter()
            .filter(|f| f.t > died && f.t <= t)
            .any(|f| Self::frame_player(f, p) == Some(true));
        if acted_since || frame_alive_since {
            return Life::Alive;
        }

        let level = usize::from(self.level_at(p, died).clamp(1, 18));
        let min_respawn = cfg.min_respawn_s.get(level - 1).copied().unwrap_or(0);
        if t - died < min_respawn {
            return Life::Dead;
        }

        if let Some(next) = self.timeline.frames.iter().find(|f| f.t >= t) {
            let died_again = !self.deaths_between(p, died + 1, next.t).is_empty();
            if !died_again && Self::frame_player(next, p) == Some(false) {
                return Life::Dead;
            }
        }
        Life::Unknown
    }

    /// Last frame at or before `t`.
    pub fn frame_at_or_before(&self, t: u32) -> Option<&Frame> {
        self.timeline.frames.iter().rev().find(|f| f.t <= t)
    }

    /// First frame at or after `t`.
    pub fn frame_at_or_after(&self, t: u32) -> Option<&Frame> {
        self.timeline.frames.iter().find(|f| f.t >= t)
    }
}

pub(crate) fn side_index(side: Side) -> usize {
    match side {
        Side::Blue => 0,
        Side::Red => 1,
    }
}

pub(crate) fn side_name(side: Side) -> &'static str {
    match side {
        Side::Blue => "Blue",
        Side::Red => "Red",
    }
}

/// `12:05`.
pub(crate) fn clock(t: u32) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}

/// `1,500`.
pub(crate) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_and_clock() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(650), "650");
        assert_eq!(thousands(1500), "1,500");
        assert_eq!(thousands(-1234567), "-1,234,567");
        assert_eq!(clock(605), "10:05");
    }
}
