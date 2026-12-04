//! One game's [`Timeline`]: a [`Frame`] every 60 s of game time and the
//! game's events, read from a series feed.
//!
//! What GRID gives, and therefore what a frame holds (verified on the corpus):
//! - **Time** is the game's `clock.currentSeconds` in each event's `seriesState`
//!   (negative before the clock starts; clamped to 0). Frame `t` holds the state
//!   after every event with clock `<= t`. Frames run from 0 to the end of the game
//!   (`team-won-game`, else the last clock seen): `end / 60 + 1` frames.
//! - **Position, net worth, alive, kills, deaths, assists** ride on almost every
//!   event's partial state, so they are current to a few seconds. A position counts
//!   as updated when its value changes (GRID repeats the last value in every
//!   state); `position_age_s` is the time since that change. Positions outside
//!   `game.map.bounds` (seen in the fountain, a few hundred units out) are clamped.
//! - **XP, CS, vision score and damage dealt** only arrive with full states
//!   (`includesFullState`, a few per game, at objective respawn-clock events), so
//!   they can lag by several minutes. They are carried forward, not interpolated.
//! - **CS** = `unitKills` entries `minion` + `neutralMinion` (lane minions plus
//!   jungle monsters, as the in-game CS counter). GRID also counts `ward` kills
//!   there; those are excluded.
//! - **Level** = 1 + the player's `player-completed-increaseLevel` events (GRID has
//!   no level field; the first level-up comes after the game starts).
//! - **Team gold** = the sum of the side's player net worths.
//! - **Objective timers** come from the `nonPlayerCharacters[].respawnClock` and
//!   `alive` fields: a spawn time `<= t` means the objective is up since then,
//!   `None` means none is scheduled.
//!
//! Events: kills (`*-killed-player`; assisters from the killer's `stateDelta`),
//! epic monsters and scuttles (`*-killed-*TierNPC`, one per monster, drake and
//! Atakhan variant from the NPC id), plates (`*-completed-destroyTurretPlate*`),
//! towers, inhibitors (`fortifier`) and nexus (`base`) from `*-destroyed-*`, pauses
//! (`series-paused-game` / `series-resumed-game`; `series-!paused-game` drops the
//! pause), items (`player-purchased-item` -> `ItemPurchased`; `player-!purchased-item`
//! and `player-sold-item` -> `ItemUndone`). GRID names the item only on purchases;
//! undos and sales carry just GRID's item id, which is mapped back to the name seen
//! on an earlier event of the feed. Names `champions` doesn't know get no event
//! (`read_series` reports them in `unresolved_items`). An objective's `side` is the side that took it. GRID's `*-completed-slay*`
//! and `*-completed-destroyTower` duplicates are not read.

use crate::envelope::{Event, FeedReader};
use crate::error::GridError;
use champions::Champions;
use core_model::{
    Frame, GameEvent, GameRef, Objective, ObjectiveTimers, PlayerFrame, PlayerId, Side, Timeline,
    Vec2,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::io::BufRead;

#[derive(Deserialize, Default)]
#[serde(default)]
struct PState {
    games: Option<Vec<PGame>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PGame {
    id: Option<String>,
    clock: Option<PClock>,
    map: Option<PMap>,
    teams: Option<Vec<PTeam>>,
    non_player_characters: Option<Vec<PNpc>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PClock {
    current_seconds: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PMap {
    bounds: Option<PBounds>,
}

#[derive(Deserialize, Clone, Copy)]
struct PBounds {
    min: PVec,
    max: PVec,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
struct PVec {
    x: f64,
    y: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PTeam {
    id: Option<String>,
    side: Option<String>,
    players: Option<Vec<PPlayer>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PPlayer {
    id: Option<String>,
    position: Option<PVec>,
    alive: Option<bool>,
    net_worth: Option<f64>,
    experience_points: Option<f64>,
    unit_kills: Option<Vec<PUnitKills>>,
    kills: Option<f64>,
    deaths: Option<f64>,
    kill_assists_given: Option<f64>,
    vision_score: Option<f64>,
    damage_dealt: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PUnitKills {
    unit_name: Option<String>,
    count: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PNpc {
    id: Option<String>,
    alive: Option<bool>,
    respawn_clock: Option<PClock>,
}

/// `actor.state` / `target.state` of an event: side and in-game position.
#[derive(Deserialize, Default)]
#[serde(default)]
struct EntState {
    side: Option<String>,
    game: Option<EntGame>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct EntGame {
    position: Option<PVec>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct KillDelta {
    game: Option<KillDeltaGame>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct KillDeltaGame {
    kill_assists_received_from_player: Option<Vec<Assist>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Assist {
    player_id: Option<String>,
}

fn n(v: f64) -> u32 {
    if v.is_finite() && v > 0.0 {
        v.min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

fn n16(v: f64) -> u16 {
    u16::try_from(n(v)).unwrap_or(u16::MAX)
}

fn clamp_t(clock: f64) -> u32 {
    n(clock.floor())
}

fn parse_side(s: &str) -> Option<Side> {
    match s.to_ascii_lowercase().as_str() {
        "blue" => Some(Side::Blue),
        "red" => Some(Side::Red),
        _ => None,
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::Blue => Side::Red,
        Side::Red => Side::Blue,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The objective an NPC id stands for (`cloudDrake`, `voidGrub2`, `ruinousAtakhan`, ...).
fn npc_objective(id: &str) -> Option<Objective> {
    match id {
        "baron" => Some(Objective::Baron),
        "elderDragon" => Some(Objective::ElderDragon),
        "riftHerald" => Some(Objective::RiftHerald),
        _ if id.starts_with("voidGrub") => Some(Objective::VoidGrub),
        _ if id.starts_with("riftScuttler") => Some(Objective::Scuttle),
        _ => {
            if let Some(kind) = id.strip_suffix("Drake").filter(|k| !k.is_empty()) {
                Some(Objective::Dragon(capitalize(kind)))
            } else {
                id.strip_suffix("Atakhan")
                    .filter(|k| !k.is_empty())
                    .map(|k| Objective::Atakhan(capitalize(k)))
            }
        }
    }
}

/// Largest forward clock step taken from a single event (see [`GameBuilder::set_clock`]).
const MAX_CLOCK_JUMP_S: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum NpcState {
    /// Respawn clock running: spawns at this game time.
    Pending(i64),
    /// Up since this game time.
    Up(i64),
    Gone,
}

#[derive(Default)]
struct PlayerAcc {
    id: String,
    team: String,
    position: Option<PVec>,
    position_t: u32,
    alive: Option<bool>,
    level: u8,
    xp: u32,
    net_worth: u32,
    cs: u32,
    kills: u16,
    deaths: u16,
    assists: u16,
    vision_score: f32,
    damage_dealt: u32,
}

struct GameBuilder {
    game: GameRef,
    /// Game clock in seconds (may be negative before the start).
    clock: f64,
    seen: bool,
    /// A clock jump not confirmed yet and the envelope it came in (see [`GameBuilder::set_clock`]).
    jump: Option<(f64, u64)>,
    end: Option<u32>,
    next_t: u32,
    bounds: Option<PBounds>,
    team_side: HashMap<String, Side>,
    players: Vec<PlayerAcc>,
    npcs: HashMap<String, NpcState>,
    frames: Vec<Frame>,
    events: Vec<GameEvent>,
    /// Item events, named at the end (some names only show up later in the feed).
    items: Vec<(u32, PlayerId, ItemRef)>,
}

impl GameBuilder {
    fn new(game: GameRef) -> Self {
        Self {
            game,
            clock: 0.0,
            seen: false,
            jump: None,
            end: None,
            next_t: 0,
            bounds: None,
            team_side: HashMap::new(),
            players: Vec::new(),
            npcs: HashMap::new(),
            frames: Vec::new(),
            events: Vec::new(),
            items: Vec::new(),
        }
    }

    /// Moves the game clock to `c`, emitting the frames it passes. GRID sometimes
    /// sends a wild value on a single event (seen: 1619 s -> 35,302,736 s -> 1623 s),
    /// in one envelope (seen: 1619 s -> 35,302,736 s -> 1623 s, in an envelope
    /// stamped a year later), so a jump of more than [`MAX_CLOCK_JUMP_S`] forward
    /// is only taken once another envelope confirms it.
    fn set_clock(&mut self, c: f64, envelope: u64) {
        if c > self.clock + MAX_CLOCK_JUMP_S {
            let confirmed = self
                .jump
                .is_some_and(|(j, env)| env != envelope && (c - j).abs() <= MAX_CLOCK_JUMP_S);
            if !confirmed {
                if self.jump.is_none_or(|(_, env)| env != envelope) {
                    self.jump = Some((c, envelope));
                }
                return;
            }
        }
        self.jump = None;
        let t = clamp_t(c);
        if t > 0 {
            self.frames_through(t - 1);
        }
        self.clock = c;
    }

    fn t(&self) -> u32 {
        clamp_t(self.clock)
    }

    /// Emits every frame `<= upto` not emitted yet, from the current state.
    fn frames_through(&mut self, upto: u32) {
        let upto = self.end.map_or(upto, |e| e.min(upto));
        while self.next_t <= upto {
            let frame = self.frame(self.next_t);
            self.frames.push(frame);
            match self.next_t.checked_add(60) {
                Some(t) => self.next_t = t,
                None => break,
            }
        }
    }

    fn clamp(&self, p: PVec) -> Vec2 {
        let (mut x, mut y) = (p.x, p.y);
        if let Some(b) = self.bounds {
            x = x.clamp(b.min.x.min(b.max.x), b.max.x.max(b.min.x));
            y = y.clamp(b.min.y.min(b.max.y), b.max.y.max(b.min.y));
        }
        Vec2 {
            x: x as f32,
            y: y as f32,
        }
    }

    fn side_of_player(&self, p: &PlayerAcc) -> Option<Side> {
        self.team_side.get(&p.team).copied()
    }

    fn frame(&self, t: u32) -> Frame {
        let mut order: Vec<&PlayerAcc> = self.players.iter().collect();
        order.sort_by_key(|p| match self.side_of_player(p) {
            Some(Side::Blue) => 0,
            Some(Side::Red) => 1,
            None => 2,
        });
        let mut team_gold = [0u32; 2];
        let players = order
            .into_iter()
            .take(10)
            .map(|p| {
                match self.side_of_player(p) {
                    Some(Side::Blue) => team_gold[0] = team_gold[0].saturating_add(p.net_worth),
                    Some(Side::Red) => team_gold[1] = team_gold[1].saturating_add(p.net_worth),
                    None => {}
                }
                PlayerFrame {
                    player: PlayerId(p.id.clone()),
                    alive: p.alive.unwrap_or(true),
                    position: p.position.map(|v| self.clamp(v)),
                    position_age_s: p.position.map(|_| t.saturating_sub(p.position_t)),
                    level: p.level.saturating_add(1),
                    xp: p.xp,
                    net_worth: p.net_worth,
                    cs: p.cs,
                    kills: p.kills,
                    deaths: p.deaths,
                    assists: p.assists,
                    vision_score: p.vision_score,
                    damage_dealt: p.damage_dealt,
                }
            })
            .collect();
        Frame {
            t,
            players,
            team_gold,
            objectives: self.timers(),
        }
    }

    fn timer(&self, pick: impl Fn(&str) -> bool) -> Option<u32> {
        let states: Vec<NpcState> = self
            .npcs
            .iter()
            .filter(|(id, _)| pick(id))
            .map(|(_, s)| *s)
            .collect();
        let up = states
            .iter()
            .filter_map(|s| match s {
                NpcState::Up(t) => Some(*t),
                _ => None,
            })
            .min();
        let pending = states
            .iter()
            .filter_map(|s| match s {
                NpcState::Pending(t) => Some(*t),
                _ => None,
            })
            .min();
        up.or(pending)
            .map(|t| u32::try_from(t.max(0)).unwrap_or(u32::MAX))
    }

    fn timers(&self) -> ObjectiveTimers {
        ObjectiveTimers {
            dragon_spawn_t: self.timer(|id| id.ends_with("Drake") || id == "elderDragon"),
            baron_spawn_t: self.timer(|id| id == "baron"),
            herald_or_grubs_spawn_t: self
                .timer(|id| id == "riftHerald" || id.starts_with("voidGrub")),
        }
    }

    fn player_mut(&mut self, id: &str, team: Option<&str>) -> &mut PlayerAcc {
        let i = match self.players.iter().position(|p| p.id == id) {
            Some(i) => i,
            None => {
                self.players.push(PlayerAcc {
                    id: id.to_string(),
                    ..PlayerAcc::default()
                });
                self.players.len() - 1
            }
        };
        let p = &mut self.players[i];
        if let Some(team) = team {
            if p.team.is_empty() {
                p.team = team.to_string();
            }
        }
        p
    }

    fn apply_state(&mut self, g: PGame) {
        if let Some(b) = g.map.and_then(|m| m.bounds) {
            self.bounds = Some(b);
        }
        let now = self.t();
        let clock = self.clock.floor() as i64;
        for team in g.teams.into_iter().flatten() {
            let Some(team_id) = team.id else { continue };
            if let Some(side) = team.side.as_deref().and_then(parse_side) {
                self.team_side.insert(team_id.clone(), side);
            }
            for p in team.players.into_iter().flatten() {
                let Some(pid) = p.id else { continue };
                let acc = self.player_mut(&pid, Some(&team_id));
                if let Some(pos) = p.position {
                    if acc.position != Some(pos) {
                        acc.position = Some(pos);
                        acc.position_t = now;
                    }
                }
                if let Some(a) = p.alive {
                    acc.alive = Some(a);
                }
                if let Some(v) = p.net_worth {
                    acc.net_worth = n(v);
                }
                if let Some(v) = p.experience_points {
                    acc.xp = n(v);
                }
                if let Some(list) = p.unit_kills {
                    acc.cs = list
                        .iter()
                        .filter(|u| {
                            matches!(u.unit_name.as_deref(), Some("minion" | "neutralMinion"))
                        })
                        .map(|u| n(u.count.unwrap_or(0.0)))
                        .fold(0u32, u32::saturating_add);
                }
                if let Some(v) = p.kills {
                    acc.kills = n16(v);
                }
                if let Some(v) = p.deaths {
                    acc.deaths = n16(v);
                }
                if let Some(v) = p.kill_assists_given {
                    acc.assists = n16(v);
                }
                if let Some(v) = p.vision_score {
                    acc.vision_score = v as f32;
                }
                if let Some(v) = p.damage_dealt {
                    acc.damage_dealt = n(v);
                }
            }
        }
        for npc in g.non_player_characters.into_iter().flatten() {
            let Some(id) = npc.id else { continue };
            let current = self.npcs.get(&id).copied();
            let next = if npc.alive == Some(true) {
                match current {
                    Some(NpcState::Up(since)) => Some(NpcState::Up(since)),
                    _ => Some(NpcState::Up(clock)),
                }
            } else if let Some(s) = npc.respawn_clock.and_then(|c| c.current_seconds) {
                if s > 0.0 {
                    Some(NpcState::Pending(clock + s.round() as i64))
                } else if npc.alive == Some(false) && matches!(current, Some(NpcState::Up(_))) {
                    Some(NpcState::Gone)
                } else {
                    current
                }
            } else if npc.alive == Some(false) && matches!(current, Some(NpcState::Up(_))) {
                Some(NpcState::Gone)
            } else {
                current
            };
            if let Some(s) = next {
                self.npcs.insert(id, s);
            }
        }
    }

    fn apply_event(&mut self, e: &Event) {
        let t = self.t();
        if self.end.is_some_and(|end| t > end) {
            return;
        }
        let kind = e.kind.as_str();
        let actor = ent_state(e.actor.state.as_deref());
        let actor_side = actor.side.as_deref().and_then(parse_side);
        let actor_pos = actor.game.and_then(|g| g.position).map(|p| self.clamp(p));
        let actor_player = (e.actor.kind == "player").then(|| PlayerId(e.actor.id.clone()));
        match kind {
            "player-killed-player" | "team-killed-player" | "game-killed-player" => {
                let target = ent_state(e.target.state.as_deref());
                let at = target
                    .game
                    .and_then(|g| g.position)
                    .map(|p| self.clamp(p))
                    .or(actor_pos);
                let assists = if actor_player.is_some() {
                    assists(e)
                } else {
                    Vec::new()
                };
                self.events.push(GameEvent::Kill {
                    t,
                    killer: actor_player,
                    victim: PlayerId(e.target.id.clone()),
                    assists,
                    at,
                });
            }
            "player-completed-increaseLevel" => {
                let p = self.player_mut(&e.actor.id, None);
                p.level = p.level.saturating_add(1).min(17);
            }
            "series-paused-game" if e.target.id == self.game.game_id.0 => {
                self.events.push(GameEvent::Paused { t });
            }
            "series-resumed-game" if e.target.id == self.game.game_id.0 => {
                self.events.push(GameEvent::Resumed { t });
            }
            "series-!paused-game" if e.target.id == self.game.game_id.0 => {
                if let Some(i) = self
                    .events
                    .iter()
                    .rposition(|x| matches!(x, GameEvent::Paused { .. }))
                {
                    self.events.remove(i);
                }
            }
            "team-won-game" => {
                self.end = Some(t);
            }
            _ => {
                let objective = if kind.ends_with("TierNPC") && kind.contains("-killed-") {
                    self.npcs.insert(e.target.id.clone(), NpcState::Gone);
                    npc_objective(&e.target.id)
                } else if kind.contains("-completed-destroyTurretPlate") {
                    Some(Objective::TurretPlate)
                } else if kind.contains("-destroyed-") {
                    match e.target.kind.as_str() {
                        "tower" => Some(Objective::Tower),
                        "fortifier" => Some(Objective::Inhibitor),
                        "base" => Some(Objective::Nexus),
                        _ => None,
                    }
                } else {
                    None
                };
                let Some(objective) = objective else { return };
                let owner = e.target.id.split('-').next().and_then(parse_side);
                let side = actor_side
                    .or_else(|| {
                        (e.actor.kind == "team")
                            .then(|| self.team_side.get(&e.actor.id).copied())
                            .flatten()
                    })
                    .or_else(|| {
                        let p = self.players.iter().find(|p| p.id == e.actor.id)?;
                        self.side_of_player(p)
                    })
                    .or(owner.map(other));
                if let Some(side) = side {
                    self.events.push(GameEvent::Objective {
                        t,
                        kind: objective,
                        side,
                        player: actor_player,
                        at: actor_pos,
                    });
                }
            }
        }
    }

    fn item(&mut self, e: &Event, item: ItemRef) {
        let t = self.t();
        if self.end.is_some_and(|end| t > end) {
            return;
        }
        self.items.push((t, PlayerId(e.actor.id.clone()), item));
    }

    fn finish(mut self, names: &ItemNames, champions: &Champions) -> Result<Timeline, GridError> {
        if !self.seen {
            return Err(GridError::UnknownGame(self.game.game_id.0.clone()));
        }
        for (t, player, item) in std::mem::take(&mut self.items) {
            let Some(id) = names
                .name(&item)
                .and_then(|n| champions.resolve_item_name(n))
                .map(|i| i.id)
            else {
                continue;
            };
            self.events.push(match item.action {
                ItemAction::Purchased => GameEvent::ItemPurchased {
                    t,
                    player,
                    item: id,
                },
                ItemAction::Undone => GameEvent::ItemUndone {
                    t,
                    player,
                    item: id,
                },
            });
        }
        let end = self.end.unwrap_or_else(|| self.t());
        self.frames_through(end);
        self.events.sort_by_key(GameEvent::t);
        Ok(Timeline {
            game: self.game,
            frames: self.frames,
            events: self.events,
        })
    }
}

fn ent_state(raw: Option<&serde_json::value::RawValue>) -> EntState {
    raw.and_then(|r| serde_json::from_str(r.get()).ok())
        .unwrap_or_default()
}

fn assists(e: &Event) -> Vec<PlayerId> {
    e.actor
        .state_delta
        .as_deref()
        .and_then(|r| serde_json::from_str::<KillDelta>(r.get()).ok())
        .and_then(|d| d.game)
        .and_then(|g| g.kill_assists_received_from_player)
        .into_iter()
        .flatten()
        .filter_map(|a| a.player_id)
        .map(PlayerId)
        .collect()
}

/// GRID item id -> name, learned from item events (their item, and the actor's inventory).
#[derive(Default)]
pub(crate) struct ItemNames(HashMap<String, String>);

#[derive(Deserialize, Default)]
#[serde(default)]
struct NamedItem {
    id: Option<String>,
    name: Option<String>,
}

/// `actor.state` of an item event: the player's inventory after it.
#[derive(Deserialize, Default)]
#[serde(default)]
struct InventoryHolder {
    game: Option<InventoryGame>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct InventoryGame {
    inventory: Option<Inventory>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Inventory {
    items: Option<Vec<NamedItem>>,
}

/// The inventories in a `seriesState`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct InventoryState {
    games: Option<Vec<InventoryStateGame>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct InventoryStateGame {
    teams: Option<Vec<InventoryStateTeam>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct InventoryStateTeam {
    players: Option<Vec<InventoryGame>>,
}

/// A purchase, undo or sale, named once the whole feed has been read.
#[derive(Clone, Debug)]
pub(crate) struct ItemRef {
    pub(crate) action: ItemAction,
    pub(crate) grid_id: String,
    named: Option<String>,
}

/// What an item event does, if it is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ItemAction {
    Purchased,
    Undone,
}

impl ItemNames {
    fn learn(&mut self, items: impl Iterator<Item = NamedItem>) {
        for item in items {
            if let (Some(id), Some(name)) = (item.id, item.name) {
                self.0.entry(id).or_insert(name);
            }
        }
    }

    /// Learns the inventories in the event's `seriesState`.
    fn learn_state(&mut self, e: &Event) {
        let Some(raw) = &e.series_state else { return };
        let Ok(state) = serde_json::from_str::<InventoryState>(raw.get()) else {
            return;
        };
        let items = state
            .games
            .into_iter()
            .flatten()
            .flat_map(|g| g.teams.into_iter().flatten())
            .flat_map(|t| t.players.into_iter().flatten())
            .flat_map(|p| p.inventory.and_then(|i| i.items).into_iter().flatten());
        self.learn(items);
    }

    /// Learns the item names on any event (item events and full states) and,
    /// for a purchase, undo or sale, returns what to name later with [`ItemNames::name`].
    pub(crate) fn read(&mut self, e: &Event) -> Option<ItemRef> {
        if e.includes_full_state && e.target.kind != "item" {
            self.learn_state(e);
        }
        self.read_item(e)
    }

    /// Learns the name on an item event and returns the event's action and item
    /// name (`None` for an id never named in the feed).
    fn read_item(&mut self, e: &Event) -> Option<ItemRef> {
        if e.target.kind != "item" {
            return None;
        }
        let named = e
            .target
            .state
            .as_deref()
            .and_then(|r| serde_json::from_str::<NamedItem>(r.get()).ok())
            .and_then(|n| n.name);
        if let Some(name) = &named {
            self.0.insert(e.target.id.clone(), name.clone());
        }
        // Items a player gets without buying them (rune items such as Total
        // Biscuit of Everlasting Will) and some purchases are only named in
        // inventories: the actor's, and the ones in the event's state.
        let held = e
            .actor
            .state
            .as_deref()
            .and_then(|r| serde_json::from_str::<InventoryHolder>(r.get()).ok())
            .and_then(|h| h.game?.inventory?.items);
        self.learn(held.into_iter().flatten());
        self.learn_state(e);
        let action = match e.kind.as_str() {
            "player-purchased-item" => ItemAction::Purchased,
            "player-!purchased-item" | "player-sold-item" => ItemAction::Undone,
            _ => return None,
        };
        Some(ItemRef {
            action,
            grid_id: e.target.id.clone(),
            named,
        })
    }

    /// The item's name: the one on its event, else any learnt for its GRID id.
    pub(crate) fn name<'a>(&'a self, item: &'a ItemRef) -> Option<&'a str> {
        item.named
            .as_deref()
            .or_else(|| self.0.get(&item.grid_id).map(String::as_str))
    }
}

/// Reads the timelines of `games` from one series feed in a single pass.
/// Returns them in the order asked; a game missing from its session is an error.
pub fn read_timelines<R: BufRead>(
    reader: FeedReader<R>,
    games: &[GameRef],
    champions: &Champions,
) -> Result<Vec<Timeline>, GridError> {
    let mut names = ItemNames::default();
    let mut builders: Vec<GameBuilder> = games.iter().cloned().map(GameBuilder::new).collect();
    let mut current: Option<usize> = None;
    let mut session = 0u8;
    for item in reader {
        let (s, env) = item?;
        if s != session {
            session = s;
            current = None;
        }
        if !builders.iter().any(|b| b.game.session == session) {
            continue;
        }
        for e in &env.events {
            if let Some(raw) = &e.series_state {
                let state: PState = serde_json::from_str(raw.get()).map_err(GridError::State)?;
                let mut games = state.games.unwrap_or_default();
                // The current game is the last one in the state.
                let last = games.pop();
                current = last.as_ref().and_then(|g| {
                    let id = g.id.as_deref()?;
                    builders
                        .iter()
                        .position(|b| b.game.session == session && b.game.game_id.0 == id)
                });
                if let (Some(i), Some(g)) = (current, last) {
                    let b = &mut builders[i];
                    if let Some(c) = g.clock.as_ref().and_then(|c| c.current_seconds) {
                        b.set_clock(c, env.sequence_number);
                    }
                    b.seen = true;
                    b.apply_state(g);
                }
            }
            let item = names.read(e);
            if let Some(i) = current {
                builders[i].apply_event(e);
                if let Some(item) = item {
                    builders[i].item(e, item);
                }
            }
        }
    }
    builders
        .into_iter()
        .map(|b| b.finish(&names, champions))
        .collect()
}

/// [`read_timelines`] for one game.
pub fn read_timeline<R: BufRead>(
    reader: FeedReader<R>,
    game: &GameRef,
    champions: &Champions,
) -> Result<Timeline, GridError> {
    read_timelines(reader, std::slice::from_ref(game), champions)?
        .pop()
        .ok_or_else(|| GridError::UnknownGame(game.game_id.0.clone()))
}
