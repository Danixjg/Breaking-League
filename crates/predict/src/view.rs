//! Read-only views of a game, and helpers shared by labels and features.

use crate::zones::{distance, Zones};
use core_model::{
    Frame, GameEvent, GameRecord, Objective, Participant, PlayerFrame, PlayerId, Role, Side,
    Timeline, Vec2,
};

/// Frames and events of one game, possibly cut off at some time `t`.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub frames: &'a [Frame],
    pub events: &'a [GameEvent],
}

impl<'a> View<'a> {
    pub fn full(tl: &'a Timeline) -> Self {
        View {
            frames: &tl.frames,
            events: &tl.events,
        }
    }

    /// Only frames with `frame.t <= t` and events with `event.t() <= t`.
    /// Features are computed on this view, so they can't read the future.
    pub fn until(tl: &'a Timeline, t: u32) -> Self {
        let nf = tl.frames.partition_point(|f| f.t <= t);
        let ne = tl.events.partition_point(|e| e.t() <= t);
        View {
            frames: &tl.frames[..nf],
            events: &tl.events[..ne],
        }
    }

    pub fn frame_at(&self, t: u32) -> Option<&'a Frame> {
        self.frames.iter().rev().find(|f| f.t == t)
    }

    /// Events with `from < t <= to`.
    pub fn events_in(&self, from: u32, to: u32) -> impl Iterator<Item = &'a GameEvent> {
        let start = self.events.partition_point(|e| e.t() <= from);
        self.events[start..].iter().take_while(move |e| e.t() <= to)
    }
}

/// Frames at which player stats were refreshed. GRID sends CS, XP, vision and
/// damage only with full states (a few per game), so frames between two
/// refreshes repeat the old values. A refresh is the first frame, or any frame
/// where some player's CS, XP, vision or damage differs from the frame before.
pub fn stat_refreshes(frames: &[Frame]) -> Vec<&Frame> {
    let key = |f: &Frame| -> Vec<(u32, u32, u32, u32)> {
        f.players
            .iter()
            .map(|p| (p.cs, p.xp, p.vision_score.to_bits(), p.damage_dealt))
            .collect()
    };
    let mut out: Vec<&Frame> = Vec::new();
    let mut last = None;
    for f in frames {
        let k = key(f);
        if last.as_ref() != Some(&k) {
            out.push(f);
            last = Some(k);
        }
    }
    out
}

/// `stat` of `player` at time `t`, linearly interpolated between the stat
/// refreshes around `t` (held after the last one). Reads frames after `t`:
/// for labels only, never for features.
pub fn interpolated_stat(
    refreshes: &[&Frame],
    player: &PlayerId,
    t: u32,
    stat: impl Fn(&PlayerFrame) -> f32,
) -> Option<f32> {
    let value = |f: &Frame| player_frame(f, player).map(&stat);
    let after = refreshes.partition_point(|f| f.t <= t);
    let before = refreshes.get(after.checked_sub(1)?)?;
    let v0 = value(before)?;
    match refreshes.get(after) {
        None => Some(v0),
        Some(next) => {
            let v1 = value(next)?;
            let w = (t - before.t) as f32 / (next.t - before.t) as f32;
            Some(v0 + (v1 - v0) * w)
        }
    }
}

pub fn player_frame<'a>(frame: &'a Frame, player: &PlayerId) -> Option<&'a PlayerFrame> {
    frame.players.iter().find(|p| &p.player == player)
}

/// Who is who in one game.
#[derive(Clone, Debug)]
pub struct Roster<'a> {
    pub rec: &'a GameRecord,
}

impl<'a> Roster<'a> {
    pub fn new(rec: &'a GameRecord) -> Self {
        Roster { rec }
    }

    pub fn participant(&self, player: &PlayerId) -> Option<&'a Participant> {
        self.rec.participants.iter().find(|p| &p.player == player)
    }

    pub fn side(&self, player: &PlayerId) -> Option<Side> {
        self.participant(player).map(|p| p.side)
    }

    pub fn role(&self, player: &PlayerId) -> Option<Role> {
        self.participant(player).and_then(|p| p.role)
    }

    /// Same role on the other side.
    pub fn lane_opponent(&self, player: &PlayerId) -> Option<&'a Participant> {
        let me = self.participant(player)?;
        let role = me.role?;
        self.rec
            .participants
            .iter()
            .find(|p| p.side != me.side && p.role == Some(role))
    }

    pub fn is_ally(&self, me: Side, other: &PlayerId) -> bool {
        self.side(other) == Some(me)
    }
}

/// `true` if the player took part in the kill (killer, victim or assist).
pub fn involved_in_kill(e: &GameEvent, player: &PlayerId) -> bool {
    match e {
        GameEvent::Kill {
            killer,
            victim,
            assists,
            ..
        } => killer.as_ref() == Some(player) || victim == player || assists.contains(player),
        _ => false,
    }
}

/// Where an objective is: the event location if known, else its pit.
pub fn objective_location(zones: &Zones, kind: &Objective, at: Option<Vec2>) -> Option<Vec2> {
    if at.is_some() {
        return at;
    }
    match kind {
        Objective::Dragon(_) | Objective::ElderDragon => Some(zones.dragon_pit()),
        Objective::Baron | Objective::RiftHerald | Objective::VoidGrub => Some(zones.baron_pit()),
        _ => None,
    }
}

/// A timestamped position observation of one player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub t: f32,
    pub pos: Vec2,
}

/// Every position observation of `player` in `[from, to]` game seconds: frame
/// positions at the time they were observed (`frame.t - position_age_s`) and
/// kill events the player took part in.
pub fn position_samples(view: &View, player: &PlayerId, from: f32, to: f32) -> Vec<Sample> {
    let mut out = Vec::new();
    for f in view.frames {
        if let Some(pf) = player_frame(f, player) {
            if let Some(pos) = pf.position {
                let t = f.t as f32 - pf.position_age_s.unwrap_or(0) as f32;
                if t >= from && t <= to {
                    out.push(Sample { t, pos });
                }
            }
        }
    }
    for e in view.events {
        if let GameEvent::Kill {
            t, at: Some(at), ..
        } = e
        {
            let t = *t as f32;
            if t >= from && t <= to && involved_in_kill(e, player) {
                out.push(Sample { t, pos: *at });
            }
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// Best estimate of where the player was at `t`: linear interpolation between
/// the observations either side (if they're at most 90 s apart), else the
/// nearest observation within 30 s.
pub fn position_at(samples: &[Sample], t: f32) -> Option<Vec2> {
    let before = samples.iter().rev().find(|s| s.t <= t);
    let after = samples.iter().find(|s| s.t >= t);
    match (before, after) {
        (Some(a), Some(b)) if b.t - a.t <= 90.0 => {
            if b.t - a.t < 1e-3 {
                return Some(a.pos);
            }
            let w = (t - a.t) / (b.t - a.t);
            Some(Vec2 {
                x: a.pos.x + w * (b.pos.x - a.pos.x),
                y: a.pos.y + w * (b.pos.y - a.pos.y),
            })
        }
        (a, b) => [a, b]
            .into_iter()
            .flatten()
            .filter(|s| (s.t - t).abs() <= 30.0)
            .min_by(|x, y| (x.t - t).abs().total_cmp(&(y.t - t).abs()))
            .map(|s| s.pos),
    }
}

/// Approximate death timer in seconds at `level` and game time `t` (patch-independent
/// enough for labelling: base timer by level, plus late-game scaling).
pub fn respawn_estimate(level: u8, t: u32) -> f32 {
    const BRW: [f32; 18] = [
        6.0, 6.0, 8.0, 8.0, 10.0, 12.0, 16.0, 21.0, 26.0, 32.5, 35.0, 37.5, 40.0, 42.5, 45.0, 47.5,
        50.0, 52.5,
    ];
    let idx = usize::from(level.clamp(1, 18)) - 1;
    let minutes = t as f32 / 60.0;
    let scale = if minutes > 15.0 {
        1.0 + ((minutes - 15.0) * 0.0425).min(0.5)
    } else {
        1.0
    };
    BRW[idx] * scale
}

/// Centroid of the given points.
pub fn mean(points: &[Vec2]) -> Option<Vec2> {
    if points.is_empty() {
        return None;
    }
    let n = points.len() as f32;
    Some(Vec2 {
        x: points.iter().map(|p| p.x).sum::<f32>() / n,
        y: points.iter().map(|p| p.y).sum::<f32>() / n,
    })
}

pub fn within(a: Option<Vec2>, b: Option<Vec2>, r: f32) -> bool {
    matches!((a, b), (Some(a), Some(b)) if distance(a, b) <= r)
}
