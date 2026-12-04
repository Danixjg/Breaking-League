//! Draft formats and the sandbox state. Plain data, no hidden engine state:
//! the App applies and undoes actions to try what-ifs.

use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Role, Side};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use ActionKind::{Ban, Pick};
use Side::{Blue, Red};

/// Pro draft: bans B R B R B R, picks B R R B B R, bans R B R B, picks R B B R.
const TOURNAMENT: [(Side, ActionKind); 20] = [
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Pick),
    (Red, Pick),
    (Red, Pick),
    (Blue, Pick),
    (Blue, Pick),
    (Red, Pick),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Pick),
    (Blue, Pick),
    (Blue, Pick),
    (Red, Pick),
];

/// Ranked Solo/Duo: 10 bans (5 per side, revealed together, listed alternating),
/// then picks B1, R1 R2, B2 B3, R3 R4, B4 B5, R5.
const RANKED_SOLO: [(Side, ActionKind); 20] = [
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Ban),
    (Red, Ban),
    (Blue, Pick),
    (Red, Pick),
    (Red, Pick),
    (Blue, Pick),
    (Blue, Pick),
    (Red, Pick),
    (Red, Pick),
    (Blue, Pick),
    (Blue, Pick),
    (Red, Pick),
];

/// Champion id of a skipped ban (no champion chosen; LCU reports champion 0).
pub const NO_BAN: &str = "";

/// `true` for a ban turn that was used without banning a champion.
pub fn is_skipped_ban(a: &DraftAction) -> bool {
    a.kind == Ban && a.champion.0 == NO_BAN
}

/// Number of bans per side in Ranked Solo's simultaneous ban phase.
const RANKED_BANS_PER_SIDE: usize = 5;

/// The canonical action order of a format (20 actions).
pub fn sequence(format: DraftFormat) -> &'static [(Side, ActionKind); 20] {
    match format {
        DraftFormat::RankedSolo => &RANKED_SOLO,
        DraftFormat::Tournament => &TOURNAMENT,
    }
}

/// Whose turn it is and what they do.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Index of the action in the draft (0..=19).
    pub seq: u8,
    pub side: Side,
    pub kind: ActionKind,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DraftError {
    #[error("the draft is complete")]
    Complete,
    #[error("not this action's turn (expected {expected:?})")]
    WrongTurn { expected: Turn },
    #[error("{0} is already picked, banned or locked")]
    Unavailable(ChampionId),
    #[error("a pick needs a champion")]
    NoChampion,
}

/// One of our players. `pick_slot` is 1-based (1 = our first pick).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PlayerSlot {
    pub pick_slot: u8,
    pub role: Role,
    /// Champions this player owns / plays. `None` = anything.
    pub pool: Option<Vec<ChampionId>>,
}

impl PlayerSlot {
    /// `true` if the champion is in this player's pool (or the pool is open).
    pub fn plays(&self, c: &ChampionId) -> bool {
        self.pool.as_ref().is_none_or(|p| p.contains(c))
    }
}

/// The whole draft as plain data.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DraftState {
    pub format: DraftFormat,
    pub our_side: Side,
    pub actions: Vec<DraftAction>,
    /// Champions nobody can pick (empty by default; Fearless would fill it).
    pub locked: HashSet<ChampionId>,
    pub our_players: Vec<PlayerSlot>,
}

impl DraftState {
    pub fn new(format: DraftFormat, our_side: Side) -> Self {
        DraftState {
            format,
            our_side,
            actions: Vec::new(),
            locked: HashSet::new(),
            our_players: Vec::new(),
        }
    }

    pub fn with_players(mut self, players: Vec<PlayerSlot>) -> Self {
        self.our_players = players;
        self
    }

    /// The next action, or `None` when all 20 are done.
    pub fn next_turn(&self) -> Option<Turn> {
        let n = self.actions.len();
        let (side, kind) = *sequence(self.format).get(n)?;
        let seq = u8::try_from(n).ok()?;
        if self.format == DraftFormat::RankedSolo && kind == Ban {
            // Simultaneous bans: suggest Blue first, but either side with bans left may act.
            let blue = self.count(Blue, Ban);
            let side = if blue < RANKED_BANS_PER_SIDE && blue <= self.count(Red, Ban) {
                Blue
            } else {
                Red
            };
            return Some(Turn { seq, side, kind });
        }
        Some(Turn { seq, side, kind })
    }

    /// `true` if `side` may perform `kind` now.
    fn allowed(&self, side: Side, kind: ActionKind, expected: Turn) -> bool {
        if self.format == DraftFormat::RankedSolo && expected.kind == Ban {
            kind == Ban && self.count(side, Ban) < RANKED_BANS_PER_SIDE
        } else {
            expected.side == side && expected.kind == kind
        }
    }

    /// Number of actions of this kind taken by `side` so far.
    pub fn count(&self, side: Side, kind: ActionKind) -> usize {
        self.actions
            .iter()
            .filter(|a| a.side == side && a.kind == kind)
            .count()
    }

    /// Picked, banned or locked. (A skipped ban takes nothing.)
    pub fn is_unavailable(&self, c: &ChampionId) -> bool {
        self.locked.contains(c)
            || self
                .actions
                .iter()
                .any(|a| &a.champion == c && !is_skipped_ban(a))
    }

    /// Champions picked by `side`, in order.
    pub fn picks(&self, side: Side) -> Vec<&ChampionId> {
        self.actions
            .iter()
            .filter(|a| a.side == side && a.kind == Pick)
            .map(|a| &a.champion)
            .collect()
    }

    /// Uses `side`'s ban turn without banning anyone (timeout, or "no ban" in
    /// ranked). Recorded as a ban of [`NO_BAN`].
    pub fn skip_ban(&mut self, side: Side) -> Result<DraftAction, DraftError> {
        self.apply(side, Ban, ChampionId(NO_BAN.into()))
    }

    /// Records an action after checking turn order and availability. A ban of
    /// [`NO_BAN`] is a skipped ban; a pick must name a champion.
    pub fn apply(
        &mut self,
        side: Side,
        kind: ActionKind,
        champion: ChampionId,
    ) -> Result<DraftAction, DraftError> {
        let expected = self.next_turn().ok_or(DraftError::Complete)?;
        if !self.allowed(side, kind, expected) {
            return Err(DraftError::WrongTurn { expected });
        }
        if champion.0 == NO_BAN {
            if kind == Pick {
                return Err(DraftError::NoChampion);
            }
        } else if self.is_unavailable(&champion) {
            return Err(DraftError::Unavailable(champion));
        }
        let action = DraftAction {
            seq: expected.seq,
            side,
            kind,
            champion,
            team: None,
        };
        self.actions.push(action.clone());
        Ok(action)
    }

    /// Like `apply`, keeping the action's team (seq is renumbered).
    pub fn push(&mut self, action: DraftAction) -> Result<(), DraftError> {
        let team = action.team.clone();
        self.apply(action.side, action.kind, action.champion)?;
        if let Some(last) = self.actions.last_mut() {
            last.team = team;
        }
        Ok(())
    }

    /// Removes and returns the last action.
    pub fn undo(&mut self) -> Option<DraftAction> {
        self.actions.pop()
    }

    /// Turns still to come, starting with the next one.
    pub fn remaining_turns(&self) -> Vec<Turn> {
        let mut s = self.clone();
        let mut out = Vec::new();
        let mut i = 0usize;
        while let Some(t) = s.next_turn() {
            out.push(t);
            // Placeholder ids just advance the sequence; never shown to anyone.
            let filler = ChampionId(format!("\u{0}turn{i}"));
            if s.apply(t.side, t.kind, filler).is_err() {
                break;
            }
            i += 1;
        }
        out
    }
}
