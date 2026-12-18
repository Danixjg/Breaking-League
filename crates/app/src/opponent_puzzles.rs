//! Opponent puzzles (specs/09-opponent-puzzles.md): Puzzles-tab spots cut from a
//! scouted team's own games. The player moves that team's champions; the answer
//! is where they actually went in the next minute.

use crate::builds::clock;
use champions::Champions;
use core_model::{
    GameEvent, GameRecord, Objective, Participant, PlayerFrame, PlayerId, Role, Side, TeamId,
    Timeline, Vec2,
};
use predict::zones::{distance, Zone as MapZone, Zones};
use serde::Serialize;
use std::collections::BTreeMap;

/// Radius of the answer circle (map units).
pub const TARGET_RADIUS: f32 = 1200.0;
/// Radius of a wrong-answer circle.
pub const WRONG_RADIUS: f32 = 900.0;
/// A player must have moved this far in the minute to be a step.
pub const MIN_MOVE: f32 = 1500.0;
/// Steps per puzzle.
pub const MAX_STEPS: usize = 2;
/// Wrong zones per step.
pub const MAX_WRONG: usize = 3;
/// A position this old (seconds) still puts a piece on the board.
pub const ON_BOARD_S: u32 = 60;
/// Fresher than this, a position is "seen"; older enemies are ghosts.
pub const FRESH_S: u32 = 10;
/// Spots start at 2:00.
pub const FIRST_SPOT_T: u32 = 120;
/// "At the pit": within this many units.
pub const PIT_RADIUS: f32 = 3000.0;

/// A circle on the map.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzleCircle {
    pub at: Vec2,
    pub r: f32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzleWrong {
    pub at: Vec2,
    pub r: f32,
    pub reason: String,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzlePiece {
    /// The player's id (unique in the game).
    pub id: String,
    /// Data Dragon champion id.
    pub champion: String,
    pub name: String,
    /// `TOP`, `JGL`, `MID`, `BOT` or `SUP`.
    pub role: String,
    pub side: Side,
    pub at: Vec2,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzleStep {
    pub piece: String,
    pub prompt: String,
    pub target: PuzzleCircle,
    pub wrong: Vec<PuzzleWrong>,
    pub miss: String,
    /// Where the other pieces go after a correct move.
    pub then: BTreeMap<String, Vec2>,
}

/// Same JSON shape as `Puzzle` in `ui/src/lib/puzzle/engine.ts`.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Puzzle {
    pub id: String,
    pub title: String,
    pub rating: u32,
    pub to_move: Side,
    pub clock: String,
    pub objective: String,
    pub you: String,
    pub pieces: Vec<PuzzlePiece>,
    pub last_seen: BTreeMap<String, Vec2>,
    pub steps: Vec<PuzzleStep>,
    pub solution: String,
}

fn role_tag(role: Role) -> &'static str {
    match role {
        Role::Top => "TOP",
        Role::Jungle => "JGL",
        Role::Mid => "MID",
        Role::Bot => "BOT",
        Role::Support => "SUP",
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Top => "top laner",
        Role::Jungle => "jungler",
        Role::Mid => "mid laner",
        Role::Bot => "bot laner",
        Role::Support => "support",
    }
}

fn zone_name(zone: MapZone) -> &'static str {
    match zone {
        MapZone::BlueBase => "the blue base",
        MapZone::RedBase => "the red base",
        MapZone::TopLane => "top lane",
        MapZone::MidLane => "mid lane",
        MapZone::BotLane => "bot lane",
        MapZone::TopRiver => "the top river",
        MapZone::BotRiver => "the bottom river",
        MapZone::BlueTopJungle => "blue's top jungle",
        MapZone::BlueBotJungle => "blue's bottom jungle",
        MapZone::RedTopJungle => "red's top jungle",
        MapZone::RedBotJungle => "red's bottom jungle",
    }
}

/// The objective types that make spots: label, id slug, and which pit.
fn objective_kind(kind: &Objective) -> Option<(&'static str, &'static str, bool)> {
    match kind {
        Objective::Dragon(_) => Some(("Dragon", "dragon", true)),
        Objective::ElderDragon => Some(("Elder Dragon", "elder", true)),
        Objective::Baron => Some(("Baron", "baron", false)),
        Objective::RiftHerald => Some(("Rift Herald", "herald", false)),
        Objective::VoidGrub => Some(("Void Grubs", "grubs", false)),
        _ => None,
    }
}

/// `player` in the frame at `t`, if alive with a position at most `max_age` old.
fn seen_at<'a>(
    tl: &'a Timeline,
    t: u32,
    player: &PlayerId,
    max_age: u32,
) -> Option<&'a PlayerFrame> {
    tl.frames
        .iter()
        .find(|f| f.t == t)?
        .players
        .iter()
        .find(|p| &p.player == player)
        .filter(|p| p.alive && p.position.is_some() && p.position_age_s.unwrap_or(0) <= max_age)
}

fn position(p: &PlayerFrame) -> Vec2 {
    p.position.unwrap_or(Vec2 { x: 0.0, y: 0.0 })
}

/// Puzzles from one game of the scouted `team`: one per objective type, at the
/// minute before the first kill of that type that makes a puzzle, in game order.
pub fn opponent_puzzles(
    tl: &Timeline,
    record: &GameRecord,
    team: &TeamId,
    zones: &Zones,
    champions: &Champions,
) -> Vec<Puzzle> {
    let Some((_, team_name, side)) = record.teams.iter().find(|(id, _, _)| id == team) else {
        return Vec::new();
    };
    let mut done: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    let mut objectives: Vec<(u32, &Objective, Side)> = tl
        .events
        .iter()
        .filter_map(|e| match e {
            GameEvent::Objective { t, kind, side, .. } => Some((*t, kind, *side)),
            _ => None,
        })
        .collect();
    objectives.sort_by_key(|(t, _, _)| *t);
    for (t, kind, taker) in objectives {
        let Some((label, slug, dragon_pit)) = objective_kind(kind) else {
            continue;
        };
        if done.contains(&slug) {
            continue;
        }
        let spot = Spot {
            tl,
            record,
            team_name,
            side: *side,
            zones,
            champions,
            label,
            slug,
            objective_t: t,
            taker,
            pit: if dragon_pit {
                zones.dragon_pit()
            } else {
                zones.baron_pit()
            },
        };
        if let Some(p) = spot.puzzle() {
            done.push(slug);
            out.push(p);
        }
    }
    out
}

/// Puzzles from the scouted `team`'s newest `limit` valid games (by date), in
/// that order. A game whose timeline can't be read is skipped.
pub fn team_puzzles(
    games: &[crate::scout::ScoutGame],
    team: &TeamId,
    limit: usize,
    timeline: &dyn Fn(&core_model::GameRef) -> Result<Timeline, String>,
    zones: &Zones,
    champions: &Champions,
) -> Vec<Puzzle> {
    let mut ours: Vec<&crate::scout::ScoutGame> = games
        .iter()
        .filter(|g| g.record.game.valid && g.record.teams.iter().any(|(id, _, _)| id == team))
        .collect();
    // Newest first; within a day, later games first.
    ours.reverse();
    ours.sort_by(|a, b| b.date.cmp(&a.date));
    ours.into_iter()
        .take(limit)
        .filter_map(|g| timeline(&g.record.game).ok().map(|tl| (g, tl)))
        .flat_map(|(g, tl)| opponent_puzzles(&tl, &g.record, team, zones, champions))
        .collect()
}

struct Spot<'a> {
    tl: &'a Timeline,
    record: &'a GameRecord,
    team_name: &'a str,
    side: Side,
    zones: &'a Zones,
    champions: &'a Champions,
    label: &'static str,
    slug: &'static str,
    objective_t: u32,
    taker: Side,
    pit: Vec2,
}

impl Spot<'_> {
    fn puzzle(&self) -> Option<Puzzle> {
        let t0 = self.objective_t.checked_sub(60)? / 60 * 60;
        if t0 < FIRST_SPOT_T {
            return None;
        }
        let t1 = t0 + 60;
        self.tl.frames.iter().find(|f| f.t == t1)?;

        let on_board: Vec<(&Participant, Role, &PlayerFrame)> = self
            .record
            .participants
            .iter()
            .filter_map(|p| Some((p, p.role?, seen_at(self.tl, t0, &p.player, ON_BOARD_S)?)))
            .collect();
        let pieces: Vec<PuzzlePiece> = on_board
            .iter()
            .map(|(p, role, f)| PuzzlePiece {
                id: p.player.0.clone(),
                champion: p.champion.0.clone(),
                name: self
                    .champions
                    .by_id(&p.champion)
                    .map_or_else(|| p.champion.0.clone(), |c| c.name.clone()),
                role: role_tag(*role).into(),
                side: p.side,
                at: position(f),
            })
            .collect();
        let last_seen: BTreeMap<String, Vec2> = on_board
            .iter()
            .filter(|(p, _, f)| p.side != self.side && f.position_age_s.unwrap_or(0) > FRESH_S)
            .map(|(p, _, f)| (p.player.0.clone(), position(f)))
            .collect();
        let after: BTreeMap<String, Vec2> = on_board
            .iter()
            .filter_map(|(p, _, _)| {
                let f = seen_at(self.tl, t1, &p.player, ON_BOARD_S)?;
                Some((p.player.0.clone(), position(f)))
            })
            .collect();

        // Our players who moved far in the minute, jungler first, then furthest.
        let mut movers: Vec<(&Participant, Role, Vec2, Vec2, f32)> = on_board
            .iter()
            .filter(|(p, _, f)| p.side == self.side && f.position_age_s.unwrap_or(0) <= FRESH_S)
            .filter_map(|(p, role, f)| {
                let to = position(seen_at(self.tl, t1, &p.player, FRESH_S)?);
                let from = position(f);
                let moved = distance(from, to);
                (moved >= MIN_MOVE).then_some((*p, *role, from, to, moved))
            })
            .collect();
        movers.sort_by(|a, b| {
            (b.1 == Role::Jungle)
                .cmp(&(a.1 == Role::Jungle))
                .then(b.4.total_cmp(&a.4))
        });
        movers.truncate(MAX_STEPS);
        if movers.is_empty() {
            return None;
        }

        let last = movers.len() - 1;
        let steps: Vec<PuzzleStep> = movers
            .iter()
            .enumerate()
            .map(|(i, (p, role, from, to, _))| {
                let then = if i == last {
                    after
                        .iter()
                        .filter(|(id, _)| **id != p.player.0)
                        .map(|(id, v)| (id.clone(), *v))
                        .collect()
                } else {
                    BTreeMap::new()
                };
                self.step(p, *role, *from, *to, then)
            })
            .collect();

        let near_pit = on_board
            .iter()
            .filter(|(p, _, _)| p.side == self.side)
            .filter_map(|(p, _, _)| seen_at(self.tl, t1, &p.player, FRESH_S))
            .filter(|f| distance(position(f), self.pit) <= PIT_RADIUS)
            .count();
        let taker_name = self
            .record
            .teams
            .iter()
            .find(|(_, _, s)| *s == self.taker)
            .map_or("A team", |(_, n, _)| n.as_str());

        Some(Puzzle {
            id: format!("{}-{}-{t0}", self.record.game.game_id.0, self.slug),
            title: format!("{}: {} setup", self.team_name, self.label),
            rating: 0,
            to_move: self.side,
            clock: clock(t0),
            objective: format!("{} taken in {}", self.label, clock(self.objective_t - t0)),
            you: movers[0].0.player.0.clone(),
            pieces,
            last_seen,
            steps,
            solution: format!(
                "{taker_name} took the {} at {}; {} had {near_pit} players near the pit.",
                self.label,
                clock(self.objective_t),
                self.team_name
            ),
        })
    }

    fn step(
        &self,
        p: &Participant,
        role: Role,
        from: Vec2,
        to: Vec2,
        then: BTreeMap<String, Vec2>,
    ) -> PuzzleStep {
        let who = format!("{}'s {}", self.team_name, role_name(role));
        let went = zone_name(self.zones.zone_of(to));
        let target_zone = self.zones.zone_of(to);
        let mut others: Vec<(MapZone, Vec2)> = MapZone::ALL
            .into_iter()
            .filter(|z| *z != target_zone)
            .map(|z| (z, self.zones.anchor(z)))
            .filter(|(_, at)| distance(*at, to) > TARGET_RADIUS + WRONG_RADIUS)
            .collect();
        others.sort_by(|a, b| distance(a.1, from).total_cmp(&distance(b.1, from)));
        let wrong = others
            .into_iter()
            .take(MAX_WRONG)
            .map(|(z, at)| PuzzleWrong {
                at,
                r: WRONG_RADIUS,
                reason: format!("{who} went to {went}, not {}.", zone_name(z)),
            })
            .collect();
        let name = self
            .champions
            .by_id(&p.champion)
            .map_or_else(|| p.champion.0.clone(), |c| c.name.clone());
        PuzzleStep {
            piece: p.player.0.clone(),
            prompt: format!("{name}: where does {who} go?"),
            target: PuzzleCircle {
                at: to,
                r: TARGET_RADIUS,
            },
            wrong,
            miss: format!("Not where {who} went. Think about the {}.", self.label),
            then,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{
        ChampionId, Draft, DraftFormat, Frame, GameEvent, GameId, GameRecord, GameRef, Objective,
        ObjectiveTimers, Participant, PlayerFrame, PlayerId, Role, SeriesId, Side, TeamId,
        Timeline, Vec2,
    };
    use predict::zones::{Bounds, Zone, Zones};

    const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];
    const CHAMPS: [[&str; 5]; 2] = [
        ["KSante", "LeeSin", "Ahri", "Jinx", "Nautilus"],
        ["Gnar", "Vi", "Orianna", "Kaisa", "Thresh"],
    ];

    fn zones() -> Zones {
        Zones::new(Bounds::SUMMONERS_RIFT)
    }

    fn champions() -> champions::Champions {
        champions::Champions::load_bundled().unwrap()
    }

    fn id(side: Side, role: Role) -> PlayerId {
        let s = if side == Side::Blue { "b" } else { "r" };
        PlayerId(format!("{s}{role:?}"))
    }

    /// T1 on blue, GEN on red.
    fn record() -> GameRecord {
        let participants = [Side::Blue, Side::Red]
            .into_iter()
            .enumerate()
            .flat_map(|(i, side)| {
                ROLES
                    .into_iter()
                    .zip(CHAMPS[i])
                    .map(move |(role, c)| Participant {
                        player: id(side, role),
                        name: format!("{side:?}{role:?}"),
                        team: TeamId(if side == Side::Blue { "t1" } else { "gen" }.into()),
                        side,
                        champion: ChampionId(c.into()),
                        role: Some(role),
                    })
            })
            .collect();
        GameRecord {
            game: GameRef {
                series_id: SeriesId("s1".into()),
                game_id: GameId("g1".into()),
                game_number: 1,
                session: 1,
                valid: true,
            },
            patch: None,
            teams: [
                (TeamId("t1".into()), "T1".into(), Side::Blue),
                (TeamId("gen".into()), "Gen.G".into(), Side::Red),
            ],
            draft: Draft {
                format: DraftFormat::Tournament,
                actions: vec![],
            },
            participants,
            winner: Some(Side::Blue),
            final_items: vec![],
            duration_s: Some(1800),
        }
    }

    fn pf(player: PlayerId, pos: Vec2, age: u32, alive: bool) -> PlayerFrame {
        PlayerFrame {
            player,
            alive,
            position: Some(pos),
            position_age_s: Some(age),
            level: 9,
            xp: 0,
            net_worth: 5000,
            cs: 100,
            kills: 0,
            deaths: 0,
            assists: 0,
            vision_score: 0.0,
            damage_dealt: 0,
        }
    }

    fn frame(t: u32, players: Vec<PlayerFrame>) -> Frame {
        Frame {
            t,
            players,
            team_gold: [0, 0],
            objectives: ObjectiveTimers::default(),
        }
    }

    fn dragon(t: u32, side: Side) -> GameEvent {
        GameEvent::Objective {
            t,
            kind: Objective::Dragon("Ocean".into()),
            side,
            player: None,
            at: Some(zones().dragon_pit()),
        }
    }

    /// Every player at their lane/jungle anchor at `t0`. At `t0 + 60` T1's
    /// jungler and support moved to the bottom river and their mid to the
    /// dragon pit side of mid; everyone else stayed.
    fn spot(t0: u32, events: Vec<GameEvent>) -> Timeline {
        let z = zones();
        let home = |side: Side, role: Role| {
            let zone = match (side, role) {
                (_, Role::Top) => Zone::TopLane,
                (_, Role::Mid) => Zone::MidLane,
                (_, Role::Bot | Role::Support) => Zone::BotLane,
                (Side::Blue, Role::Jungle) => Zone::BlueTopJungle,
                (Side::Red, Role::Jungle) => Zone::RedTopJungle,
            };
            z.anchor(zone)
        };
        let before: Vec<PlayerFrame> = [Side::Blue, Side::Red]
            .into_iter()
            .flat_map(|s| ROLES.map(|r| pf(id(s, r), home(s, r), 0, true)))
            .collect();
        let after: Vec<PlayerFrame> = before
            .iter()
            .map(|p| {
                let moved = match p.player.0.as_str() {
                    "bJungle" | "bSupport" => Some(z.anchor(Zone::BotRiver)),
                    "bMid" => Some(Vec2 {
                        x: z.anchor(Zone::MidLane).x + 1000.0,
                        y: z.anchor(Zone::MidLane).y - 600.0,
                    }),
                    "rJungle" => Some(z.anchor(Zone::RedBotJungle)),
                    _ => None,
                };
                PlayerFrame {
                    position: moved.or(p.position),
                    ..p.clone()
                }
            })
            .collect();
        Timeline {
            game: record().game,
            frames: vec![frame(t0, before), frame(t0 + 60, after)],
            events,
        }
    }

    fn puzzles(tl: &Timeline, team: &str) -> Vec<Puzzle> {
        opponent_puzzles(tl, &record(), &TeamId(team.into()), &zones(), &champions())
    }

    #[test]
    fn the_minute_before_a_dragon_becomes_a_puzzle_with_the_scouted_team_to_move() {
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        let p = puzzles(&tl, "t1");
        assert_eq!(p.len(), 1);
        let p = &p[0];
        assert_eq!(p.to_move, Side::Blue);
        assert_eq!(p.clock, "13:00");
        assert_eq!(p.objective, "Dragon taken in 1:30");
        assert_eq!(p.title, "T1: Dragon setup");
        assert_eq!(p.pieces.len(), 10);
        let lee = p.pieces.iter().find(|x| x.id == "bJungle").unwrap();
        assert_eq!(
            (lee.champion.as_str(), lee.name.as_str(), lee.role.as_str()),
            ("LeeSin", "Lee Sin", "JGL")
        );
        assert_eq!(p.you, "bJungle");
        assert!(
            p.solution.contains("T1 took the Dragon at 14:30"),
            "{}",
            p.solution
        );

        // Scouting Gen.G in the same game: they move.
        let g = puzzles(&tl, "gen");
        assert_eq!(g[0].to_move, Side::Red);
        assert_eq!(g[0].title, "Gen.G: Dragon setup");
    }

    #[test]
    fn steps_are_the_teams_biggest_moves_jungler_first_at_most_two() {
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        let p = &puzzles(&tl, "t1")[0];
        let z = zones();
        // Jungler and support moved far; mid moved ~1,170 units, under the bar.
        let pieces: Vec<&str> = p.steps.iter().map(|s| s.piece.as_str()).collect();
        assert_eq!(pieces, vec!["bJungle", "bSupport"]);
        let s = &p.steps[0];
        assert_eq!(s.target.at, z.anchor(Zone::BotRiver));
        assert_eq!(s.target.r, TARGET_RADIUS);
        assert_eq!(s.prompt, "Lee Sin: where does T1's jungler go?");
    }

    #[test]
    fn wrong_zones_are_other_places_with_a_reason_naming_the_team() {
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        let p = &puzzles(&tl, "t1")[0];
        let z = zones();
        for s in &p.steps {
            assert!(!s.wrong.is_empty() && s.wrong.len() <= 3);
            for w in &s.wrong {
                assert_ne!(z.zone_of(w.at), Zone::BotRiver);
                assert!(predict::zones::distance(w.at, s.target.at) > s.target.r + w.r);
                assert!(w.reason.starts_with("T1's"), "{}", w.reason);
                assert!(w.reason.contains("bottom river"), "{}", w.reason);
            }
        }
    }

    #[test]
    fn the_rest_of_the_board_answers_after_the_last_step() {
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        let p = &puzzles(&tl, "t1")[0];
        let z = zones();
        assert!(p.steps[0].then.is_empty());
        let last = p.steps.last().unwrap();
        // Everyone but the piece just moved goes to their t0 + 60 spot,
        // including the earlier step's piece and the enemy jungler.
        assert!(!last.then.contains_key("bSupport"));
        assert_eq!(last.then["bJungle"], z.anchor(Zone::BotRiver));
        assert_eq!(last.then["rJungle"], z.anchor(Zone::RedBotJungle));
        assert_eq!(last.then.len(), 9);
    }

    #[test]
    fn unseen_enemies_are_ghosts_and_lost_players_are_left_off() {
        let mut tl = spot(780, vec![dragon(870, Side::Blue)]);
        let players = &mut tl.frames[0].players;
        // Red jungler last seen 40 s ago: on the board, drawn as a ghost.
        players
            .iter_mut()
            .find(|p| p.player.0 == "rJungle")
            .unwrap()
            .position_age_s = Some(40);
        // Red top dead, red mid unseen for two minutes: off the board.
        players
            .iter_mut()
            .find(|p| p.player.0 == "rTop")
            .unwrap()
            .alive = false;
        players
            .iter_mut()
            .find(|p| p.player.0 == "rMid")
            .unwrap()
            .position_age_s = Some(120);
        let p = &puzzles(&tl, "t1")[0];
        let ids: Vec<&str> = p.pieces.iter().map(|x| x.id.as_str()).collect();
        assert!(ids.contains(&"rJungle") && !ids.contains(&"rTop") && !ids.contains(&"rMid"));
        assert_eq!(p.last_seen.keys().collect::<Vec<_>>(), vec!["rJungle"]);
        assert!(!p.steps.iter().any(|s| s.then.contains_key("rTop")));
    }

    #[test]
    fn spots_need_a_move_a_team_in_the_game_and_two_minutes_of_play() {
        // Nobody on Gen.G moved more than the bar except the jungler... who did.
        // A team that isn't in the game gets nothing.
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        assert!(puzzles(&tl, "fnc").is_empty());
        // An objective before 3:00 has no full minute before it from 2:00 on.
        let early = spot(60, vec![dragon(170, Side::Red)]);
        assert!(puzzles(&early, "t1").is_empty());
        // Without the t0 + 60 frame there is no answer.
        let mut cut = spot(780, vec![dragon(870, Side::Blue)]);
        cut.frames.pop();
        assert!(puzzles(&cut, "t1").is_empty());
    }

    #[test]
    fn one_puzzle_per_objective_type_per_game() {
        let tl = spot(
            780,
            vec![
                dragon(870, Side::Blue),
                // A second dragon later in the game (no frames there): skipped
                // anyway, because the first dragon already gave a puzzle.
                dragon(1500, Side::Red),
                GameEvent::Objective {
                    t: 850,
                    kind: Objective::RiftHerald,
                    side: Side::Red,
                    player: None,
                    at: Some(zones().baron_pit()),
                },
            ],
        );
        let p = puzzles(&tl, "t1");
        let titles: Vec<&str> = p.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, vec!["T1: Rift Herald setup", "T1: Dragon setup"]);
        assert_ne!(p[0].id, p[1].id);
    }

    #[test]
    fn puzzles_serialise_like_the_puzzle_engine_expects() {
        let tl = spot(780, vec![dragon(870, Side::Blue)]);
        let json = serde_json::to_value(&puzzles(&tl, "t1")[0]).unwrap();
        for key in [
            "id",
            "title",
            "rating",
            "toMove",
            "clock",
            "objective",
            "you",
            "pieces",
            "lastSeen",
            "steps",
            "solution",
        ] {
            assert!(json.get(key).is_some(), "missing {key}");
        }
        assert_eq!(json["toMove"], "Blue");
        let step = &json["steps"][0];
        for key in ["piece", "prompt", "target", "wrong", "miss", "then"] {
            assert!(step.get(key).is_some(), "missing step.{key}");
        }
        assert!(step["target"]["at"]["x"].is_number());
        assert!(json["pieces"][0]["at"]["y"].is_number());
    }

    fn scout_game(n: u8, date: &str) -> crate::scout::ScoutGame {
        let mut record = record();
        record.game.game_id = GameId(format!("g{n}"));
        crate::scout::ScoutGame {
            record,
            event: "LCK".into(),
            date: date.into(),
            firsts: None,
            macros: None,
        }
    }

    #[test]
    fn a_teams_puzzles_come_from_its_newest_games_and_skip_unreadable_ones() {
        let games = vec![
            scout_game(1, "2026-01-10"),
            scout_game(2, "2026-02-10"),
            scout_game(3, "2026-03-10"),
        ];
        let asked = std::cell::RefCell::new(Vec::new());
        let timeline = |g: &GameRef| {
            asked.borrow_mut().push(g.game_id.0.clone());
            if g.game_id.0 == "g3" {
                return Err("unreadable".to_string());
            }
            let mut tl = spot(780, vec![dragon(870, Side::Blue)]);
            tl.game = g.clone();
            Ok(tl)
        };
        let p = team_puzzles(
            &games,
            &TeamId("t1".into()),
            2,
            &timeline,
            &zones(),
            &champions(),
        );
        // Newest two games: g3 (unreadable, skipped) and g2.
        assert_eq!(*asked.borrow(), vec!["g3", "g2"]);
        assert_eq!(p.len(), 1);
        assert!(p[0].id.starts_with("g2-"));
        assert!(team_puzzles(
            &games,
            &TeamId("fnc".into()),
            5,
            &timeline,
            &zones(),
            &champions()
        )
        .is_empty());
    }
}
