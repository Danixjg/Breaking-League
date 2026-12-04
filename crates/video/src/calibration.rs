//! Events the user can spot in a recording and pick as sync anchors.

use core_model::{GameEvent, Objective, Timeline};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum AnchorKind {
    GameStart,
    FirstBlood,
    FirstTower,
    FirstDragon,
    Pause,
    Resume,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AnchorCandidate {
    pub kind: AnchorKind,
    pub game_t: u32,
    /// e.g. `"First blood (4:10)"`.
    pub label: String,
    /// Offered as an extra anchor (pauses), rather than a regular pick.
    pub suggested: bool,
}

/// `m:ss` game clock.
pub fn clock(t: u32) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}

fn candidate(kind: AnchorKind, game_t: u32, name: &str, suggested: bool) -> AnchorCandidate {
    AnchorCandidate {
        kind,
        game_t,
        label: format!("{name} ({})", clock(game_t)),
        suggested,
    }
}

/// Game start, first blood, first tower and first Dragon in game-time order, then
/// every pause and resume (suggested as extra anchors: the video keeps running
/// while the game clock stops).
pub fn candidates(tl: &Timeline) -> Vec<AnchorCandidate> {
    let mut out = vec![candidate(AnchorKind::GameStart, 0, "Game start", false)];
    let mut first = |kind: AnchorKind, name: &str, pred: &dyn Fn(&GameEvent) -> bool| {
        if let Some(e) = tl.events.iter().find(|e| pred(e)) {
            out.push(candidate(kind, e.t(), name, false));
        }
    };
    first(AnchorKind::FirstBlood, "First blood", &|e| {
        matches!(e, GameEvent::Kill { .. })
    });
    first(AnchorKind::FirstTower, "First tower", &|e| {
        matches!(
            e,
            GameEvent::Objective {
                kind: Objective::Tower,
                ..
            }
        )
    });
    first(AnchorKind::FirstDragon, "First Dragon", &|e| {
        matches!(
            e,
            GameEvent::Objective {
                kind: Objective::Dragon(_),
                ..
            }
        )
    });
    out.sort_by_key(|c| c.game_t);
    for e in &tl.events {
        match e {
            GameEvent::Paused { t } => {
                out.push(candidate(AnchorKind::Pause, *t, "Game paused", true))
            }
            GameEvent::Resumed { t } => {
                out.push(candidate(AnchorKind::Resume, *t, "Game resumed", true))
            }
            _ => {}
        }
    }
    out
}
