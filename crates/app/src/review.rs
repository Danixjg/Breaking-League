//! Review screen view models: the game picker (event → series → game), the
//! timeline with moment markers, and the minimap at one moment (portraits,
//! events, predicted and actual arrows for the focused player).

use crate::builds::clock;
use crate::scout::ScoutGame;
use core_model::{
    GameEvent, GameRecord, GameRef, MacroAction, Moment, Objective, PlayerId, Prediction, Role,
    Side, Timeline, Vec2,
};
use lesson::PredictSource;
use serde::Serialize;
use video::geometry::ArrowStyle;
use video::overlay::MapArrow;
use video::scene::{portraits_at, Portrait};

// ---- Game picker ----

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct GameChoice {
    pub game: GameRef,
    /// "Game 2"
    pub label: String,
    pub winner: Option<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SeriesChoice {
    pub series_id: String,
    /// "Cloud9 vs Team Liquid"
    pub title: String,
    pub date: String,
    pub games: Vec<GameChoice>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct EventChoice {
    pub event: String,
    pub series: Vec<SeriesChoice>,
}

/// Valid games grouped by event, then series (both in data order).
pub fn game_tree(games: &[ScoutGame]) -> Vec<EventChoice> {
    let mut out: Vec<EventChoice> = Vec::new();
    for g in games.iter().filter(|g| g.record.game.valid) {
        let r = &g.record;
        let event = match out.iter_mut().position(|e| e.event == g.event) {
            Some(i) => &mut out[i],
            None => {
                out.push(EventChoice {
                    event: g.event.clone(),
                    series: Vec::new(),
                });
                let last = out.len() - 1;
                &mut out[last]
            }
        };
        let sid = &r.game.series_id.0;
        let series = match event.series.iter().position(|s| &s.series_id == sid) {
            Some(i) => &mut event.series[i],
            None => {
                event.series.push(SeriesChoice {
                    series_id: sid.clone(),
                    title: format!("{} vs {}", r.teams[0].1, r.teams[1].1),
                    date: g.date.clone(),
                    games: Vec::new(),
                });
                let last = event.series.len() - 1;
                &mut event.series[last]
            }
        };
        series.games.push(GameChoice {
            game: r.game.clone(),
            label: format!("Game {}", r.game.game_number),
            winner: r
                .winner
                .and_then(|w| r.teams.iter().find(|t| t.2 == w))
                .map(|t| t.1.clone()),
        });
    }
    out
}

/// What the Review screen needs before a game is chosen.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ReviewIndex {
    pub status: crate::games::GamesStatus,
    pub events: Vec<EventChoice>,
    /// Cached Data Dragon `map11.png` (a file path for `convertFileSrc`), once downloaded.
    pub minimap: Option<String>,
}

// ---- One loaded game ----

/// A game opened on the Review screen: its record, timeline and moments.
pub struct LoadedGame {
    pub record: GameRecord,
    pub timeline: Timeline,
    pub moments: Vec<Moment>,
}

/// Where the timeline of a game comes from (GRID in the app, fixtures in tests).
pub type TimelineFn<'a> = dyn Fn(&GameRef) -> Result<Timeline, String> + 'a;

/// Find the game among the loaded records, read its timeline and detect moments.
pub fn load_game(
    games: &[ScoutGame],
    game: &GameRef,
    timeline: &TimelineFn<'_>,
) -> Result<LoadedGame, String> {
    let record = games
        .iter()
        .map(|g| &g.record)
        .find(|r| &r.game == game)
        .cloned()
        .ok_or_else(|| "That game isn't in the loaded data.".to_string())?;
    let timeline = timeline(game)?;
    let moments = moments::detect(&timeline, &record, &moments::ReviewConfig::default());
    Ok(LoadedGame {
        record,
        timeline,
        moments,
    })
}

/// The GRID timeline. Errors are shown as they are (the adapter's messages say
/// what's missing, e.g. while timelines aren't implemented yet).
pub fn grid_timeline(data_dir: &std::path::Path, game: &GameRef) -> Result<Timeline, String> {
    use core_model::MatchSource;
    let source = grid_adapter::GridSource::new(data_dir).map_err(|e| e.to_string())?;
    source
        .timeline(game)
        .map_err(|e| format!("Couldn't read this game's timeline: {e}"))
}

/// Events of the open game the user can pick as video sync anchors (game
/// start, first blood, first tower, first dragon, pauses).
pub fn sync_candidates(game: &LoadedGame) -> Vec<video::calibration::AnchorCandidate> {
    video::calibration::candidates(&game.timeline)
}

// ---- Timeline and moments ----

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PlayerChip {
    pub player: String,
    pub name: String,
    pub champion: String,
    pub side: Side,
    pub role: Option<Role>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct TagView {
    pub code: String,
    pub title: String,
    pub detail: String,
    pub side: Side,
    /// 1 (minor) to 5 (major), from `lesson::severity`: colours the marker.
    pub severity: u32,
    pub players: Vec<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct MomentMarker {
    pub t: u32,
    pub clock: String,
    pub window: (u32, u32),
    /// What happened, e.g. "Dragon (Ocean) · Red".
    pub title: String,
    /// Position on the timeline bar, 0–100.
    pub left: f32,
    /// Highest tag severity (0 without tags).
    pub severity: u32,
    pub tags: Vec<TagView>,
    pub focus: Vec<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ReviewGame {
    pub game: GameRef,
    pub title: String,
    pub duration: u32,
    pub players: Vec<PlayerChip>,
    pub moments: Vec<MomentMarker>,
}

fn name_of(rec: &GameRecord, p: &PlayerId) -> String {
    rec.participants
        .iter()
        .find(|x| &x.player == p)
        .map_or_else(|| p.0.clone(), |x| x.name.clone())
}

fn objective_label(o: &Objective) -> String {
    match o {
        Objective::Dragon(kind) => format!("Dragon ({kind})"),
        Objective::ElderDragon => "Elder Dragon".into(),
        Objective::Baron => "Baron".into(),
        Objective::RiftHerald => "Rift Herald".into(),
        Objective::VoidGrub => "Void grubs".into(),
        Objective::Atakhan(kind) => format!("Atakhan ({kind})"),
        Objective::Scuttle => "Scuttle crab".into(),
        Objective::Tower => "Tower".into(),
        Objective::TurretPlate => "Turret plate".into(),
        Objective::Inhibitor => "Inhibitor".into(),
        Objective::Nexus => "Nexus".into(),
    }
}

/// One line for an event, with player names.
pub fn event_label(e: &GameEvent, rec: &GameRecord) -> String {
    match e {
        GameEvent::Kill { killer, victim, .. } => match killer {
            Some(k) => format!("{} killed {}", name_of(rec, k), name_of(rec, victim)),
            None => format!("{} died", name_of(rec, victim)),
        },
        GameEvent::Objective { kind, side, .. } => format!("{} · {side:?}", objective_label(kind)),
        GameEvent::ItemPurchased { player, .. } => {
            format!("{} bought an item", name_of(rec, player))
        }
        GameEvent::ItemUndone { player, .. } => {
            format!("{} undid a purchase", name_of(rec, player))
        }
        GameEvent::Paused { .. } => "Game paused".into(),
        GameEvent::Resumed { .. } => "Game resumed".into(),
    }
}

fn tag_view(t: &core_model::Tag, rec: &GameRecord) -> TagView {
    TagView {
        code: t.code.clone(),
        title: lesson::tag_title(&t.code),
        detail: t.detail.clone(),
        side: t.side,
        severity: lesson::severity(&t.code),
        players: t.players.iter().map(|p| name_of(rec, p)).collect(),
    }
}

/// Game length: the record's duration, else the last frame or event.
fn duration(tl: &Timeline, rec: &GameRecord) -> u32 {
    rec.duration_s
        .or_else(|| tl.frames.last().map(|f| f.t))
        .unwrap_or(0)
        .max(tl.events.last().map_or(0, GameEvent::t))
        .max(1)
}

pub fn review_game(tl: &Timeline, rec: &GameRecord, moments: &[Moment]) -> ReviewGame {
    let length = duration(tl, rec);
    ReviewGame {
        game: rec.game.clone(),
        title: format!(
            "{} vs {} · Game {}",
            rec.teams[0].1, rec.teams[1].1, rec.game.game_number
        ),
        duration: length,
        players: rec
            .participants
            .iter()
            .map(|p| PlayerChip {
                player: p.player.0.clone(),
                name: p.name.clone(),
                champion: p.champion.0.clone(),
                side: p.side,
                role: p.role,
            })
            .collect(),
        moments: moments
            .iter()
            .map(|m| {
                let tags: Vec<TagView> = m.tags.iter().map(|t| tag_view(t, rec)).collect();
                MomentMarker {
                    t: m.t,
                    clock: clock(m.t),
                    window: m.window,
                    title: event_label(&m.trigger, rec),
                    left: (m.t as f32 / length as f32 * 100.0).clamp(0.0, 100.0),
                    severity: tags.iter().map(|t| t.severity).max().unwrap_or(0),
                    tags,
                    focus: m.focus.iter().map(|p| p.0.clone()).collect(),
                }
            })
            .collect(),
    }
}

// ---- Minimap at one moment ----

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct EventMark {
    pub t: u32,
    pub label: String,
    pub at: Vec2,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ActionOdds {
    pub action: MacroAction,
    /// Percent.
    pub pct: i32,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct FrameView {
    pub t: u32,
    pub clock: String,
    pub portraits: Vec<Portrait>,
    pub events: Vec<EventMark>,
    /// Predicted (dashed) and actual (solid) arrows for the focused player.
    pub arrows: Vec<MapArrow>,
    /// What pros did here, most likely first (top 3).
    pub predicted: Vec<ActionOdds>,
    /// "Played for the objective" — what the player did in the next minute.
    pub actual: Option<String>,
    /// Why there are no arrows, when there aren't.
    pub note: Option<String>,
}

/// `predict_at`: what pros did in this player's place at `t` (every action,
/// most likely first) and what the player did in the next minute.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PredictionView {
    pub t: u32,
    pub player: String,
    pub odds: Vec<ActionOdds>,
    /// Where pros went (map units), when the model gives a target.
    pub target: Option<Vec2>,
    /// "Kept farming".
    pub actual: Option<String>,
    /// Where the player went (map units).
    pub actual_at: Option<Vec2>,
}

fn odds(p: &Prediction, n: usize) -> Vec<ActionOdds> {
    p.probs
        .iter()
        .take(n)
        .map(|(a, pr)| ActionOdds {
            action: *a,
            pct: (pr * 100.0).round() as i32,
        })
        .collect()
}

/// The prediction for `player` at `t`; `None` when no model is loaded.
pub fn prediction_view(
    tl: &Timeline,
    rec: &GameRecord,
    player: &PlayerId,
    t: u32,
    predictor: &dyn PredictSource,
) -> Option<PredictionView> {
    let p = predictor.predict(tl, rec, player, t)?;
    let actual = predictor.actual(tl, rec, player, t);
    Some(PredictionView {
        t,
        player: player.0.clone(),
        odds: odds(&p, p.probs.len()),
        target: p.target,
        actual: actual.map(|(a, _)| capitalise(lesson::action_phrase(a))),
        actual_at: actual.and_then(|(_, at)| at),
    })
}

/// Events with a position within ±`radius` seconds of `t`.
const EVENT_RADIUS_S: u32 = 30;

/// The minimap at `t`: everyone's portrait, nearby events, and, for `focus`,
/// arrows from where they stood to where pros went (dashed) and where they went
/// (solid).
pub fn frame_view(
    tl: &Timeline,
    rec: &GameRecord,
    t: u32,
    focus: Option<&PlayerId>,
    predictor: &dyn PredictSource,
) -> FrameView {
    let nobody = PlayerId(String::new());
    let portraits = portraits_at(tl, rec, t, focus.unwrap_or(&nobody));
    let events = tl
        .events
        .iter()
        .filter(|e| e.t().abs_diff(t) <= EVENT_RADIUS_S)
        .filter_map(|e| {
            let at = match e {
                GameEvent::Kill { at, .. } | GameEvent::Objective { at, .. } => *at,
                _ => None,
            }?;
            Some(EventMark {
                t: e.t(),
                label: format!("{} {}", clock(e.t()), event_label(e, rec)),
                at,
            })
        })
        .collect();
    let mut view = FrameView {
        t,
        clock: clock(t),
        portraits,
        events,
        arrows: Vec::new(),
        predicted: Vec::new(),
        actual: None,
        note: None,
    };
    let Some(focus) = focus else {
        view.note = Some("Pick a player to see predicted and actual arrows.".into());
        return view;
    };
    let from = view
        .portraits
        .iter()
        .find(|p| &p.player == focus)
        .map(|p| p.at);
    let prediction: Option<Prediction> = predictor.predict(tl, rec, focus, t);
    let actual = predictor.actual(tl, rec, focus, t);
    if let Some(p) = &prediction {
        view.predicted = odds(p, 3);
    }
    view.actual = actual.map(|(a, _)| capitalise(lesson::action_phrase(a)));
    if let Some(from) = from {
        if let Some(to) = prediction.as_ref().and_then(|p| p.target) {
            view.arrows.push(MapArrow {
                from,
                to,
                style: ArrowStyle::Dashed,
            });
        }
        if let Some(to) = actual.and_then(|(_, at)| at) {
            view.arrows.push(MapArrow {
                from,
                to,
                style: ArrowStyle::Solid,
            });
        }
    }
    if view.arrows.is_empty() {
        view.note = Some(if prediction.is_none() && actual.is_none() {
            "No prediction model loaded (see Settings).".into()
        } else if from.is_none() {
            "This player's position isn't known at this moment.".into()
        } else {
            "No target to draw for this moment.".into()
        });
    }
    view
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// `predict::Predictor` as the lesson crate's prediction source.
pub struct ModelPredictions<'a>(pub &'a predict::Predictor);

impl PredictSource for ModelPredictions<'_> {
    fn predict(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<Prediction> {
        let p = self.0.predict(tl, rec, player, t);
        (!p.probs.is_empty()).then_some(p)
    }

    fn actual(
        &self,
        tl: &Timeline,
        rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<(MacroAction, Option<Vec2>)> {
        self.0.actual(tl, rec, player, t)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::scout::tests::game;
    use core_model::{Frame, ObjectiveTimers, PlayerFrame, Tag};
    use lesson::NoPredictions;
    use video::geometry::{MapBounds, MapTransform, Rect};

    fn pf(p: &str, x: f32, y: f32) -> PlayerFrame {
        PlayerFrame {
            player: PlayerId(p.into()),
            alive: true,
            position: Some(Vec2 { x, y }),
            position_age_s: Some(0),
            level: 6,
            xp: 0,
            net_worth: 3000,
            cs: 50,
            kills: 0,
            deaths: 0,
            assists: 0,
            vision_score: 0.0,
            damage_dealt: 0,
        }
    }

    fn timeline(g: &ScoutGame) -> Timeline {
        Timeline {
            game: g.record.game.clone(),
            frames: vec![Frame {
                t: 600,
                players: vec![pf("b1", 5000.0, 6000.0), pf("r1", 9000.0, 4000.0)],
                team_gold: [10000, 9000],
                objectives: ObjectiveTimers::default(),
            }],
            events: vec![
                GameEvent::Kill {
                    t: 590,
                    killer: Some(PlayerId("r1".into())),
                    victim: PlayerId("b1".into()),
                    assists: vec![],
                    at: Some(Vec2 {
                        x: 7000.0,
                        y: 7000.0,
                    }),
                },
                GameEvent::Objective {
                    t: 660,
                    kind: Objective::Dragon("Ocean".into()),
                    side: Side::Red,
                    player: None,
                    at: None,
                },
            ],
        }
    }

    /// Fixed answers, like a trained model would give.
    struct Fake;
    impl PredictSource for Fake {
        fn predict(
            &self,
            _: &Timeline,
            _: &GameRecord,
            p: &PlayerId,
            t: u32,
        ) -> Option<Prediction> {
            Some(Prediction {
                player: p.clone(),
                t,
                probs: vec![
                    (MacroAction::Objective, 0.62),
                    (MacroAction::Farm, 0.25),
                    (MacroAction::Fight, 0.1),
                    (MacroAction::Vision, 0.03),
                ],
                target: Some(Vec2 {
                    x: 9866.0,
                    y: 4414.0,
                }),
            })
        }
        fn actual(
            &self,
            _: &Timeline,
            _: &GameRecord,
            _: &PlayerId,
            _: u32,
        ) -> Option<(MacroAction, Option<Vec2>)> {
            Some((
                MacroAction::Farm,
                Some(Vec2 {
                    x: 3000.0,
                    y: 11000.0,
                }),
            ))
        }
    }

    #[test]
    fn loading_a_game_finds_its_record_reads_the_timeline_and_detects_moments() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let games = vec![g.clone()];
        let loaded = load_game(&games, &g.record.game, &|_| Ok(timeline(&g))).unwrap();
        assert_eq!(loaded.record, g.record);
        assert_eq!(loaded.timeline.frames.len(), 1);
        assert!(loaded.moments.iter().all(|m| m.game == g.record.game));

        let other = game(2, "LCS", "2026-01-11", "C9", "TL", Side::Blue);
        let err = load_game(&games, &other.record.game, &|_| Ok(timeline(&g))).err();
        assert_eq!(err.as_deref(), Some("That game isn't in the loaded data."));
        let err = load_game(&games, &g.record.game, &|_| Err("no timeline".into())).err();
        assert_eq!(err.as_deref(), Some("no timeline"));
    }

    #[test]
    fn sync_candidates_come_from_the_open_games_timeline() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let loaded = load_game(std::slice::from_ref(&g), &g.record.game, &|_| {
            Ok(timeline(&g))
        })
        .unwrap();
        let c = sync_candidates(&loaded);
        // Game start, then the first blood at 9:50 from the synthetic timeline.
        assert_eq!(c[0].game_t, 0);
        assert!(c.iter().any(|c| c.game_t == 590), "{c:?}");
    }

    #[test]
    fn games_are_grouped_by_event_then_series() {
        let mut g2 = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Red);
        g2.record.game.game_number = 2;
        let mut bad = game(3, "LCS", "2026-01-11", "C9", "FLY", Side::Red);
        bad.record.game.valid = false;
        let games = vec![
            game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue),
            g2,
            game(2, "MSI", "2026-05-01", "G2", "C9", Side::Blue),
            bad,
        ];
        let tree = game_tree(&games);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].event, "LCS");
        assert_eq!(tree[0].series.len(), 1);
        let s = &tree[0].series[0];
        assert_eq!(
            (s.title.as_str(), s.date.as_str()),
            ("Team C9 vs Team TL", "2026-01-10")
        );
        assert_eq!(
            s.games
                .iter()
                .map(|g| (g.label.as_str(), g.winner.as_deref()))
                .collect::<Vec<_>>(),
            vec![("Game 1", Some("Team C9")), ("Game 2", Some("Team TL"))]
        );
        assert_eq!(tree[1].series[0].title, "Team G2 vs Team C9");
    }

    #[test]
    fn moments_become_markers_along_the_game() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let tl = timeline(&g);
        let m = Moment {
            game: g.record.game.clone(),
            t: 660,
            window: (600, 690),
            trigger: tl.events[1].clone(),
            tags: vec![Tag {
                code: "DIED_BEFORE_OBJECTIVE".into(),
                side: Side::Blue,
                players: vec![PlayerId("b1".into())],
                detail: "Died 70 s before Dragon".into(),
            }],
            focus: vec![PlayerId("b1".into())],
        };
        let v = review_game(&tl, &g.record, &[m]);
        assert_eq!(v.title, "Team C9 vs Team TL · Game 1");
        assert_eq!(v.duration, 1800);
        assert_eq!(v.players.len(), 2);
        let mk = &v.moments[0];
        assert_eq!(
            (mk.clock.as_str(), mk.title.as_str()),
            ("11:00", "Dragon (Ocean) · Red")
        );
        assert!((mk.left - 36.666).abs() < 0.01);
        assert_eq!(mk.tags[0].title, "Died before an objective");
        assert_eq!(mk.tags[0].players, vec!["b1"]);
        assert!(mk.severity >= 1);
        assert_eq!(mk.severity, mk.tags[0].severity);
    }

    /// Snapshot of one review moment's arrows: both start at the focus
    /// player's position; dashed to the predicted target, solid to the actual.
    #[test]
    fn arrow_endpoints_snapshot() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let tl = timeline(&g);
        let v = frame_view(&tl, &g.record, 600, Some(&PlayerId("b1".into())), &Fake);
        let snap: Vec<String> = v
            .arrows
            .iter()
            .map(|a| {
                format!(
                    "{:?} ({}, {}) -> ({}, {})",
                    a.style, a.from.x, a.from.y, a.to.x, a.to.y
                )
            })
            .collect();
        assert_eq!(
            snap,
            vec![
                "Dashed (5000, 6000) -> (9866, 4414)",
                "Solid (5000, 6000) -> (3000, 11000)"
            ]
        );
        assert_eq!(
            v.predicted
                .iter()
                .map(|o| (o.action, o.pct))
                .collect::<Vec<_>>(),
            vec![
                (MacroAction::Objective, 62),
                (MacroAction::Farm, 25),
                (MacroAction::Fight, 10)
            ]
        );
        assert_eq!(v.actual.as_deref(), Some("Kept farming"));
        assert!(v.note.is_none());
        let focus: Vec<_> = v.portraits.iter().filter(|p| p.focus).collect();
        assert_eq!(focus.len(), 1);
        // The kill 10 s earlier has a position; the dragon a minute later doesn't.
        assert_eq!(v.events.len(), 1);
        assert_eq!(v.events[0].label, "9:50 r1 killed b1");
    }

    #[test]
    fn predict_at_gives_every_action_the_target_and_what_happened() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let tl = timeline(&g);
        let b1 = PlayerId("b1".into());
        let v = prediction_view(&tl, &g.record, &b1, 600, &Fake).unwrap();
        assert_eq!((v.t, v.player.as_str()), (600, "b1"));
        assert_eq!(
            v.odds.iter().map(|o| o.pct).collect::<Vec<_>>(),
            vec![62, 25, 10, 3]
        );
        assert_eq!(v.target.map(|p| (p.x, p.y)), Some((9866.0, 4414.0)));
        assert_eq!(v.actual.as_deref(), Some("Kept farming"));
        assert_eq!(v.actual_at.map(|p| (p.x, p.y)), Some((3000.0, 11000.0)));
        assert!(prediction_view(&tl, &g.record, &b1, 600, &NoPredictions).is_none());
    }

    #[test]
    fn without_a_model_or_focus_the_minimap_explains_the_missing_arrows() {
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let tl = timeline(&g);
        let v = frame_view(&tl, &g.record, 600, None, &Fake);
        assert!(v.arrows.is_empty() && v.note.unwrap().starts_with("Pick a player"));
        assert_eq!(v.portraits.len(), 2);
        let v = frame_view(
            &tl,
            &g.record,
            600,
            Some(&PlayerId("b1".into())),
            &NoPredictions,
        );
        assert!(v.arrows.is_empty() && v.note.unwrap().contains("No prediction model"));
    }

    /// Map units ↔ minimap pixels round-trip at the corners and the centre.
    #[test]
    fn minimap_coordinates_round_trip() {
        let bounds = MapBounds::grid_seen();
        let px = Rect::new(0.0, 0.0, 320.0, 320.0);
        let t = MapTransform::new(bounds, px).unwrap();
        let (lo, hi) = (bounds.min, bounds.max);
        let mid = Vec2 {
            x: (lo.x + hi.x) / 2.0,
            y: (lo.y + hi.y) / 2.0,
        };
        for p in [
            lo,
            hi,
            Vec2 { x: lo.x, y: hi.y },
            Vec2 { x: hi.x, y: lo.y },
            mid,
        ] {
            let back = t.to_map(t.to_px(p));
            assert!(
                (back.x - p.x).abs() < 0.5 && (back.y - p.y).abs() < 0.5,
                "{p:?} -> {back:?}"
            );
        }
        // North is up: the map's top-left corner (min x, max y) is pixel (0, 0).
        let top_left = t.to_px(Vec2 { x: lo.x, y: hi.y });
        assert!(
            top_left.x.abs() < 1e-6 && top_left.y.abs() < 1e-6,
            "{top_left:?}"
        );
        let centre = t.to_px(mid);
        assert!((centre.x - 160.0).abs() < 1e-3 && (centre.y - 160.0).abs() < 1e-3);
    }
}
