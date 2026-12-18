//! Player positions from a timeline's one-minute frames, shared by the macro
//! scouting rules (`scout_macro`) and the opponent puzzles.

use core_model::{PlayerId, Timeline, Vec2};

/// A position at most this old (seconds) counts as "seen now".
pub const FRESH_S: u32 = 10;
/// "At the pit" (dragon or Baron): within this many map units.
pub const PIT_RADIUS: f32 = 3000.0;

/// Where a player was seen in a frame, and how old that position was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub at: Vec2,
    /// Seconds since the position was last updated (0 when not reported).
    pub age_s: u32,
}

/// `player` in the frame at `t`: alive, with a position at most `max_age_s` old.
pub fn seen_at(tl: &Timeline, t: u32, player: &PlayerId, max_age_s: u32) -> Option<Seen> {
    let pf = tl
        .frames
        .iter()
        .find(|f| f.t == t)?
        .players
        .iter()
        .find(|p| &p.player == player)?;
    let age_s = pf.position_age_s.unwrap_or(0);
    if !pf.alive || age_s > max_age_s {
        return None;
    }
    Some(Seen {
        at: pf.position?,
        age_s,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{Frame, ObjectiveTimers, PlayerFrame, PlayerId, Timeline, Vec2};

    fn frame(t: u32, alive: bool, position: Option<Vec2>, age: Option<u32>) -> Frame {
        Frame {
            t,
            players: vec![PlayerFrame {
                player: PlayerId("p".into()),
                alive,
                position,
                position_age_s: age,
                level: 1,
                xp: 0,
                net_worth: 500,
                cs: 0,
                kills: 0,
                deaths: 0,
                assists: 0,
                vision_score: 0.0,
                damage_dealt: 0,
            }],
            team_gold: [0, 0],
            objectives: ObjectiveTimers::default(),
        }
    }

    fn timeline(frames: Vec<Frame>) -> Timeline {
        Timeline {
            game: core_model::GameRef {
                series_id: core_model::SeriesId("s".into()),
                game_id: core_model::GameId("g".into()),
                game_number: 1,
                session: 1,
                valid: true,
            },
            frames,
            events: vec![],
        }
    }

    const AT: Vec2 = Vec2 { x: 100.0, y: 200.0 };

    #[test]
    fn a_live_player_with_a_recent_position_is_seen_with_its_age() {
        let tl = timeline(vec![frame(60, true, Some(AT), Some(8))]);
        let p = PlayerId("p".into());
        assert_eq!(
            seen_at(&tl, 60, &p, FRESH_S),
            Some(Seen { at: AT, age_s: 8 })
        );
        // No age reported: the position is current.
        let tl = timeline(vec![frame(60, true, Some(AT), None)]);
        assert_eq!(seen_at(&tl, 60, &p, 0).map(|s| s.age_s), Some(0));
    }

    #[test]
    fn dead_stale_unplaced_or_missing_is_not_seen() {
        let p = PlayerId("p".into());
        let dead = timeline(vec![frame(60, false, Some(AT), Some(0))]);
        let stale = timeline(vec![frame(60, true, Some(AT), Some(FRESH_S + 1))]);
        let unplaced = timeline(vec![frame(60, true, None, Some(0))]);
        for tl in [&dead, &stale, &unplaced] {
            assert_eq!(seen_at(tl, 60, &p, FRESH_S), None);
        }
        // No frame at that time, or no such player.
        assert_eq!(seen_at(&stale, 120, &p, 60), None);
        assert_eq!(seen_at(&stale, 60, &PlayerId("q".into()), 60), None);
        // A wider window accepts the older position.
        assert!(seen_at(&stale, 60, &p, 60).is_some());
    }
}
