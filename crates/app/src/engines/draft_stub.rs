//! STUB of `draft-engine` (specs/03-draft.md) with the same public names and
//! signatures, so the App can be built before the Draft agent merges. The draft
//! state machine is real (formats, turn order, apply/undo); the *model* is not:
//! it ranks champions by a fixed hash and carries no statistics. The UI marks every
//! suggestion from it as "stub". Delete this file when `draft-engine` lands.

use champions::Champions;
use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Role, Side};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use ActionKind::{Ban, Pick};
use Side::{Blue, Red};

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

const RANKED_BANS_PER_SIDE: usize = 5;

pub fn sequence(format: DraftFormat) -> &'static [(Side, ActionKind); 20] {
    match format {
        DraftFormat::RankedSolo => &RANKED_SOLO,
        DraftFormat::Tournament => &TOURNAMENT,
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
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
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PlayerSlot {
    pub pick_slot: u8,
    pub role: Role,
    pub pool: Option<Vec<ChampionId>>,
}

impl PlayerSlot {
    pub fn plays(&self, c: &ChampionId) -> bool {
        self.pool.as_ref().is_none_or(|p| p.contains(c))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DraftState {
    pub format: DraftFormat,
    pub our_side: Side,
    pub actions: Vec<DraftAction>,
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

    pub fn next_turn(&self) -> Option<Turn> {
        let n = self.actions.len();
        let (side, kind) = *sequence(self.format).get(n)?;
        let seq = u8::try_from(n).ok()?;
        if self.format == DraftFormat::RankedSolo && kind == Ban {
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

    fn allowed(&self, side: Side, kind: ActionKind, expected: Turn) -> bool {
        if self.format == DraftFormat::RankedSolo && expected.kind == Ban {
            kind == Ban && self.count(side, Ban) < RANKED_BANS_PER_SIDE
        } else {
            expected.side == side && expected.kind == kind
        }
    }

    pub fn count(&self, side: Side, kind: ActionKind) -> usize {
        self.actions
            .iter()
            .filter(|a| a.side == side && a.kind == kind)
            .count()
    }

    pub fn is_unavailable(&self, c: &ChampionId) -> bool {
        self.locked.contains(c) || self.actions.iter().any(|a| &a.champion == c)
    }

    pub fn picks(&self, side: Side) -> Vec<&ChampionId> {
        self.actions
            .iter()
            .filter(|a| a.side == side && a.kind == Pick)
            .map(|a| &a.champion)
            .collect()
    }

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
        if self.is_unavailable(&champion) {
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

    pub fn undo(&mut self) -> Option<DraftAction> {
        self.actions.pop()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EvidenceKind {
    Presence,
    WinRate,
    RoleShare,
    ResponseTo(ChampionId),
    Flex,
    Contested,
    OwnPool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub value: f32,
    pub sample: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub champion: ChampionId,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlannedPick {
    pub slot: u8,
    pub champion: ChampionId,
    pub role: Role,
    pub for_slot: u8,
    pub p_taken: f32,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct PickPlan {
    pub assignments: Vec<(u8, ChampionId)>,
    pub trades: Vec<(u8, u8)>,
    pub rationale: Vec<Evidence>,
    pub picks: Vec<PlannedPick>,
}

/// Stub model: every champion, ranked by a fixed hash of its id.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DraftModel {
    ranked: Vec<ChampionId>,
}

fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl DraftModel {
    /// Not in the real crate (it has `train`): builds the hash-ranked stub.
    pub fn stub(champions: &Champions) -> Self {
        let mut ranked: Vec<ChampionId> = champions.all().map(|c| c.id.clone()).collect();
        ranked.sort_by_key(|c| fnv1a(&c.0));
        Self { ranked }
    }

    fn available<'a>(
        &'a self,
        s: &'a DraftState,
        pool: Option<&'a [ChampionId]>,
    ) -> impl Iterator<Item = &'a ChampionId> + 'a {
        self.ranked
            .iter()
            .filter(move |c| !s.is_unavailable(c))
            .filter(move |c| pool.is_none_or(|p| p.contains(c)))
    }

    fn to_suggestions<'a>(it: impl Iterator<Item = &'a ChampionId>, n: usize) -> Vec<Suggestion> {
        it.take(n)
            .enumerate()
            .map(|(i, c)| Suggestion {
                champion: c.clone(),
                score: 1.0 - i as f32 * 0.1,
                evidence: Vec::new(),
            })
            .collect()
    }

    pub fn suggest_bans(&self, s: &DraftState, n: usize) -> Vec<Suggestion> {
        Self::to_suggestions(self.available(s, None), n)
    }

    pub fn suggest_picks(&self, s: &DraftState, role: Option<Role>, n: usize) -> Vec<Suggestion> {
        let pool = role
            .and_then(|r| s.our_players.iter().find(|p| p.role == r))
            .and_then(|p| p.pool.as_deref());
        Self::to_suggestions(self.available(s, pool), n)
    }

    /// Assigns the top remaining champion (within each player's pool) to each of
    /// our open pick slots, in order. No trades.
    pub fn plan_pick_order(&self, s: &DraftState) -> PickPlan {
        let done = s.picks(s.our_side).len();
        let mut taken: Vec<ChampionId> = Vec::new();
        let mut plan = PickPlan::default();
        for slot in (done + 1)..=5 {
            let slot = u8::try_from(slot).unwrap_or(5);
            let player = s.our_players.iter().find(|p| p.pick_slot == slot);
            let pick = self
                .available(s, player.and_then(|p| p.pool.as_deref()))
                .find(|c| !taken.contains(c));
            if let Some(c) = pick {
                taken.push(c.clone());
                plan.assignments.push((slot, c.clone()));
                plan.picks.push(PlannedPick {
                    slot,
                    champion: c.clone(),
                    role: player.map_or(Role::Top, |p| p.role),
                    for_slot: slot,
                    p_taken: 0.0,
                    score: 0.0,
                    evidence: Vec::new(),
                });
            }
        }
        plan
    }
}
