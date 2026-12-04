//! Side minimap contents at a game time.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::*;
use video::scene::{nearest_frame, portraits_at};

fn game() -> GameRef {
    GameRef {
        series_id: SeriesId("s".into()),
        game_id: GameId("g".into()),
        game_number: 1,
        session: 1,
        valid: true,
    }
}

fn pf(id: &str, at: Option<(f32, f32)>, age: u32) -> PlayerFrame {
    PlayerFrame {
        player: PlayerId(id.into()),
        alive: true,
        position: at.map(|(x, y)| Vec2 { x, y }),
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

fn frame(t: u32, players: Vec<PlayerFrame>) -> Frame {
    Frame {
        t,
        players,
        team_gold: [0, 0],
        objectives: ObjectiveTimers::default(),
    }
}

fn record() -> GameRecord {
    let part = |id: &str, champ: &str, side| Participant {
        player: PlayerId(id.into()),
        name: id.to_uppercase(),
        team: TeamId(format!("{side:?}")),
        side,
        champion: ChampionId(champ.into()),
        role: None,
    };
    GameRecord {
        game: game(),
        patch: None,
        teams: [
            (TeamId("Blue".into()), "Blue team".into(), Side::Blue),
            (TeamId("Red".into()), "Red team".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions: vec![],
        },
        participants: vec![
            part("a", "Ahri", Side::Blue),
            part("b", "KSante", Side::Red),
        ],
        winner: None,
        final_items: vec![],
        duration_s: None,
    }
}

#[test]
fn nearest_frame_rounds_to_the_closest_minute() {
    let tl = Timeline {
        game: game(),
        frames: vec![frame(0, vec![]), frame(60, vec![]), frame(120, vec![])],
        events: vec![],
    };
    assert_eq!(nearest_frame(&tl, 89).unwrap().t, 60);
    assert_eq!(nearest_frame(&tl, 91).unwrap().t, 120);
    assert_eq!(nearest_frame(&tl, 90).unwrap().t, 60, "ties go earlier");
    assert_eq!(nearest_frame(&tl, 9999).unwrap().t, 120);
}

#[test]
fn portraits_carry_champion_side_focus_and_staleness() {
    let tl = Timeline {
        game: game(),
        frames: vec![frame(
            60,
            vec![
                pf("a", Some((1000.0, 2000.0)), 2),
                pf("b", Some((9000.0, 9000.0)), 25),
            ],
        )],
        events: vec![],
    };
    let p = portraits_at(&tl, &record(), 70, &PlayerId("a".into()));
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].champion, ChampionId("Ahri".into()));
    assert!(p[0].focus && !p[0].stale);
    assert_eq!(p[1].side, Side::Red);
    assert!(!p[1].focus && p[1].stale);
}

#[test]
fn players_without_a_position_or_participant_are_left_out() {
    let tl = Timeline {
        game: game(),
        frames: vec![frame(
            0,
            vec![pf("a", None, 0), pf("ghost", Some((1.0, 1.0)), 0)],
        )],
        events: vec![],
    };
    assert!(portraits_at(&tl, &record(), 0, &PlayerId("a".into())).is_empty());
    let empty = Timeline {
        game: game(),
        frames: vec![],
        events: vec![],
    };
    assert!(portraits_at(&empty, &record(), 0, &PlayerId("a".into())).is_empty());
}
