//! Contract tests for the shared types. Every other crate builds on these,
//! so a failure here means the contract changed.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use core_model::*;
use serde::{de::DeserializeOwned, Serialize};
use std::fmt::Debug;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) {
    let json = serde_json::to_string(value).expect("serialize");
    let back: T = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(&back, value, "round trip changed the value: {json}");
}

fn game_ref() -> GameRef {
    GameRef {
        series_id: SeriesId("3000378".into()),
        game_id: GameId("g-1".into()),
        game_number: 1,
        session: 1,
        valid: true,
    }
}

fn kill() -> GameEvent {
    GameEvent::Kill {
        t: 291,
        killer: Some(PlayerId("vulcan".into())),
        victim: PlayerId("berserker".into()),
        assists: vec![PlayerId("tactical".into())],
        at: Some(Vec2 {
            x: 9800.0,
            y: 4400.0,
        }),
    }
}

#[test]
fn ids_and_enums_round_trip() {
    round_trip(&SeriesId("2754338".into()));
    round_trip(&GameId("g".into()));
    round_trip(&TeamId("52747".into()));
    round_trip(&PlayerId("p".into()));
    round_trip(&ChampionId("MonkeyKing".into()));
    round_trip(&ItemId(2504));
    for side in [Side::Blue, Side::Red] {
        round_trip(&side);
    }
    for role in [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support] {
        round_trip(&role);
    }
    for action in [
        MacroAction::Farm,
        MacroAction::Objective,
        MacroAction::Fight,
        MacroAction::Poke,
        MacroAction::Rotate,
        MacroAction::Vision,
    ] {
        round_trip(&action);
    }
}

#[test]
fn ids_serialize_as_plain_values() {
    // Newtypes must stay transparent so JSON (and the TypeScript side) sees strings/numbers.
    assert_eq!(
        serde_json::to_string(&SeriesId("1".into())).unwrap(),
        "\"1\""
    );
    assert_eq!(serde_json::to_string(&ItemId(3001)).unwrap(), "3001");
}

#[test]
fn draft_round_trips() {
    let draft = Draft {
        format: DraftFormat::Tournament,
        actions: vec![
            DraftAction {
                seq: 0,
                side: Side::Blue,
                kind: ActionKind::Ban,
                champion: ChampionId("Rumble".into()),
                team: Some(TeamId("t1".into())),
            },
            DraftAction {
                seq: 1,
                side: Side::Red,
                kind: ActionKind::Pick,
                champion: ChampionId("KSante".into()),
                team: None,
            },
        ],
    };
    round_trip(&draft);
    round_trip(&DraftFormat::RankedSolo);
}

#[test]
fn game_record_round_trips() {
    let record = GameRecord {
        game: game_ref(),
        patch: Some("16.17".into()),
        teams: [
            (TeamId("lyon".into()), "LYON".into(), Side::Blue),
            (TeamId("c9".into()), "Cloud9 Kia".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions: vec![],
        },
        participants: vec![Participant {
            player: PlayerId("thanatos".into()),
            name: "Thanatos".into(),
            team: TeamId("c9".into()),
            side: Side::Red,
            champion: ChampionId("KSante".into()),
            role: Some(Role::Top),
        }],
        winner: Some(Side::Red),
        final_items: vec![(
            PlayerId("thanatos".into()),
            vec![ItemId(2504), ItemId(3111)],
        )],
        duration_s: Some(1833),
    };
    round_trip(&record);
}

#[test]
fn timeline_round_trips() {
    let timeline = Timeline {
        game: game_ref(),
        frames: vec![Frame {
            t: 60,
            players: vec![PlayerFrame {
                player: PlayerId("inspired".into()),
                alive: true,
                position: Some(Vec2 { x: 554.0, y: 581.0 }),
                position_age_s: Some(2),
                level: 2,
                xp: 300,
                net_worth: 600,
                cs: 4,
                kills: 0,
                deaths: 0,
                assists: 0,
                vision_score: 1.5,
                damage_dealt: 120,
            }],
            team_gold: [2500, 2550],
            objectives: ObjectiveTimers {
                dragon_spawn_t: Some(300),
                baron_spawn_t: None,
                herald_or_grubs_spawn_t: Some(480),
            },
        }],
        events: vec![
            kill(),
            GameEvent::Objective {
                t: 369,
                kind: Objective::Dragon("Ocean".into()),
                side: Side::Red,
                player: Some(PlayerId("blaber".into())),
                at: None,
            },
            GameEvent::ItemPurchased {
                t: 666,
                player: PlayerId("thanatos".into()),
                item: ItemId(2504),
            },
            GameEvent::ItemUndone {
                t: 667,
                player: PlayerId("thanatos".into()),
                item: ItemId(1001),
            },
            GameEvent::Paused { t: 700 },
            GameEvent::Resumed { t: 760 },
        ],
    };
    round_trip(&timeline);
    for kind in [
        Objective::ElderDragon,
        Objective::Baron,
        Objective::RiftHerald,
        Objective::VoidGrub,
        Objective::Atakhan("Ruinous".into()),
        Objective::Scuttle,
        Objective::Tower,
        Objective::TurretPlate,
        Objective::Inhibitor,
        Objective::Nexus,
    ] {
        round_trip(&kind);
    }
}

#[test]
fn moment_and_prediction_round_trip() {
    let moment = Moment {
        game: game_ref(),
        t: 1038,
        window: (993, 1053),
        trigger: kill(),
        tags: vec![Tag {
            code: "NO_SETUP_OBJECTIVE".into(),
            side: Side::Blue,
            players: vec![PlayerId("inspired".into())],
            detail: "1 player within range in the 30 s before".into(),
        }],
        focus: vec![PlayerId("inspired".into())],
    };
    round_trip(&moment);
    let prediction = Prediction {
        player: PlayerId("inspired".into()),
        t: 1020,
        probs: vec![(MacroAction::Objective, 0.62), (MacroAction::Rotate, 0.21)],
        target: Some(Vec2 {
            x: 9800.0,
            y: 4400.0,
        }),
    };
    round_trip(&prediction);
}

#[test]
fn split_golden_values() {
    // Golden values computed independently (Python FNV-1a 64) — must never change.
    let cases = [
        ("2754338", false),
        ("2885343", false),
        ("3000378", true),
        ("2748702", false),
        ("2781239", false),
    ];
    for (id, expected) in cases {
        assert_eq!(
            split::is_test(&SeriesId(id.into())),
            expected,
            "series {id}"
        );
    }
    assert_eq!(split::fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(split::fnv1a64(b"3000378"), 0x8091_5ff9_2b62_15b0);
}

#[test]
fn split_is_about_twenty_percent_on_synthetic_ids() {
    let test = (2_700_000..2_710_000)
        .filter(|n: &u32| split::is_test(&SeriesId(n.to_string())))
        .count();
    let share = test as f64 / 10_000.0;
    assert!((0.17..=0.23).contains(&share), "share was {share}");
}

/// Real series: needs the data repo. `STL_DATA_DIR=... cargo test -- --ignored`
#[test]
#[ignore = "needs STL_DATA_DIR"]
fn split_is_about_twenty_percent_on_real_series() {
    // Same rule as `champions::stl_data_dir`: relative to the workspace root, default sibling clone.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = match std::env::var_os("STL_DATA_DIR").filter(|v| !v.is_empty()) {
        Some(d) => root.join(d), // `join` keeps an absolute path as is
        None => root.join("../stl-hackathon-2026-grid-starter"),
    };
    let mut reader = csv::Reader::from_path(dir.join("lol").join("series.csv"))
        .expect("series.csv (clone the data repo or set STL_DATA_DIR)");
    let ids: Vec<String> = reader
        .records()
        .map(|r| r.expect("row")[0].to_string())
        .collect();
    assert_eq!(ids.len(), 745);
    let test = ids
        .iter()
        .filter(|id| split::is_test(&SeriesId((*id).clone())))
        .count();
    assert_eq!(test, 152, "the split changed");
}

struct Empty;
#[derive(Debug)]
struct NoError;
impl std::fmt::Display for NoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("none")
    }
}
impl std::error::Error for NoError {}

impl MatchSource for Empty {
    type Error = NoError;
    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Self::Error>> + '_> {
        Box::new(std::iter::empty())
    }
    fn timeline(&self, _game: &GameRef) -> Result<Timeline, Self::Error> {
        Err(NoError)
    }
}

#[test]
fn match_source_is_object_safe_enough_to_use_generically() {
    fn count<S: MatchSource>(source: &S) -> usize {
        source.games().count()
    }
    assert_eq!(count(&Empty), 0);
    assert!(Empty.timeline(&game_ref()).is_err());
}
