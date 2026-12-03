//! TEST-ONLY stopgap reader for the GRID feeds, until `grid-adapter` lands.
//!
//! Include it from an integration test with
//! `#[path = "support/grid_lite.rs"] mod grid_lite;` (adjust the path from other crates).
//! It needs `core-model`, `champions`, `serde_json` and `ruzstd` as dev-dependencies.
//!
//! What it reads, per feed session (split at `grid-started-feed`):
//! - the **last** `seriesState` with `includesFullState: true` for teams, sides, players,
//!   champions, winner, final inventories and `valid` (no partial-state merging needed for
//!   final values; this matches `tools/fixtures/make_expected.py`);
//! - `team-banned-character` / `team-picked-character` in feed order for the draft;
//! - `player-purchased-item`, `player-!purchased-item`, `player-sold-item` for item events.
//!   Undo/sell events only carry the item's UUID, so names are learned from purchase events
//!   and from inventories seen in full states;
//! - the game an event belongs to is the last game in that event's (partial) `seriesState`,
//!   and its time is that game's `clock.currentSeconds`.
//!
//! Rolled-back games (`series-!started-game`) and games missing from the session's last full
//! state are skipped. Roles (GRID never fills them, and the listed player order is NOT a
//! reliable role order): jungle = most neutral-monster kills, support = the one holder of a
//! support-quest item (else fewest minion kills), top / mid / bot = the remaining three
//! split by position between 1:30 and 8:00 (bot = closest to the support, mid = nearest the
//! diagonal, top = the other).
//!
//! The data is licensed: never write anything this produces outside `target/` or `.cache/`.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use champions::Champions;
use core_model::{
    ActionKind, Draft, DraftAction, DraftFormat, GameEvent, GameId, GameRecord, GameRef,
    Participant, PlayerId, Role, SeriesId, Side, TeamId, Timeline,
};
use serde_json::Value;

/// `STL_DATA_DIR`, else `../stl-hackathon-2026-grid-starter` next to the workspace root.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("STL_DATA_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("stl-hackathon-2026-grid-starter")
}

/// One game: the record plus a timeline with item events only (`frames` is empty).
#[derive(Clone, Debug)]
pub struct LiteGame {
    pub record: GameRecord,
    pub timeline: Timeline,
}

/// Diagnostics collected while loading (counts only, safe to print).
#[derive(Clone, Debug, Default)]
pub struct LiteStats {
    pub feeds: usize,
    pub sessions: usize,
    pub rolled_back_games: usize,
    /// Teams with exactly 5 players in the final state.
    pub teams_with_five: usize,
    /// Teams where the most-neutral-monster-kills player is listed 2nd.
    pub jungle_order_agrees: usize,
    /// Teams where the support-item holder (else fewest minion kills) is listed 5th.
    pub support_order_agrees: usize,
    /// Teams whose inferred roles equal the listed order (top, jungle, mid, bot, support).
    pub listed_order_agrees: usize,
    /// Teams whose support came from a support-quest item (not the minion fallback).
    pub support_from_item: usize,
    /// Teams where some laner had no position in the laning window (listed order kept).
    pub no_lane_positions: usize,
    /// Unresolved champion names.
    pub unresolved_champion_names: BTreeMap<String, usize>,
    pub final_item_names: usize,
    pub final_items_resolved: usize,
    pub item_events: usize,
    pub item_events_resolved: usize,
    pub unresolved_champions: usize,
    /// Unresolved item names and how often they occurred.
    pub unresolved_items: BTreeMap<String, usize>,
}

/// Every lol feed, every session, every (non-rolled-back) game.
pub fn load_all(champions: &Champions) -> Result<Vec<LiteGame>, String> {
    load_all_with_stats(champions).map(|(games, _)| games)
}

/// [`load_all`] plus loading diagnostics.
pub fn load_all_with_stats(champions: &Champions) -> Result<(Vec<LiteGame>, LiteStats), String> {
    let feeds = feed_paths(&data_dir())?;
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = feeds.len().div_ceil(threads).max(1);
    // Feeds are independent; load chunks in parallel and concatenate in path order.
    let results: Vec<Result<(Vec<LiteGame>, LiteStats), String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = feeds
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    let mut stats = LiteStats::default();
                    let mut games = Vec::new();
                    for (series, path) in part {
                        let mut names = HashMap::new();
                        games.extend(load_feed(path, series, champions, &mut names, &mut stats)?);
                    }
                    Ok((games, stats))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("loader thread panicked".to_string()))
            })
            .collect()
    });
    let mut games = Vec::new();
    let mut stats = LiteStats::default();
    for result in results {
        let (part_games, part_stats) = result?;
        games.extend(part_games);
        stats.merge(part_stats);
    }
    Ok((games, stats))
}

impl LiteStats {
    fn merge(&mut self, other: LiteStats) {
        self.feeds += other.feeds;
        self.sessions += other.sessions;
        self.rolled_back_games += other.rolled_back_games;
        self.teams_with_five += other.teams_with_five;
        self.jungle_order_agrees += other.jungle_order_agrees;
        self.support_order_agrees += other.support_order_agrees;
        self.listed_order_agrees += other.listed_order_agrees;
        self.support_from_item += other.support_from_item;
        self.no_lane_positions += other.no_lane_positions;
        self.final_item_names += other.final_item_names;
        self.final_items_resolved += other.final_items_resolved;
        self.item_events += other.item_events;
        self.item_events_resolved += other.item_events_resolved;
        self.unresolved_champions += other.unresolved_champions;
        for (name, n) in other.unresolved_champion_names {
            *self.unresolved_champion_names.entry(name).or_default() += n;
        }
        for (name, n) in other.unresolved_items {
            *self.unresolved_items.entry(name).or_default() += n;
        }
    }
}

/// One series' feed (all sessions).
pub fn load_series(champions: &Champions, series_id: &str) -> Result<Vec<LiteGame>, String> {
    let path = data_dir()
        .join("lol")
        .join(format!("events_{series_id}_grid.jsonl.zst"));
    let mut stats = LiteStats::default();
    load_feed(&path, series_id, champions, &mut HashMap::new(), &mut stats)
}

/// `(series_id, path)` of every `lol/events_<id>_grid.jsonl.zst`, sorted by path.
pub fn feed_paths(data_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let dir = data_dir.join("lol");
    let entries =
        std::fs::read_dir(&dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        if let Some(id) = file
            .strip_prefix("events_")
            .and_then(|f| f.strip_suffix("_grid.jsonl.zst"))
        {
            out.push((id.to_string(), path.clone()));
        }
    }
    out.sort();
    Ok(out)
}

// ---------------------------------------------------------------- decoding

/// Reads a zstd stream that may hold several concatenated frames.
struct MultiFrame {
    inner:
        Option<ruzstd::decoding::StreamingDecoder<BufReader<File>, ruzstd::decoding::FrameDecoder>>,
}

impl MultiFrame {
    fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let decoder = ruzstd::decoding::StreamingDecoder::new(BufReader::new(file))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(MultiFrame {
            inner: Some(decoder),
        })
    }
}

impl Read for MultiFrame {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let Some(decoder) = self.inner.as_mut() else {
                return Ok(0);
            };
            let n = decoder.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            // End of this frame: start the next one if there is more input.
            let Some(mut source) = self.inner.take().map(|d| d.into_inner()) else {
                return Ok(0);
            };
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.inner = Some(
                ruzstd::decoding::StreamingDecoder::new(source).map_err(std::io::Error::other)?,
            );
        }
    }
}

// ---------------------------------------------------------------- feed state

#[derive(Default)]
struct RawItem {
    t: u32,
    player: String,
    item_uuid: String,
    name: Option<String>,
    undone: bool,
}

#[derive(Default)]
struct GameAcc {
    /// `(kind, team id, champion name)` in feed order.
    draft: Vec<(ActionKind, String, String)>,
    items: Vec<RawItem>,
    clock: u32,
    won_t: Option<u32>,
    /// Last known position per player (tracked until the laning window ends).
    last_pos: HashMap<String, (f64, f64)>,
    /// Snapshot of `last_pos` at each new game second inside [`LANE_WINDOW`].
    lane_samples: Vec<HashMap<String, (f64, f64)>>,
    last_sample_t: Option<u32>,
}

/// Game-time window (s) whose mean position decides top / mid / bot.
const LANE_WINDOW: (u32, u32) = (90, 480);

#[derive(Default)]
struct Session {
    games: HashMap<String, GameAcc>,
    order: Vec<String>,
    rolled_back: HashSet<String>,
    last_full: Option<Value>,
}

fn load_feed(
    path: &Path,
    series_id: &str,
    champions: &Champions,
    names: &mut HashMap<String, String>,
    stats: &mut LiteStats,
) -> Result<Vec<LiteGame>, String> {
    let reader = BufReader::new(MultiFrame::open(path)?);
    let mut sessions: Vec<Session> = Vec::new();
    for (line_no, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("{}:{}: {e}", path.display(), line_no + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        let envelope: Value = serde_json::from_str(&line)
            .map_err(|e| format!("{}:{}: {e}", path.display(), line_no + 1))?;
        let Value::Object(mut envelope) = envelope else {
            return Err(format!(
                "{}:{}: envelope is not an object",
                path.display(),
                line_no + 1
            ));
        };
        let Some(Value::Array(events)) = envelope.remove("events") else {
            continue;
        };
        for event in events {
            on_event(event, &mut sessions, names);
        }
    }
    stats.feeds += 1;
    stats.sessions += sessions.len();

    let mut out = Vec::new();
    for (index, session) in sessions.into_iter().enumerate() {
        let session_no = u8::try_from(index + 1).unwrap_or(u8::MAX);
        out.extend(build_session(
            series_id, session_no, session, champions, names, stats,
        ));
    }
    Ok(out)
}

fn on_event(mut event: Value, sessions: &mut Vec<Session>, names: &mut HashMap<String, String>) {
    let kind = str_at(&event, &["type"]).unwrap_or_default().to_string();
    if kind == "grid-started-feed" || sessions.is_empty() {
        sessions.push(Session::default());
    }
    let Some(session) = sessions.last_mut() else {
        return;
    };

    // Which game is this event about, and what time is it there?
    let mut current: Option<String> = None;
    if let Some(Value::Array(games)) = event.get("seriesState").and_then(|s| s.get("games")) {
        for game in games {
            let Some(id) = str_at(game, &["id"]) else {
                continue;
            };
            let acc = session.games.entry(id.to_string()).or_insert_with(|| {
                session.order.push(id.to_string());
                GameAcc::default()
            });
            if let Some(clock) = game
                .get("clock")
                .and_then(|c| c.get("currentSeconds"))
                .and_then(Value::as_f64)
            {
                acc.clock = clock.max(0.0) as u32;
            }
            if acc.clock <= LANE_WINDOW.1 {
                for player in arr(game, "teams").iter().flat_map(|t| arr(t, "players")) {
                    let (Some(id), Some(x), Some(y)) = (
                        str_at(player, &["id"]),
                        player
                            .get("position")
                            .and_then(|p| p.get("x"))
                            .and_then(Value::as_f64),
                        player
                            .get("position")
                            .and_then(|p| p.get("y"))
                            .and_then(Value::as_f64),
                    ) else {
                        continue;
                    };
                    acc.last_pos.insert(id.to_string(), (x, y));
                }
                if acc.clock >= LANE_WINDOW.0 && acc.last_sample_t != Some(acc.clock) {
                    acc.last_sample_t = Some(acc.clock);
                    acc.lane_samples.push(acc.last_pos.clone());
                }
            }
            current = Some(id.to_string());
        }
    }

    // Learn item UUID -> name from any event targeting a named item.
    if str_at(&event, &["target", "type"]) == Some("item") {
        if let (Some(id), Some(name)) = (
            str_at(&event, &["target", "id"]),
            str_at(&event, &["target", "state", "name"]),
        ) {
            names.insert(id.to_string(), name.to_string());
        }
    }

    if kind == "series-!started-game" {
        if let Some(id) = str_at(&event, &["target", "id"]) {
            session.rolled_back.insert(id.to_string());
        }
    }

    if let Some(game_id) = current {
        if let Some(acc) = session.games.get_mut(&game_id) {
            match kind.as_str() {
                "team-banned-character" | "team-picked-character" => {
                    let action = if kind == "team-banned-character" {
                        ActionKind::Ban
                    } else {
                        ActionKind::Pick
                    };
                    let team = str_at(&event, &["actor", "id"]).unwrap_or_default();
                    let champ = str_at(&event, &["target", "state", "name"]).unwrap_or_default();
                    acc.draft
                        .push((action, team.to_string(), champ.to_string()));
                }
                "player-purchased-item" | "player-!purchased-item" | "player-sold-item" => {
                    acc.items.push(RawItem {
                        t: acc.clock,
                        player: str_at(&event, &["actor", "id"])
                            .unwrap_or_default()
                            .to_string(),
                        item_uuid: str_at(&event, &["target", "id"])
                            .unwrap_or_default()
                            .to_string(),
                        name: str_at(&event, &["target", "state", "name"]).map(str::to_string),
                        undone: kind != "player-purchased-item",
                    });
                }
                "team-won-game" => acc.won_t = Some(acc.clock),
                _ => {}
            }
        }
    }

    if event.get("includesFullState").and_then(Value::as_bool) == Some(true) {
        if let Some(state) = event.get_mut("seriesState").map(Value::take) {
            learn_inventory_names(&state, names);
            session.last_full = Some(state);
        }
    }
}

fn learn_inventory_names(state: &Value, names: &mut HashMap<String, String>) {
    for game in arr(state, "games") {
        for team in arr(game, "teams") {
            for player in arr(team, "players") {
                let items = player.get("inventory").map(|i| arr(i, "items"));
                for item in items.into_iter().flatten() {
                    if let (Some(id), Some(name)) = (str_at(item, &["id"]), str_at(item, &["name"]))
                    {
                        names.insert(id.to_string(), name.to_string());
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- records

fn build_session(
    series_id: &str,
    session_no: u8,
    mut session: Session,
    champions: &Champions,
    names: &HashMap<String, String>,
    stats: &mut LiteStats,
) -> Vec<LiteGame> {
    stats.rolled_back_games += session.rolled_back.len();
    let Some(full) = session.last_full.take() else {
        return Vec::new();
    };
    let valid = full.get("valid").and_then(Value::as_bool).unwrap_or(false);
    let final_games: HashMap<&str, &Value> = arr(&full, "games")
        .iter()
        .filter_map(|g| str_at(g, &["id"]).map(|id| (id, g)))
        .collect();

    let mut out = Vec::new();
    for game_id in &session.order {
        if session.rolled_back.contains(game_id) {
            continue;
        }
        let (Some(game), Some(acc)) = (
            final_games.get(game_id.as_str()),
            session.games.get(game_id),
        ) else {
            continue;
        };
        let game_number = u8::try_from(out.len() + 1).unwrap_or(u8::MAX);
        let game_ref = GameRef {
            series_id: SeriesId(series_id.to_string()),
            game_id: GameId(game_id.clone()),
            game_number,
            session: session_no,
            valid,
        };
        if let Some(record) = build_record(game_ref.clone(), game, acc, champions, stats) {
            let timeline = build_timeline(game_ref, acc, champions, names, stats);
            out.push(LiteGame { record, timeline });
        }
    }
    out
}

fn side_of(value: &Value) -> Option<Side> {
    match str_at(value, &["side"])? {
        s if s.eq_ignore_ascii_case("blue") => Some(Side::Blue),
        s if s.eq_ignore_ascii_case("red") => Some(Side::Red),
        _ => None,
    }
}

fn build_record(
    game_ref: GameRef,
    game: &Value,
    acc: &GameAcc,
    champions: &Champions,
    stats: &mut LiteStats,
) -> Option<GameRecord> {
    let teams_json = arr(game, "teams");
    let mut teams = Vec::new();
    let mut side_by_team: HashMap<&str, Side> = HashMap::new();
    for team in teams_json {
        let id = str_at(team, &["id"])?;
        let side = side_of(team)?;
        side_by_team.insert(id, side);
        let name = str_at(team, &["name"]).unwrap_or_default().to_string();
        teams.push((TeamId(id.to_string()), name, side));
    }
    let teams: [(TeamId, String, Side); 2] = teams.try_into().ok()?;

    let mut actions = Vec::new();
    for (kind, team, champ) in &acc.draft {
        let Some(side) = side_by_team.get(team.as_str()).copied() else {
            continue;
        };
        let Some(champion) = champions.resolve_name(champ) else {
            stats.unresolved_champions += 1;
            *stats
                .unresolved_champion_names
                .entry(champ.to_string())
                .or_default() += 1;
            continue;
        };
        actions.push(DraftAction {
            seq: u8::try_from(actions.len()).unwrap_or(u8::MAX),
            side,
            kind: *kind,
            champion: champion.id.clone(),
            team: Some(TeamId(team.clone())),
        });
    }

    let mut participants = Vec::new();
    let mut final_items = Vec::new();
    for team in teams_json {
        let (Some(team_id), Some(side)) = (str_at(team, &["id"]), side_of(team)) else {
            continue;
        };
        let players = arr(team, "players");
        // Only players who played a champion get a role (some teams list a 6th, benched player).
        let playing: Vec<usize> = (0..players.len())
            .filter(|&i| str_at(&players[i], &["character", "name"]).is_some_and(|n| !n.is_empty()))
            .collect();
        let refs: Vec<&Value> = playing.iter().map(|&i| &players[i]).collect();
        let mut roles = vec![None; players.len()];
        for (&i, role) in playing
            .iter()
            .zip(infer_roles(&refs, &acc.lane_samples, stats))
        {
            roles[i] = role;
        }
        for (player, role) in players.iter().zip(roles) {
            let Some(player_id) = str_at(player, &["id"]) else {
                continue;
            };
            let mut items = Vec::new();
            for name in inventory_names(player) {
                stats.final_item_names += 1;
                match champions.resolve_item_name(name) {
                    Some(item) => {
                        stats.final_items_resolved += 1;
                        items.push(item.id);
                    }
                    None => *stats.unresolved_items.entry(name.to_string()).or_default() += 1,
                }
            }
            final_items.push((PlayerId(player_id.to_string()), items));
            let Some(champ_name) = str_at(player, &["character", "name"]) else {
                continue;
            };
            let Some(champion) = champions.resolve_name(champ_name) else {
                stats.unresolved_champions += 1;
                *stats
                    .unresolved_champion_names
                    .entry(champ_name.to_string())
                    .or_default() += 1;
                continue;
            };
            participants.push(Participant {
                player: PlayerId(player_id.to_string()),
                name: str_at(player, &["name"]).unwrap_or_default().to_string(),
                team: TeamId(team_id.to_string()),
                side,
                champion: champion.id.clone(),
                role,
            });
        }
    }

    let winner = teams_json
        .iter()
        .find(|t| t.get("won").and_then(Value::as_bool) == Some(true))
        .and_then(side_of);
    let final_clock = game
        .get("clock")
        .and_then(|c| c.get("currentSeconds"))
        .and_then(Value::as_f64)
        .map(|s| s.max(0.0) as u32);
    let duration_s = acc.won_t.or(final_clock).or(Some(acc.clock));

    Some(GameRecord {
        game: game_ref,
        patch: str_at(game, &["titleVersion", "name"]).map(str::to_string),
        teams,
        draft: Draft {
            format: DraftFormat::Tournament,
            actions,
        },
        participants,
        winner,
        final_items,
        duration_s,
    })
}

fn build_timeline(
    game_ref: GameRef,
    acc: &GameAcc,
    champions: &Champions,
    names: &HashMap<String, String>,
    stats: &mut LiteStats,
) -> Timeline {
    let mut events = Vec::new();
    for raw in &acc.items {
        stats.item_events += 1;
        let name = raw
            .name
            .as_deref()
            .or_else(|| names.get(&raw.item_uuid).map(String::as_str));
        let Some(item) = name.and_then(|n| champions.resolve_item_name(n)) else {
            let key = name.unwrap_or("<unknown item uuid>").to_string();
            *stats.unresolved_items.entry(key).or_default() += 1;
            continue;
        };
        stats.item_events_resolved += 1;
        let (t, player, item) = (raw.t, PlayerId(raw.player.clone()), item.id);
        events.push(if raw.undone {
            GameEvent::ItemUndone { t, player, item }
        } else {
            GameEvent::ItemPurchased { t, player, item }
        });
    }
    events.sort_by_key(GameEvent::t);
    Timeline {
        game: game_ref,
        frames: Vec::new(),
        events,
    }
}

// ---------------------------------------------------------------- roles

const ORDER: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

/// Support-quest item line (World Atlas and its upgrades), normalised.
const SUPPORT_ITEMS: [&str; 8] = [
    "worldatlas",
    "runiccompass",
    "bountyofworlds",
    "celestialopposition",
    "solsticesleigh",
    "bloodsong",
    "dreammaker",
    "zazzaksrealmspike",
];

fn normalise(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn unit_kills(player: &Value, unit: &str) -> f64 {
    arr(player, "unitKills")
        .iter()
        .filter(|u| str_at(u, &["unitName"]) == Some(unit))
        .filter_map(|u| u.get("count").and_then(Value::as_f64))
        .sum()
}

fn has_support_item(player: &Value) -> bool {
    inventory_names(player).any(|n| SUPPORT_ITEMS.contains(&normalise(n).as_str()))
}

/// Jungle = most neutral-monster kills; support = the one holder of a support-quest item
/// (else fewest minion kills); bot = the laner who stays closest to the support during
/// [`LANE_WINDOW`] (robust to lane swaps); mid = the remaining laner nearer the `x = y`
/// diagonal; top = the last one. Laners without positions keep their listed relative order.
fn infer_roles(
    players: &[&Value],
    samples: &[HashMap<String, (f64, f64)>],
    stats: &mut LiteStats,
) -> Vec<Option<Role>> {
    if players.len() != 5 {
        return vec![None; players.len()];
    }
    stats.teams_with_five += 1;
    let neutral: Vec<f64> = players
        .iter()
        .map(|p| unit_kills(p, "neutralMinion"))
        .collect();
    let minions: Vec<f64> = players.iter().map(|p| unit_kills(p, "minion")).collect();
    let support_holders: Vec<usize> = (0..5).filter(|&i| has_support_item(players[i])).collect();

    let jungle = argmax(&neutral);
    let support = match support_holders.as_slice() {
        [only] if *only != jungle => *only,
        _ => (0..5)
            .filter(|&i| i != jungle)
            .min_by(|&a, &b| minions[a].total_cmp(&minions[b]))
            .unwrap_or(4),
    };
    stats.support_from_item +=
        usize::from(support_holders.len() == 1 && support_holders[0] != jungle);

    let id = |i: usize| str_at(players[i], &["id"]).unwrap_or_default();
    // Mean of f(position of a, position of b) over samples where both are known.
    let mean_pair = |a: usize, b: usize, f: &dyn Fn((f64, f64), (f64, f64)) -> f64| {
        let (sum, n) = samples
            .iter()
            .filter_map(|s| Some(f(*s.get(id(a))?, *s.get(id(b))?)))
            .fold((0.0, 0u32), |(sum, n), v| (sum + v, n + 1));
        (n > 0).then(|| sum / f64::from(n))
    };
    let distance = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
    let off_diagonal = |p: (f64, f64), _: (f64, f64)| (p.1 - p.0).abs();

    let mut laners: Vec<usize> = (0..5).filter(|&i| i != jungle && i != support).collect();
    let to_support: Option<Vec<f64>> = laners
        .iter()
        .map(|&i| mean_pair(i, support, &distance))
        .collect();
    let diagonal: Option<Vec<f64>> = laners
        .iter()
        .map(|&i| mean_pair(i, i, &off_diagonal))
        .collect();
    if let (Some(to_support), Some(diagonal)) = (to_support, diagonal) {
        let bot = argmin(&to_support);
        let rest: Vec<usize> = (0..3).filter(|&k| k != bot).collect();
        let (mid, top) = if diagonal[rest[0]] <= diagonal[rest[1]] {
            (rest[0], rest[1])
        } else {
            (rest[1], rest[0])
        };
        laners = vec![laners[top], laners[mid], laners[bot]];
    } else {
        stats.no_lane_positions += 1;
    }

    let mut roles = vec![None; 5];
    roles[jungle] = Some(Role::Jungle);
    roles[support] = Some(Role::Support);
    for (i, role) in laners.into_iter().zip([Role::Top, Role::Mid, Role::Bot]) {
        roles[i] = Some(role);
    }

    stats.jungle_order_agrees += usize::from(jungle == 1);
    stats.support_order_agrees += usize::from(support == 4);
    let listed = roles.iter().zip(ORDER).all(|(r, o)| *r == Some(o));
    stats.listed_order_agrees += usize::from(listed);
    roles
}

fn argmax(values: &[f64]) -> usize {
    (0..values.len())
        .max_by(|&a, &b| values[a].total_cmp(&values[b]))
        .unwrap_or(0)
}

// ---------------------------------------------------------------- json helpers

fn str_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut v = value;
    for key in path {
        v = v.get(key)?;
    }
    v.as_str()
}

fn arr<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn inventory_names(player: &Value) -> impl Iterator<Item = &str> {
    player
        .get("inventory")
        .map(|i| arr(i, "items"))
        .unwrap_or(&[])
        .iter()
        .filter_map(|i| str_at(i, &["name"]))
}

fn argmin(values: &[f64]) -> usize {
    (0..values.len())
        .min_by(|&a, &b| values[a].total_cmp(&values[b]))
        .unwrap_or(0)
}
