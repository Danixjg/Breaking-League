//! Live mode: the League client's champ select (`lcu-client`) → the same
//! `DraftState` the sandbox uses, plus the connection status the UI shows.

use crate::draft_view::{draft_view_at, DraftSource, DraftView, Progress};
use crate::engines::draft::{DraftModel, DraftState, PlayerSlot, Turn};
use crate::vm::Role;
use champions::Champions;
use lcu_client::{LcuError, LiveDraft, Phase};
use serde::{Deserialize, Serialize};

/// Connection to the League client, as the Draft screen's Live mode shows it.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub enum LcuState {
    /// No lockfile: the client isn't running (or is installed somewhere else).
    NotRunning,
    /// Connected; not in champ select.
    Idle,
    InChampSelect,
    /// Connected but a request failed; retried every poll.
    Error,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct LcuStatus {
    pub state: LcuState,
    /// One line for the UI.
    pub message: String,
}

impl LcuStatus {
    pub fn not_running() -> Self {
        Self {
            state: LcuState::NotRunning,
            message: "League client not found. Start it and enter champ select.".into(),
        }
    }

    /// Status after a poll: the session, or the error that stopped it.
    pub fn from_poll(result: &Result<Option<LiveDraft>, LcuError>) -> Self {
        match result {
            Ok(Some(_)) => Self {
                state: LcuState::InChampSelect,
                message: "In champ select.".into(),
            },
            Ok(None) => Self {
                state: LcuState::Idle,
                message: "Connected. Waiting for champ select.".into(),
            },
            Err(LcuError::NotRunning) => Self::not_running(),
            Err(e) => Self {
                state: LcuState::Error,
                message: e.to_string(),
            },
        }
    }
}

/// Our five players in the client's pick order (cell order), with their assigned
/// roles; a player without one (blind pick, customs) gets the first role left.
pub fn our_players(live: &LiveDraft) -> Vec<PlayerSlot> {
    let ours: Vec<_> = live
        .players
        .iter()
        .filter(|p| p.side == live.our_side)
        .collect();
    let mut free: Vec<Role> = crate::vm::ROLES
        .into_iter()
        .filter(|r| !ours.iter().any(|p| p.role == Some(*r)))
        .collect();
    free.reverse();
    ours.iter()
        .zip(1u8..)
        .map(|(p, pick_slot)| PlayerSlot {
            pick_slot,
            role: p
                .role
                .or_else(|| free.pop())
                .unwrap_or(core_model::Role::Top),
            pool: None,
        })
        .collect()
}

/// The live session as a `DraftState` for the draft engine and `draft_view`.
pub fn live_state(live: &LiveDraft) -> DraftState {
    let mut s = DraftState::new(live.format, live.our_side).with_players(our_players(live));
    s.actions = live.actions.clone();
    s
}

/// Turn and completion as the client reports them: the client is the source of
/// truth (it knows the planning phase, and a turn in progress), so the action
/// list is not counted. Skipped bans are kept in that list as
/// [`draft_engine::NO_BAN`], so the two agree.
pub fn live_progress(live: &LiveDraft) -> Progress {
    Progress {
        turn: live.turn.as_ref().map(|t| Turn {
            seq: u8::try_from(live.actions.len()).unwrap_or(u8::MAX),
            side: t.side,
            kind: t.kind,
        }),
        complete: live.phase == Phase::Finalization,
    }
}

/// The Draft screen for the live session.
pub fn live_view(
    live: &LiveDraft,
    model: &DraftModel,
    champions: &Champions,
    role: Option<Role>,
    stub: bool,
) -> DraftView {
    draft_view_at(
        &live_state(live),
        live_progress(live),
        model,
        champions,
        DraftSource::Live,
        role,
        stub,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Side};
    use lcu_client::LivePlayer;

    fn player(cell: u32, side: Side, role: Option<core_model::Role>) -> LivePlayer {
        LivePlayer {
            cell,
            side,
            role,
            champion: None,
            is_local: cell == 7,
        }
    }

    fn live(roles: [Option<core_model::Role>; 5]) -> LiveDraft {
        let mut players: Vec<_> = (0..5).map(|c| player(c, Side::Blue, None)).collect();
        players.extend(roles.iter().zip(5..).map(|(r, c)| player(c, Side::Red, *r)));
        LiveDraft {
            phase: Phase::BanPick,
            format: DraftFormat::RankedSolo,
            our_side: Side::Red,
            local_cell: 7,
            actions: vec![
                DraftAction {
                    seq: 0,
                    side: Side::Blue,
                    kind: ActionKind::Ban,
                    champion: ChampionId("Aatrox".into()),
                    team: None,
                },
                DraftAction {
                    seq: 1,
                    side: Side::Red,
                    kind: ActionKind::Ban,
                    champion: ChampionId("Ahri".into()),
                    team: None,
                },
            ],
            players,
            turn: None,
            unknown_champion_keys: vec![],
        }
    }

    #[test]
    fn our_players_follow_cell_order_and_assigned_roles() {
        use core_model::Role::*;
        let l = live([Some(Jungle), Some(Top), Some(Mid), Some(Support), Some(Bot)]);
        let p = our_players(&l);
        assert_eq!(
            p.iter().map(|p| (p.pick_slot, p.role)).collect::<Vec<_>>(),
            vec![(1, Jungle), (2, Top), (3, Mid), (4, Support), (5, Bot)]
        );
    }

    #[test]
    fn missing_roles_get_the_roles_left_over() {
        use core_model::Role::*;
        let l = live([None, Some(Top), None, Some(Support), None]);
        let roles: Vec<_> = our_players(&l).iter().map(|p| p.role).collect();
        assert_eq!(roles, vec![Jungle, Top, Mid, Support, Bot]);
    }

    #[test]
    fn live_state_carries_side_format_and_actions() {
        let l = live([None; 5]);
        let s = live_state(&l);
        assert_eq!(s.our_side, Side::Red);
        assert_eq!(s.format, DraftFormat::RankedSolo);
        assert_eq!(s.actions.len(), 2);
        assert!(s.is_unavailable(&ChampionId("Ahri".into())));
        // Two of ten ranked bans are in, so it's still the ban phase.
        assert_eq!(s.next_turn().map(|t| t.kind), Some(ActionKind::Ban));
    }

    /// Bans and picks in ranked order, with blue's third ban skipped (the
    /// client sends champion 0; lcu-client keeps it as a skipped ban).
    fn after_skipped_ban(picks: usize) -> Vec<DraftAction> {
        let champs = Champions::load_bundled().unwrap();
        let mut ids = champs.all().map(|c| c.id.clone());
        let mut out = Vec::new();
        let mut push = |side, kind, skip: bool| {
            let champion = if skip {
                ChampionId(lcu_client::SKIPPED_BAN.into())
            } else {
                ids.next().unwrap()
            };
            out.push(DraftAction {
                seq: u8::try_from(out.len()).unwrap(),
                side,
                kind,
                champion,
                team: None,
            })
        };
        for i in 0..5 {
            push(Side::Blue, ActionKind::Ban, i == 2);
            push(Side::Red, ActionKind::Ban, false);
        }
        // Ranked pick order: B, RR, BB, RR, BB, R.
        let order = [
            Side::Blue,
            Side::Red,
            Side::Red,
            Side::Blue,
            Side::Blue,
            Side::Red,
            Side::Red,
            Side::Blue,
            Side::Blue,
            Side::Red,
        ];
        for side in order.into_iter().take(picks) {
            push(side, ActionKind::Pick, false);
        }
        out
    }

    fn view_of(l: &LiveDraft) -> DraftView {
        let c = Champions::load_bundled().unwrap();
        live_view(l, &DraftModel::train(&[], &c), &c, None, true)
    }

    #[test]
    fn after_a_skipped_ban_the_view_shows_the_clients_turn() {
        let mut l = live([None; 5]);
        l.actions = after_skipped_ban(0);
        l.turn = Some(lcu_client::LiveTurn {
            side: Side::Blue,
            kind: ActionKind::Pick,
            actor_cell: 0,
            ours: false,
        });
        // The engine, replaying the kept list, agrees with the client.
        let next = live_state(&l).next_turn().expect("a turn");
        assert_eq!((next.side, next.kind), (Side::Blue, ActionKind::Pick));
        let v = view_of(&l);
        let t = v.turn.expect("a turn");
        assert_eq!(
            (t.side, t.kind, t.ours),
            (crate::vm::Side::Blue, crate::vm::ActionKind::Pick, false)
        );
        assert_eq!(v.suggestions_for, Some(crate::vm::Side::Blue));
        assert!(!v.complete);
    }

    #[test]
    fn after_a_skipped_ban_a_finished_draft_is_complete() {
        let mut l = live([None; 5]);
        l.actions = after_skipped_ban(10);
        l.phase = Phase::Finalization;
        l.turn = None;
        assert!(live_state(&l).next_turn().is_none());
        let v = view_of(&l);
        assert!(v.turn.is_none());
        assert!(v.complete);
        assert!(v.suggestions.is_empty());
        // The skipped slot reads "No ban" and holds no champion.
        let ban = &v.blue.bans[2];
        assert_eq!(
            (ban.champion.as_deref(), ban.name.as_deref()),
            (None, Some("No ban"))
        );
    }

    #[test]
    fn the_clients_skipped_ban_is_the_engines() {
        assert_eq!(lcu_client::SKIPPED_BAN, draft_engine::NO_BAN);
    }

    #[test]
    fn planning_is_not_complete() {
        let mut l = live([None; 5]);
        l.actions.clear();
        l.phase = Phase::Planning;
        l.turn = None;
        let v = view_of(&l);
        assert!(v.turn.is_none());
        assert!(!v.complete);
    }

    #[test]
    fn status_lines() {
        assert_eq!(
            LcuStatus::from_poll(&Err(LcuError::NotRunning)).state,
            LcuState::NotRunning
        );
        assert_eq!(LcuStatus::from_poll(&Ok(None)).state, LcuState::Idle);
        assert_eq!(
            LcuStatus::from_poll(&Ok(Some(live([None; 5])))).state,
            LcuState::InChampSelect
        );
        let err = LcuStatus::from_poll(&Err(LcuError::Http("timeout".into())));
        assert_eq!(err.state, LcuState::Error);
        assert!(err.message.contains("timeout"));
    }
}
