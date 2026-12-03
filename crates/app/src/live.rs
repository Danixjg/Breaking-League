//! Live mode: the League client's champ select (`lcu-client`) → the same
//! `DraftState` the sandbox uses, plus the connection status the UI shows.

use crate::engines::draft::{DraftState, PlayerSlot};
use crate::vm::Role;
use lcu_client::{LcuError, LiveDraft};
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
    let mut free: Vec<Role> = Role::ALL
        .into_iter()
        .filter(|r| !ours.iter().any(|p| p.role == Some((*r).into())))
        .collect();
    free.reverse();
    ours.iter()
        .zip(1u8..)
        .map(|(p, pick_slot)| PlayerSlot {
            pick_slot,
            role: p
                .role
                .or_else(|| free.pop().map(Into::into))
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Side};
    use lcu_client::{LivePlayer, Phase};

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
