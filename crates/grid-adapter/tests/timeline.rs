//! Timelines on synthetic feeds (invented values, safe to commit).
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use champions::Champions;
use common::*;
use core_model::{GameEvent, GameId, GameRef, Objective, SeriesId, Side, Timeline};
use grid_adapter::{read_timeline, FeedReader, GridError};
use serde_json::{json, Value};
use std::io::Cursor;

fn game_ref(session: u8) -> GameRef {
    GameRef {
        series_id: SeriesId(SERIES.into()),
        game_id: GameId(G.into()),
        game_number: 1,
        session,
        valid: true,
    }
}

fn champs() -> Champions {
    Champions::load_bundled().unwrap()
}

fn timeline(events: Vec<Value>) -> Timeline {
    read_timeline(
        FeedReader::new(Cursor::new(feed(events))),
        &game_ref(1),
        &champs(),
    )
    .unwrap()
}

/// Feed start, a full state with sides and bounds, then `body`, then the win at `end`.
fn game(body: Vec<Value>, end: i64) -> Vec<Value> {
    let mut ev = vec![started_feed()];
    ev.extend(game_body(body, end));
    ev
}

/// [`game`] without the feed start.
fn game_body(body: Vec<Value>, end: i64) -> Vec<Value> {
    let mut ev = vec![started_game(G), in_progress()];
    ev.extend(body);
    ev.push(at(
        end,
        "team-won-game",
        ("team", BLUE),
        ("game", G),
        json!([]),
    ));
    ev
}

fn tick(clock: i64, teams: Value) -> Value {
    at(
        clock,
        "player-used-ability",
        ("player", "p-blue-0"),
        ("ability", "q"),
        teams,
    )
}

fn frame_player<'a>(tl: &'a Timeline, t: u32, id: &str) -> &'a core_model::PlayerFrame {
    let f = tl.frames.iter().find(|f| f.t == t).unwrap();
    f.players.iter().find(|p| p.player.0 == id).unwrap()
}

#[test]
fn one_frame_every_60_s_from_zero_to_the_end() {
    let tl = timeline(game(vec![tick(30, json!([])), tick(125, json!([]))], 200));
    let ts: Vec<u32> = tl.frames.iter().map(|f| f.t).collect();
    assert_eq!(ts, vec![0, 60, 120, 180]);
    assert_eq!(tl.game, game_ref(1));
    assert!(tl.frames.iter().all(|f| f.players.len() == 10));
}

#[test]
fn frames_carry_positions_forward_with_their_age() {
    let pos = |x: f64| {
        blue(vec![player(
            "p-blue-0",
            json!({"position": {"x": x, "y": 500.0}}),
        )])
    };
    let tl = timeline(game(
        vec![
            tick(30, pos(1000.0)),
            tick(70, pos(1000.0)), // same position again: not an update
            tick(125, pos(2000.0)),
        ],
        200,
    ));
    let p = |t| frame_player(&tl, t, "p-blue-0");
    assert_eq!(p(0).position, None);
    assert_eq!(p(0).position_age_s, None);
    assert_eq!(p(60).position.map(|v| v.x), Some(1000.0));
    assert_eq!(p(60).position_age_s, Some(30));
    assert_eq!(p(120).position_age_s, Some(90));
    assert_eq!(p(180).position.map(|v| v.x), Some(2000.0));
    assert_eq!(p(180).position_age_s, Some(55));
}

#[test]
fn positions_are_clamped_into_the_map_bounds() {
    // Bounds in the synthetic full state: (0, -300) .. (15000, 14700).
    let teams = blue(vec![player(
        "p-blue-0",
        json!({"position": {"x": -40.0, "y": 15000.0}}),
    )]);
    let tl = timeline(game(vec![tick(30, teams)], 70));
    let p = frame_player(&tl, 60, "p-blue-0").position.unwrap();
    assert_eq!((p.x, p.y), (0.0, 14700.0));
}

#[test]
fn stats_come_from_state_and_cs_counts_minions_and_monsters() {
    let teams = blue(vec![player(
        "p-blue-1",
        json!({
            "netWorth": 1234, "experiencePoints": 2280, "alive": false,
            "kills": 2, "deaths": 1, "killAssistsGiven": 3,
            "visionScore": 4.5, "damageDealt": 9001,
            "unitKills": [
                {"id": "unitKills-minion", "unitName": "minion", "count": 40},
                {"id": "unitKills-neutralMinion", "unitName": "neutralMinion", "count": 12},
                {"id": "unitKills-ward", "unitName": "ward", "count": 3}
            ],
        }),
    )]);
    let level_up = || {
        at(
            50,
            "player-completed-increaseLevel",
            ("player", "p-blue-1"),
            ("increaseLevel", "increaseLevel"),
            json!([]),
        )
    };
    let tl = timeline(game(vec![tick(40, teams), level_up(), level_up()], 70));
    let p = frame_player(&tl, 60, "p-blue-1");
    assert_eq!(p.net_worth, 1234);
    assert_eq!(p.xp, 2280);
    assert!(!p.alive);
    assert_eq!((p.kills, p.deaths, p.assists), (2, 1, 3));
    assert_eq!(p.vision_score, 4.5);
    assert_eq!(p.damage_dealt, 9001);
    assert_eq!(p.cs, 52, "minion + neutralMinion, wards excluded");
    assert_eq!(p.level, 3, "level 1 plus two level-ups");
    let start = frame_player(&tl, 0, "p-blue-1");
    assert_eq!((start.level, start.cs, start.alive), (1, 0, true));
    let f = tl.frames.iter().find(|f| f.t == 60).unwrap();
    assert_eq!(f.team_gold, [1234, 0]);
}

#[test]
fn kills_have_killer_victim_assists_and_place() {
    let mut k = with_target_pos(kill(G, 0, "p-blue-0", "p-red-2"), 7000.0, 7100.0);
    k["seriesState"] = game_state(95, json!([]), json!([]))["seriesState"].clone();
    k["actor"]["stateDelta"] = json!({"id": "p-blue-0", "game": {"id": "p-blue-0",
    "killAssistsReceivedFromPlayer": [
        {"id": "killAssistsReceivedFromPlayer-p-blue-3", "playerId": "p-blue-3", "killAssistsReceived": 1},
        {"id": "killAssistsReceivedFromPlayer-p-blue-4", "playerId": "p-blue-4", "killAssistsReceived": 2}
    ]}});
    let executed = at(
        130,
        "team-killed-player",
        ("team", RED),
        ("player", "p-blue-4"),
        json!([]),
    );
    let tl = timeline(game(vec![k, executed], 200));
    let kills: Vec<&GameEvent> = tl
        .events
        .iter()
        .filter(|e| matches!(e, GameEvent::Kill { .. }))
        .collect();
    assert_eq!(kills.len(), 2);
    match kills[0] {
        GameEvent::Kill {
            t,
            killer,
            victim,
            assists,
            at,
        } => {
            assert_eq!(*t, 95);
            assert_eq!(killer.as_ref().unwrap().0, "p-blue-0");
            assert_eq!(victim.0, "p-red-2");
            let a: Vec<&str> = assists.iter().map(|p| p.0.as_str()).collect();
            assert_eq!(a, vec!["p-blue-3", "p-blue-4"]);
            assert_eq!(at.map(|v| (v.x, v.y)), Some((7000.0, 7100.0)));
        }
        _ => unreachable!(),
    }
    match kills[1] {
        GameEvent::Kill {
            t, killer, victim, ..
        } => {
            assert_eq!(
                (*t, killer.is_none(), victim.0.as_str()),
                (130, true, "p-blue-4")
            );
        }
        _ => unreachable!(),
    }
}

fn objectives(tl: &Timeline) -> Vec<(u32, Objective, Side, Option<String>)> {
    tl.events
        .iter()
        .filter_map(|e| match e {
            GameEvent::Objective {
                t,
                kind,
                side,
                player,
                ..
            } => Some((
                *t,
                kind.clone(),
                *side,
                player.as_ref().map(|p| p.0.clone()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn every_objective_type_becomes_an_event() {
    let npc = |clock, tier: &str, id: &str, who: &str, side: &str| {
        let kind = format!("player-killed-{tier}");
        with_actor(
            at(clock, &kind, ("player", who), (tier, id), json!([])),
            side,
            Some((5000.0, 5000.0)),
        )
    };
    let structure = |clock, actor: (&str, &str), kind: &str, ttype: &str, id: &str, side: &str| {
        with_actor(at(clock, kind, actor, (ttype, id), json!([])), side, None)
    };
    let body = vec![
        npc(100, "BTierNPC", "riftScuttlerTop", "p-red-1", "red"),
        npc(110, "ATierNPC", "voidGrub2", "p-blue-1", "blue"),
        npc(120, "ATierNPC", "oceanDrake", "p-blue-1", "blue"),
        npc(130, "ATierNPC", "hextechDrake", "p-red-1", "red"),
        npc(140, "ATierNPC", "riftHerald", "p-red-1", "red"),
        npc(150, "ATierNPC", "voraciousAtakhan", "p-blue-1", "blue"),
        npc(160, "STierNPC", "baron", "p-blue-1", "blue"),
        npc(170, "STierNPC", "elderDragon", "p-red-1", "red"),
        structure(
            180,
            ("player", "p-red-0"),
            "player-completed-destroyTurretPlateTop",
            "destroyTurretPlateTop",
            "destroyTurretPlateTop",
            "red",
        ),
        structure(
            181,
            ("team", BLUE),
            "team-completed-destroyTurretPlateMid2",
            "destroyTurretPlateMid2",
            "destroyTurretPlateMid2",
            "blue",
        ),
        structure(
            190,
            ("player", "p-red-0"),
            "player-destroyed-tower",
            "tower",
            "blue-turret-top-1",
            "red",
        ),
        // GRID also sends `*-completed-destroyTower` for the same tower: not a second event.
        structure(
            190,
            ("player", "p-red-0"),
            "player-completed-destroyTower",
            "destroyTower",
            "destroyTower",
            "red",
        ),
        structure(
            200,
            ("team", BLUE),
            "team-destroyed-tower",
            "tower",
            "red-turret-mid-1",
            "blue",
        ),
        structure(
            210,
            ("player", "p-blue-2"),
            "player-destroyed-fortifier",
            "fortifier",
            "red-inhibitor-mid",
            "blue",
        ),
        structure(
            220,
            ("player", "p-blue-2"),
            "player-destroyed-base",
            "base",
            "red-nexus",
            "blue",
        ),
        // The variant-free duplicate GRID adds next to each drake: ignored.
        structure(
            120,
            ("player", "p-blue-1"),
            "player-completed-slayDragon",
            "slayDragon",
            "slayDragon",
            "blue",
        ),
    ];
    let tl = timeline(game(body, 230));
    let p = |s: &str| Some(s.to_string());
    assert_eq!(
        objectives(&tl),
        vec![
            (100, Objective::Scuttle, Side::Red, p("p-red-1")),
            (110, Objective::VoidGrub, Side::Blue, p("p-blue-1")),
            (
                120,
                Objective::Dragon("Ocean".into()),
                Side::Blue,
                p("p-blue-1")
            ),
            (
                130,
                Objective::Dragon("Hextech".into()),
                Side::Red,
                p("p-red-1")
            ),
            (140, Objective::RiftHerald, Side::Red, p("p-red-1")),
            (
                150,
                Objective::Atakhan("Voracious".into()),
                Side::Blue,
                p("p-blue-1")
            ),
            (160, Objective::Baron, Side::Blue, p("p-blue-1")),
            (170, Objective::ElderDragon, Side::Red, p("p-red-1")),
            (180, Objective::TurretPlate, Side::Red, p("p-red-0")),
            (181, Objective::TurretPlate, Side::Blue, None),
            (190, Objective::Tower, Side::Red, p("p-red-0")),
            (200, Objective::Tower, Side::Blue, None),
            (210, Objective::Inhibitor, Side::Blue, p("p-blue-2")),
            (220, Objective::Nexus, Side::Blue, p("p-blue-2")),
        ]
    );
    let first = tl
        .events
        .iter()
        .find(|e| matches!(e, GameEvent::Objective { .. }))
        .unwrap();
    assert!(matches!(first, GameEvent::Objective { at: Some(_), .. }));
}

#[test]
fn structure_side_falls_back_to_the_other_team_of_the_owner() {
    // No actor side and an unknown team: the taker is the side that doesn't own the tower.
    let e = at(
        90,
        "team-destroyed-tower",
        ("team", "t-unknown"),
        ("tower", "blue-turret-bot-1"),
        json!([]),
    );
    let tl = timeline(game(vec![e], 100));
    assert_eq!(
        objectives(&tl),
        vec![(90, Objective::Tower, Side::Red, None)]
    );
}

#[test]
fn pauses_and_resumes_are_events_and_undone_pauses_are_dropped() {
    let ev = |clock, kind: &str| at(clock, kind, ("series", SERIES), ("game", G), json!([]));
    let tl = timeline(game(
        vec![
            ev(300, "series-paused-game"),
            ev(300, "series-resumed-game"),
            ev(400, "series-paused-game"),
            ev(400, "series-!paused-game"),
        ],
        500,
    ));
    let p: Vec<&GameEvent> = tl
        .events
        .iter()
        .filter(|e| matches!(e, GameEvent::Paused { .. } | GameEvent::Resumed { .. }))
        .collect();
    assert_eq!(
        p,
        vec![
            &GameEvent::Paused { t: 300 },
            &GameEvent::Resumed { t: 300 }
        ]
    );
}

#[test]
fn objective_timers_follow_npc_respawn_clocks() {
    let npcs = |clock, list: Value| {
        event(
            "game-set-npcRespawnClock",
            ("game", G),
            ("npcRespawnClock", "c1"),
            game_state(clock, json!([]), list),
        )
    };
    let body = vec![
        // Set before the clock starts: spawn at -6 + 300 = 294.
        npcs(
            -6,
            json!([
                {"id": "cloudDrake", "respawnClock": {"currentSeconds": 300}},
                {"id": "baron", "respawnClock": {"currentSeconds": 1506}},
                {"id": "voidGrub1", "respawnClock": {"currentSeconds": 366}},
                {"id": "riftHerald", "respawnClock": {"currentSeconds": 966}}
            ]),
        ),
        npcs(
            294,
            json!([{"id": "cloudDrake", "alive": true, "respawnClock": {"currentSeconds": 0}}]),
        ),
        with_actor(
            at(
                400,
                "player-killed-ATierNPC",
                ("player", "p-blue-1"),
                ("ATierNPC", "cloudDrake"),
                json!([]),
            ),
            "blue",
            None,
        ),
        npcs(
            400,
            json!([{"id": "oceanDrake", "respawnClock": {"currentSeconds": 300}}]),
        ),
    ];
    let tl = timeline(game(body, 500));
    let timers = |t: u32| {
        tl.frames
            .iter()
            .find(|f| f.t == t)
            .unwrap()
            .objectives
            .clone()
    };
    assert_eq!(timers(0).dragon_spawn_t, Some(294));
    assert_eq!(timers(0).baron_spawn_t, Some(1500));
    assert_eq!(timers(0).herald_or_grubs_spawn_t, Some(360));
    // Up since 294 (a value <= t means the objective is up).
    assert_eq!(timers(300).dragon_spawn_t, Some(294));
    assert_eq!(timers(420).dragon_spawn_t, Some(700));
}

#[test]
fn only_the_requested_game_and_session_are_read() {
    let other = |clock| {
        let mut e = kill("g0", clock, "p-red-1", "p-blue-0");
        e["seriesState"]["games"][0]["clock"]["currentSeconds"] = json!(clock);
        e
    };
    let mut ev = vec![
        started_feed(),
        started_game("g0"),
        other(50),
        team_won("g0", RED, 900),
    ];
    ev.extend(game_body(vec![], 120));
    let tl = timeline(ev);
    assert!(tl
        .events
        .iter()
        .all(|e| !matches!(e, GameEvent::Kill { .. })));
    assert_eq!(tl.frames.len(), 3);

    let mut two = vec![started_feed(), started_game(G), team_won(G, RED, 60)];
    two.extend(game(vec![], 120));
    let s2 = read_timeline(
        FeedReader::new(Cursor::new(feed(two))),
        &game_ref(2),
        &champs(),
    )
    .unwrap();
    assert_eq!(s2.frames.len(), 3, "session 2's copy of the game id");
}

#[test]
fn unknown_game_is_an_error() {
    let mut r = game_ref(1);
    r.game_id = GameId("nope".into());
    let err = read_timeline(
        FeedReader::new(Cursor::new(feed(game(vec![], 60)))),
        &r,
        &champs(),
    )
    .unwrap_err();
    assert!(matches!(err, GridError::UnknownGame(_)), "{err}");
}

/// Property check on a messy synthetic game: `t` steps by 60, at most 10
/// players, positions inside the bounds, events sorted.
#[test]
fn frames_hold_their_invariants() {
    let mut body = Vec::new();
    for i in 0..400i64 {
        let x = (i * 997 % 17000) as f64 - 1000.0;
        let y = (i * 613 % 16500) as f64 - 800.0;
        let id = format!("p-{}-{}", if i % 2 == 0 { "blue" } else { "red" }, i % 5);
        let team = if i % 2 == 0 { BLUE } else { RED };
        let teams = json!([{"id": team, "players": [{"id": id, "position": {"x": x, "y": y}}]}]);
        body.push(tick(i * 7 - 6, teams));
    }
    let tl = timeline(game(body, 2795));
    assert_eq!(tl.frames.len(), 2795 / 60 + 1);
    for (i, f) in tl.frames.iter().enumerate() {
        assert_eq!(f.t, 60 * i as u32);
        assert!(f.players.len() <= 10);
        for p in &f.players {
            if let Some(v) = p.position {
                assert!((0.0..=15000.0).contains(&v.x) && (-300.0..=14700.0).contains(&v.y));
            }
        }
    }
    assert!(tl.events.windows(2).all(|w| w[0].t() <= w[1].t()));
}

#[test]
fn a_single_wild_clock_value_is_ignored_but_a_confirmed_jump_is_taken() {
    let tl = timeline(game(
        vec![
            tick(100, json!([])),
            tick(35_302_736, json!([])), // one bad event
            tick(110, json!([])),
            tick(900, json!([])), // a real gap in the feed: two events agree
            tick(905, json!([])),
        ],
        960,
    ));
    assert_eq!(tl.frames.len(), 960 / 60 + 1);
}

#[test]
fn a_wild_clock_repeated_inside_one_envelope_is_still_ignored() {
    let mut events = game(vec![tick(100, json!([]))], 200);
    let win = events.pop().unwrap();
    let mut text = feed(events);
    let wild = || tick(35_302_736, json!([]));
    text.push_str(&envelope(999, vec![wild(), wild(), wild()]));
    text.push('\n');
    text.push_str(&feed(vec![tick(110, json!([])), win]));
    let tl = read_timeline(FeedReader::new(Cursor::new(text)), &game_ref(1), &champs()).unwrap();
    assert_eq!(tl.frames.len(), 200 / 60 + 1);
}

/// An item event; `name` is only on purchases (GRID leaves it off undos and sales).
fn item(clock: i64, kind: &str, who: &str, grid_id: &str, name: Option<&str>) -> Value {
    let mut e = at(clock, kind, ("player", who), ("item", grid_id), json!([]));
    e["target"]["state"] = match name {
        Some(n) => json!({"id": grid_id, "name": n, "quantity": 1}),
        None => json!({"id": grid_id, "statePath": []}),
    };
    e
}

/// A rune item (never bought) shows up in the inventory on another item event,
/// then gets sold.
fn sale_after_inventory() -> Vec<Value> {
    let mut potion = item(
        490,
        "player-purchased-item",
        "p-blue-1",
        "i-pot",
        Some("Health Potion"),
    );
    potion["actor"]["state"] = json!({"id": "p-blue-1", "game": {"inventory": {"items": [
        {"id": "i-pot", "name": "Health Potion"},
        {"id": "i-biscuit", "name": "Total Biscuit of Everlasting Will"}
    ]}}});
    vec![
        potion,
        item(500, "player-sold-item", "p-blue-1", "i-biscuit", None),
    ]
}

#[test]
fn purchases_undos_and_sales_become_item_events() {
    let mut body = vec![
        item(
            0,
            "player-purchased-item",
            "p-blue-0",
            "i-blade",
            Some("Doran's Blade"),
        ),
        item(
            0,
            "player-purchased-item",
            "p-blue-4",
            "i-ward",
            Some("Control Ward"),
        ),
        item(5, "player-!purchased-item", "p-blue-4", "i-ward", None),
        item(
            200,
            "player-purchased-item",
            "p-blue-0",
            "i-boots",
            Some("Berserker's Greaves"),
        ),
        item(450, "player-sold-item", "p-blue-0", "i-blade", None),
        // A name the champions snapshot doesn't know: no event (the census counts it).
        item(
            550,
            "player-purchased-item",
            "p-blue-0",
            "i-x",
            Some("Imaginary Sword"),
        ),
    ];
    // Never bought, only seen in an inventory (e.g. a rune item), then sold.
    body.splice(5..5, sale_after_inventory());
    let tl = timeline(game(body, 600));
    let items: Vec<(u32, bool, &str, u32)> = tl
        .events
        .iter()
        .filter_map(|e| match e {
            GameEvent::ItemPurchased { t, player, item } => {
                Some((*t, true, player.0.as_str(), item.0))
            }
            GameEvent::ItemUndone { t, player, item } => {
                Some((*t, false, player.0.as_str(), item.0))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        items,
        vec![
            (0, true, "p-blue-0", 1055),
            (0, true, "p-blue-4", 2055),
            (5, false, "p-blue-4", 2055),
            (200, true, "p-blue-0", 3006),
            (450, false, "p-blue-0", 1055),
            (490, true, "p-blue-1", 2003),
            (500, false, "p-blue-1", 2010),
        ]
    );
}
