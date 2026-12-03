//! One series feed -> `GameRecord`s, per feed session.
//!
//! Drafts come from `team-picked-character` / `team-banned-character` in event
//! order. Teams, sides, participants, winner and final items come from the last
//! full `seriesState` of the session. Games rolled back with
//! `series-!started-game`, or missing from that final state, are dropped.

use crate::envelope::{Event, FeedReader};
use crate::error::GridError;
use champions::Champions;
use core_model::{
    ActionKind, ChampionId, Draft, DraftAction, DraftFormat, GameId, GameRecord, GameRef, ItemId,
    Participant, PlayerId, SeriesId, Side, TeamId,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::BufRead;

/// Everything read from one series feed.
#[derive(Clone, Debug)]
pub struct SeriesData {
    pub series_id: SeriesId,
    pub sessions: Vec<SessionData>,
    /// Event type -> count, all sessions.
    pub event_counts: BTreeMap<String, u64>,
    /// GRID champion names `champions::resolve_name` didn't know -> occurrences.
    pub unresolved_champions: BTreeMap<String, u64>,
    /// GRID item names `champions::resolve_item_name` didn't know -> occurrences.
    pub unresolved_items: BTreeMap<String, u64>,
}

#[derive(Clone, Debug)]
pub struct SessionData {
    pub session: u8,
    /// GRID's `valid` at the end of the session.
    pub valid: bool,
    pub games: Vec<GameRecord>,
}

impl SeriesData {
    pub fn games(&self) -> impl Iterator<Item = &GameRecord> {
        self.sessions.iter().flat_map(|s| s.games.iter())
    }

    pub fn into_games(self) -> impl Iterator<Item = GameRecord> {
        self.sessions.into_iter().flat_map(|s| s.games.into_iter())
    }
}

#[derive(Deserialize)]
struct LightState {
    #[serde(default)]
    games: Vec<LightGame>,
}

#[derive(Deserialize)]
struct LightGame {
    id: Option<String>,
    clock: Option<LightClock>,
}

#[derive(Deserialize)]
struct LightClock {
    #[serde(rename = "currentSeconds")]
    current_seconds: Option<f64>,
}

#[derive(Deserialize)]
struct NamedState {
    name: Option<String>,
}

struct RawDraft {
    kind: ActionKind,
    team: String,
    champion_name: String,
}

#[derive(Default)]
struct GameAcc {
    draft: Vec<RawDraft>,
    clock: u32,
    won_t: Option<u32>,
    won_team: Option<String>,
}

#[derive(Default)]
struct SessionAcc {
    order: Vec<String>,
    games: HashMap<String, GameAcc>,
    rolled_back: HashSet<String>,
    last_full: Option<Value>,
}

impl SessionAcc {
    fn game(&mut self, id: &str) -> &mut GameAcc {
        if !self.games.contains_key(id) {
            self.order.push(id.to_string());
        }
        self.games.entry(id.to_string()).or_default()
    }

    fn apply(&mut self, e: &Event) -> Result<(), GridError> {
        let mut current: Option<String> = None;
        if let Some(raw) = &e.series_state {
            if e.includes_full_state {
                self.last_full = Some(serde_json::from_str(raw.get()).map_err(GridError::State)?);
            }
            let light: LightState = serde_json::from_str(raw.get()).map_err(GridError::State)?;
            for g in light.games {
                let Some(id) = g.id else { continue };
                let secs = g.clock.and_then(|c| c.current_seconds);
                let acc = self.game(&id);
                if let Some(s) = secs {
                    acc.clock = s.max(0.0) as u32;
                }
                current = Some(id);
            }
        }
        match e.kind.as_str() {
            "series-!started-game" => {
                self.rolled_back.insert(e.target.id.clone());
            }
            "team-picked-character" | "team-banned-character" => {
                if let Some(gid) = current {
                    let name = e
                        .target
                        .state
                        .as_ref()
                        .and_then(|s| serde_json::from_str::<NamedState>(s.get()).ok())
                        .and_then(|s| s.name)
                        .unwrap_or_default();
                    let kind = if e.kind == "team-picked-character" {
                        ActionKind::Pick
                    } else {
                        ActionKind::Ban
                    };
                    self.game(&gid).draft.push(RawDraft {
                        kind,
                        team: e.actor.id.clone(),
                        champion_name: name,
                    });
                }
            }
            "team-won-game" => {
                let gid = e.target.id.clone();
                let acc = self.game(&gid);
                acc.won_t = Some(acc.clock);
                acc.won_team = Some(e.actor.id.clone());
            }
            _ => {}
        }
        Ok(())
    }
}

fn side(v: &Value) -> Option<Side> {
    match v.as_str()?.to_ascii_lowercase().as_str() {
        "blue" => Some(Side::Blue),
        "red" => Some(Side::Red),
        _ => None,
    }
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn bump(map: &mut BTreeMap<String, u64>, key: &str) {
    *map.entry(key.to_string()).or_default() += 1;
}

struct Builder<'a> {
    series_id: SeriesId,
    champions: &'a Champions,
    unresolved_champions: BTreeMap<String, u64>,
    unresolved_items: BTreeMap<String, u64>,
}

impl Builder<'_> {
    fn champion(&mut self, name: &str) -> Option<ChampionId> {
        if name.is_empty() {
            return None;
        }
        let found = self.champions.resolve_name(name).map(|c| c.id.clone());
        if found.is_none() {
            bump(&mut self.unresolved_champions, name);
        }
        found
    }

    fn item(&mut self, name: &str) -> Option<ItemId> {
        let found = self.champions.resolve_item_name(name).map(|i| i.id);
        if found.is_none() {
            bump(&mut self.unresolved_items, name);
        }
        found
    }

    fn session(&mut self, session: u8, acc: SessionAcc) -> SessionData {
        let final_state = acc.last_full.unwrap_or(Value::Null);
        let valid = final_state["valid"].as_bool().unwrap_or(false);
        let final_games: HashMap<&str, &Value> = final_state["games"]
            .as_array()
            .map(|gs| {
                gs.iter()
                    .filter_map(|g| Some((g["id"].as_str()?, g)))
                    .collect()
            })
            .unwrap_or_default();
        let mut games = Vec::new();
        for gid in &acc.order {
            if acc.rolled_back.contains(gid) {
                continue;
            }
            let (Some(fg), Some(ga)) = (final_games.get(gid.as_str()), acc.games.get(gid)) else {
                continue;
            };
            let number = u8::try_from(games.len() + 1).unwrap_or(u8::MAX);
            if let Some(record) = self.game(session, valid, number, gid, fg, ga) {
                games.push(record);
            }
        }
        SessionData {
            session,
            valid,
            games,
        }
    }

    fn game(
        &mut self,
        session: u8,
        valid: bool,
        game_number: u8,
        gid: &str,
        fg: &Value,
        ga: &GameAcc,
    ) -> Option<GameRecord> {
        let teams_json = fg["teams"].as_array()?;
        let mut teams = Vec::new();
        for t in teams_json {
            teams.push((
                TeamId(str_of(&t["id"])),
                str_of(&t["name"]),
                side(&t["side"])?,
            ));
        }
        let teams: [(TeamId, String, Side); 2] = teams.try_into().ok()?;
        let side_of = |team: &str| teams.iter().find(|t| t.0 .0 == team).map(|t| t.2);

        let mut actions = Vec::new();
        for (seq, a) in ga.draft.iter().enumerate() {
            let Some(champion) = self.champion(&a.champion_name) else {
                continue;
            };
            let Some(side) = side_of(&a.team) else {
                continue;
            };
            actions.push(DraftAction {
                seq: u8::try_from(seq).unwrap_or(u8::MAX),
                side,
                kind: a.kind,
                champion,
                team: Some(TeamId(a.team.clone())),
            });
        }

        let mut participants = Vec::new();
        let mut final_items = Vec::new();
        for t in teams_json {
            let (Some(team_side), team) = (side(&t["side"]), TeamId(str_of(&t["id"]))) else {
                continue;
            };
            for p in t["players"].as_array().into_iter().flatten() {
                let player = PlayerId(str_of(&p["id"]));
                let items: Vec<ItemId> = p["inventory"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i["name"].as_str())
                    .filter_map(|n| self.item(n))
                    .collect();
                final_items.push((player.clone(), items));
                let Some(champion) = self.champion(p["character"]["name"].as_str().unwrap_or(""))
                else {
                    continue;
                };
                participants.push(Participant {
                    player,
                    name: str_of(&p["name"]),
                    team: team.clone(),
                    side: team_side,
                    champion,
                    role: None,
                });
            }
        }

        let winner = teams_json
            .iter()
            .find(|t| t["won"].as_bool() == Some(true))
            .and_then(|t| side(&t["side"]))
            .or_else(|| ga.won_team.as_deref().and_then(side_of));
        let finished = fg["finished"].as_bool().unwrap_or(false);
        let final_clock = fg["clock"]["currentSeconds"]
            .as_f64()
            .map(|s| s.max(0.0) as u32);
        let duration_s = ga.won_t.or(if finished { final_clock } else { None });

        Some(GameRecord {
            game: GameRef {
                series_id: self.series_id.clone(),
                game_id: GameId(gid.to_string()),
                game_number,
                session,
                valid,
            },
            patch: fg["titleVersion"]["name"].as_str().map(str::to_string),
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
}

/// Reads one series feed into games, per feed session.
pub fn read_series<R: BufRead>(
    series_id: &str,
    reader: FeedReader<R>,
    champions: &Champions,
) -> Result<SeriesData, GridError> {
    let mut event_counts = BTreeMap::new();
    let mut sessions: Vec<(u8, SessionAcc)> = Vec::new();
    for item in reader {
        let (session, env) = item?;
        if sessions.last().map(|s| s.0) != Some(session) {
            sessions.push((session, SessionAcc::default()));
        }
        let Some((_, acc)) = sessions.last_mut() else {
            continue;
        };
        for e in &env.events {
            bump(&mut event_counts, &e.kind);
            acc.apply(e)?;
        }
    }
    let mut b = Builder {
        series_id: SeriesId(series_id.to_string()),
        champions,
        unresolved_champions: BTreeMap::new(),
        unresolved_items: BTreeMap::new(),
    };
    let sessions = sessions
        .into_iter()
        .map(|(n, acc)| b.session(n, acc))
        .collect();
    Ok(SeriesData {
        series_id: b.series_id,
        sessions,
        event_counts,
        unresolved_champions: b.unresolved_champions,
        unresolved_items: b.unresolved_items,
    })
}
