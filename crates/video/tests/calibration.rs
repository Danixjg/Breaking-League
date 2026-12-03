//! Events the user can recognise in a recording, offered as sync anchors.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::{GameEvent, GameId, GameRef, Objective, PlayerId, SeriesId, Side, Timeline};
use video::calibration::{candidates, AnchorKind};

fn timeline(events: Vec<GameEvent>) -> Timeline {
    Timeline {
        game: GameRef {
            series_id: SeriesId("s".into()),
            game_id: GameId("g".into()),
            game_number: 1,
            session: 1,
            valid: true,
        },
        frames: vec![],
        events,
    }
}

fn kill(t: u32) -> GameEvent {
    GameEvent::Kill {
        t,
        killer: Some(PlayerId("a".into())),
        victim: PlayerId("b".into()),
        assists: vec![],
        at: None,
    }
}

fn objective(t: u32, kind: Objective) -> GameEvent {
    GameEvent::Objective {
        t,
        kind,
        side: Side::Red,
        player: None,
        at: None,
    }
}

#[test]
fn offers_game_start_first_blood_first_dragon_and_first_tower() {
    let tl = timeline(vec![
        objective(200, Objective::Scuttle),
        kill(250),
        kill(260),
        objective(400, Objective::Tower),
        objective(420, Objective::Dragon("Ocean".into())),
        objective(900, Objective::Dragon("Infernal".into())),
        objective(950, Objective::Tower),
    ]);
    let c = candidates(&tl);
    let kinds: Vec<_> = c.iter().map(|c| (c.kind, c.game_t)).collect();
    assert_eq!(
        kinds,
        vec![
            (AnchorKind::GameStart, 0),
            (AnchorKind::FirstBlood, 250),
            (AnchorKind::FirstTower, 400),
            (AnchorKind::FirstDragon, 420),
        ]
    );
    assert_eq!(c[0].label, "Game start (0:00)");
    assert_eq!(c[1].label, "First blood (4:10)");
    assert_eq!(c[3].label, "First Dragon (7:00)");
}

#[test]
fn pauses_are_suggested_as_extra_anchors() {
    let tl = timeline(vec![
        kill(100),
        GameEvent::Paused { t: 1234 },
        GameEvent::Resumed { t: 1234 },
    ]);
    let c = candidates(&tl);
    let pauses: Vec<_> = c.iter().filter(|c| c.kind == AnchorKind::Pause).collect();
    let resumes: Vec<_> = c.iter().filter(|c| c.kind == AnchorKind::Resume).collect();
    assert_eq!(pauses.len(), 1);
    assert_eq!(resumes.len(), 1);
    assert_eq!(pauses[0].game_t, 1234);
    assert!(pauses[0].suggested);
    assert!(
        !c[0].suggested,
        "game start is a regular pick, not a suggestion"
    );
    assert_eq!(pauses[0].label, "Game paused (20:34)");
    assert_eq!(resumes[0].label, "Game resumed (20:34)");
}

#[test]
fn a_game_without_events_still_offers_game_start() {
    let c = candidates(&timeline(vec![]));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].kind, AnchorKind::GameStart);
}
