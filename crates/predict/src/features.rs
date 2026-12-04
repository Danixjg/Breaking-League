//! Per-player features at frame `t` (specs/05-predict.md, Features).
//!
//! [`features`] cuts the timeline at `t` with [`View::until`] before reading
//! anything, so no feature can see a frame or event after `t`. Positions and
//! zones are expressed relative to the player's side (Red is mirrored across
//! the anti-diagonal), so "own jungle" means the same for both teams.

use crate::labels::{self, CLASSES, WINDOW};
use crate::view::{player_frame, Roster, View};
use crate::zones::{distance, Zone, Zones};
use core_model::{
    Frame, GameEvent, GameRecord, Objective, PlayerFrame, PlayerId, Role, Side, Timeline,
};

pub const FEATURE_NAMES: [&str; 76] = [
    "t_min",
    "role_top",
    "role_jungle",
    "role_mid",
    "role_bot",
    "role_support",
    "side_blue",
    "level",
    "level_diff",
    "xp_diff_k",
    "net_worth_k",
    "net_worth_diff_k",
    "cs",
    "cs_diff",
    "alive",
    "since_death_s",
    "died_last_60s",
    "kills",
    "deaths",
    "assists",
    "zone_own_base",
    "zone_enemy_base",
    "zone_top_lane",
    "zone_mid_lane",
    "zone_bot_lane",
    "zone_top_river",
    "zone_bot_river",
    "zone_own_top_jungle",
    "zone_own_bot_jungle",
    "zone_enemy_top_jungle",
    "zone_enemy_bot_jungle",
    "zone_unknown",
    "pos_u",
    "pos_v",
    "position_age_s",
    "dist_dragon_k",
    "dist_baron_k",
    "team_gold_diff_k",
    "allies_alive",
    "enemies_alive",
    "allies_near",
    "enemies_near",
    "nearest_enemy_k",
    "nearest_ally_k",
    "dragon_in_s",
    "dragon_known",
    "baron_in_s",
    "baron_known",
    "herald_grubs_in_s",
    "herald_grubs_known",
    "own_dragons",
    "enemy_dragons",
    "own_barons",
    "enemy_barons",
    "own_herald_grubs",
    "enemy_herald_grubs",
    "own_towers",
    "enemy_towers",
    "own_inhibs",
    "enemy_inhibs",
    "own_atakhan",
    "enemy_atakhan",
    "team_kill_diff",
    "cs_last_min",
    "vision_last_min",
    "net_worth_last_min_k",
    "moved_zone_last_min",
    "kills_last_60s",
    "kills_near_last_60s",
    "prev_farm",
    "prev_objective",
    "prev_fight",
    "prev_rotate",
    "prev_vision",
    "prev_none",
    "lane_opp_alive",
];

pub const N_FEATURES: usize = FEATURE_NAMES.len();
const NEAR: f32 = 3000.0;
const TIMER_CAP: f32 = 900.0;

/// Zones in "relative to my side" order, matching the `zone_*` features.
const REL_ZONES: [Zone; 11] = [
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

fn b(v: bool) -> f32 {
    if v {
        1.0
    } else {
        0.0
    }
}

fn timer(spawn: Option<u32>, t: u32) -> (f32, f32) {
    match spawn {
        Some(s) => ((s as f32 - t as f32).clamp(-TIMER_CAP, TIMER_CAP), 1.0),
        None => (TIMER_CAP, 0.0),
    }
}

/// Features of `player` at frame `t`, or `None` if there's no frame at `t`
/// or the player isn't in it / the game.
pub fn features(
    tl: &Timeline,
    rec: &GameRecord,
    zones: &Zones,
    player: &PlayerId,
    t: u32,
) -> Option<Vec<f32>> {
    features_in(&View::until(tl, t), rec, zones, player, t)
}

/// Same as [`features`] on an already-truncated view.
pub fn features_in(
    view: &View,
    rec: &GameRecord,
    zones: &Zones,
    player: &PlayerId,
    t: u32,
) -> Option<Vec<f32>> {
    let view = View {
        frames: &view.frames[..view.frames.partition_point(|f| f.t <= t)],
        events: &view.events[..view.events.partition_point(|e| e.t() <= t)],
    };
    let roster = Roster::new(rec);
    let frame = view.frame_at(t)?;
    let me = player_frame(frame, player)?;
    let side = roster.side(player)?;
    let role = roster.role(player);
    let opp = roster
        .lane_opponent(player)
        .and_then(|o| player_frame(frame, &o.player));
    let prev = t.checked_sub(WINDOW).and_then(|pt| view.frame_at(pt));
    let prev_me = prev.and_then(|f| player_frame(f, player));

    let mut x: Vec<f32> = Vec::with_capacity(N_FEATURES);
    x.push(t as f32 / 60.0);
    for r in [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support] {
        x.push(b(role == Some(r)));
    }
    x.push(b(side == Side::Blue));

    // Me vs lane opponent.
    x.push(f32::from(me.level));
    let d = |f: fn(&PlayerFrame) -> f32| opp.map(|o| f(me) - f(o)).unwrap_or(0.0);
    x.push(d(|p| f32::from(p.level)));
    x.push(d(|p| p.xp as f32 / 1000.0));
    x.push(me.net_worth as f32 / 1000.0);
    x.push(d(|p| p.net_worth as f32 / 1000.0));
    x.push(me.cs as f32);
    x.push(d(|p| p.cs as f32));

    // Alive / deaths.
    x.push(b(me.alive));
    let last_death = view.events.iter().rev().find_map(|e| match e {
        GameEvent::Kill { t, victim, .. } if victim == player => Some(*t),
        _ => None,
    });
    let since_death = last_death
        .map(|d| (t - d) as f32)
        .unwrap_or(300.0)
        .min(300.0);
    x.push(since_death);
    x.push(b(since_death < 60.0));
    x.push(f32::from(me.kills));
    x.push(f32::from(me.deaths));
    x.push(f32::from(me.assists));

    // Where.
    let pos = me.position;
    let zone = pos.map(|p| zones.zone_of(p).relative_to(side));
    for z in REL_ZONES {
        x.push(b(zone == Some(z)));
    }
    x.push(b(zone.is_none()));
    let rel = pos.map(|p| match side {
        Side::Blue => zones.normalise(p),
        Side::Red => zones.normalise(zones.mirror(p)),
    });
    x.push(rel.map(|r| r.0).unwrap_or(0.5));
    x.push(rel.map(|r| r.1).unwrap_or(0.5));
    x.push(
        me.position_age_s
            .map(|a| a.min(120) as f32)
            .unwrap_or(120.0),
    );
    x.push(
        pos.map(|p| distance(p, zones.dragon_pit()) / 1000.0)
            .unwrap_or(10.0),
    );
    x.push(
        pos.map(|p| distance(p, zones.baron_pit()) / 1000.0)
            .unwrap_or(10.0),
    );

    // Teams.
    let (own_i, enemy_i) = match side {
        Side::Blue => (0, 1),
        Side::Red => (1, 0),
    };
    x.push((frame.team_gold[own_i] as f32 - frame.team_gold[enemy_i] as f32) / 1000.0);
    let (allies, enemies) = split_teams(frame, &roster, side, player);
    x.push(allies.iter().filter(|p| p.alive).count() as f32);
    x.push(enemies.iter().filter(|p| p.alive).count() as f32);
    let dists = |ps: &[&PlayerFrame]| -> Vec<f32> {
        match pos {
            Some(me_pos) => ps
                .iter()
                .filter(|p| p.alive)
                .filter_map(|p| p.position.map(|q| distance(me_pos, q)))
                .collect(),
            None => vec![],
        }
    };
    let da = dists(&allies);
    let de = dists(&enemies);
    x.push(da.iter().filter(|d| **d <= NEAR).count() as f32);
    x.push(de.iter().filter(|d| **d <= NEAR).count() as f32);
    let nearest = |v: &[f32]| v.iter().copied().fold(15_000f32, f32::min) / 1000.0;
    x.push(nearest(&de));
    x.push(nearest(&da));

    // Objective timers.
    for spawn in [
        frame.objectives.dragon_spawn_t,
        frame.objectives.baron_spawn_t,
        frame.objectives.herald_or_grubs_spawn_t,
    ] {
        let (s, known) = timer(spawn, t);
        x.push(s);
        x.push(known);
    }

    // Objectives so far, own then enemy, per kind.
    let mut taken = [[0f32; 2]; 6];
    let mut kills = [0f32; 2];
    for e in view.events {
        match e {
            GameEvent::Objective { kind, side: s, .. } => {
                let k = match kind {
                    Objective::Dragon(_) | Objective::ElderDragon => 0,
                    Objective::Baron => 1,
                    Objective::RiftHerald | Objective::VoidGrub => 2,
                    Objective::Tower => 3,
                    Objective::Inhibitor => 4,
                    Objective::Atakhan(_) => 5,
                    _ => continue,
                };
                taken[k][usize::from(*s != side)] += 1.0;
            }
            GameEvent::Kill { victim, .. } => {
                // Credit the side opposite the victim (covers executions).
                if let Some(vs) = roster.side(victim) {
                    kills[usize::from(vs == side)] += 1.0;
                }
            }
            _ => {}
        }
    }
    for k in taken {
        x.push(k[0]);
        x.push(k[1]);
    }
    x.push(kills[0] - kills[1]);

    // Last minute.
    x.push(prev_me.map(|p| me.cs as f32 - p.cs as f32).unwrap_or(0.0));
    x.push(
        prev_me
            .map(|p| me.vision_score - p.vision_score)
            .unwrap_or(0.0),
    );
    x.push(
        prev_me
            .map(|p| (me.net_worth as f32 - p.net_worth as f32) / 1000.0)
            .unwrap_or(0.0),
    );
    let prev_zone = prev_me.and_then(|p| p.position).map(|p| zones.zone_of(p));
    x.push(b(
        matches!((prev_zone, pos.map(|p| zones.zone_of(p))), (Some(a), Some(c)) if a != c),
    ));
    let recent: Vec<&GameEvent> = view
        .events_in(t.saturating_sub(60), t)
        .filter(|e| matches!(e, GameEvent::Kill { .. }))
        .collect();
    x.push(recent.len() as f32);
    x.push(
        recent
            .iter()
            .filter(|e| match (e, pos) {
                (GameEvent::Kill { at: Some(a), .. }, Some(p)) => distance(*a, p) <= NEAR,
                _ => false,
            })
            .count() as f32,
    );

    // What the player did in the last minute (the label of (t-60, t], all in the past).
    let prev_label = t
        .checked_sub(WINDOW)
        .and_then(|pt| labels::label(&view, &roster, zones, player, pt))
        .map(|l| l.action);
    for c in CLASSES {
        x.push(b(prev_label == Some(c)));
    }
    x.push(b(prev_label.is_none()));
    x.push(opp.map(|o| b(o.alive)).unwrap_or(1.0));

    debug_assert_eq!(x.len(), N_FEATURES);
    Some(x)
}

/// Allies (excluding `player`) and enemies in `frame`.
fn split_teams<'a>(
    frame: &'a Frame,
    roster: &Roster,
    side: Side,
    player: &PlayerId,
) -> (Vec<&'a PlayerFrame>, Vec<&'a PlayerFrame>) {
    let mut allies = Vec::new();
    let mut enemies = Vec::new();
    for p in &frame.players {
        if &p.player == player {
            continue;
        }
        match roster.side(&p.player) {
            Some(s) if s == side => allies.push(p),
            Some(_) => enemies.push(p),
            None => {}
        }
    }
    (allies, enemies)
}

/// Index of a feature by name (for tests and reports).
pub fn feature_index(name: &str) -> Option<usize> {
    FEATURE_NAMES.iter().position(|n| *n == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{self, kill, pf_mut, pid, push_event};
    use core_model::Vec2;

    fn f(tl: &Timeline, who: &str, t: u32) -> Vec<f32> {
        let rec = synth::record("s1");
        features(tl, &rec, &Zones::default(), &pid(who), t).unwrap()
    }

    fn get(x: &[f32], name: &str) -> f32 {
        x[feature_index(name).unwrap()]
    }

    #[test]
    fn names_match_vector_length_for_every_player() {
        let tl = synth::busy_timeline("s1", 25, 1);
        for p in synth::record("s1").participants {
            for t in [0, 60, 120, 600, 1500] {
                assert_eq!(f(&tl, &p.player.0, t).len(), N_FEATURES);
            }
        }
        let mut names = FEATURE_NAMES.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), N_FEATURES, "duplicate feature names");
    }

    #[test]
    fn all_features_are_finite() {
        let tl = synth::busy_timeline("s1", 30, 2);
        for p in synth::record("s1").participants {
            for t in labels::label_times(&tl) {
                assert!(f(&tl, &p.player.0, t).iter().all(|v| v.is_finite()));
            }
        }
    }

    /// Mutates everything after `t` in every way the model could read it.
    fn scramble_future(tl: &mut Timeline, t: u32) {
        for fr in tl.frames.iter_mut().filter(|f| f.t > t) {
            fr.team_gold = [99_999, 1];
            fr.objectives.dragon_spawn_t = Some(1);
            for p in &mut fr.players {
                p.alive = !p.alive;
                p.position = Some(Vec2 { x: 7.0, y: 7.0 });
                p.position_age_s = Some(0);
                p.level = 18;
                p.xp = 99_999;
                p.net_worth = 99_999;
                p.cs = 9_999;
                p.kills = 99;
                p.deaths = 99;
                p.assists = 99;
                p.vision_score = 999.0;
                p.damage_dealt = 999_999;
            }
        }
        let z = Zones::default();
        for dt in [1, 10, 30, 59, 60, 61, 300] {
            push_event(tl, kill(t + dt, "r1", "b1", &["r2", "r3"], z.dragon_pit()));
            push_event(
                tl,
                GameEvent::Objective {
                    t: t + dt,
                    kind: Objective::Baron,
                    side: Side::Red,
                    player: Some(pid("r2")),
                    at: None,
                },
            );
        }
        tl.frames.push(Frame {
            t: 99_960,
            players: vec![],
            team_gold: [0, 0],
            objectives: Default::default(),
        });
    }

    #[test]
    fn features_never_read_the_future() {
        let base = synth::busy_timeline("s1", 30, 3);
        for t in [120, 300, 600, 900, 1200, 1740] {
            let mut future = base.clone();
            scramble_future(&mut future, t);
            assert_ne!(base, future);
            for p in synth::record("s1").participants {
                assert_eq!(
                    f(&base, &p.player.0, t),
                    f(&future, &p.player.0, t),
                    "{} at {t}",
                    p.player
                );
            }
        }
    }

    #[test]
    fn leak_test_is_not_vacuous_the_past_does_matter() {
        let base = synth::busy_timeline("s1", 30, 3);
        let mut past = base.clone();
        let z = Zones::default();
        push_event(
            &mut past,
            kill(590, "r1", "b1", &[], z.anchor(Zone::TopLane)),
        );
        pf_mut(&mut past, 600, "b1").cs += 30;
        assert_ne!(f(&base, "b1", 600), f(&past, "b1", 600));
    }

    #[test]
    fn values_make_sense() {
        let mut tl = synth::timeline("s1", 20);
        let z = Zones::default();
        pf_mut(&mut tl, 600, "b1").cs = 80;
        pf_mut(&mut tl, 600, "r1").cs = 70;
        pf_mut(&mut tl, 540, "b1").cs = 72;
        push_event(&mut tl, kill(570, "r2", "b1", &[], z.anchor(Zone::TopLane)));
        push_event(
            &mut tl,
            GameEvent::Objective {
                t: 500,
                kind: Objective::Dragon("Ocean".into()),
                side: Side::Red,
                player: None,
                at: None,
            },
        );
        let x = f(&tl, "b1", 600);
        assert_eq!(get(&x, "t_min"), 10.0);
        assert_eq!(get(&x, "role_top"), 1.0);
        assert_eq!(get(&x, "side_blue"), 1.0);
        assert_eq!(get(&x, "cs_diff"), 10.0);
        assert_eq!(get(&x, "cs_last_min"), 8.0);
        assert_eq!(get(&x, "since_death_s"), 30.0);
        assert_eq!(get(&x, "died_last_60s"), 1.0);
        assert_eq!(get(&x, "zone_top_lane"), 1.0);
        assert_eq!(get(&x, "enemy_dragons"), 1.0);
        assert_eq!(get(&x, "own_dragons"), 0.0);
        assert_eq!(get(&x, "team_kill_diff"), -1.0);
        assert_eq!(get(&x, "kills_last_60s"), 1.0);
        assert_eq!(get(&x, "kills_near_last_60s"), 1.0);
        // The kill at 570 makes the previous minute a Fight.
        assert_eq!(get(&x, "prev_fight"), 1.0);
        assert_eq!(get(&x, "dragon_in_s"), -300.0);

        // Red sees the same thing from its own side.
        let r = f(&tl, "r1", 600);
        assert_eq!(get(&r, "side_blue"), 0.0);
        assert_eq!(get(&r, "own_dragons"), 1.0);
        assert_eq!(get(&r, "zone_top_lane"), 1.0);
        let r2 = f(&tl, "r2", 600);
        assert_eq!(get(&r2, "zone_own_top_jungle"), 1.0);
        let b2 = f(&tl, "b2", 600);
        assert_eq!(get(&b2, "zone_own_top_jungle"), 1.0);
    }

    #[test]
    fn missing_frame_or_player_gives_none() {
        let tl = synth::timeline("s1", 5);
        let rec = synth::record("s1");
        let z = Zones::default();
        assert!(features(&tl, &rec, &z, &pid("b1"), 90).is_none());
        assert!(features(&tl, &rec, &z, &pid("x"), 60).is_none());
        assert!(features(&tl, &rec, &z, &pid("b1"), 600).is_none());
    }
}
