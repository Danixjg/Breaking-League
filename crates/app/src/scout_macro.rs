//! Macro scouting (specs/08-scout-macro.md): a team's early map habits from game
//! timelines. Each rule reads one frame or one event; a rule that lacks fresh
//! positions answers `None` (unknown), which is left out of the row's sample.

use crate::builds::clock;
use crate::positions::seen_at;
use crate::positions::{FRESH_S, PIT_RADIUS};
use core_model::{
    GameEvent, GameRecord, Objective, Participant, PlayerId, Role, Side, Timeline, Vec2,
};
use predict::zones::{distance, Zone, Zones};
use serde::Serialize;

/// Frame read for the jungler's start.
pub const START_T: u32 = 120;
/// Frame read for level-1 invades.
pub const INVADE_T: u32 = 60;
/// Players in the enemy jungle at [`INVADE_T`] that make an invade.
pub const INVADERS: usize = 3;
/// Frame read for lane swaps.
pub const SWAP_T: u32 = 180;
/// Ganks count until this game time (seconds).
pub const GANK_UNTIL: u32 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JungleStart {
    /// Own top-side jungle (Baron side).
    TopSide,
    /// Own bottom-side jungle (Dragon side).
    BotSide,
    /// Anywhere else at 2:00: river, enemy jungle, a lane.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GankLane {
    Top,
    Mid,
    Bot,
    River,
}

impl GankLane {
    pub const ALL: [GankLane; 4] = [GankLane::Top, GankLane::Mid, GankLane::Bot, GankLane::River];

    fn of(zone: Zone) -> Option<GankLane> {
        match zone {
            Zone::TopLane => Some(GankLane::Top),
            Zone::MidLane => Some(GankLane::Mid),
            Zone::BotLane => Some(GankLane::Bot),
            Zone::TopRiver | Zone::BotRiver => Some(GankLane::River),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            GankLane::Top => "top lane",
            GankLane::Mid => "mid lane",
            GankLane::Bot => "bot lane",
            GankLane::River => "river",
        }
    }
}

/// One team's early map habits in one game.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GameMacro {
    pub jungle_start: Option<JungleStart>,
    pub level1_invade: Option<bool>,
    /// Time and place of the jungler's first lane or river kill before [`GANK_UNTIL`].
    pub first_gank: Option<(u32, GankLane)>,
    pub lane_swap: Option<bool>,
    /// For each dragon: the team's players within [`PIT_RADIUS`] of the pit.
    pub dragon_setup: Vec<u8>,
}

/// One team in one game, as the rules read it.
struct TeamGame<'a> {
    tl: &'a Timeline,
    record: &'a GameRecord,
    side: Side,
    zones: &'a Zones,
    team: Vec<&'a Participant>,
}

impl TeamGame<'_> {
    fn with_role(&self, role: Role) -> Option<&PlayerId> {
        self.team
            .iter()
            .find(|p| p.role == Some(role))
            .map(|p| &p.player)
    }

    /// `player`'s position at the frame `t`, if alive and at most [`FRESH_S`] old.
    fn fresh(&self, t: u32, player: &PlayerId) -> Option<Vec2> {
        seen_at(self.tl, t, player, FRESH_S).map(|s| s.at)
    }

    /// Zones seen from our side: our jungle reads as Blue*Jungle for both teams.
    fn own_zone(&self, p: Vec2) -> Zone {
        self.zones.zone_of(p).relative_to(self.side)
    }

    /// The jungler's zone at [`START_T`].
    fn jungle_start(&self) -> Option<JungleStart> {
        let p = self.fresh(START_T, self.with_role(Role::Jungle)?)?;
        Some(match self.own_zone(p) {
            Zone::BlueTopJungle => JungleStart::TopSide,
            Zone::BlueBotJungle => JungleStart::BotSide,
            _ => JungleStart::Other,
        })
    }

    /// At least [`INVADERS`] players in the enemy jungle at [`INVADE_T`];
    /// unknown with fewer than [`INVADERS`] fresh positions.
    fn level1_invade(&self) -> Option<bool> {
        let zones: Vec<Zone> = self
            .team
            .iter()
            .filter_map(|p| self.fresh(INVADE_T, &p.player))
            .map(|p| self.own_zone(p))
            .collect();
        (zones.len() >= INVADERS).then(|| {
            zones
                .iter()
                .filter(|z| matches!(z, Zone::RedTopJungle | Zone::RedBotJungle))
                .count()
                >= INVADERS
        })
    }

    fn is_enemy(&self, p: &PlayerId) -> bool {
        self.record
            .participants
            .iter()
            .any(|x| &x.player == p && x.side != self.side)
    }

    /// The jungler's first kill or assist on an enemy in a lane or the river
    /// before [`GANK_UNTIL`].
    fn first_gank(&self) -> Option<(u32, GankLane)> {
        let j = self.with_role(Role::Jungle)?;
        self.tl.events.iter().find_map(|e| match e {
            GameEvent::Kill {
                t,
                killer,
                victim,
                assists,
                at: Some(at),
            } if *t <= GANK_UNTIL
                && self.is_enemy(victim)
                && (killer.as_ref() == Some(j) || assists.contains(j)) =>
            {
                GankLane::of(self.zones.zone_of(*at)).map(|lane| (*t, lane))
            }
            _ => None,
        })
    }

    /// The Bot-role player in top lane at [`SWAP_T`]; unknown outside the lanes.
    fn lane_swap(&self) -> Option<bool> {
        let p = self.fresh(SWAP_T, self.with_role(Role::Bot)?)?;
        match self.zones.zone_of(p) {
            Zone::TopLane => Some(true),
            Zone::MidLane | Zone::BotLane => Some(false),
            _ => None,
        }
    }

    /// For each dragon, our players within [`PIT_RADIUS`] of the pit at the
    /// frame before it died.
    fn dragon_setup(&self) -> Vec<u8> {
        let pit = self.zones.dragon_pit();
        self.tl
            .events
            .iter()
            .filter_map(|e| match e {
                GameEvent::Objective {
                    t,
                    kind: Objective::Dragon(_) | Objective::ElderDragon,
                    ..
                } => Some(*t / 60 * 60),
                _ => None,
            })
            .map(|frame_t| {
                let near = self
                    .team
                    .iter()
                    .filter_map(|p| self.fresh(frame_t, &p.player))
                    .filter(|p| distance(*p, pit) <= PIT_RADIUS)
                    .count();
                u8::try_from(near).unwrap_or(u8::MAX)
            })
            .collect()
    }
}

/// The habits of the team on `side` in this game.
pub fn game_macro(tl: &Timeline, record: &GameRecord, side: Side, zones: &Zones) -> GameMacro {
    let g = TeamGame {
        tl,
        record,
        side,
        zones,
        team: record
            .participants
            .iter()
            .filter(|p| p.side == side)
            .collect(),
    };
    GameMacro {
        jungle_start: g.jungle_start(),
        level1_invade: g.level1_invade(),
        first_gank: g.first_gank(),
        lane_swap: g.lane_swap(),
        dragon_setup: g.dragon_setup(),
    }
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct MacroRow {
    pub label: String,
    /// "62%", "3", "40% (median 3:45)".
    pub value: String,
    pub sample: u32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct MacroView {
    pub rows: Vec<MacroRow>,
    /// Shown when there is nothing to aggregate.
    pub note: Option<String>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn percent(part: usize, whole: usize) -> String {
    let p = if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    };
    format!("{}%", p.round())
}

fn median(mut v: Vec<u32>) -> Option<u32> {
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

/// A share row over the known values; `None` when nothing is known.
fn share_row(label: &str, known: &[bool]) -> Option<MacroRow> {
    (!known.is_empty()).then(|| MacroRow {
        label: label.into(),
        value: percent(known.iter().filter(|b| **b).count(), known.len()),
        sample: count(known.len()),
    })
}

/// One team's habits over its games (only games that have a timeline).
pub fn macro_view(games: &[&GameMacro]) -> MacroView {
    if games.is_empty() {
        return MacroView {
            rows: Vec::new(),
            note: Some(
                "Map habits need game timelines: still loading, or not provided by the data source yet."
                    .into(),
            ),
        };
    }
    let mut rows = Vec::new();

    let starts: Vec<JungleStart> = games.iter().filter_map(|g| g.jungle_start).collect();
    for (label, which) in [
        ("Jungler starts top side", JungleStart::TopSide),
        ("Jungler starts bot side", JungleStart::BotSide),
    ] {
        let known: Vec<bool> = starts.iter().map(|s| *s == which).collect();
        rows.extend(share_row(label, &known));
    }

    let invades: Vec<bool> = games.iter().filter_map(|g| g.level1_invade).collect();
    rows.extend(share_row("Level-1 invade", &invades));

    let ganks: Vec<(u32, GankLane)> = games.iter().filter_map(|g| g.first_gank).collect();
    let gank_median = median(ganks.iter().map(|(t, _)| *t).collect());
    rows.push(MacroRow {
        label: format!("First gank before {}", clock(GANK_UNTIL)),
        value: match gank_median {
            Some(t) => format!(
                "{} (median {})",
                percent(ganks.len(), games.len()),
                clock(t)
            ),
            None => percent(0, games.len()),
        },
        sample: count(games.len()),
    });
    for lane in GankLane::ALL {
        let known: Vec<bool> = ganks.iter().map(|(_, l)| *l == lane).collect();
        rows.extend(share_row(&format!("First gank: {}", lane.label()), &known));
    }

    let swaps: Vec<bool> = games.iter().filter_map(|g| g.lane_swap).collect();
    rows.extend(share_row("Early lane swap", &swaps));

    let at_dragon: Vec<u32> = games
        .iter()
        .flat_map(|g| g.dragon_setup.iter().map(|n| u32::from(*n)))
        .collect();
    let dragons = at_dragon.len();
    if let Some(m) = median(at_dragon) {
        rows.push(MacroRow {
            label: "Players at dragon (median)".into(),
            value: m.to_string(),
            sample: count(dragons),
        });
    }

    MacroView { rows, note: None }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{
        ChampionId, Draft, DraftFormat, Frame, GameId, GameRef, ObjectiveTimers, PlayerFrame,
        SeriesId, TeamId,
    };
    use predict::zones::Bounds;

    const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

    fn zones() -> Zones {
        Zones::new(Bounds::SUMMONERS_RIFT)
    }

    /// `"b"`/`"r"` + role, e.g. `"bJungle"`.
    fn id(side: Side, role: Role) -> PlayerId {
        let s = if side == Side::Blue { "b" } else { "r" };
        PlayerId(format!("{s}{role:?}"))
    }

    fn record() -> GameRecord {
        let participants = [Side::Blue, Side::Red]
            .into_iter()
            .flat_map(|side| {
                ROLES.into_iter().map(move |role| Participant {
                    player: id(side, role),
                    name: format!("{side:?} {role:?}"),
                    team: TeamId(format!("{side:?}")),
                    side,
                    champion: ChampionId("Ahri".into()),
                    role: Some(role),
                })
            })
            .collect();
        GameRecord {
            game: GameRef {
                series_id: SeriesId("s".into()),
                game_id: GameId("g".into()),
                game_number: 1,
                session: 1,
                valid: true,
            },
            patch: None,
            teams: [
                (TeamId("Blue".into()), "Blue".into(), Side::Blue),
                (TeamId("Red".into()), "Red".into(), Side::Red),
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

    fn at(player: PlayerId, pos: Vec2, age: u32, alive: bool) -> PlayerFrame {
        PlayerFrame {
            player,
            alive,
            position: Some(pos),
            position_age_s: Some(age),
            level: 1,
            xp: 0,
            net_worth: 500,
            cs: 0,
            kills: 0,
            deaths: 0,
            assists: 0,
            vision_score: 0.0,
            damage_dealt: 0,
        }
    }

    /// A fresh, alive position.
    fn seen(player: PlayerId, pos: Vec2) -> PlayerFrame {
        at(player, pos, 0, true)
    }

    fn frame(t: u32, players: Vec<PlayerFrame>) -> Frame {
        Frame {
            t,
            players,
            team_gold: [0, 0],
            objectives: ObjectiveTimers::default(),
        }
    }

    fn timeline(frames: Vec<Frame>, events: Vec<GameEvent>) -> Timeline {
        Timeline {
            game: record().game,
            frames,
            events,
        }
    }

    fn kill(
        t: u32,
        killer: PlayerId,
        victim: PlayerId,
        assists: Vec<PlayerId>,
        pos: Vec2,
    ) -> GameEvent {
        GameEvent::Kill {
            t,
            killer: Some(killer),
            victim,
            assists,
            at: Some(pos),
        }
    }

    fn of(tl: &Timeline, side: Side) -> GameMacro {
        game_macro(tl, &record(), side, &zones())
    }

    #[test]
    fn jungle_start_is_the_two_minute_zone_seen_from_the_junglers_side() {
        let z = zones();
        let tl = timeline(
            vec![frame(
                START_T,
                vec![
                    seen(id(Side::Blue, Role::Jungle), z.anchor(Zone::BlueTopJungle)),
                    // Red's top-side jungle mirrors to "own top side".
                    seen(id(Side::Red, Role::Jungle), z.anchor(Zone::RedTopJungle)),
                ],
            )],
            vec![],
        );
        assert_eq!(of(&tl, Side::Blue).jungle_start, Some(JungleStart::TopSide));
        assert_eq!(of(&tl, Side::Red).jungle_start, Some(JungleStart::TopSide));

        let tl = timeline(
            vec![frame(
                START_T,
                vec![
                    seen(id(Side::Blue, Role::Jungle), z.anchor(Zone::BlueBotJungle)),
                    seen(id(Side::Red, Role::Jungle), z.anchor(Zone::BotRiver)),
                ],
            )],
            vec![],
        );
        assert_eq!(of(&tl, Side::Blue).jungle_start, Some(JungleStart::BotSide));
        assert_eq!(of(&tl, Side::Red).jungle_start, Some(JungleStart::Other));
    }

    #[test]
    fn stale_dead_or_missing_positions_are_unknown_not_no() {
        let z = zones();
        let j = id(Side::Blue, Role::Jungle);
        let stale = timeline(
            vec![frame(
                START_T,
                vec![at(
                    j.clone(),
                    z.anchor(Zone::BlueTopJungle),
                    FRESH_S + 1,
                    true,
                )],
            )],
            vec![],
        );
        let dead = timeline(
            vec![frame(
                START_T,
                vec![at(j, z.anchor(Zone::BlueTopJungle), 0, false)],
            )],
            vec![],
        );
        let empty = timeline(vec![], vec![]);
        for tl in [&stale, &dead, &empty] {
            let m = of(tl, Side::Blue);
            assert_eq!(m.jungle_start, None);
            assert_eq!(m.level1_invade, None);
            assert_eq!(m.lane_swap, None);
        }
    }

    #[test]
    fn a_level_one_invade_needs_three_players_in_the_enemy_jungle() {
        let z = zones();
        let blue = |roles: &[Role], zone: Zone| {
            roles
                .iter()
                .map(|r| seen(id(Side::Blue, *r), z.anchor(zone)))
                .collect::<Vec<_>>()
        };
        let mut players = blue(
            &[Role::Jungle, Role::Mid, Role::Support],
            Zone::RedBotJungle,
        );
        players.extend(blue(&[Role::Top, Role::Bot], Zone::BlueBase));
        let invade = timeline(vec![frame(INVADE_T, players)], vec![]);
        assert_eq!(of(&invade, Side::Blue).level1_invade, Some(true));

        let mut players = blue(&[Role::Jungle, Role::Mid], Zone::RedTopJungle);
        players.extend(blue(
            &[Role::Top, Role::Bot, Role::Support],
            Zone::BlueBotJungle,
        ));
        let no_invade = timeline(vec![frame(INVADE_T, players)], vec![]);
        assert_eq!(of(&no_invade, Side::Blue).level1_invade, Some(false));

        // Two known positions can't tell.
        let few = timeline(
            vec![frame(
                INVADE_T,
                blue(&[Role::Jungle, Role::Mid], Zone::RedTopJungle),
            )],
            vec![],
        );
        assert_eq!(of(&few, Side::Blue).level1_invade, None);
    }

    #[test]
    fn the_first_gank_is_the_junglers_first_lane_kill_before_eight_minutes() {
        let z = zones();
        let bj = id(Side::Blue, Role::Jungle);
        let tl = timeline(
            vec![],
            vec![
                // A jungle skirmish isn't a gank.
                kill(
                    150,
                    bj.clone(),
                    id(Side::Red, Role::Jungle),
                    vec![],
                    z.anchor(Zone::RedTopJungle),
                ),
                // A lane kill without the jungler isn't one either.
                kill(
                    200,
                    id(Side::Blue, Role::Mid),
                    id(Side::Red, Role::Mid),
                    vec![],
                    z.anchor(Zone::MidLane),
                ),
                // The jungler assists in bot lane: the first gank.
                kill(
                    225,
                    id(Side::Blue, Role::Bot),
                    id(Side::Red, Role::Bot),
                    vec![bj.clone()],
                    z.anchor(Zone::BotLane),
                ),
                kill(
                    300,
                    bj.clone(),
                    id(Side::Red, Role::Top),
                    vec![],
                    z.anchor(Zone::TopLane),
                ),
            ],
        );
        assert_eq!(of(&tl, Side::Blue).first_gank, Some((225, GankLane::Bot)));
        // Red's jungler took part in none of them.
        assert_eq!(of(&tl, Side::Red).first_gank, None);

        let late = timeline(
            vec![],
            vec![kill(
                GANK_UNTIL + 1,
                bj,
                id(Side::Red, Role::Top),
                vec![],
                z.anchor(Zone::TopLane),
            )],
        );
        assert_eq!(of(&late, Side::Blue).first_gank, None);
    }

    #[test]
    fn a_lane_swap_is_the_bot_laner_in_top_lane_at_three_minutes() {
        let z = zones();
        let tl = timeline(
            vec![frame(
                SWAP_T,
                vec![
                    seen(id(Side::Blue, Role::Bot), z.anchor(Zone::TopLane)),
                    seen(id(Side::Red, Role::Bot), z.anchor(Zone::BotLane)),
                ],
            )],
            vec![],
        );
        assert_eq!(of(&tl, Side::Blue).lane_swap, Some(true));
        assert_eq!(of(&tl, Side::Red).lane_swap, Some(false));
    }

    #[test]
    fn dragon_setup_counts_the_team_near_the_pit_at_the_frame_before() {
        let z = zones();
        let pit = z.dragon_pit();
        let near = |dx: f32| Vec2 {
            x: pit.x + dx,
            y: pit.y,
        };
        let tl = timeline(
            vec![frame(
                600,
                vec![
                    seen(id(Side::Blue, Role::Jungle), near(0.0)),
                    seen(id(Side::Blue, Role::Bot), near(500.0)),
                    seen(id(Side::Blue, Role::Support), near(-1500.0)),
                    seen(id(Side::Blue, Role::Top), z.anchor(Zone::TopLane)),
                    seen(id(Side::Red, Role::Jungle), near(100.0)),
                ],
            )],
            vec![GameEvent::Objective {
                t: 645,
                kind: Objective::Dragon("Ocean".into()),
                side: Side::Red,
                player: Some(id(Side::Red, Role::Jungle)),
                at: Some(pit),
            }],
        );
        assert_eq!(of(&tl, Side::Blue).dragon_setup, vec![3]);
        assert_eq!(of(&tl, Side::Red).dragon_setup, vec![1]);
    }

    fn row<'a>(v: &'a MacroView, label: &str) -> &'a MacroRow {
        v.rows
            .iter()
            .find(|r| r.label == label)
            .unwrap_or_else(|| panic!("no row {label:?} in {:?}", v.rows))
    }

    #[test]
    fn the_view_shares_known_values_and_shows_sample_sizes() {
        let games = [
            GameMacro {
                jungle_start: Some(JungleStart::TopSide),
                level1_invade: Some(true),
                first_gank: Some((200, GankLane::Bot)),
                lane_swap: Some(false),
                dragon_setup: vec![4, 5],
            },
            GameMacro {
                jungle_start: Some(JungleStart::TopSide),
                level1_invade: Some(false),
                first_gank: Some((300, GankLane::Top)),
                lane_swap: None,
                dragon_setup: vec![3],
            },
            GameMacro {
                jungle_start: Some(JungleStart::BotSide),
                level1_invade: None,
                first_gank: None,
                lane_swap: Some(true),
                dragon_setup: vec![],
            },
            GameMacro::default(),
        ];
        let v = macro_view(&games.iter().collect::<Vec<_>>());
        assert_eq!(v.note, None);
        let r = |label| {
            let x = row(&v, label);
            (x.value.as_str(), x.sample)
        };
        assert_eq!(r("Jungler starts top side"), ("67%", 3));
        assert_eq!(r("Jungler starts bot side"), ("33%", 3));
        assert_eq!(r("Level-1 invade"), ("50%", 2));
        assert_eq!(r("First gank before 8:00"), ("50% (median 5:00)", 4));
        assert_eq!(r("First gank: bot lane"), ("50%", 2));
        assert_eq!(r("First gank: top lane"), ("50%", 2));
        assert_eq!(r("First gank: mid lane"), ("0%", 2));
        assert_eq!(r("Early lane swap"), ("50%", 2));
        assert_eq!(r("Players at dragon (median)"), ("4", 3));
    }

    #[test]
    fn rows_without_any_known_value_are_left_out() {
        let v = macro_view(&[&GameMacro::default()]);
        let labels: Vec<_> = v.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, vec!["First gank before 8:00"]);
        assert_eq!(v.rows[0].value, "0%");
    }

    #[test]
    fn no_timelines_means_a_note_and_no_rows() {
        let v = macro_view(&[]);
        assert!(v.rows.is_empty());
        assert!(v.note.is_some());
    }
}
