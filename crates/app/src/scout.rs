//! Scout screen view model: one team's most-picked and most-banned champions and
//! first-objective timings, from `GameRecord`s (and timelines when available).
//! Filters: event and date range.

use crate::builds::clock;
use crate::scout_macro::{macro_view, GameMacro, MacroRow};
use champions::Champions;
use core_model::{
    ActionKind, ChampionId, GameEvent, GameRecord, Objective, Side, TeamId, Timeline,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One game with what the series index adds (event, date) and, once the data
/// source provides timelines, its first objectives.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoutGame {
    pub record: GameRecord,
    pub event: String,
    /// `YYYY-MM-DD` (from the series' scheduled start).
    pub date: String,
    /// First time each objective type was taken, and by which side.
    pub firsts: Option<Vec<(ObjectiveKind, u32, Side)>>,
    /// Map habits of each team, `[blue, red]` (`None` without a timeline).
    pub macros: Option<[GameMacro; 2]>,
}

/// Objective types the first-objective table shows.
#[derive(
    Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum ObjectiveKind {
    FirstBlood,
    VoidGrubs,
    Dragon,
    RiftHerald,
    Tower,
    Baron,
}

impl ObjectiveKind {
    fn label(self) -> &'static str {
        match self {
            ObjectiveKind::FirstBlood => "First blood",
            ObjectiveKind::VoidGrubs => "Void grubs",
            ObjectiveKind::Dragon => "Dragon",
            ObjectiveKind::RiftHerald => "Rift Herald",
            ObjectiveKind::Tower => "Tower",
            ObjectiveKind::Baron => "Baron",
        }
    }
}

/// The first of each objective type in a timeline.
pub fn first_objectives(tl: &Timeline, record: &GameRecord) -> Vec<(ObjectiveKind, u32, Side)> {
    let side_of = |p: &core_model::PlayerId| {
        record
            .participants
            .iter()
            .find(|x| &x.player == p)
            .map(|x| x.side)
    };
    let mut firsts: BTreeMap<ObjectiveKind, (u32, Side)> = BTreeMap::new();
    for e in &tl.events {
        let found = match e {
            GameEvent::Kill { t, killer, .. } => killer
                .as_ref()
                .and_then(side_of)
                .map(|s| (ObjectiveKind::FirstBlood, *t, s)),
            GameEvent::Objective { t, kind, side, .. } => {
                let k = match kind {
                    Objective::VoidGrub => Some(ObjectiveKind::VoidGrubs),
                    Objective::Dragon(_) => Some(ObjectiveKind::Dragon),
                    Objective::RiftHerald => Some(ObjectiveKind::RiftHerald),
                    Objective::Tower => Some(ObjectiveKind::Tower),
                    Objective::Baron => Some(ObjectiveKind::Baron),
                    _ => None,
                };
                k.map(|k| (k, *t, *side))
            }
            _ => None,
        };
        if let Some((k, t, s)) = found {
            firsts.entry(k).or_insert((t, s));
        }
    }
    firsts.into_iter().map(|(k, (t, s))| (k, t, s)).collect()
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, Default, PartialEq, Eq)]
pub struct ScoutFilter {
    pub event: Option<String>,
    /// Inclusive `YYYY-MM-DD` bounds.
    pub from: Option<String>,
    pub to: Option<String>,
}

impl ScoutFilter {
    fn keeps(&self, g: &ScoutGame) -> bool {
        self.event.as_ref().is_none_or(|e| &g.event == e)
            && self
                .from
                .as_ref()
                .is_none_or(|f| g.date.as_str() >= f.as_str())
            && self
                .to
                .as_ref()
                .is_none_or(|t| g.date.as_str() <= t.as_str())
    }
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct TeamOption {
    pub id: String,
    pub name: String,
    pub games: u32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ChampionCount {
    pub champion: String,
    pub name: String,
    pub count: u32,
    /// Share of the team's games, in percent.
    pub share: i32,
    /// Wins when picked (picks only).
    pub wins: u32,
    /// Picks whose game has a known result, the denominator of the win rate
    /// (picks only; 0 for bans).
    pub known_results: u32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ObjectiveRow {
    pub objective: String,
    /// Share of games where this team took it first, in percent.
    pub taken_first: i32,
    /// Median time of the first one (either team), "8:15".
    pub median: String,
    pub sample: u32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ScoutView {
    pub team: TeamOption,
    pub games: u32,
    pub wins: u32,
    /// Games with a known result, the denominator of the win rate.
    pub known_results: u32,
    pub blue_games: u32,
    pub events: Vec<String>,
    pub most_picked: Vec<ChampionCount>,
    pub most_banned: Vec<ChampionCount>,
    /// Champions the opponents banned against this team.
    pub banned_against: Vec<ChampionCount>,
    pub objectives: Vec<ObjectiveRow>,
    /// Shown when objective timings can't be computed yet.
    pub objectives_note: Option<String>,
    /// The team's early map habits (specs/08-scout-macro.md), with sample sizes.
    pub macro_rows: Vec<MacroRow>,
    /// Shown when no game has a timeline yet.
    pub macro_note: Option<String>,
}

/// What the Scout screen needs before a team is chosen.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ScoutIndex {
    pub status: crate::games::GamesStatus,
    pub teams: Vec<TeamOption>,
    pub events: Vec<String>,
}

const TOP: usize = 10;

fn usable(g: &ScoutGame) -> bool {
    g.record.game.valid
}

/// Every team with its number of (valid) games, most games first.
pub fn teams(games: &[ScoutGame]) -> Vec<TeamOption> {
    let mut by_id: BTreeMap<TeamId, (String, u32)> = BTreeMap::new();
    for g in games.iter().filter(|g| usable(g)) {
        for (id, name, _) in &g.record.teams {
            let e = by_id.entry(id.clone()).or_insert_with(|| (name.clone(), 0));
            e.1 += 1;
        }
    }
    let mut out: Vec<TeamOption> = by_id
        .into_iter()
        .map(|(id, (name, games))| TeamOption {
            id: id.0,
            name,
            games,
        })
        .collect();
    out.sort_by(|a, b| b.games.cmp(&a.games).then(a.name.cmp(&b.name)));
    out
}

/// Distinct events, in first-seen order.
pub fn events(games: &[ScoutGame]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for g in games {
        if !out.contains(&g.event) {
            out.push(g.event.clone());
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    count: u32,
    wins: u32,
    known_results: u32,
}

fn counts(
    map: BTreeMap<ChampionId, Tally>,
    games: u32,
    champions: &Champions,
) -> Vec<ChampionCount> {
    let mut v: Vec<ChampionCount> = map
        .into_iter()
        .map(|(c, tally)| ChampionCount {
            name: champions
                .by_id(&c)
                .map_or_else(|| c.0.clone(), |x| x.name.clone()),
            champion: c.0,
            count: tally.count,
            share: if games == 0 {
                0
            } else {
                ((tally.count as f32 / games as f32) * 100.0).round() as i32
            },
            wins: tally.wins,
            known_results: tally.known_results,
        })
        .collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
    v.truncate(TOP);
    v
}

fn median(mut v: Vec<u32>) -> Option<u32> {
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

pub fn scout_view(
    games: &[ScoutGame],
    team: &str,
    filter: &ScoutFilter,
    champions: &Champions,
) -> Option<ScoutView> {
    let team_id = TeamId(team.into());
    let ours: Vec<(&ScoutGame, Side)> = games
        .iter()
        .filter(|g| usable(g) && filter.keeps(g))
        .filter_map(|g| {
            g.record
                .teams
                .iter()
                .find(|(id, _, _)| id == &team_id)
                .map(|(_, _, side)| (g, *side))
        })
        .collect();
    let name = games
        .iter()
        .flat_map(|g| g.record.teams.iter())
        .find(|(id, _, _)| id == &team_id)
        .map(|(_, n, _)| n.clone())?;
    let n = u32::try_from(ours.len()).unwrap_or(u32::MAX);

    let mut picks: BTreeMap<ChampionId, Tally> = BTreeMap::new();
    let mut bans: BTreeMap<ChampionId, Tally> = BTreeMap::new();
    let mut against: BTreeMap<ChampionId, Tally> = BTreeMap::new();
    let mut wins = 0;
    let mut known_results = 0;
    let mut blue = 0;
    let mut firsts: BTreeMap<ObjectiveKind, (u32, Vec<u32>)> = BTreeMap::new();
    let mut with_timeline = 0u32;
    for (g, side) in &ours {
        let won = g.record.winner == Some(*side);
        let known = u32::from(g.record.winner.is_some());
        wins += u32::from(won);
        known_results += known;
        blue += u32::from(*side == Side::Blue);
        for a in &g.record.draft.actions {
            let entry = match (a.kind, a.side == *side) {
                (ActionKind::Pick, true) => picks.entry(a.champion.clone()).or_default(),
                (ActionKind::Ban, true) => bans.entry(a.champion.clone()).or_default(),
                (ActionKind::Ban, false) => against.entry(a.champion.clone()).or_default(),
                (ActionKind::Pick, false) => continue,
            };
            entry.count += 1;
            if a.kind == ActionKind::Pick {
                entry.wins += u32::from(won);
                entry.known_results += known;
            }
        }
        if let Some(f) = &g.firsts {
            with_timeline += 1;
            for (k, t, s) in f {
                let e = firsts.entry(*k).or_default();
                e.0 += u32::from(s == side);
                e.1.push(*t);
            }
        }
    }
    let objectives: Vec<ObjectiveRow> = firsts
        .into_iter()
        .map(|(k, (ours_first, times))| ObjectiveRow {
            objective: k.label().into(),
            taken_first: ((ours_first as f32 / times.len().max(1) as f32) * 100.0).round() as i32,
            sample: u32::try_from(times.len()).unwrap_or(u32::MAX),
            median: median(times).map(clock).unwrap_or_default(),
        })
        .collect();
    let objectives_note = (with_timeline == 0 && n > 0).then(|| {
        "First-objective timings need game timelines: still loading, or not provided by the data source yet."
            .to_string()
    });

    // The team's side of each game that has a timeline.
    let habits: Vec<&GameMacro> = ours
        .iter()
        .filter_map(|(g, side)| {
            let [blue, red] = g.macros.as_ref()?;
            Some(if *side == Side::Blue { blue } else { red })
        })
        .collect();
    let macro_view = macro_view(&habits);

    Some(ScoutView {
        team: TeamOption {
            id: team.into(),
            name,
            games: n,
        },
        games: n,
        wins,
        known_results,
        blue_games: blue,
        events: events(games),
        most_picked: counts(picks, n, champions),
        most_banned: counts(bans, n, champions),
        banned_against: counts(against, n, champions),
        objectives,
        objectives_note,
        macro_rows: macro_view.rows,
        // Like `objectives_note`: no note when the filter keeps no games.
        macro_note: macro_view.note.filter(|_| n > 0),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use core_model::{
        Draft, DraftAction, DraftFormat, GameId, GameRef, Participant, PlayerId, SeriesId,
    };

    pub(crate) fn game(
        n: u8,
        event: &str,
        date: &str,
        blue: &str,
        red: &str,
        winner: Side,
    ) -> ScoutGame {
        let act = |seq: u8, side, kind, c: &str| DraftAction {
            seq,
            side,
            kind,
            champion: ChampionId(c.into()),
            team: None,
        };
        let player = |p: &str, side, c: &str| Participant {
            player: PlayerId(p.into()),
            name: p.into(),
            team: TeamId(if side == Side::Blue { blue } else { red }.into()),
            side,
            champion: ChampionId(c.into()),
            role: None,
        };
        ScoutGame {
            record: GameRecord {
                game: GameRef {
                    series_id: SeriesId(format!("s{n}")),
                    game_id: GameId(format!("g{n}")),
                    game_number: 1,
                    session: 1,
                    valid: true,
                },
                patch: None,
                teams: [
                    (TeamId(blue.into()), format!("Team {blue}"), Side::Blue),
                    (TeamId(red.into()), format!("Team {red}"), Side::Red),
                ],
                draft: Draft {
                    format: DraftFormat::Tournament,
                    actions: vec![
                        act(0, Side::Blue, ActionKind::Ban, "Azir"),
                        act(1, Side::Red, ActionKind::Ban, "Ahri"),
                        act(2, Side::Blue, ActionKind::Pick, "KSante"),
                        act(3, Side::Red, ActionKind::Pick, "Jinx"),
                    ],
                },
                participants: vec![
                    player("b1", Side::Blue, "KSante"),
                    player("r1", Side::Red, "Jinx"),
                ],
                winner: Some(winner),
                final_items: vec![],
                duration_s: Some(1800),
            },
            event: event.into(),
            date: date.into(),
            firsts: None,
            macros: None,
        }
    }

    #[test]
    fn map_habits_read_the_teams_own_side_in_each_game() {
        use crate::scout_macro::GameMacro;
        let invades = |blue: bool, red: bool| {
            Some([
                GameMacro {
                    level1_invade: Some(blue),
                    ..GameMacro::default()
                },
                GameMacro {
                    level1_invade: Some(red),
                    ..GameMacro::default()
                },
            ])
        };
        // C9 is blue in game 1 and red in game 2, and invades in both.
        let mut g1 = game(1, "LCS", "2026-01-01", "C9", "TL", Side::Blue);
        g1.macros = invades(true, false);
        let mut g2 = game(2, "LCS", "2026-01-02", "TL", "C9", Side::Red);
        g2.macros = invades(false, true);
        // No timeline: left out of the sample.
        let g3 = game(3, "LCS", "2026-01-03", "C9", "TL", Side::Blue);
        let c = champs();
        let v = scout_view(&[g1, g2, g3.clone()], "C9", &ScoutFilter::default(), &c).unwrap();
        let row = v
            .macro_rows
            .iter()
            .find(|r| r.label == "Level-1 invade")
            .unwrap();
        assert_eq!((row.value.as_str(), row.sample), ("100%", 2));
        assert_eq!(v.macro_note, None);

        let v = scout_view(std::slice::from_ref(&g3), "C9", &ScoutFilter::default(), &c).unwrap();
        assert!(v.macro_rows.is_empty());
        assert!(v.macro_note.is_some());

        // A filter that keeps no games: no timeline note (it would give the
        // wrong reason), like the first-objectives panel.
        let none = ScoutFilter {
            event: Some("Worlds".into()),
            ..ScoutFilter::default()
        };
        let v = scout_view(&[g3], "C9", &none, &c).unwrap();
        assert_eq!(v.games, 0);
        assert_eq!(v.macro_note, None);
    }

    fn champs() -> Champions {
        Champions::load_bundled().unwrap()
    }

    #[test]
    fn counts_picks_bans_and_bans_against_from_either_side() {
        let games = vec![
            game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue),
            game(2, "LCS", "2026-01-17", "TL", "C9", Side::Blue),
        ];
        let v = scout_view(&games, "C9", &ScoutFilter::default(), &champs()).unwrap();
        assert_eq!((v.games, v.wins, v.blue_games), (2, 1, 1));
        assert_eq!(v.team.name, "Team C9");
        assert_eq!(v.known_results, 2);
        assert!(v.most_picked.iter().all(|pick| pick.known_results == 1));
        // Blue in game 1 (picked K'Sante, banned Azir), red in game 2 (Jinx, Ahri).
        let names = |c: &[ChampionCount]| {
            c.iter()
                .map(|x| (x.name.clone(), x.count, x.share))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&v.most_picked),
            vec![("Jinx".into(), 1, 50), ("K'Sante".into(), 1, 50)]
        );
        assert_eq!(
            names(&v.most_banned),
            vec![("Ahri".into(), 1, 50), ("Azir".into(), 1, 50)]
        );
        assert_eq!(
            v.most_picked
                .iter()
                .find(|c| c.champion == "KSante")
                .unwrap()
                .wins,
            1
        );
        assert_eq!(
            v.most_picked
                .iter()
                .find(|c| c.champion == "Jinx")
                .unwrap()
                .wins,
            0
        );
        assert_eq!(v.banned_against.len(), 2);
        assert!(v.objectives.is_empty());
        assert!(v.objectives_note.is_some());
    }

    #[test]
    fn unknown_results_count_for_drafts_but_not_win_rates() {
        let mut unknown = game(3, "LCS", "2026-01-03", "C9", "TL", Side::Blue);
        unknown.record.winner = None;
        let games = [
            game(1, "LCS", "2026-01-01", "C9", "TL", Side::Blue),
            game(2, "LCS", "2026-01-02", "C9", "TL", Side::Red),
            unknown,
        ];
        let c = champs();
        let v = scout_view(&games, "C9", &ScoutFilter::default(), &c).unwrap();
        assert_eq!((v.games, v.known_results, v.wins), (3, 2, 1));
        let pick = &v.most_picked[0];
        assert_eq!((pick.count, pick.known_results, pick.wins), (3, 2, 1));
        assert_eq!(pick.share, 100);
        assert_eq!(v.most_banned[0].count, 3);
        assert_eq!(v.banned_against[0].count, 3);

        let v = scout_view(&games[2..], "C9", &ScoutFilter::default(), &c).unwrap();
        assert_eq!((v.games, v.known_results), (1, 0));
        assert_eq!(v.most_picked[0].known_results, 0);
    }

    #[test]
    fn filters_by_event_and_date_range() {
        let games = vec![
            game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue),
            game(2, "MSI", "2026-05-01", "C9", "G2", Side::Red),
            game(3, "LCS", "2026-02-01", "C9", "FLY", Side::Blue),
        ];
        let c = champs();
        let f = ScoutFilter {
            event: Some("LCS".into()),
            ..Default::default()
        };
        assert_eq!(scout_view(&games, "C9", &f, &c).unwrap().games, 2);
        let f = ScoutFilter {
            event: None,
            from: Some("2026-01-15".into()),
            to: Some("2026-03-01".into()),
        };
        assert_eq!(scout_view(&games, "C9", &f, &c).unwrap().games, 1);
        assert_eq!(events(&games), vec!["LCS", "MSI"]);
        assert!(scout_view(&games, "NOPE", &f, &c).is_none());
    }

    #[test]
    fn teams_are_listed_by_game_count_and_invalid_games_are_skipped() {
        let mut bad = game(3, "LCS", "2026-02-01", "TL", "FLY", Side::Blue);
        bad.record.game.valid = false;
        let games = vec![
            game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue),
            game(2, "LCS", "2026-01-17", "C9", "FLY", Side::Blue),
            bad,
        ];
        let t = teams(&games);
        assert_eq!(
            t.iter()
                .map(|t| (t.id.as_str(), t.games))
                .collect::<Vec<_>>(),
            vec![("C9", 2), ("FLY", 1), ("TL", 1)]
        );
    }

    #[test]
    fn first_objectives_from_a_synthetic_timeline() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let tl = Timeline {
            game: g.record.game.clone(),
            frames: vec![],
            events: vec![
                GameEvent::Kill {
                    t: 200,
                    killer: Some(PlayerId("r1".into())),
                    victim: PlayerId("b1".into()),
                    assists: vec![],
                    at: None,
                },
                GameEvent::Objective {
                    t: 330,
                    kind: Objective::Dragon("Ocean".into()),
                    side: Side::Blue,
                    player: None,
                    at: None,
                },
                GameEvent::Objective {
                    t: 900,
                    kind: Objective::Dragon("Hextech".into()),
                    side: Side::Red,
                    player: None,
                    at: None,
                },
                GameEvent::Kill {
                    t: 950,
                    killer: Some(PlayerId("b1".into())),
                    victim: PlayerId("r1".into()),
                    assists: vec![],
                    at: None,
                },
            ],
        };
        let f = first_objectives(&tl, &g.record);
        assert_eq!(
            f,
            vec![
                (ObjectiveKind::FirstBlood, 200, Side::Red),
                (ObjectiveKind::Dragon, 330, Side::Blue)
            ]
        );
        let mut with = g.clone();
        with.firsts = Some(f);
        let mut other = game(2, "LCS", "2026-01-17", "TL", "C9", Side::Red);
        other.firsts = Some(vec![(ObjectiveKind::Dragon, 450, Side::Red)]);
        let v = scout_view(&[with, other], "C9", &ScoutFilter::default(), &champs()).unwrap();
        let dragon = v
            .objectives
            .iter()
            .find(|o| o.objective == "Dragon")
            .unwrap();
        assert_eq!(
            (dragon.taken_first, dragon.sample, dragon.median.as_str()),
            (100, 2, "7:30")
        );
        let fb = v
            .objectives
            .iter()
            .find(|o| o.objective == "First blood")
            .unwrap();
        assert_eq!((fb.taken_first, fb.sample), (0, 1));
        assert!(v.objectives_note.is_none());
    }
}
