//! Opponent puzzles (specs/09-opponent-puzzles.md): Puzzles-tab spots cut from a
//! scouted team's own games. The player moves that team's champions; the answer
//! is where they actually went in the next minute.

use crate::builds::clock;
use crate::positions::{seen_at, Seen, FRESH_S, PIT_RADIUS};
use champions::Champions;
use core_model::{
    GameEvent, GameRecord, Objective, Participant, Role, Side, TeamId, Timeline, Vec2,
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
/// Spots start at 2:00.
pub const FIRST_SPOT_T: u32 = 120;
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

/// A piece's role, as the puzzle engine's `RoleTag` spells it.
#[derive(Serialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum PuzzleRole {
    Top,
    Jgl,
    Mid,
    Bot,
    Sup,
}

impl From<Role> for PuzzleRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Top => Self::Top,
            Role::Jungle => Self::Jgl,
            Role::Mid => Self::Mid,
            Role::Bot => Self::Bot,
            Role::Support => Self::Sup,
        }
    }
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzlePiece {
    /// The player's id (unique in the game).
    pub id: String,
    /// Data Dragon champion id.
    pub champion: String,
    pub name: String,
    pub role: PuzzleRole,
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

/// The JSON keys of `Puzzle` in `ui/src/lib/puzzle/engine.ts`. The bindings type
/// allows null numbers and ratings, so the UI converts it with `fromBindings`
/// (`ui/src/lib/puzzle/opponent.ts`).
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Puzzle {
    pub id: String,
    pub title: String,
    /// Difficulty; `None` until puzzles are rated (specs/09-opponent-puzzles.md).
    pub rating: Option<u32>,
    pub to_move: Side,
    pub clock: String,
    pub objective: String,
    pub you: String,
    pub pieces: Vec<PuzzlePiece>,
    pub last_seen: BTreeMap<String, Vec2>,
    pub steps: Vec<PuzzleStep>,
    pub solution: String,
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

/// The pit an objective spawns in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pit {
    Dragon,
    Baron,
}

impl Pit {
    fn at(self, zones: &Zones) -> Vec2 {
        match self {
            Self::Dragon => zones.dragon_pit(),
            Self::Baron => zones.baron_pit(),
        }
    }
}

/// An objective type that makes spots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ObjectiveKind {
    label: &'static str,
    /// Part of the puzzle id.
    slug: &'static str,
    pit: Pit,
}

fn objective_kind(kind: &Objective) -> Option<ObjectiveKind> {
    let (label, slug, pit) = match kind {
        Objective::Dragon(_) => ("Dragon", "dragon", Pit::Dragon),
        Objective::ElderDragon => ("Elder Dragon", "elder", Pit::Dragon),
        Objective::Baron => ("Baron", "baron", Pit::Baron),
        Objective::RiftHerald => ("Rift Herald", "herald", Pit::Baron),
        Objective::VoidGrub => ("Void Grubs", "grubs", Pit::Baron),
        _ => return None,
    };
    Some(ObjectiveKind { label, slug, pit })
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
        let Some(kind) = objective_kind(kind) else {
            continue;
        };
        if done.contains(&kind.slug) {
            continue;
        }
        let spot = Spot {
            tl,
            record,
            team_name,
            side: *side,
            zones,
            champions,
            kind,
            objective_t: t,
            taker,
        };
        if let Some(p) = spot.puzzle() {
            done.push(kind.slug);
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
    kind: ObjectiveKind,
    objective_t: u32,
    taker: Side,
}

/// A player on the board at `t0`.
struct OnBoard<'a> {
    p: &'a Participant,
    role: Role,
    seen: Seen,
}

/// One of the scouted team's players who moved far in the minute.
struct Mover<'a> {
    p: &'a Participant,
    role: Role,
    from: Vec2,
    to: Vec2,
}

impl Spot<'_> {
    fn puzzle(&self) -> Option<Puzzle> {
        let t0 = self.objective_t.checked_sub(60)? / 60 * 60;
        if t0 < FIRST_SPOT_T {
            return None;
        }
        let t1 = t0 + 60;
        self.tl.frames.iter().find(|f| f.t == t1)?;

        let on_board = self.on_board(t0);
        let movers = self.movers(&on_board, t1);
        let you = movers.first()?.p.player.0.clone();
        let steps = self.steps(&movers, &self.after(&on_board, t1));
        let label = self.kind.label;
        Some(Puzzle {
            id: format!("{}-{}-{t0}", self.record.game.game_id.0, self.kind.slug),
            title: format!("{}: {label} setup", self.team_name),
            rating: None,
            to_move: self.side,
            clock: clock(t0),
            objective: format!("{label} taken in {}", clock(self.objective_t - t0)),
            you,
            pieces: self.pieces(&on_board),
            last_seen: self.last_seen(&on_board),
            steps,
            solution: self.solution(&on_board, t1),
        })
    }

    /// Players with a known position at `t0` (alive, at most [`ON_BOARD_S`] old).
    fn on_board(&self, t0: u32) -> Vec<OnBoard<'_>> {
        self.record
            .participants
            .iter()
            .filter_map(|p| {
                Some(OnBoard {
                    p,
                    role: p.role?,
                    seen: seen_at(self.tl, t0, &p.player, ON_BOARD_S)?,
                })
            })
            .collect()
    }

    fn champion_name(&self, p: &Participant) -> String {
        self.champions
            .by_id(&p.champion)
            .map_or_else(|| p.champion.0.clone(), |c| c.name.clone())
    }

    fn pieces(&self, on_board: &[OnBoard]) -> Vec<PuzzlePiece> {
        on_board
            .iter()
            .map(|b| PuzzlePiece {
                id: b.p.player.0.clone(),
                champion: b.p.champion.0.clone(),
                name: self.champion_name(b.p),
                role: b.role.into(),
                side: b.p.side,
                at: b.seen.at,
            })
            .collect()
    }

    /// Enemies whose position is older than [`FRESH_S`]: drawn as ghosts.
    fn last_seen(&self, on_board: &[OnBoard]) -> BTreeMap<String, Vec2> {
        on_board
            .iter()
            .filter(|b| b.p.side != self.side && b.seen.age_s > FRESH_S)
            .map(|b| (b.p.player.0.clone(), b.seen.at))
            .collect()
    }

    /// Where each piece is at `t1`, if known.
    fn after(&self, on_board: &[OnBoard], t1: u32) -> BTreeMap<String, Vec2> {
        on_board
            .iter()
            .filter_map(|b| {
                let s = seen_at(self.tl, t1, &b.p.player, ON_BOARD_S)?;
                Some((b.p.player.0.clone(), s.at))
            })
            .collect()
    }

    /// Our freshly seen players who moved at least [`MIN_MOVE`] by `t1`:
    /// jungler first, then furthest, at most [`MAX_STEPS`].
    fn movers<'a>(&self, on_board: &[OnBoard<'a>], t1: u32) -> Vec<Mover<'a>> {
        let mut movers: Vec<(Mover, f32)> = on_board
            .iter()
            .filter(|b| b.p.side == self.side && b.seen.age_s <= FRESH_S)
            .filter_map(|b| {
                let to = seen_at(self.tl, t1, &b.p.player, FRESH_S)?.at;
                let from = b.seen.at;
                let moved = distance(from, to);
                let m = Mover {
                    p: b.p,
                    role: b.role,
                    from,
                    to,
                };
                (moved >= MIN_MOVE).then_some((m, moved))
            })
            .collect();
        movers.sort_by(|(a, da), (b, db)| {
            (b.role == Role::Jungle)
                .cmp(&(a.role == Role::Jungle))
                .then(db.total_cmp(da))
        });
        movers.truncate(MAX_STEPS);
        movers.into_iter().map(|(m, _)| m).collect()
    }

    /// One step per mover; after the last one, the rest of the board moves.
    fn steps(&self, movers: &[Mover], after: &BTreeMap<String, Vec2>) -> Vec<PuzzleStep> {
        let last = movers.len().saturating_sub(1);
        movers
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let then = if i == last {
                    after
                        .iter()
                        .filter(|(id, _)| **id != m.p.player.0)
                        .map(|(id, v)| (id.clone(), *v))
                        .collect()
                } else {
                    BTreeMap::new()
                };
                self.step(m.p, m.role, m.from, m.to, then)
            })
            .collect()
    }

    /// What happened: who took the objective, and how many of ours were near the pit.
    fn solution(&self, on_board: &[OnBoard], t1: u32) -> String {
        let pit = self.kind.pit.at(self.zones);
        let near_pit = on_board
            .iter()
            .filter(|b| b.p.side == self.side)
            .filter_map(|b| seen_at(self.tl, t1, &b.p.player, FRESH_S))
            .filter(|s| distance(s.at, pit) <= PIT_RADIUS)
            .count();
        let taker_name = self
            .record
            .teams
            .iter()
            .find(|(_, _, s)| *s == self.taker)
            .map_or("A team", |(_, n, _)| n.as_str());
        format!(
            "{taker_name} took the {} at {}; {} had {near_pit} players near the pit.",
            self.kind.label,
            clock(self.objective_t),
            self.team_name
        )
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
        let name = self.champion_name(p);
        PuzzleStep {
            piece: p.player.0.clone(),
            prompt: format!("{name}: where does {who} go?"),
            target: PuzzleCircle {
                at: to,
                r: TARGET_RADIUS,
            },
            wrong,
            miss: format!("Not where {who} went. Think about the {}.", self.kind.label),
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
            (lee.champion.as_str(), lee.name.as_str(), lee.role),
            ("LeeSin", "Lee Sin", PuzzleRole::Jgl)
        );
        // No rating model yet: unrated, not a made-up number.
        assert_eq!(p.rating, None);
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
        // The engine's RoleTag strings, and no rating yet.
        let roles: Vec<&str> = json["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["role"].as_str().unwrap())
            .collect();
        for tag in ["TOP", "JGL", "MID", "BOT", "SUP"] {
            assert!(roles.contains(&tag), "{tag} in {roles:?}");
        }
        assert!(json["rating"].is_null());
    }

    #[test]
    fn objective_kinds_name_their_pit() {
        let z = zones();
        let pit = |o: Objective| objective_kind(&o).map(|k| k.pit);
        assert_eq!(pit(Objective::ElderDragon), Some(Pit::Dragon));
        assert_eq!(pit(Objective::Baron), Some(Pit::Baron));
        assert_eq!(pit(Objective::RiftHerald), Some(Pit::Baron));
        assert_eq!(pit(Objective::VoidGrub), Some(Pit::Baron));
        assert_eq!(Pit::Dragon.at(&z), z.dragon_pit());
        assert_eq!(Pit::Baron.at(&z), z.baron_pit());
        let dragon = objective_kind(&Objective::Dragon("Infernal".into())).unwrap();
        assert_eq!(
            (dragon.label, dragon.slug, dragon.pit),
            ("Dragon", "dragon", Pit::Dragon)
        );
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
