//! `GET /lol-champ-select/v1/session` JSON → [`LiveDraft`].
//!
//! Only the fields we use are parsed; everything else (summoner names, account
//! IDs, skins, timers) is ignored and never stored.

use crate::LcuError;
use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Role, Side};
use serde::{Deserialize, Serialize};

/// Champ select phase (`timer.phase`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Planning,
    BanPick,
    Finalization,
    Other,
}

/// One of the ten players in champ select.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LivePlayer {
    pub cell: u32,
    pub side: Side,
    /// Assigned position (ranked shows it for our team only).
    pub role: Option<Role>,
    /// Locked champion, if any (hovers are ignored).
    pub champion: Option<ChampionId>,
    pub is_local: bool,
}

/// The action being taken right now.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveTurn {
    pub side: Side,
    pub kind: ActionKind,
    pub actor_cell: u32,
    /// True when one of our players acts.
    pub ours: bool,
}

/// What the League client's champ select shows, in `core-model` terms.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LiveDraft {
    pub phase: Phase,
    /// The client doesn't say; matchmade queues are all `RankedSolo`-shaped.
    pub format: DraftFormat,
    pub our_side: Side,
    pub local_cell: u32,
    /// Completed bans and picks in the order the session lists them. Skipped bans
    /// (champion 0) and hovers are left out; `seq` counts what is kept.
    pub actions: Vec<DraftAction>,
    pub players: Vec<LivePlayer>,
    pub turn: Option<LiveTurn>,
    /// Champion keys the champion base doesn't know (new champion before a refresh).
    /// Their actions are kept, with [`unknown_champion`] as the id.
    pub unknown_champion_keys: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSession {
    local_player_cell_id: i64,
    #[serde(default)]
    my_team: Vec<RawPlayer>,
    #[serde(default)]
    their_team: Vec<RawPlayer>,
    #[serde(default)]
    actions: Vec<Vec<RawAction>>,
    #[serde(default)]
    timer: Option<RawTimer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPlayer {
    cell_id: i64,
    #[serde(default)]
    team: i64,
    #[serde(default)]
    assigned_position: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAction {
    actor_cell_id: i64,
    #[serde(default)]
    champion_id: i64,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    is_in_progress: bool,
    #[serde(rename = "type", default)]
    kind: String,
}

#[derive(Deserialize)]
struct RawTimer {
    #[serde(default)]
    phase: String,
}

fn phase(s: &str) -> Phase {
    match s {
        "PLANNING" => Phase::Planning,
        "BAN_PICK" => Phase::BanPick,
        "FINALIZATION" => Phase::Finalization,
        _ => Phase::Other,
    }
}

fn role(s: &str) -> Option<Role> {
    match s {
        "top" => Some(Role::Top),
        "jungle" => Some(Role::Jungle),
        "middle" => Some(Role::Mid),
        "bottom" => Some(Role::Bot),
        "utility" => Some(Role::Support),
        _ => None,
    }
}

fn kind(s: &str) -> Option<ActionKind> {
    match s {
        "ban" => Some(ActionKind::Ban),
        "pick" => Some(ActionKind::Pick),
        _ => None,
    }
}

/// `team` is 1 (blue) or 2 (red); cells 0–4 are blue, 5–9 red when it's missing.
fn side_of(team: i64, cell: i64) -> Side {
    match team {
        1 => Side::Blue,
        2 => Side::Red,
        _ if cell < 5 => Side::Blue,
        _ => Side::Red,
    }
}

/// Id prefix for a champion key the bundled data doesn't know (a patch newer
/// than the app). The action keeps its place; the UI shows it as unknown.
const UNKNOWN_PREFIX: &str = "unknown:";

/// Placeholder id for an unknown champion key, e.g. `unknown:9999`.
pub fn unknown_champion(key: u32) -> ChampionId {
    ChampionId(format!("{UNKNOWN_PREFIX}{key}"))
}

/// Champion id of a ban turn used without banning (the client sends champion
/// 0). The same value as `draft_engine::NO_BAN`, so the action list replays
/// as is.
pub const SKIPPED_BAN: &str = "";

/// True for a placeholder made by [`unknown_champion`].
pub fn is_unknown_champion(c: &ChampionId) -> bool {
    c.0.starts_with(UNKNOWN_PREFIX)
}

/// Map a session JSON to a [`LiveDraft`]. `resolve` turns a numeric champion key
/// (Data Dragon `key`) into a canonical id, e.g. `|k| champions.by_key(k).map(|c| c.id.clone())`.
pub fn map_session(
    json: &str,
    resolve: impl Fn(u32) -> Option<ChampionId>,
) -> Result<LiveDraft, LcuError> {
    let raw: RawSession = serde_json::from_str(json)?;
    let mut unknown = Vec::new();
    // `None` only for "no champion" (0: a skipped ban). A key the bundled data
    // doesn't know keeps its action, with a placeholder id, so later actions
    // stay in their slots.
    let mut champion = |key: i64| -> Option<ChampionId> {
        let key = u32::try_from(key).ok().filter(|&k| k != 0)?;
        Some(resolve(key).unwrap_or_else(|| {
            if !unknown.contains(&key) {
                unknown.push(key);
            }
            unknown_champion(key)
        }))
    };

    let our_side = raw
        .my_team
        .first()
        .map_or(side_of(0, raw.local_player_cell_id), |p| {
            side_of(p.team, p.cell_id)
        });
    let raw_players = || raw.my_team.iter().chain(&raw.their_team);
    let side_of_cell = |cell: i64| {
        raw_players()
            .find(|p| p.cell_id == cell)
            .map_or(side_of(0, cell), |p| side_of(p.team, p.cell_id))
    };

    let mut actions: Vec<DraftAction> = Vec::new();
    let mut pick_cells = Vec::new();
    let mut in_progress = Vec::new();
    for a in raw.actions.iter().flatten() {
        let Some(k) = kind(&a.kind) else { continue };
        let side = side_of_cell(a.actor_cell_id);
        if a.completed {
            let c = match champion(a.champion_id) {
                Some(c) => Some(c),
                // Keep skipped bans so later actions stay in their slots.
                None if k == ActionKind::Ban => Some(ChampionId(SKIPPED_BAN.into())),
                None => None,
            };
            if let Some(c) = c {
                let seq = u8::try_from(actions.len()).unwrap_or(u8::MAX);
                actions.push(DraftAction {
                    seq,
                    side,
                    kind: k,
                    champion: c,
                    team: None,
                });
                if k == ActionKind::Pick {
                    pick_cells.push((a.actor_cell_id, actions.len() - 1));
                }
            }
        } else if a.is_in_progress {
            if let Ok(cell) = u32::try_from(a.actor_cell_id) {
                in_progress.push(LiveTurn {
                    side,
                    kind: k,
                    actor_cell: cell,
                    ours: side == our_side,
                });
            }
        }
    }
    // Several actions run at once (ranked bans, double picks): prefer the local
    // player's, then any of ours, then the first.
    let local = u32::try_from(raw.local_player_cell_id).ok();
    let turn = in_progress
        .iter()
        .find(|t| Some(t.actor_cell) == local)
        .or_else(|| in_progress.iter().find(|t| t.ours))
        .or(in_progress.first())
        .copied();
    let mut players: Vec<LivePlayer> = raw_players()
        .filter_map(|p| {
            Some(LivePlayer {
                cell: u32::try_from(p.cell_id).ok()?,
                side: side_of(p.team, p.cell_id),
                role: role(&p.assigned_position),
                champion: pick_cells
                    .iter()
                    .find(|(cell, _)| *cell == p.cell_id)
                    .and_then(|&(_, i)| actions.get(i))
                    .map(|a| a.champion.clone()),
                is_local: p.cell_id == raw.local_player_cell_id,
            })
        })
        .collect();
    players.sort_by_key(|p| p.cell);

    Ok(LiveDraft {
        phase: phase(raw.timer.as_ref().map_or("", |t| t.phase.as_str())),
        format: DraftFormat::RankedSolo,
        our_side,
        local_cell: local.unwrap_or(0),
        actions,
        players,
        turn,
        unknown_champion_keys: unknown,
    })
}
