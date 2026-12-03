//! Synthetic game for lesson tests. Every value is invented (no GRID data).
#![allow(dead_code)]

use core_model::*;
use lesson::PredictSource;

pub fn pid(s: &str) -> PlayerId {
    PlayerId(s.into())
}

pub fn game() -> GameRef {
    GameRef {
        series_id: SeriesId("synthetic".into()),
        game_id: GameId("synthetic-1".into()),
        game_number: 1,
        session: 1,
        valid: true,
    }
}

/// Blue: b1..b5, Red: r1..r5. b2 is the focus player in most tests ("Jinx").
pub fn record() -> GameRecord {
    let mut participants = Vec::new();
    let champs = ["Garen", "Jinx", "Ahri", "LeeSin", "Thresh"];
    for (i, c) in champs.iter().enumerate() {
        participants.push(Participant {
            player: pid(&format!("b{}", i + 1)),
            name: format!("Blue{}", i + 1),
            team: TeamId("tb".into()),
            side: Side::Blue,
            champion: ChampionId((*c).into()),
            role: None,
        });
        participants.push(Participant {
            player: pid(&format!("r{}", i + 1)),
            name: format!("Red{}", i + 1),
            team: TeamId("tr".into()),
            side: Side::Red,
            champion: ChampionId(format!("{c}Red")),
            role: None,
        });
    }
    GameRecord {
        game: game(),
        patch: Some("16.23".into()),
        teams: [
            (TeamId("tb".into()), "Blue Wolves".into(), Side::Blue),
            (TeamId("tr".into()), "Red Herons".into(), Side::Red),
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

/// Frames every 60 s to 30:00. Blue gold leads by `lead(t)`.
pub fn timeline() -> Timeline {
    let lead = |t: u32| -> i64 {
        match t {
            0..=599 => 0,
            600..=899 => 3000, // Blue snowballs from 10:00 to 15:00…
            _ => -1000,        // …then throws.
        }
    };
    let frames = (0..=30)
        .map(|m| {
            let t = m * 60;
            let base: u32 = 2500 * 5 + t * 20;
            let l = lead(t);
            Frame {
                t,
                players: record()
                    .participants
                    .iter()
                    .map(|p| PlayerFrame {
                        player: p.player.clone(),
                        alive: true,
                        position: Some(Vec2 {
                            x: 7000.0,
                            y: 7000.0,
                        }),
                        position_age_s: Some(1),
                        level: 1,
                        xp: 0,
                        net_worth: 500,
                        cs: 0,
                        kills: 0,
                        deaths: 0,
                        assists: 0,
                        vision_score: 0.0,
                        damage_dealt: 0,
                    })
                    .collect(),
                team_gold: [
                    (i64::from(base) + l.max(0)) as u32,
                    (i64::from(base) - l.min(0)) as u32,
                ],
                objectives: ObjectiveTimers::default(),
            }
        })
        .collect();
    Timeline {
        game: game(),
        frames,
        events: vec![],
    }
}

pub fn kill(t: u32, killer: &str, victim: &str) -> GameEvent {
    GameEvent::Kill {
        t,
        killer: Some(pid(killer)),
        victim: pid(victim),
        assists: vec![],
        at: Some(Vec2 {
            x: 5000.0,
            y: 5000.0,
        }),
    }
}

pub fn tag(code: &str, side: Side, players: &[&str], detail: &str) -> Tag {
    Tag {
        code: code.into(),
        side,
        players: players.iter().map(|p| pid(p)).collect(),
        detail: detail.into(),
    }
}

pub fn moment(t: u32, trigger: GameEvent, tags: Vec<Tag>, focus: &[&str]) -> Moment {
    Moment {
        game: game(),
        t,
        window: (t.saturating_sub(45), t + 15),
        trigger,
        tags,
        focus: focus.iter().map(|p| pid(p)).collect(),
    }
}

/// Moments at 3:00 … 25:00; the focus player b2 is in five of them.
pub fn moments() -> Vec<Moment> {
    vec![
        // b2 not involved.
        moment(
            180,
            kill(180, "r1", "b1"),
            vec![tag(
                "ISOLATED_DEATH",
                Side::Blue,
                &["b1"],
                "Blue1 died 5,200 units from the nearest teammate.",
            )],
            &["b1", "r1"],
        ),
        // b2 in focus, low severity.
        moment(300, kill(300, "b2", "r2"), vec![], &["b2", "r2"]),
        // b2 named by a tag only.
        moment(
            420,
            GameEvent::Objective {
                t: 420,
                kind: Objective::Dragon("Ocean".into()),
                side: Side::Red,
                player: Some(pid("r4")),
                at: Some(Vec2 {
                    x: 9800.0,
                    y: 4400.0,
                }),
            },
            vec![tag(
                "DIED_BEFORE_OBJECTIVE",
                Side::Blue,
                &["b2"],
                "Ocean Dragon taken 18 s after Blue2 died, 3 of 5 alive.",
            )],
            &["r4"],
        ),
        // b2 in focus, big gold swing (window spans the 15:00 throw).
        moment(
            905,
            kill(905, "r3", "b2"),
            vec![tag(
                "THROW_AFTER_LEAD",
                Side::Blue,
                &["b2", "b3"],
                "Blue led by 3,000 gold and lost a fight worth 4,000.",
            )],
            &["b2", "b3", "r3"],
        ),
        moment(
            1200,
            kill(1200, "r5", "b2"),
            vec![tag(
                "LATE_ROTATION",
                Side::Blue,
                &["b2"],
                "Blue2 arrived 6 s after the first kill.",
            )],
            &["b2"],
        ),
        moment(1500, kill(1500, "b2", "r1"), vec![], &["b2"]),
        // b2 not involved.
        moment(
            1600,
            kill(1600, "r2", "b4"),
            vec![tag(
                "OUTNUMBERED_FIGHT",
                Side::Blue,
                &["b4"],
                "3 v 5 at the fight's start.",
            )],
            &["b4"],
        ),
    ]
}

/// Deterministic fake model: pros mostly fight; the "actual" action depends on t.
pub struct FakePredictor;

impl PredictSource for FakePredictor {
    fn predict(
        &self,
        _tl: &Timeline,
        _rec: &GameRecord,
        player: &PlayerId,
        t: u32,
    ) -> Option<Prediction> {
        Some(Prediction {
            player: player.clone(),
            t,
            probs: vec![
                (MacroAction::Rotate, 0.62),
                (MacroAction::Objective, 0.21),
                (MacroAction::Farm, 0.12),
                (MacroAction::Fight, 0.05),
            ],
            target: Some(Vec2 {
                x: 9800.0,
                y: 4400.0,
            }),
        })
    }

    fn actual(
        &self,
        _tl: &Timeline,
        _rec: &GameRecord,
        _player: &PlayerId,
        t: u32,
    ) -> Option<(MacroAction, Option<Vec2>)> {
        let a = match (t / 60) % 3 {
            0 => MacroAction::Farm,
            1 => MacroAction::Vision, // not among the top predictions
            _ => MacroAction::Rotate,
        };
        Some((
            a,
            Some(Vec2 {
                x: 2000.0,
                y: 12000.0,
            }),
        ))
    }
}

/// A model that knows nothing (Predict not merged yet, or no model trained).
pub struct Blind;

impl PredictSource for Blind {
    fn predict(&self, _: &Timeline, _: &GameRecord, _: &PlayerId, _: u32) -> Option<Prediction> {
        None
    }
    fn actual(
        &self,
        _: &Timeline,
        _: &GameRecord,
        _: &PlayerId,
        _: u32,
    ) -> Option<(MacroAction, Option<Vec2>)> {
        None
    }
}
