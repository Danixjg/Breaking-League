//! Synthetic GRID-shaped feeds with invented IDs, names and numbers (safe to commit).
#![allow(dead_code)]

use serde_json::{json, Value};

pub const SERIES: &str = "9000001";
pub const BLUE: &str = "t-blue";
pub const RED: &str = "t-red";

/// Real champion names (Data Dragon, not GRID data) so they resolve.
pub const BANS: [&str; 10] = [
    "Aatrox", "Ahri", "Akali", "Alistar", "Amumu", "Anivia", "Annie", "Ashe", "Azir", "Bard",
];
pub const BLUE_PICKS: [&str; 5] = ["Garen", "Lee Sin", "Lux", "Jinx", "Thresh"];
pub const RED_PICKS: [&str; 5] = ["Darius", "Vi", "Zed", "Caitlyn", "Lulu"];

pub fn event(kind: &str, actor: (&str, &str), target: (&str, &str), extra: Value) -> Value {
    let (actor_type, actor_id) = actor;
    let (target_type, target_id) = target;
    let action = kind
        .strip_prefix(&format!("{actor_type}-"))
        .and_then(|rest| rest.strip_suffix(&format!("-{target_type}")))
        .unwrap_or("?");
    let mut e = json!({
        "id": format!("ev-{kind}-{target_id}"),
        "type": kind,
        "action": action,
        "actor": {"type": actor_type, "id": actor_id, "state": {"id": actor_id}},
        "target": {"type": target_type, "id": target_id, "state": {"id": target_id}},
        "includesFullState": false,
    });
    if let (Some(obj), Value::Object(more)) = (e.as_object_mut(), extra) {
        for (k, v) in more {
            obj.insert(k, v);
        }
    }
    e
}

pub fn envelope(seq: u64, events: Vec<Value>) -> String {
    json!({
        "id": format!("env-{seq}"),
        "correlationId": "c",
        "occurredAt": "2030-01-01T00:00:00Z",
        "seriesId": SERIES,
        "sequenceNumber": seq,
        "events": events,
    })
    .to_string()
}

pub fn started_feed() -> Value {
    event(
        "grid-started-feed",
        ("grid", "GRID"),
        ("feed", "feed-1"),
        json!({"includesFullState": true}),
    )
}

fn partial(game: &str, clock: u32) -> Value {
    json!({"seriesState": {"id": SERIES, "games": [{"id": game, "clock": {"currentSeconds": clock}}]}})
}

pub fn started_game(game: &str) -> Value {
    event(
        "series-started-game",
        ("series", SERIES),
        ("game", game),
        partial(game, 0),
    )
}

pub fn draft_action(game: &str, team: &str, pick: bool, champion: &str) -> Value {
    let kind = if pick {
        "team-picked-character"
    } else {
        "team-banned-character"
    };
    let mut e = event(
        kind,
        ("team", team),
        ("character", champion),
        partial(game, 0),
    );
    e["target"]["state"] = json!({"id": champion, "type": "character", "name": champion});
    e
}

/// Tournament order: bans B R B R B R, picks B R R B B R, bans R B R B, picks R B B R.
pub fn full_draft(game: &str) -> Vec<Value> {
    let b = |i: usize| (BLUE, false, BANS[i]);
    let r = |i: usize| (RED, false, BANS[i]);
    let bp = |i: usize| (BLUE, true, BLUE_PICKS[i]);
    let rp = |i: usize| (RED, true, RED_PICKS[i]);
    let order = [
        b(0),
        r(1),
        b(2),
        r(3),
        b(4),
        r(5),
        bp(0),
        rp(0),
        rp(1),
        bp(1),
        bp(2),
        rp(2),
        r(6),
        b(7),
        r(8),
        b(9),
        rp(3),
        bp(3),
        bp(4),
        rp(4),
    ];
    order
        .iter()
        .map(|&(team, pick, champ)| draft_action(game, team, pick, champ))
        .collect()
}

pub fn kill(game: &str, clock: u32, killer: &str, victim: &str) -> Value {
    event(
        "player-killed-player",
        ("player", killer),
        ("player", victim),
        partial(game, clock),
    )
}

pub fn team_won(game: &str, team: &str, clock: u32) -> Value {
    event(
        "team-won-game",
        ("team", team),
        ("game", game),
        partial(game, clock),
    )
}

pub fn rolled_back(game: &str) -> Value {
    event(
        "series-!started-game",
        ("series", SERIES),
        ("game", game),
        json!({}),
    )
}

fn players(team: &str, side: &str, picks: [&str; 5]) -> Value {
    let items = ["Doran's Blade", "Berserker's Greaves"];
    let list: Vec<Value> = picks
        .iter()
        .enumerate()
        .map(|(i, champ)| {
            json!({
                "id": format!("p-{side}-{i}"),
                "name": format!("Player{side}{i}"),
                "character": {"id": format!("c-{champ}"), "name": champ},
                "roles": [],
                "inventory": {"items": items.iter().map(|n| json!({"id": n, "name": n})).collect::<Vec<_>>()},
            })
        })
        .collect();
    json!({"id": team, "name": format!("Team {side}"), "side": side, "won": false, "players": list})
}

/// A full series state with `games` (id, finished, clock, winner team id).
pub fn full_state(games: &[(&str, bool, u32, Option<&str>)], valid: bool) -> Value {
    let gs: Vec<Value> = games
        .iter()
        .map(|&(id, finished, clock, winner)| {
            let mut blue = players(BLUE, "blue", BLUE_PICKS);
            let mut red = players(RED, "red", RED_PICKS);
            blue["won"] = json!(winner == Some(BLUE));
            red["won"] = json!(winner == Some(RED));
            json!({
                "id": id,
                "finished": finished,
                "titleVersion": {"name": "99.1"},
                "clock": {"currentSeconds": clock},
                "map": {"bounds": {"min": {"x": 0.0, "y": -300.0}, "max": {"x": 15000.0, "y": 14700.0}}},
                "teams": [red, blue],
            })
        })
        .collect();
    let mut e = event(
        "tournament-ended-series",
        ("tournament", "tour-1"),
        ("series", SERIES),
        json!({}),
    );
    e["includesFullState"] = json!(true);
    e["seriesState"] = json!({"id": SERIES, "valid": valid, "games": gs});
    e
}

/// One envelope per event, sequence numbers from 1.
pub fn feed(events: Vec<Value>) -> String {
    let mut out = String::new();
    for (i, e) in events.into_iter().enumerate() {
        out.push_str(&envelope(i as u64 + 1, vec![e]));
        out.push('\n');
    }
    out
}

/// The game every timeline helper below refers to.
pub const G: &str = "g1";

/// A partial `seriesState` for game [`G`] at `clock`, with partial `teams`
/// (e.g. `[{"id": BLUE, "players": [{"id": "p-blue-0", "netWorth": 600}]}]`).
pub fn game_state(clock: i64, teams: Value, npcs: Value) -> Value {
    json!({"seriesState": {"id": SERIES, "games": [{
        "id": G, "clock": {"currentSeconds": clock}, "teams": teams, "nonPlayerCharacters": npcs,
    }]}})
}

/// An in-game event for game [`G`] at `clock` carrying a partial state.
pub fn at(
    clock: i64,
    kind: &str,
    actor: (&str, &str),
    target: (&str, &str),
    teams: Value,
) -> Value {
    event(kind, actor, target, game_state(clock, teams, json!([])))
}

/// One player's partial game state.
pub fn player(id: &str, fields: Value) -> Value {
    let mut p = json!({"id": id});
    if let (Some(obj), Value::Object(more)) = (p.as_object_mut(), fields) {
        for (k, v) in more {
            obj.insert(k, v);
        }
    }
    p
}

/// Partial `teams` with the given players on the blue team.
pub fn blue(players: Vec<Value>) -> Value {
    json!([{"id": BLUE, "players": players}])
}

/// Sets `actor.state` (side, in-game position) on an event.
pub fn with_actor(mut e: Value, side: &str, pos: Option<(f64, f64)>) -> Value {
    let id = e["actor"]["id"].clone();
    e["actor"]["state"] = json!({"id": id, "side": side, "game": {"id": id}});
    if let Some((x, y)) = pos {
        e["actor"]["state"]["game"]["position"] = json!({"x": x, "y": y});
    }
    e
}

/// Sets `target.state` with an in-game position (e.g. a kill victim).
pub fn with_target_pos(mut e: Value, x: f64, y: f64) -> Value {
    let id = e["target"]["id"].clone();
    e["target"]["state"] = json!({"id": id, "game": {"id": id, "position": {"x": x, "y": y}}});
    e
}

/// A game in progress (full state, game [`G`] not finished) so sides and map bounds are known.
pub fn in_progress() -> Value {
    full_state(&[(G, false, 0, None)], true)
}
