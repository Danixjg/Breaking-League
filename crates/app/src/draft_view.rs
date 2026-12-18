//! Draft screen view model: a `DraftState` (sandbox or live) plus the draft model →
//! two columns of ban/pick slots, the current turn, top-5 suggestions with evidence
//! lines, and the pick-order plan.

use crate::engines::draft::{
    is_skipped_ban, DraftModel, DraftState, Evidence, EvidenceKind, Fearless, PickPlan, PlayerSlot,
    Turn,
};
use crate::vm::{ActionKind, DraftFormat, Role, Side};
use champions::Champions;
use core_model::{ChampionId, DraftAction};
use serde::{Deserialize, Serialize};

/// Suggestions shown per turn.
pub const SUGGESTIONS: usize = 5;

#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftSource {
    Sandbox,
    Live,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SlotView {
    /// Champion id once picked/banned; `None` for a skipped ban.
    pub champion: Option<String>,
    /// The champion's name, or "No ban" for a skipped ban.
    pub name: Option<String>,
    /// This slot is the one being filled now.
    pub active: bool,
    /// For our picks: "Slot 2 · Jungle".
    pub label: Option<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SideView {
    pub side: Side,
    pub ours: bool,
    pub bans: Vec<SlotView>,
    pub picks: Vec<SlotView>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct TurnView {
    pub seq: u8,
    pub side: Side,
    pub kind: ActionKind,
    pub ours: bool,
    /// "Blue ban 3 of 5", "Ban phase: both teams ban".
    pub text: String,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SuggestionView {
    pub champion: String,
    pub name: String,
    pub score: f32,
    /// One readable line per evidence item ("Picked or banned in 68% of games, n = 412").
    pub evidence: Vec<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PlanRow {
    pub slot: u8,
    pub champion: String,
    pub name: String,
    pub role: Role,
    pub for_slot: u8,
    /// "Slot 2 locks Ahri for Slot 5, then trade".
    pub text: String,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PlanView {
    pub rows: Vec<PlanRow>,
    pub trades: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PlayerView {
    pub pick_slot: u8,
    pub role: Role,
    /// Champion ids; `None` = plays anything.
    pub pool: Option<Vec<String>>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct DraftView {
    pub source: DraftSource,
    pub format: DraftFormat,
    pub our_side: Side,
    pub blue: SideView,
    pub red: SideView,
    pub turn: Option<TurnView>,
    /// Who the suggestions are for (the side whose turn it is).
    pub suggestions_for: Option<Side>,
    pub suggestions: Vec<SuggestionView>,
    /// Role the pick suggestions were filtered to.
    pub suggestion_role: Option<Role>,
    pub plan: PlanView,
    pub players: Vec<PlayerView>,
    pub can_undo: bool,
    pub complete: bool,
    /// No trained draft model is loaded: suggestions carry no statistics.
    pub stub: bool,
    /// The sandbox series this draft belongs to (`None` outside a series and in Live mode).
    pub series: Option<SeriesView>,
}

/// Fearless rule of a sandbox series (`draft_engine::Fearless`, for the UI).
#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FearlessMode {
    /// Every game is a fresh draft.
    Off,
    /// Champions picked in an earlier game are locked for both teams.
    Hard,
}

impl From<FearlessMode> for Fearless {
    fn from(m: FearlessMode) -> Self {
        match m {
            FearlessMode::Off => Fearless::Off,
            FearlessMode::Hard => Fearless::Hard,
        }
    }
}

impl From<Fearless> for FearlessMode {
    fn from(f: Fearless) -> Self {
        match f {
            Fearless::Off => FearlessMode::Off,
            Fearless::Hard => FearlessMode::Hard,
        }
    }
}

/// A best-of series in the sandbox, with its Fearless locks.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SeriesView {
    /// 1-based number of the game on screen: the one being drafted, or the
    /// last game played once the series is over.
    pub game: u8,
    pub best_of: u8,
    pub fearless: FearlessMode,
    pub wins: u8,
    pub losses: u8,
    /// Champions nobody can pick this game, in game and draft order.
    pub locked: Vec<LockedView>,
    /// The draft is complete and the series isn't decided: "Next game" works.
    pub can_next: bool,
    /// A team has won the majority, or every game was played.
    pub over: bool,
}

/// A champion locked by Fearless.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct LockedView {
    pub champion: String,
    pub name: String,
    /// The game it was played in (1-based).
    pub game: u8,
    /// Played by our team (else by the opponent).
    pub ours: bool,
}

/// Our five players in pick order, roles Top → Support, open pools.
pub fn default_players() -> Vec<PlayerSlot> {
    crate::vm::ROLES
        .iter()
        .zip(1u8..)
        .map(|(&role, pick_slot)| PlayerSlot {
            pick_slot,
            role,
            pool: None,
        })
        .collect()
}

/// What a skipped ban slot shows.
pub const NO_BAN_NAME: &str = "No ban";

pub(crate) fn name_of(champions: &Champions, id: &ChampionId) -> String {
    if lcu_client::is_unknown_champion(id) {
        return "Unknown champion".into();
    }
    champions
        .by_id(id)
        .map_or_else(|| id.0.clone(), |c| c.name.clone())
}

fn pct(v: f32) -> i32 {
    // Rounded percentage of a share in 0..=1.
    (v * 100.0).round() as i32
}

/// One readable line for an evidence item, with its sample size.
pub fn evidence_line(e: &Evidence, champions: &Champions) -> String {
    match &e.kind {
        EvidenceKind::Presence => format!(
            "Picked or banned in {}% of games, n = {}",
            pct(e.value),
            e.sample
        ),
        EvidenceKind::WinRate => format!("Won {}% of games, n = {}", pct(e.value), e.sample),
        EvidenceKind::RoleShare => {
            format!(
                "Played in this role {}% of the time, n = {}",
                pct(e.value),
                e.sample
            )
        }
        EvidenceKind::ResponseTo(x) => format!(
            "Taken after {} ×{:.2} more often, n = {}",
            name_of(champions, x),
            e.value,
            e.sample
        ),
        EvidenceKind::Flex => format!(
            "Flex pick: played in {} roles, n = {}",
            e.value.round() as i32,
            e.sample
        ),
        EvidenceKind::Contested => format!(
            "{}% chance the enemy takes it before our turn",
            pct(e.value)
        ),
        EvidenceKind::OwnPool => {
            format!("In {} of our players' pools (ban penalty)", e.sample)
        }
    }
}

fn slot_label(players: &[PlayerSlot], slot: u8) -> String {
    match players.iter().find(|p| p.pick_slot == slot) {
        Some(p) => format!("Slot {slot} · {:?}", p.role),
        None => format!("Slot {slot}"),
    }
}

fn side_view(
    s: &DraftState,
    next: Option<Turn>,
    side: core_model::Side,
    champions: &Champions,
) -> SideView {
    let ours = side == s.our_side;
    let of = |kind: core_model::ActionKind| -> Vec<&DraftAction> {
        s.actions
            .iter()
            .filter(|a| a.side == side && a.kind == kind)
            .collect()
    };
    let slots = |kind: core_model::ActionKind| -> Vec<SlotView> {
        let done = of(kind);
        let active_here = next.is_some_and(|t| t.side == side && t.kind == kind)
            || (s.format == core_model::DraftFormat::RankedSolo
                && kind == core_model::ActionKind::Ban
                && next.is_some_and(|t| t.kind == kind));
        (0..5)
            .map(|i| {
                let action = done.get(i).filter(|a| !is_skipped_ban(a));
                let skipped = done.get(i).is_some_and(|a| is_skipped_ban(a));
                SlotView {
                    champion: action.map(|a| a.champion.0.clone()),
                    name: if skipped {
                        Some(NO_BAN_NAME.into())
                    } else {
                        action.map(|a| name_of(champions, &a.champion))
                    },
                    active: active_here && i == done.len(),
                    label: (ours && kind == core_model::ActionKind::Pick)
                        .then(|| slot_label(&s.our_players, (i + 1) as u8)),
                }
            })
            .collect()
    };
    SideView {
        side,
        ours,
        bans: slots(core_model::ActionKind::Ban),
        picks: slots(core_model::ActionKind::Pick),
    }
}

fn turn_view(s: &DraftState, t: Option<Turn>) -> Option<TurnView> {
    let t = t?;
    let side: Side = t.side;
    let kind: ActionKind = t.kind;
    let text = if s.format == core_model::DraftFormat::RankedSolo && kind == ActionKind::Ban {
        format!("Ban phase: both teams ban ({} of 10 done)", s.actions.len())
    } else {
        let n = s.count(t.side, t.kind) + 1;
        let what = if kind == ActionKind::Ban {
            "ban"
        } else {
            "pick"
        };
        format!("{side:?} {what} {n} of 5")
    };
    Some(TurnView {
        seq: t.seq,
        side,
        kind,
        ours: t.side == s.our_side,
        text,
    })
}

fn plan_view(plan: &PickPlan, champions: &Champions) -> PlanView {
    let rows = plan
        .picks
        .iter()
        .map(|p| {
            let name = name_of(champions, &p.champion);
            let text = if p.slot == p.for_slot {
                format!("Slot {} locks {name} ({:?})", p.slot, p.role)
            } else {
                format!(
                    "Slot {} locks {name} for Slot {}, then trade",
                    p.slot, p.for_slot
                )
            };
            PlanRow {
                slot: p.slot,
                champion: p.champion.0.clone(),
                name,
                role: p.role,
                for_slot: p.for_slot,
                text,
            }
        })
        .collect();
    PlanView {
        rows,
        trades: plan
            .trades
            .iter()
            .map(|(a, b)| format!("Trade: Slot {a} ↔ Slot {b}"))
            .collect(),
        notes: plan
            .rationale
            .iter()
            .map(|e| evidence_line(e, champions))
            .collect(),
    }
}

/// The pick role to suggest for: the explicit filter, else the role of the player
/// on the side to move who picks next.
fn pick_role(s: &DraftState, role: Option<Role>) -> Option<core_model::Role> {
    role.or_else(|| {
        let slot = s.count(s.our_side, core_model::ActionKind::Pick) + 1;
        s.our_players
            .iter()
            .find(|p| usize::from(p.pick_slot) == slot)
            .map(|p| p.role)
    })
}

/// Whose move it is and whether drafting is over. The sandbox derives both from
/// its own action list; Live mode takes them from the League client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub turn: Option<Turn>,
    pub complete: bool,
}

impl Progress {
    /// From the state's own action list (sandbox).
    pub fn of(s: &DraftState) -> Self {
        let turn = s.next_turn();
        Self {
            turn,
            complete: turn.is_none(),
        }
    }
}

/// The Draft screen for a state whose turn follows from its action list.
pub fn draft_view(
    s: &DraftState,
    model: &DraftModel,
    champions: &Champions,
    source: DraftSource,
    role: Option<Role>,
    stub: bool,
) -> DraftView {
    draft_view_at(s, Progress::of(s), model, champions, source, role, stub)
}

/// The Draft screen with the turn and completion given by the caller. `role`
/// filters pick suggestions (None = the next player's role).
pub fn draft_view_at(
    s: &DraftState,
    progress: Progress,
    model: &DraftModel,
    champions: &Champions,
    source: DraftSource,
    role: Option<Role>,
    stub: bool,
) -> DraftView {
    let turn = progress.turn;
    // Suggestions are for whoever moves; for the enemy, score from their side.
    let (suggestions_for, suggestions, suggestion_role) = match turn {
        None => (None, Vec::new(), None),
        Some(t) => {
            let mut view_state = s.clone();
            if t.side != s.our_side {
                view_state.our_side = t.side;
                view_state.our_players = Vec::new();
            }
            let (list, r) = if t.kind == core_model::ActionKind::Ban {
                (model.suggest_bans(&view_state, SUGGESTIONS), None)
            } else {
                let r = pick_role(&view_state, role);
                (model.suggest_picks(&view_state, r, SUGGESTIONS), r)
            };
            let views = list
                .iter()
                .map(|sg| SuggestionView {
                    champion: sg.champion.0.clone(),
                    name: name_of(champions, &sg.champion),
                    score: sg.score,
                    evidence: sg
                        .evidence
                        .iter()
                        .map(|e| evidence_line(e, champions))
                        .collect(),
                })
                .collect();
            (Some(t.side), views, r)
        }
    };
    DraftView {
        source,
        format: s.format,
        our_side: s.our_side,
        blue: side_view(s, turn, core_model::Side::Blue, champions),
        red: side_view(s, turn, core_model::Side::Red, champions),
        turn: turn_view(s, turn),
        suggestions_for,
        suggestions,
        suggestion_role,
        plan: plan_view(&model.plan_pick_order(s), champions),
        players: s
            .our_players
            .iter()
            .map(|p| PlayerView {
                pick_slot: p.pick_slot,
                role: p.role,
                pool: p
                    .pool
                    .as_ref()
                    .map(|pool| pool.iter().map(|c| c.0.clone()).collect()),
            })
            .collect(),
        can_undo: !s.actions.is_empty(),
        complete: progress.complete,
        stub,
        series: None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::engines::draft::PlannedPick;
    use core_model::{ActionKind as K, DraftFormat as F, Side as S};

    fn champs() -> Champions {
        Champions::load_bundled().unwrap()
    }

    fn id(s: &str) -> ChampionId {
        ChampionId(s.into())
    }

    fn state(format: F) -> DraftState {
        DraftState::new(format, S::Blue).with_players(default_players())
    }

    fn view(s: &DraftState) -> DraftView {
        let c = champs();
        draft_view(
            s,
            &DraftModel::train(&[], &c),
            &c,
            DraftSource::Sandbox,
            None,
            true,
        )
    }

    #[test]
    fn unknown_live_champions_are_named_as_unknown() {
        let c = champs();
        assert_eq!(
            name_of(&c, &lcu_client::unknown_champion(9999)),
            "Unknown champion"
        );
        assert_eq!(name_of(&c, &id("Ahri")), "Ahri");
    }

    #[test]
    fn empty_tournament_draft_highlights_blues_first_ban() {
        let v = view(&state(F::Tournament));
        assert_eq!(v.blue.bans.len(), 5);
        assert_eq!(v.red.picks.len(), 5);
        assert!(v.blue.bans[0].active);
        assert!(!v.red.bans[0].active);
        assert_eq!(v.blue.bans.iter().filter(|s| s.active).count(), 1);
        let t = v.turn.unwrap();
        assert_eq!(
            (t.side, t.kind, t.ours),
            (Side::Blue, ActionKind::Ban, true)
        );
        assert_eq!(t.text, "Blue ban 1 of 5");
        assert_eq!(v.suggestions.len(), SUGGESTIONS);
        assert_eq!(v.suggestions_for, Some(Side::Blue));
        assert!(!v.can_undo && !v.complete && v.stub);
    }

    #[test]
    fn slots_fill_in_order_and_names_are_resolved() {
        let mut s = state(F::Tournament);
        s.apply(S::Blue, K::Ban, id("MonkeyKing")).unwrap();
        s.apply(S::Red, K::Ban, id("Ahri")).unwrap();
        let v = view(&s);
        assert_eq!(v.blue.bans[0].champion.as_deref(), Some("MonkeyKing"));
        assert_eq!(v.blue.bans[0].name.as_deref(), Some("Wukong"));
        assert_eq!(v.red.bans[0].name.as_deref(), Some("Ahri"));
        assert!(v.blue.bans[1].active);
        assert!(v.can_undo);
    }

    #[test]
    fn a_skipped_ban_fills_its_slot_without_a_champion() {
        let mut s = state(F::Tournament);
        s.skip_ban(S::Blue).unwrap();
        s.apply(S::Red, K::Ban, id("Ahri")).unwrap();
        let v = view(&s);
        let b = &v.blue.bans[0];
        assert_eq!(
            (b.champion.as_deref(), b.name.as_deref()),
            (None, Some("No ban"))
        );
        assert!(!b.active);
        assert_eq!(v.red.bans[0].champion.as_deref(), Some("Ahri"));
        assert!(v.blue.bans[1].active);
    }

    #[test]
    fn our_pick_slots_carry_player_roles() {
        let v = view(&state(F::Tournament));
        assert_eq!(v.blue.picks[1].label.as_deref(), Some("Slot 2 · Jungle"));
        assert!(v.red.picks[0].label.is_none());
        assert_eq!(v.players.len(), 5);
        assert_eq!(v.players[4].role, Role::Support);
    }

    #[test]
    fn suggestions_never_include_taken_champions() {
        let mut s = state(F::Tournament);
        let c = champs();
        let model = DraftModel::train(&[], &c);
        let first = model.suggest_bans(&s, 1)[0].champion.clone();
        s.apply(S::Blue, K::Ban, first.clone()).unwrap();
        let v = view(&s);
        assert!(v.suggestions.iter().all(|x| x.champion != first.0));
    }

    #[test]
    fn enemy_turn_suggestions_are_for_the_enemy() {
        let mut s = state(F::Tournament);
        s.apply(S::Blue, K::Ban, id("Ahri")).unwrap();
        let v = view(&s);
        assert_eq!(v.suggestions_for, Some(Side::Red));
        assert!(!v.turn.unwrap().ours);
    }

    #[test]
    fn ranked_ban_phase_is_simultaneous_and_picks_follow() {
        let mut s = state(F::RankedSolo);
        let v = view(&s);
        assert!(v.blue.bans[0].active && v.red.bans[0].active);
        assert!(v
            .turn
            .unwrap()
            .text
            .starts_with("Ban phase: both teams ban"));
        let all: Vec<ChampionId> = champs().all().take(10).map(|c| c.id.clone()).collect();
        for (i, c) in all.into_iter().enumerate() {
            let side = if i % 2 == 0 { S::Blue } else { S::Red };
            s.apply(side, K::Ban, c).unwrap();
        }
        let v = view(&s);
        let t = v.turn.unwrap();
        assert_eq!((t.side, t.kind), (Side::Blue, ActionKind::Pick));
        assert!(v.blue.picks[0].active);
        // Our first picker is the Top player, so pick suggestions are for Top.
        assert_eq!(v.suggestion_role, Some(Role::Top));
    }

    #[test]
    fn a_finished_draft_is_complete_with_no_suggestions() {
        let mut s = state(F::Tournament);
        let ids: Vec<ChampionId> = champs().all().take(20).map(|c| c.id.clone()).collect();
        for c in ids {
            let t = s.next_turn().unwrap();
            s.apply(t.side, t.kind, c).unwrap();
        }
        let v = view(&s);
        assert!(v.complete);
        assert!(v.turn.is_none());
        assert!(v.suggestions.is_empty());
        assert!(v
            .blue
            .picks
            .iter()
            .all(|p| p.champion.is_some() && !p.active));
    }

    #[test]
    fn evidence_lines_read_like_the_spec() {
        let c = champs();
        let e = |kind, value, sample| Evidence {
            kind,
            value,
            sample,
        };
        assert_eq!(
            evidence_line(&e(EvidenceKind::Presence, 0.684, 412), &c),
            "Picked or banned in 68% of games, n = 412"
        );
        assert_eq!(
            evidence_line(&e(EvidenceKind::ResponseTo(id("KSante")), 1.5, 23), &c),
            "Taken after K'Sante ×1.50 more often, n = 23"
        );
        assert_eq!(
            evidence_line(&e(EvidenceKind::Contested, 0.4, 3), &c),
            "40% chance the enemy takes it before our turn"
        );
        assert_eq!(
            evidence_line(&e(EvidenceKind::Flex, 3.0, 90), &c),
            "Flex pick: played in 3 roles, n = 90"
        );
    }

    #[test]
    fn plan_rows_describe_locks_and_trades() {
        let c = champs();
        let plan = PickPlan {
            assignments: vec![(2, id("Ahri"))],
            trades: vec![(2, 5)],
            rationale: vec![],
            picks: vec![
                PlannedPick {
                    slot: 1,
                    champion: id("KSante"),
                    role: core_model::Role::Top,
                    for_slot: 1,
                    p_taken: 0.0,
                    score: 0.0,
                    evidence: vec![],
                },
                PlannedPick {
                    slot: 2,
                    champion: id("Ahri"),
                    role: core_model::Role::Support,
                    for_slot: 5,
                    p_taken: 0.6,
                    score: 1.0,
                    evidence: vec![],
                },
            ],
        };
        let v = plan_view(&plan, &c);
        assert_eq!(v.rows[0].text, "Slot 1 locks K'Sante (Top)");
        assert_eq!(v.rows[1].text, "Slot 2 locks Ahri for Slot 5, then trade");
        assert_eq!(v.trades, vec!["Trade: Slot 2 ↔ Slot 5"]);
    }
}
