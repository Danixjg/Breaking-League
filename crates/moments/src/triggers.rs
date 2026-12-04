//! What starts a moment: major objectives, fights and solo deaths.

use crate::config::ReviewConfig;
use crate::context::distance;
use core_model::{GameEvent, Objective, PlayerId, Side, Timeline, Vec2};

/// A kill, owned (from `GameEvent::Kill`).
#[derive(Clone, Debug, PartialEq)]
pub struct Kill {
    pub t: u32,
    pub killer: Option<PlayerId>,
    pub victim: PlayerId,
    pub assists: Vec<PlayerId>,
    pub at: Option<Vec2>,
}

impl Kill {
    pub fn from_event(e: &GameEvent) -> Option<Kill> {
        match e {
            GameEvent::Kill {
                t,
                killer,
                victim,
                assists,
                at,
            } => Some(Kill {
                t: *t,
                killer: killer.clone(),
                victim: victim.clone(),
                assists: assists.clone(),
                at: *at,
            }),
            _ => None,
        }
    }

    /// Killer and assists.
    pub fn credited(&self) -> impl Iterator<Item = &PlayerId> {
        self.killer.iter().chain(self.assists.iter())
    }

    pub fn to_event(&self) -> GameEvent {
        GameEvent::Kill {
            t: self.t,
            killer: self.killer.clone(),
            victim: self.victim.clone(),
            assists: self.assists.clone(),
            at: self.at,
        }
    }
}

/// An objective taken by `side` (from `GameEvent::Objective`).
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveTaken {
    pub t: u32,
    pub kind: Objective,
    pub side: Side,
    pub player: Option<PlayerId>,
    pub at: Option<Vec2>,
}

impl ObjectiveTaken {
    pub fn from_event(e: &GameEvent) -> Option<ObjectiveTaken> {
        match e {
            GameEvent::Objective {
                t,
                kind,
                side,
                player,
                at,
            } => Some(ObjectiveTaken {
                t: *t,
                kind: kind.clone(),
                side: *side,
                player: player.clone(),
                at: *at,
            }),
            _ => None,
        }
    }

    pub fn to_event(&self) -> GameEvent {
        GameEvent::Objective {
            t: self.t,
            kind: self.kind.clone(),
            side: self.side,
            player: self.player.clone(),
            at: self.at,
        }
    }
}

/// Objectives that make a moment (everything except Scuttle and plates).
pub fn is_major(kind: &Objective) -> bool {
    !matches!(kind, Objective::Scuttle | Objective::TurretPlate)
}

/// Epic monsters with a pit (NO_SETUP_OBJECTIVE applies to these only).
pub fn is_pit(kind: &Objective) -> bool {
    matches!(
        kind,
        Objective::Dragon(_)
            | Objective::ElderDragon
            | Objective::Baron
            | Objective::RiftHerald
            | Objective::VoidGrub
            | Objective::Atakhan(_)
    )
}

/// Display name, e.g. "Ocean Dragon".
pub fn objective_name(kind: &Objective) -> String {
    match kind {
        Objective::Dragon(t) if t.is_empty() => "Dragon".into(),
        Objective::Dragon(t) => format!("{t} Dragon"),
        Objective::ElderDragon => "Elder Dragon".into(),
        Objective::Baron => "Baron".into(),
        Objective::RiftHerald => "Rift Herald".into(),
        Objective::VoidGrub => "Void Grub".into(),
        Objective::Atakhan(t) if t.is_empty() => "Atakhan".into(),
        Objective::Atakhan(t) => format!("{t} Atakhan"),
        Objective::Scuttle => "Scuttle".into(),
        Objective::Tower => "Tower".into(),
        Objective::TurretPlate => "Turret plate".into(),
        Objective::Inhibitor => "Inhibitor".into(),
        Objective::Nexus => "Nexus".into(),
    }
}

/// Every major objective, in time order.
pub fn major_objectives(timeline: &Timeline) -> Vec<ObjectiveTaken> {
    timeline
        .events
        .iter()
        .filter_map(ObjectiveTaken::from_event)
        .filter(|o| is_major(&o.kind))
        .collect()
}

fn kills(timeline: &Timeline) -> Vec<Kill> {
    let mut k: Vec<Kill> = timeline
        .events
        .iter()
        .filter_map(Kill::from_event)
        .collect();
    k.sort_by_key(|k| k.t);
    k
}

/// Kills clustered in time and space.
#[derive(Clone, Debug, PartialEq)]
pub struct Fight {
    pub kills: Vec<Kill>,
    /// First kill.
    pub start: u32,
    /// Last kill.
    pub end: u32,
    /// Mean of the known kill positions.
    pub centre: Option<Vec2>,
}

impl Fight {
    fn new(k: Kill) -> Fight {
        Fight {
            start: k.t,
            end: k.t,
            centre: k.at,
            kills: vec![k],
        }
    }

    fn push(&mut self, k: Kill) {
        self.end = self.end.max(k.t);
        self.kills.push(k);
        let known: Vec<Vec2> = self.kills.iter().filter_map(|k| k.at).collect();
        self.centre = if known.is_empty() {
            None
        } else {
            let n = known.len() as f32;
            Some(Vec2 {
                x: known.iter().map(|p| p.x).sum::<f32>() / n,
                y: known.iter().map(|p| p.y).sum::<f32>() / n,
            })
        };
    }

    /// Smallest distance from `at` to one of the kills, or `None` if a position is missing.
    fn closest(&self, at: Option<Vec2>) -> Option<f32> {
        let at = at?;
        self.kills
            .iter()
            .filter_map(|k| k.at)
            .map(|p| distance(p, at))
            .min_by(f32::total_cmp)
    }

    /// Deaths per side `[blue, red]`.
    pub fn deaths(&self, side_of: impl Fn(&PlayerId) -> Option<Side>) -> [u32; 2] {
        let mut d = [0, 0];
        for k in &self.kills {
            match side_of(&k.victim) {
                Some(Side::Blue) => d[0] += 1,
                Some(Side::Red) => d[1] += 1,
                None => {}
            }
        }
        d
    }

    /// Side with more deaths; `None` on a tie.
    pub fn loser(&self, side_of: impl Fn(&PlayerId) -> Option<Side>) -> Option<Side> {
        let [b, r] = self.deaths(side_of);
        match b.cmp(&r) {
            std::cmp::Ordering::Greater => Some(Side::Blue),
            std::cmp::Ordering::Less => Some(Side::Red),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Everyone who killed, assisted or died in the fight.
    pub fn participants(&self) -> Vec<PlayerId> {
        let mut v: Vec<PlayerId> = self
            .kills
            .iter()
            .flat_map(|k| k.credited().chain(std::iter::once(&k.victim)))
            .cloned()
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Kills within `fight_gap_s` of a fight's last kill and within `fight_radius` of one
/// of its kills join it (a kill with no position joins on time alone). Several fights
/// may be open at once, so a pick elsewhere on the map doesn't split a teamfight.
pub fn detect_fights(timeline: &Timeline, cfg: &ReviewConfig) -> Vec<Fight> {
    let mut open: Vec<Fight> = Vec::new();
    let mut done: Vec<Fight> = Vec::new();
    for k in kills(timeline) {
        let (closed, still): (Vec<Fight>, Vec<Fight>) = open
            .into_iter()
            .partition(|f| k.t.saturating_sub(f.end) > cfg.fight_gap_s);
        done.extend(closed);
        open = still;

        let best = open
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match f.closest(k.at) {
                Some(d) if d <= cfg.fight_radius => Some((i, d)),
                Some(_) => None,
                None => Some((i, f32::MAX)),
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        match best.and_then(|i| open.get_mut(i)) {
            Some(f) => f.push(k),
            None => open.push(Fight::new(k)),
        }
    }
    done.extend(open);
    let mut fights: Vec<Fight> = done
        .into_iter()
        .filter(|f| f.kills.len() >= cfg.fight_min_kills)
        .collect();
    fights.sort_by_key(|f| f.start);
    fights
}

/// Deaths with no other kill (anywhere) within `solo_isolation_s`.
pub fn solo_deaths(timeline: &Timeline, cfg: &ReviewConfig) -> Vec<Kill> {
    let all = kills(timeline);
    all.iter()
        .enumerate()
        .filter(|(i, k)| {
            !all.iter()
                .enumerate()
                .any(|(j, o)| j != *i && o.t.abs_diff(k.t) <= cfg.solo_isolation_s)
        })
        .map(|(_, k)| k.clone())
        .collect()
}

/// One trigger before merging.
#[derive(Clone, Debug, PartialEq)]
pub enum Trigger {
    Objective(ObjectiveTaken),
    Fight(Fight),
    SoloDeath(Kill),
}

impl Trigger {
    pub fn t(&self) -> u32 {
        match self {
            Trigger::Objective(o) => o.t,
            Trigger::Fight(f) => f.start,
            Trigger::SoloDeath(k) => k.t,
        }
    }

    /// `(t - before, last_t + after)`, saturating at both ends so `start <= end` always.
    pub fn window(&self, cfg: &ReviewConfig) -> (u32, u32) {
        let last = match self {
            Trigger::Fight(f) => f.end,
            _ => self.t(),
        };
        (
            self.t().saturating_sub(cfg.window_before_s),
            last.saturating_add(cfg.window_after_s),
        )
    }

    /// Size used to pick which trigger a merged moment keeps.
    pub fn weight(&self) -> u32 {
        match self {
            Trigger::Objective(o) => match o.kind {
                Objective::Nexus => 100,
                Objective::ElderDragon => 90,
                Objective::Baron => 80,
                Objective::Atakhan(_) => 60,
                Objective::Inhibitor => 50,
                Objective::Dragon(_) => 40,
                Objective::RiftHerald => 35,
                Objective::Tower => 30,
                Objective::VoidGrub => 20,
                Objective::Scuttle | Objective::TurretPlate => 0,
            },
            // 2 kills = 35, 5 kills = 50: a teamfight outranks a dragon.
            Trigger::Fight(f) => 25 + 5 * f.kills.len() as u32,
            Trigger::SoloDeath(_) => 10,
        }
    }

    pub fn to_event(&self) -> GameEvent {
        match self {
            Trigger::Objective(o) => o.to_event(),
            Trigger::Fight(f) => f
                .kills
                .first()
                .map(Kill::to_event)
                .unwrap_or(GameEvent::Paused { t: f.start }),
            Trigger::SoloDeath(k) => k.to_event(),
        }
    }

    /// Players directly involved.
    pub fn players(&self) -> Vec<PlayerId> {
        match self {
            Trigger::Objective(o) => o.player.iter().cloned().collect(),
            Trigger::Fight(f) => f.participants(),
            Trigger::SoloDeath(k) => k
                .credited()
                .chain(std::iter::once(&k.victim))
                .cloned()
                .collect(),
        }
    }
}

/// All triggers in time order.
pub fn triggers(timeline: &Timeline, cfg: &ReviewConfig) -> Vec<Trigger> {
    let mut t: Vec<Trigger> = major_objectives(timeline)
        .into_iter()
        .map(Trigger::Objective)
        .chain(detect_fights(timeline, cfg).into_iter().map(Trigger::Fight))
        .chain(
            solo_deaths(timeline, cfg)
                .into_iter()
                .map(Trigger::SoloDeath),
        )
        .collect();
    t.sort_by_key(|t| t.t());
    t
}
