//! Pick order: which champion to lock at each of our remaining pick turns, and
//! (RankedSolo) which teammates should trade champions after the draft.
//!
//! Beam search (width 8) over assignments maximising Σ v·(1 − p_taken), where
//! `p_taken` is the chance the enemy picks or bans the champion before the turn
//! that locks it. Flex champions get a small bonus for being locked later.

use crate::model::{DraftModel, Evidence, EvidenceKind, Suggestion};
use crate::state::{DraftState, PlayerSlot};
use core_model::{ActionKind, ChampionId, DraftFormat, Role};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const BEAM_WIDTH: usize = 8;
const CANDIDATES_PER_PLAYER: usize = 8;
/// The enemy's per-action pick probability is spread over this many top champions.
const ENEMY_TOP: usize = 10;

/// One planned pick with its explanation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlannedPick {
    /// Our pick slot that locks the champion (1-based).
    pub slot: u8,
    pub champion: ChampionId,
    /// Role of the player who ends up playing it.
    pub role: Role,
    /// Pick slot of that player (differs from `slot` after a trade).
    pub for_slot: u8,
    pub p_taken: f32,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct PickPlan {
    /// `(slot that locks, champion)` in pick order.
    pub assignments: Vec<(u8, ChampionId)>,
    /// `(earlier slot, later slot)` pairs that swap champions after the draft.
    pub trades: Vec<(u8, u8)>,
    /// Contest risk and flex notes behind the order.
    pub rationale: Vec<Evidence>,
    pub picks: Vec<PlannedPick>,
}

/// One of our remaining pick turns.
struct OurTurn {
    /// 1-based index among our picks.
    slot: u8,
    /// Enemy picks and bans between now and this turn.
    enemy_before: u32,
}

struct Candidate {
    champion: ChampionId,
    value: f32,
    /// Enemy's chance of taking it on any one of their actions.
    q: f32,
    flex: u32,
    evidence: Vec<Evidence>,
}

#[derive(Clone)]
struct Node {
    score: f32,
    /// Per open player: index of the chosen candidate and the turn that locks it.
    chosen: Vec<Option<(usize, usize)>>,
    /// RankedSolo: receiver player index → locker player index.
    owes: BTreeMap<usize, usize>,
}

impl Node {
    fn uses(&self, players: &[Vec<Candidate>], c: &ChampionId) -> bool {
        self.chosen
            .iter()
            .enumerate()
            .any(|(p, ch)| ch.is_some_and(|(i, _)| &players[p][i].champion == c))
    }
}

impl DraftModel {
    /// Plans our remaining picks. See the module docs.
    pub fn plan_pick_order(&self, s: &DraftState) -> PickPlan {
        let side = s.our_side;
        let enemy = side.opponent();
        let turns = our_turns(s);
        let players = open_players(self, s);
        if turns.is_empty() || players.is_empty() {
            return PickPlan::default();
        }
        // Enemy's per-action take probability, from their own valuation.
        let enemy_v = self.ranked(s, enemy);
        // Rank-based: the enemy's top champion gets weight ENEMY_TOP, the 10th gets 1,
        // anything lower 0; weights are normalised to sum to 1 per enemy action.
        let mass = (ENEMY_TOP * (ENEMY_TOP + 1) / 2) as f32;
        let q_of = |c: &ChampionId| -> f32 {
            enemy_v
                .iter()
                .take(ENEMY_TOP)
                .position(|x| x.0 == c && x.1 > 0.0)
                .map_or(0.0, |rank| (ENEMY_TOP - rank) as f32 / mass)
        };
        let cands: Vec<Vec<Candidate>> = players
            .iter()
            .map(|p| {
                self.suggest_picks_for(s, p, CANDIDATES_PER_PLAYER)
                    .into_iter()
                    .map(|sug| Candidate {
                        q: q_of(&sug.champion),
                        flex: self.flex(&sug.champion),
                        value: sug.score,
                        champion: sug.champion,
                        evidence: sug.evidence,
                    })
                    .collect()
            })
            .collect();
        let n_steps = turns.len().min(players.len());
        let mut beam = vec![Node {
            score: 0.0,
            chosen: vec![None; players.len()],
            owes: BTreeMap::new(),
        }];
        for (ti, turn) in turns.iter().take(n_steps).enumerate() {
            let mut next = Vec::new();
            for node in &beam {
                let before = next.len();
                for (p, ci, owe) in self.options(s.format, node, &players, &cands, turn) {
                    let c = &cands[p][ci];
                    let p_taken = taken(c.q, turn.enemy_before);
                    let flex_bonus =
                        self.weights.flex_delay * c.flex.saturating_sub(1) as f32 * ti as f32;
                    let mut n = node.clone();
                    n.score += c.value * (1.0 - p_taken) + flex_bonus;
                    n.chosen[p] = Some((ci, ti));
                    match owe {
                        Owe::None => {}
                        Owe::Create { receiver, locker } => {
                            n.owes.insert(receiver, locker);
                        }
                        Owe::Settle { receiver } => {
                            n.owes.remove(&receiver);
                        }
                    }
                    next.push(n);
                }
                // A player with no candidates can't be planned; skip their turn.
                if next.len() == before {
                    next.push(node.clone());
                }
            }
            next.sort_by(|a, b| b.score.total_cmp(&a.score));
            next.truncate(BEAM_WIDTH);
            beam = next;
        }
        let Some(best) = beam.into_iter().find(|n| n.owes.is_empty()) else {
            return PickPlan::default();
        };
        self.to_plan(s.format, &best, &players, &cands, &turns)
    }

    /// Picks for one player: their role, their pool.
    fn suggest_picks_for(&self, s: &DraftState, p: &PlayerSlot, n: usize) -> Vec<Suggestion> {
        let mut one = s.clone();
        one.our_players = vec![p.clone()];
        self.suggest_picks(&one, Some(p.role), n)
    }

    /// Moves available at `turn`: (player, candidate, swap bookkeeping).
    fn options(
        &self,
        format: DraftFormat,
        node: &Node,
        players: &[PlayerSlot],
        cands: &[Vec<Candidate>],
        turn: &OurTurn,
    ) -> Vec<(usize, usize, Owe)> {
        let free = |p: usize, i: usize| {
            node.chosen[p].is_none() && !node.uses(cands, &cands[p][i].champion)
        };
        let mut out = Vec::new();
        if format == DraftFormat::Tournament {
            for (p, cs) in cands.iter().enumerate() {
                out.extend(
                    (0..cs.len())
                        .filter(|&i| free(p, i))
                        .map(|i| (p, i, Owe::None)),
                );
            }
            return out;
        }
        // RankedSolo: the player in this slot locks.
        let Some(locker) = players.iter().position(|p| p.pick_slot == turn.slot) else {
            return out;
        };
        let lockable =
            |p: usize, i: usize| free(p, i) && players[locker].plays(&cands[p][i].champion);
        if let Some(&partner) = node.owes.get(&locker) {
            // Already received a champion: lock the partner's champion back.
            out.extend(
                (0..cands[partner].len())
                    .filter(|&i| lockable(partner, i))
                    .map(|i| (partner, i, Owe::Settle { receiver: locker })),
            );
            return out;
        }
        out.extend(
            (0..cands[locker].len())
                .filter(|&i| free(locker, i))
                .map(|i| (locker, i, Owe::None)),
        );
        for (j, pj) in players.iter().enumerate() {
            if pj.pick_slot <= turn.slot || node.owes.contains_key(&j) {
                continue;
            }
            out.extend((0..cands[j].len()).filter(|&i| lockable(j, i)).map(|i| {
                (
                    j,
                    i,
                    Owe::Create {
                        receiver: j,
                        locker,
                    },
                )
            }));
        }
        out
    }

    fn to_plan(
        &self,
        format: DraftFormat,
        best: &Node,
        players: &[PlayerSlot],
        cands: &[Vec<Candidate>],
        turns: &[OurTurn],
    ) -> PickPlan {
        let mut picks: Vec<PlannedPick> = best
            .chosen
            .iter()
            .enumerate()
            .filter_map(|(p, ch)| {
                let (i, ti) = (*ch)?;
                let c = &cands[p][i];
                let turn = &turns[ti];
                let p_taken = taken(c.q, turn.enemy_before);
                let mut evidence = c.evidence.clone();
                evidence.push(Evidence::new(
                    EvidenceKind::Contested,
                    p_taken,
                    turn.enemy_before,
                ));
                Some(PlannedPick {
                    slot: turn.slot,
                    champion: c.champion.clone(),
                    role: players[p].role,
                    for_slot: match format {
                        DraftFormat::RankedSolo => players[p].pick_slot,
                        DraftFormat::Tournament => turn.slot,
                    },
                    p_taken,
                    score: c.value,
                    evidence,
                })
            })
            .collect();
        picks.sort_by_key(|p| p.slot);
        let mut trades: Vec<(u8, u8)> = picks
            .iter()
            .filter(|p| p.slot < p.for_slot)
            .map(|p| (p.slot, p.for_slot))
            .collect();
        trades.sort_unstable();
        let mut rationale = Vec::new();
        for p in &picks {
            // Contest risk if we waited until the last of our turns instead.
            let last = turns.last().map_or(0, |t| t.enemy_before);
            let q = cands
                .iter()
                .flatten()
                .find(|c| c.champion == p.champion)
                .map_or(0.0, |c| c.q);
            rationale.push(Evidence::new(EvidenceKind::Contested, taken(q, last), last));
            let flex = self.flex(&p.champion);
            if flex >= 2 {
                let sample = self.stats(&p.champion).map_or(0, |s| s.roles.iter().sum());
                rationale.push(Evidence::new(EvidenceKind::Flex, flex as f32, sample));
            }
        }
        PickPlan {
            assignments: picks.iter().map(|p| (p.slot, p.champion.clone())).collect(),
            trades,
            rationale,
            picks,
        }
    }
}

enum Owe {
    None,
    Create { receiver: usize, locker: usize },
    Settle { receiver: usize },
}

/// Chance the enemy takes a champion over `k` of their actions.
fn taken(q: f32, k: u32) -> f32 {
    1.0 - (1.0 - q).powi(k as i32)
}

/// Our remaining pick turns with the number of enemy actions before each.
fn our_turns(s: &DraftState) -> Vec<OurTurn> {
    let mut out = Vec::new();
    let mut enemy_before = 0u32;
    let mut slot = s.count(s.our_side, ActionKind::Pick) as u8;
    for t in s.remaining_turns() {
        if t.side == s.our_side {
            if t.kind == ActionKind::Pick {
                slot += 1;
                out.push(OurTurn { slot, enemy_before });
            }
        } else {
            enemy_before += 1;
        }
    }
    out
}

/// Our players who still need a champion. Without player info, one open-pool
/// player per open role, in role order.
fn open_players(m: &DraftModel, s: &DraftState) -> Vec<PlayerSlot> {
    let done = s.count(s.our_side, ActionKind::Pick) as u8;
    if s.our_players.is_empty() {
        return m
            .open_roles(s, s.our_side)
            .into_iter()
            .zip(done + 1..)
            .map(|(role, pick_slot)| PlayerSlot {
                pick_slot,
                role,
                pool: None,
            })
            .collect();
    }
    match s.format {
        DraftFormat::RankedSolo => s
            .our_players
            .iter()
            .filter(|p| p.pick_slot > done)
            .cloned()
            .collect(),
        DraftFormat::Tournament => {
            let open = m.open_roles(s, s.our_side);
            s.our_players
                .iter()
                .filter(|p| open.contains(&p.role))
                .cloned()
                .collect()
        }
    }
}
