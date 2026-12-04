//! Synthetic games with invented values, for tests and `train --synthetic`.

use core_model::{
    Draft, DraftFormat, Frame, GameEvent, GameId, GameRecord, GameRef, ObjectiveTimers,
    Participant, PlayerFrame, PlayerId, Role, SeriesId, Side, TeamId, Timeline, Vec2,
};

use crate::zones::{Zone, Zones};

pub const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

pub fn pid(s: &str) -> PlayerId {
    PlayerId(s.to_string())
}

/// `b1..b5` are Blue Top..Support, `r1..r5` Red Top..Support.
pub fn record(series: &str) -> GameRecord {
    let mut participants = Vec::new();
    for (side, prefix, team) in [(Side::Blue, "b", "tb"), (Side::Red, "r", "tr")] {
        for (i, role) in ROLES.iter().enumerate() {
            participants.push(Participant {
                player: pid(&format!("{prefix}{}", i + 1)),
                name: format!("{prefix}{}", i + 1),
                team: TeamId(team.into()),
                side,
                champion: core_model::ChampionId("Annie".into()),
                role: Some(*role),
            });
        }
    }
    GameRecord {
        game: game_ref(series),
        patch: None,
        teams: [
            (TeamId("tb".into()), "Blue team".into(), Side::Blue),
            (TeamId("tr".into()), "Red team".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions: vec![],
        },
        participants,
        winner: None,
        final_items: vec![],
        duration_s: None,
    }
}

pub fn game_ref(series: &str) -> GameRef {
    GameRef {
        series_id: SeriesId(series.into()),
        game_id: GameId(format!("{series}-1")),
        game_number: 1,
        session: 1,
        valid: true,
    }
}

/// Lane spot of each role for `side`.
pub fn home(zones: &Zones, side: Side, role: Role) -> Vec2 {
    let zone = match role {
        Role::Top => Zone::TopLane,
        Role::Mid => Zone::MidLane,
        Role::Bot | Role::Support => Zone::BotLane,
        Role::Jungle => Zone::BlueTopJungle.relative_to(side),
    };
    let p = zones.anchor(zone);
    // Shift each side towards its own half of the lane.
    match (side, role) {
        (_, Role::Jungle) => p,
        (Side::Blue, _) => Vec2 {
            x: p.x - 300.0,
            y: p.y - 300.0,
        },
        (Side::Red, _) => Vec2 {
            x: p.x + 300.0,
            y: p.y + 300.0,
        },
    }
}

/// A quiet game: everyone stands in lane with fresh positions and nothing
/// changes, so no label rule matches anywhere.
pub fn timeline(series: &str, minutes: u32) -> Timeline {
    let zones = Zones::default();
    let rec = record(series);
    let frames = (0..=minutes)
        .map(|m| Frame {
            t: m * 60,
            players: rec
                .participants
                .iter()
                .map(|p| PlayerFrame {
                    player: p.player.clone(),
                    alive: true,
                    position: Some(home(&zones, p.side, p.role.unwrap_or(Role::Mid))),
                    position_age_s: Some(1),
                    level: 1 + (m / 2).min(17) as u8,
                    xp: m * 400,
                    net_worth: 500 + m * 300,
                    cs: 0,
                    kills: 0,
                    deaths: 0,
                    assists: 0,
                    vision_score: 0.0,
                    damage_dealt: m * 1000,
                })
                .collect(),
            team_gold: [2500 + m * 1500, 2500 + m * 1500],
            objectives: ObjectiveTimers {
                dragon_spawn_t: Some(300),
                baron_spawn_t: Some(1200),
                herald_or_grubs_spawn_t: Some(360),
            },
        })
        .collect();
    Timeline {
        game: game_ref(series),
        frames,
        events: vec![],
    }
}

pub fn pf_mut<'a>(tl: &'a mut Timeline, t: u32, player: &str) -> &'a mut PlayerFrame {
    let id = pid(player);
    let frame = tl.frames.iter_mut().find(|f| f.t == t);
    let Some(frame) = frame else {
        panic!("no frame at {t}");
    };
    let Some(p) = frame.players.iter_mut().find(|p| p.player == id) else {
        panic!("no player {player}");
    };
    p
}

pub fn push_event(tl: &mut Timeline, e: GameEvent) {
    tl.events.push(e);
    tl.events.sort_by_key(|e| e.t());
}

pub fn kill(t: u32, killer: &str, victim: &str, assists: &[&str], at: Vec2) -> GameEvent {
    GameEvent::Kill {
        t,
        killer: Some(pid(killer)),
        victim: pid(victim),
        assists: assists.iter().map(|a| pid(a)).collect(),
        at: Some(at),
    }
}

/// A plausible game with some structure, for model tests: junglers farm and
/// rotate, laners farm, fights happen around dragons. Deterministic in `seed`.
pub fn busy_timeline(series: &str, minutes: u32, seed: u64) -> Timeline {
    let zones = Zones::default();
    let rec = record(series);
    let mut tl = timeline(series, minutes);
    let mut rng = crate::forest::SplitMix64::new(seed);
    let players: Vec<(PlayerId, Side, Role)> = rec
        .participants
        .iter()
        .map(|p| (p.player.clone(), p.side, p.role.unwrap_or(Role::Mid)))
        .collect();
    let mut cs = vec![0u32; players.len()];
    let mut vision = vec![0f32; players.len()];
    for m in 1..=minutes {
        let t = m * 60;
        let fight_minute = m % 5 == 0;
        for (i, (id, side, role)) in players.iter().enumerate() {
            let pf_pos = {
                let r = rng.next_f32();
                match role {
                    Role::Jungle if r < 0.5 => zones.anchor(Zone::BlueBotJungle.relative_to(*side)),
                    Role::Jungle => zones.anchor(Zone::BlueTopJungle.relative_to(*side)),
                    Role::Support if r < 0.3 => zones.anchor(Zone::BotRiver),
                    _ if fight_minute && r < 0.6 => zones.dragon_pit(),
                    _ => home(&zones, *side, *role),
                }
            };
            cs[i] += match role {
                Role::Support => (rng.next_f32() * 2.0) as u32,
                Role::Jungle => (rng.next_f32() * 8.0) as u32,
                _ => 4 + (rng.next_f32() * 6.0) as u32,
            };
            vision[i] += match role {
                Role::Support => 1.0 + rng.next_f32() * 2.0,
                _ => rng.next_f32() * 1.0,
            };
            let p = pf_mut(&mut tl, t, &id.0);
            p.position = Some(pf_pos);
            p.position_age_s = Some((rng.next_f32() * 8.0) as u32);
            p.cs = cs[i];
            p.vision_score = vision[i];
        }
        if fight_minute && m >= 3 {
            let at = zones.dragon_pit();
            push_event(&mut tl, kill(t - 20, "b4", "r4", &["b5"], at));
            push_event(&mut tl, kill(t - 15, "r2", "b5", &["r3"], at));
        }
    }
    tl
}
