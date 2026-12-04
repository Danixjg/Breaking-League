//! One pure function per tag. Each returns `None` unless the data proves the rule;
//! a player whose position or alive state is unknown makes the rule skip, never guess.

use crate::config::ReviewConfig;
use crate::context::{clock, distance, side_index, side_name, thousands, GameContext, Life};
use crate::triggers::{
    is_major, is_pit, major_objectives, objective_name, Fight, Kill, ObjectiveTaken,
};
use core_model::{PlayerId, Side, Tag, Vec2};
use serde::{Deserialize, Serialize};

pub const DIED_BEFORE_OBJECTIVE: &str = "DIED_BEFORE_OBJECTIVE";
pub const OUTNUMBERED_FIGHT: &str = "OUTNUMBERED_FIGHT";
pub const NO_SETUP_OBJECTIVE: &str = "NO_SETUP_OBJECTIVE";
pub const CROSS_MAP_TRADE: &str = "CROSS_MAP_TRADE";
pub const THROW_AFTER_LEAD: &str = "THROW_AFTER_LEAD";
pub const ISOLATED_DEATH: &str = "ISOLATED_DEATH";
pub const LATE_ROTATION: &str = "LATE_ROTATION";

/// Every tag code.
pub const ALL: [&str; 7] = [
    DIED_BEFORE_OBJECTIVE,
    OUTNUMBERED_FIGHT,
    NO_SETUP_OBJECTIVE,
    CROSS_MAP_TRADE,
    THROW_AFTER_LEAD,
    ISOLATED_DEATH,
    LATE_ROTATION,
];

/// How the Review screen should present a tag.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Something went wrong for the tagged side.
    Mistake,
    /// Worth a look, not a mistake (e.g. a trade of objectives).
    Neutral,
}

/// Display metadata for one tag code. Keys are stable: the UI keys colours on
/// `severity` and text on `label`/`about`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TagInfo {
    /// The `Tag::code` this describes.
    pub code: String,
    /// Short title, e.g. "Isolated death".
    pub label: String,
    pub severity: Severity,
    /// One sentence on what the rule checks.
    pub about: String,
}

const CATALOG: [(&str, &str, Severity, &str); 7] = [
    (
        DIED_BEFORE_OBJECTIVE,
        "Died before objective",
        Severity::Mistake,
        "A player died in the minute before their team lost an objective and was still dead when it was taken.",
    ),
    (
        OUTNUMBERED_FIGHT,
        "Outnumbered fight",
        Severity::Mistake,
        "The losing side had at least two fewer players near the fight when it started.",
    ),
    (
        NO_SETUP_OBJECTIVE,
        "No setup on objective",
        Severity::Mistake,
        "The team that lost the objective had nobody near the pit in the 30 s before.",
    ),
    (
        CROSS_MAP_TRADE,
        "Cross-map trade",
        Severity::Neutral,
        "Each team took an objective in a different place within 30 s; the detail gives the gold value of both.",
    ),
    (
        THROW_AFTER_LEAD,
        "Throw after lead",
        Severity::Mistake,
        "A team ahead by 2,000 gold or more lost a fight that cost at least 1,500 gold of that lead.",
    ),
    (
        ISOLATED_DEATH,
        "Isolated death",
        Severity::Mistake,
        "A player was caught by two or more enemies and died alone, more than 4,000 units from every living teammate.",
    ),
    (
        LATE_ROTATION,
        "Late rotation",
        Severity::Mistake,
        "A player of the losing side reached the fight only after its first kill.",
    ),
];

/// Display metadata for every tag, in the order of [`ALL`].
pub fn catalog() -> Vec<TagInfo> {
    CATALOG
        .iter()
        .map(|(code, label, severity, about)| TagInfo {
            code: (*code).to_string(),
            label: (*label).to_string(),
            severity: *severity,
            about: (*about).to_string(),
        })
        .collect()
}

/// Display metadata for one tag code; `None` for an unknown code.
pub fn info(code: &str) -> Option<TagInfo> {
    catalog().into_iter().find(|i| i.code == code)
}

fn tag(code: &str, side: Side, players: Vec<PlayerId>, detail: String) -> Tag {
    Tag {
        code: code.to_string(),
        side,
        players,
        detail,
    }
}

/// Where a player stands relative to a point at one second.
enum Presence {
    Near,
    Far,
    Unknown,
}

fn presence(
    ctx: &GameContext,
    p: &PlayerId,
    t: u32,
    at: Vec2,
    radius: f32,
    cfg: &ReviewConfig,
) -> Presence {
    match ctx.life_at(p, t, cfg) {
        Life::Dead => return Presence::Far,
        Life::Unknown => return Presence::Unknown,
        Life::Alive => {}
    }
    match ctx.position_at(p, t, cfg.max_position_age_s) {
        Some(pos) if distance(pos, at) <= radius => Presence::Near,
        Some(_) => Presence::Far,
        None => Presence::Unknown,
    }
}

/// DIED_BEFORE_OBJECTIVE: players of the team that lost the objective who died in the
/// `died_before_objective_s` before it and were provably still dead when it was taken.
pub fn died_before_objective(
    ctx: &GameContext,
    obj: &ObjectiveTaken,
    cfg: &ReviewConfig,
) -> Option<Tag> {
    if !is_major(&obj.kind) {
        return None;
    }
    let losers = obj.side.opponent();
    let team = ctx.team(losers);
    let from = obj.t.saturating_sub(cfg.died_before_objective_s);
    let mut dead: Vec<(PlayerId, u32)> = Vec::new();
    for p in &team {
        if let Some(died) = ctx.last_death_before(p, obj.t) {
            if died >= from && ctx.life_at(p, obj.t, cfg) == Life::Dead {
                dead.push(((*p).clone(), died));
            }
        }
    }
    if dead.is_empty() {
        return None;
    }
    dead.sort_by_key(|(_, t)| *t);
    let who: Vec<String> = dead
        .iter()
        .map(|(p, died)| format!("{} s after {} died", obj.t - died, ctx.name(p)))
        .collect();
    let alive = team
        .iter()
        .filter(|p| ctx.life_at(p, obj.t, cfg) == Life::Alive)
        .count();
    let detail = format!(
        "{} taken at {} {}; {} of {} {} alive",
        objective_name(&obj.kind),
        clock(obj.t),
        who.join(", "),
        alive,
        team.len(),
        side_name(losers),
    );
    Some(tag(
        DIED_BEFORE_OBJECTIVE,
        losers,
        dead.into_iter().map(|(p, _)| p).collect(),
        detail,
    ))
}

/// OUTNUMBERED_FIGHT: at the first kill, the losing side had at least
/// `outnumbered_margin` fewer players within `outnumbered_radius` of the fight centre.
/// Loser players with unknown position count as present, winners as absent,
/// so the tag only fires when it holds whatever the unknowns were.
pub fn outnumbered_fight(ctx: &GameContext, fight: &Fight, cfg: &ReviewConfig) -> Option<Tag> {
    let centre = fight.centre?;
    let loser = fight.loser(|p| ctx.side_of(p))?;
    let winner = loser.opponent();
    let first = fight.kills.first()?;
    let in_first: Vec<&PlayerId> = first
        .credited()
        .chain(std::iter::once(&first.victim))
        .collect();

    let count = |side: Side| {
        let (mut near, mut unknown) = (0u32, 0u32);
        let mut near_players = Vec::new();
        for p in ctx.team(side) {
            let state = if in_first.contains(&p) {
                Presence::Near
            } else {
                presence(ctx, p, fight.start, centre, cfg.outnumbered_radius, cfg)
            };
            match state {
                Presence::Near => {
                    near += 1;
                    near_players.push(p.clone());
                }
                Presence::Unknown => unknown += 1,
                Presence::Far => {}
            }
        }
        (near, unknown, near_players)
    };
    let (l_near, l_unknown, l_players) = count(loser);
    let (w_near, _, _) = count(winner);
    let l_max = l_near + l_unknown;
    if w_near < l_max.saturating_add(cfg.outnumbered_margin) {
        return None;
    }
    let deaths = fight.deaths(|p| ctx.side_of(p));
    let unknown_note = if l_unknown > 0 {
        format!(", {l_unknown} position unknown")
    } else {
        String::new()
    };
    let detail = format!(
        "{} fought {} v {} within {} units at {} and lost the fight {}-{}{}",
        side_name(loser),
        l_max,
        w_near,
        thousands(cfg.outnumbered_radius as i64),
        clock(fight.start),
        deaths[side_index(winner)],
        deaths[side_index(loser)],
        unknown_note,
    );
    Some(tag(OUTNUMBERED_FIGHT, loser, l_players, detail))
}

/// Where a player was relative to a point over a time window, from position sightings.
enum Stay {
    /// Within the radius at some point (or still there, as far as we know, at the start).
    Near,
    /// Provably outside the radius the whole time; the closest distance seen.
    Far(f32),
    /// The sightings don't cover the window.
    Unknown,
}

/// `p`'s presence within `radius` of `at` during `[from, to]`. A sighting stands for
/// `max_position_age_s` seconds or until the next one; every second of the window must be
/// covered by a sighting. Sightings replaced by a later one at or before `from` are ignored.
fn presence_over(
    ctx: &GameContext,
    p: &PlayerId,
    at: Vec2,
    radius: f32,
    (from, to): (u32, u32),
    cfg: &ReviewConfig,
) -> Stay {
    let age = cfg.max_position_age_s;
    let seen = ctx.observations(p, from.saturating_sub(age), to);
    let first = seen.iter().rposition(|(t, _)| *t <= from).unwrap_or(0);
    let seen = &seen[first..];
    if seen.iter().any(|(_, pos)| distance(*pos, at) <= radius) {
        return Stay::Near;
    }
    let covered = match (seen.first(), seen.last()) {
        (Some((t0, _)), Some((tn, _))) => {
            *t0 <= from && to - tn <= age && seen.windows(2).all(|w| w[1].0 - w[0].0 <= age)
        }
        _ => false,
    };
    if !covered {
        return Stay::Unknown;
    }
    seen.iter()
        .map(|(_, pos)| distance(*pos, at))
        .min_by(f32::total_cmp)
        .map_or(Stay::Unknown, Stay::Far)
}

/// NO_SETUP_OBJECTIVE: an epic monster was taken and no player of the losing team was
/// within `setup_radius` of the pit in the `setup_window_s` before.
/// Every loser must be provably far for the whole window (sightings covering it), or dead at
/// the take, for it to fire.
pub fn no_setup_objective(
    ctx: &GameContext,
    obj: &ObjectiveTaken,
    cfg: &ReviewConfig,
) -> Option<Tag> {
    if !is_pit(&obj.kind) {
        return None;
    }
    let pit = obj.at?;
    let losers = obj.side.opponent();
    let window = (obj.t.saturating_sub(cfg.setup_window_s), obj.t);
    let mut dead = 0;
    let mut nearest: Option<(f32, &PlayerId)> = None;
    for p in ctx.team(losers) {
        match presence_over(ctx, p, pit, cfg.setup_radius, window, cfg) {
            Stay::Near => return None,
            Stay::Far(d) => {
                if nearest.is_none_or(|(n, _)| d < n) {
                    nearest = Some((d, p));
                }
            }
            Stay::Unknown if ctx.life_at(p, obj.t, cfg) == Life::Dead => dead += 1,
            Stay::Unknown => return None,
        }
    }
    let nearest_note = nearest
        .map(|(d, p)| {
            format!(
                "; closest was {} at {} units",
                ctx.name(p),
                thousands(d as i64)
            )
        })
        .unwrap_or_default();
    let detail = format!(
        "{} took {} at {} with no {} player within {} units in the {} s before ({} dead){}",
        side_name(obj.side),
        objective_name(&obj.kind),
        clock(obj.t),
        side_name(losers),
        thousands(cfg.setup_radius as i64),
        cfg.setup_window_s,
        dead,
        nearest_note,
    );
    Some(tag(NO_SETUP_OBJECTIVE, losers, vec![], detail))
}

/// CROSS_MAP_TRADE (neutral): the other team took a different major objective in the
/// `cross_map_window_s` before this one, at least `cross_map_min_distance` away when
/// both positions are known (a grub split in one pit is not a trade). Reports the gold value of each side; `side` is
/// the team that got the smaller side of the trade (on a tie, the team that lost `obj`).
pub fn cross_map_trade(ctx: &GameContext, obj: &ObjectiveTaken, cfg: &ReviewConfig) -> Option<Tag> {
    if !is_major(&obj.kind) {
        return None;
    }
    let other = major_objectives(ctx.timeline)
        .into_iter()
        .filter(|o| o.side != obj.side && o.t <= obj.t && obj.t - o.t <= cfg.cross_map_window_s)
        .filter(|o| o != obj)
        .filter(|o| match (o.at, obj.at) {
            (Some(a), Some(b)) => distance(a, b) >= cfg.cross_map_min_distance,
            // GRID omits the position of some towers: keep those (the spec rule has no distance).
            _ => true,
        })
        .max_by_key(|o| cfg.objective_gold.value(&o.kind))?;
    let this_gold = cfg.objective_gold.value(&obj.kind);
    let other_gold = cfg.objective_gold.value(&other.kind);
    let smaller = match this_gold.cmp(&other_gold) {
        std::cmp::Ordering::Less => obj.side,
        std::cmp::Ordering::Greater => other.side,
        std::cmp::Ordering::Equal => obj.side.opponent(),
    };
    let detail = format!(
        "{} took {} ({} g) at {} while {} took {} ({} g) at {}; net {} g to {}",
        side_name(other.side),
        objective_name(&other.kind),
        thousands(other_gold.into()),
        clock(other.t),
        side_name(obj.side),
        objective_name(&obj.kind),
        thousands(this_gold.into()),
        clock(obj.t),
        thousands((i64::from(this_gold) - i64::from(other_gold)).abs()),
        side_name(smaller.opponent()),
    );
    Some(tag(CROSS_MAP_TRADE, smaller, vec![], detail))
}

/// THROW_AFTER_LEAD: a team at least `throw_lead_gold` ahead (frame before the fight)
/// loses the fight and its lead drops by at least `throw_swing_gold` (frame after).
pub fn throw_after_lead(ctx: &GameContext, fight: &Fight, cfg: &ReviewConfig) -> Option<Tag> {
    let loser = fight.loser(|p| ctx.side_of(p))?;
    let before = ctx.frame_at_or_before(fight.start)?;
    let after = ctx.frame_at_or_after(fight.end)?;
    if after.t <= before.t {
        return None;
    }
    let lead = |gold: [u32; 2]| {
        i64::from(gold[side_index(loser)]) - i64::from(gold[side_index(loser.opponent())])
    };
    let lead_before = lead(before.team_gold);
    let lead_after = lead(after.team_gold);
    let swing = lead_before - lead_after;
    if lead_before < i64::from(cfg.throw_lead_gold) || swing < i64::from(cfg.throw_swing_gold) {
        return None;
    }
    let deaths = fight.deaths(|p| ctx.side_of(p));
    let detail = format!(
        "{} was {} gold ahead at {}, lost the fight {}-{} and the lead fell by {} to {} at {}",
        side_name(loser),
        thousands(lead_before),
        clock(before.t),
        deaths[side_index(loser.opponent())],
        deaths[side_index(loser)],
        thousands(swing),
        thousands(lead_after),
        clock(after.t),
    );
    let players = fight
        .kills
        .iter()
        .map(|k| k.victim.clone())
        .filter(|p| ctx.side_of(p) == Some(loser))
        .collect();
    Some(tag(THROW_AFTER_LEAD, loser, players, detail))
}

/// ISOLATED_DEATH: a solo death more than `isolated_radius` from every living teammate,
/// caught by at least `isolated_min_attackers` enemies (a 1v1 is a lost duel).
/// Dead teammates count as far; a teammate with unknown position makes it skip.
pub fn isolated_death(ctx: &GameContext, death: &Kill, cfg: &ReviewConfig) -> Option<Tag> {
    let side = ctx.side_of(&death.victim)?;
    let attackers = death
        .credited()
        .filter(|p| ctx.side_of(p) == Some(side.opponent()))
        .count();
    if attackers < cfg.isolated_min_attackers {
        return None;
    }
    let at = death
        .at
        .or_else(|| ctx.position_at(&death.victim, death.t, cfg.max_position_age_s))?;
    let mut nearest: Option<(f32, &PlayerId)> = None;
    let mut dead = 0;
    let mut alive = 0;
    for p in ctx.team(side) {
        if p == &death.victim {
            continue;
        }
        match ctx.life_at(p, death.t, cfg) {
            Life::Dead => {
                dead += 1;
                continue;
            }
            Life::Unknown => return None,
            Life::Alive => alive += 1,
        }
        let d = distance(ctx.position_at(p, death.t, cfg.max_position_age_s)?, at);
        if d <= cfg.isolated_radius {
            return None;
        }
        if nearest.is_none_or(|(n, _)| d < n) {
            nearest = Some((d, p));
        }
    }
    if alive == 0 {
        return None;
    }
    let nearest_note = nearest
        .map(|(d, p)| {
            format!(
                "nearest teammate {} was {} units away",
                ctx.name(p),
                thousands(d as i64)
            )
        })
        .unwrap_or_default();
    let detail = format!(
        "{} died alone to {} enemies at {}; {} ({} teammates dead)",
        ctx.name(&death.victim),
        attackers,
        clock(death.t),
        nearest_note,
        dead,
    );
    Some(tag(
        ISOLATED_DEATH,
        side,
        vec![death.victim.clone()],
        detail,
    ))
}

/// LATE_ROTATION: players of the losing side who were alive and outside
/// `rotation_radius` of the fight centre at the first kill (even after allowing
/// `max_move_speed` for the time between their sighting and that kill), then joined the fight
/// (were seen inside the radius, or killed, assisted or died in a later kill).
pub fn late_rotation(ctx: &GameContext, fight: &Fight, cfg: &ReviewConfig) -> Option<Tag> {
    let centre = fight.centre?;
    let loser = fight.loser(|p| ctx.side_of(p))?;
    let mut late: Vec<(PlayerId, f32, u32)> = Vec::new();
    for p in ctx.team(loser) {
        if ctx.life_at(p, fight.start, cfg) != Life::Alive {
            continue;
        }
        let Some((seen, pos)) = ctx.sighting_at(p, fight.start, cfg.max_position_age_s) else {
            continue;
        };
        let away = distance(pos, centre);
        // How far they could have moved between the sighting and the first kill.
        let slack = seen.abs_diff(fight.start) as f32 * cfg.max_move_speed;
        if away - slack <= cfg.rotation_radius {
            continue;
        }
        let in_kill = fight
            .kills
            .iter()
            .filter(|k| k.t > fight.start)
            .find(|k| k.victim == *p || k.credited().any(|c| c == p))
            .map(|k| k.t);
        let seen_inside = ctx
            .observations(p, fight.start + 1, fight.end)
            .into_iter()
            .find(|(_, at)| distance(*at, centre) <= cfg.rotation_radius)
            .map(|(t, _)| t);
        let joined = match (in_kill, seen_inside) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if let Some(joined) = joined {
            late.push((p.clone(), away, joined));
        }
    }
    if late.is_empty() {
        return None;
    }
    let who: Vec<String> = late
        .iter()
        .map(|(p, away, joined)| {
            format!(
                "{} was {} units away at the first kill ({}) and joined at {}",
                ctx.name(p),
                thousands(*away as i64),
                clock(fight.start),
                clock(*joined),
            )
        })
        .collect();
    Some(tag(
        LATE_ROTATION,
        loser,
        late.into_iter().map(|(p, _, _)| p).collect(),
        who.join("; "),
    ))
}
