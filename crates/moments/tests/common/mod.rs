//! Synthetic game builder for tests. Every value here is invented (no GRID data).
//!
//! Players: blue `b1`..`b5`, red `r1`..`r5`. Frames every 60 s, everyone alive,
//! level 6, no positions unless a test sets them.

#![allow(dead_code)]

use core_model::{
    ChampionId, Draft, DraftFormat, Frame, GameEvent, GameId, GameRecord, GameRef, Objective,
    ObjectiveTimers, Participant, PlayerFrame, PlayerId, SeriesId, Side, TeamId, Timeline, Vec2,
};

pub const BLUE: [&str; 5] = ["b1", "b2", "b3", "b4", "b5"];
pub const RED: [&str; 5] = ["r1", "r2", "r3", "r4", "r5"];

pub fn pid(s: &str) -> PlayerId {
    PlayerId(s.to_string())
}

pub fn v(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

pub fn game_ref() -> GameRef {
    GameRef {
        series_id: SeriesId("s-test".into()),
        game_id: GameId("g-test".into()),
        game_number: 1,
        session: 1,
        valid: true,
    }
}

pub fn record() -> GameRecord {
    let mut participants = Vec::new();
    for (side, team, ids) in [(Side::Blue, "tb", BLUE), (Side::Red, "tr", RED)] {
        for id in ids {
            participants.push(Participant {
                player: pid(id),
                name: id.to_uppercase(),
                team: TeamId(team.into()),
                side,
                champion: ChampionId("Annie".into()),
                role: None,
            });
        }
    }
    GameRecord {
        game: game_ref(),
        patch: None,
        teams: [
            (TeamId("tb".into()), "Team Blue".into(), Side::Blue),
            (TeamId("tr".into()), "Team Red".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions: vec![],
        },
        participants,
        winner: None,
        final_items: vec![],
        duration_s: None,
    }
}

pub fn kill(t: u32, killer: &str, victim: &str, at: Vec2) -> GameEvent {
    GameEvent::Kill {
        t,
        killer: Some(pid(killer)),
        victim: pid(victim),
        assists: vec![],
        at: Some(at),
    }
}

pub fn kill_assisted(t: u32, killer: &str, victim: &str, assists: &[&str], at: Vec2) -> GameEvent {
    GameEvent::Kill {
        t,
        killer: Some(pid(killer)),
        victim: pid(victim),
        assists: assists.iter().map(|a| pid(a)).collect(),
        at: Some(at),
    }
}

pub fn objective(t: u32, kind: Objective, side: Side, at: Vec2) -> GameEvent {
    GameEvent::Objective {
        t,
        kind,
        side,
        player: None,
        at: Some(at),
    }
}

pub struct Builder {
    pub frames: Vec<Frame>,
    pub events: Vec<GameEvent>,
}

impl Builder {
    /// Frames at 0, 60, .. up to and including `end_t`.
    pub fn new(end_t: u32) -> Self {
        Builder::every(end_t, 60)
    }

    /// Frames at 0, `step`, 2 * `step`, .. up to and including `end_t`.
    pub fn every(end_t: u32, step: u32) -> Self {
        let frames = (0..=end_t / step)
            .map(|i| Frame {
                t: i * step,
                players: BLUE
                    .iter()
                    .chain(RED.iter())
                    .map(|id| PlayerFrame {
                        player: pid(id),
                        alive: true,
                        position: None,
                        position_age_s: None,
                        level: 6,
                        xp: 0,
                        net_worth: 0,
                        cs: 0,
                        kills: 0,
                        deaths: 0,
                        assists: 0,
                        vision_score: 0.0,
                        damage_dealt: 0,
                    })
                    .collect(),
                team_gold: [0, 0],
                objectives: ObjectiveTimers::default(),
            })
            .collect();
        Builder {
            frames,
            events: vec![],
        }
    }

    fn player_mut(&mut self, frame_t: u32, id: &str) -> &mut PlayerFrame {
        let frame = self
            .frames
            .iter_mut()
            .find(|f| f.t == frame_t)
            .unwrap_or_else(|| panic!("no frame at {frame_t}"));
        frame
            .players
            .iter_mut()
            .find(|p| p.player.0 == id)
            .unwrap_or_else(|| panic!("no player {id}"))
    }

    /// Position in the frame at `frame_t`, last updated `age` seconds before it.
    pub fn pos(mut self, frame_t: u32, id: &str, x: f32, y: f32, age: u32) -> Self {
        let p = self.player_mut(frame_t, id);
        p.position = Some(v(x, y));
        p.position_age_s = Some(age);
        self
    }

    /// Same position for several players.
    pub fn pos_all(mut self, frame_t: u32, ids: &[&str], x: f32, y: f32, age: u32) -> Self {
        for id in ids {
            self = self.pos(frame_t, id, x, y, age);
        }
        self
    }

    pub fn dead(mut self, frame_t: u32, id: &str) -> Self {
        self.player_mut(frame_t, id).alive = false;
        self
    }

    pub fn level(mut self, frame_t: u32, id: &str, level: u8) -> Self {
        self.player_mut(frame_t, id).level = level;
        self
    }

    pub fn gold(mut self, frame_t: u32, blue: u32, red: u32) -> Self {
        if let Some(f) = self.frames.iter_mut().find(|f| f.t == frame_t) {
            f.team_gold = [blue, red];
        }
        self
    }

    pub fn event(mut self, e: GameEvent) -> Self {
        self.events.push(e);
        self
    }

    pub fn build(mut self) -> Timeline {
        self.events.sort_by_key(|e| e.t());
        Timeline {
            game: game_ref(),
            frames: self.frames,
            events: self.events,
        }
    }
}
