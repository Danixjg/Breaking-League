//! Draft sandbox: click to add picks/bans, undo, reset, switch format, set each
//! player's role and pool. Plain data around `DraftState`; no engine state.

use crate::draft_view::default_players;
use crate::engines::draft::DraftState;
use crate::vm::{DraftFormat, Role, Side};
use champions::Champions;
use core_model::ChampionId;

#[derive(Clone, Debug, PartialEq)]
pub struct Sandbox {
    pub state: DraftState,
}

impl Default for Sandbox {
    fn default() -> Self {
        Self::new(DraftFormat::RankedSolo, Side::Blue)
    }
}

impl Sandbox {
    pub fn new(format: DraftFormat, our_side: Side) -> Self {
        Self {
            state: DraftState::new(format.into(), our_side.into()).with_players(default_players()),
        }
    }

    /// Start over with a format and side, keeping our players' roles and pools.
    pub fn reset(&mut self, format: DraftFormat, our_side: Side) {
        let players = std::mem::take(&mut self.state.our_players);
        self.state = DraftState::new(format.into(), our_side.into()).with_players(players);
    }

    /// Add `champion` for the side to move. In Ranked Solo's simultaneous ban
    /// phase `side` picks which team bans; otherwise it must match the turn.
    pub fn apply(
        &mut self,
        champions: &Champions,
        champion: &str,
        side: Option<Side>,
    ) -> Result<(), String> {
        let id = ChampionId(champion.to_string());
        if champions.by_id(&id).is_none() {
            return Err(format!("unknown champion {champion}"));
        }
        let turn = self
            .state
            .next_turn()
            .ok_or_else(|| "the draft is complete".to_string())?;
        let side = side.map_or(turn.side, Into::into);
        self.state
            .apply(side, turn.kind, id)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn undo(&mut self) -> bool {
        self.state.undo().is_some()
    }

    /// Set the role and pool of the player in `pick_slot` (1–5). Roles stay unique:
    /// the player who had `role` takes this player's old role. An empty pool means
    /// "plays anything".
    pub fn set_player(
        &mut self,
        champions: &Champions,
        pick_slot: u8,
        role: Role,
        pool: Option<Vec<String>>,
    ) -> Result<(), String> {
        let players = &mut self.state.our_players;
        let i = players
            .iter()
            .position(|p| p.pick_slot == pick_slot)
            .ok_or_else(|| format!("no player in pick slot {pick_slot}"))?;
        let pool = match pool {
            Some(ids) if !ids.is_empty() => {
                let mut out = Vec::with_capacity(ids.len());
                for c in ids {
                    let id = ChampionId(c);
                    if champions.by_id(&id).is_none() {
                        return Err(format!("unknown champion {id}"));
                    }
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
                Some(out)
            }
            _ => None,
        };
        let new_role: core_model::Role = role.into();
        let old_role = players[i].role;
        if let Some(other) = players.iter_mut().find(|p| p.role == new_role) {
            other.role = old_role;
        }
        players[i].role = new_role;
        players[i].pool = pool;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::ActionKind;

    fn champs() -> Champions {
        Champions::load_bundled().unwrap()
    }

    #[test]
    fn starts_as_ranked_on_blue_with_five_players() {
        let s = Sandbox::default();
        assert_eq!(s.state.format, core_model::DraftFormat::RankedSolo);
        assert_eq!(s.state.our_players.len(), 5);
        assert!(s.state.actions.is_empty());
    }

    #[test]
    fn apply_follows_the_turn_and_undo_reverts_it() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Red);
        s.apply(&c, "Ahri", None).unwrap();
        assert_eq!(s.state.actions[0].side, core_model::Side::Blue);
        assert_eq!(s.state.actions[0].kind, ActionKind::Ban);
        assert!(s.apply(&c, "Ahri", None).is_err(), "already banned");
        assert!(s.apply(&c, "NotAChampion", None).is_err());
        assert!(s.undo());
        assert!(s.state.actions.is_empty());
        assert!(!s.undo());
    }

    #[test]
    fn tournament_rejects_the_wrong_side() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        assert!(s.apply(&c, "Ahri", Some(Side::Red)).is_err());
    }

    #[test]
    fn ranked_bans_can_come_from_either_side() {
        let c = champs();
        let mut s = Sandbox::default();
        s.apply(&c, "Ahri", Some(Side::Red)).unwrap();
        s.apply(&c, "Zed", Some(Side::Red)).unwrap();
        assert_eq!(s.state.count(core_model::Side::Red, ActionKind::Ban), 2);
    }

    #[test]
    fn reset_changes_format_and_keeps_players() {
        let c = champs();
        let mut s = Sandbox::default();
        s.set_player(&c, 1, Role::Mid, Some(vec!["Ahri".into()]))
            .unwrap();
        s.apply(&c, "Zed", None).unwrap();
        s.reset(DraftFormat::Tournament, Side::Red);
        assert!(s.state.actions.is_empty());
        assert_eq!(s.state.format, core_model::DraftFormat::Tournament);
        assert_eq!(s.state.our_side, core_model::Side::Red);
        assert_eq!(s.state.our_players[0].role, core_model::Role::Mid);
    }

    #[test]
    fn setting_a_role_swaps_with_the_player_who_had_it() {
        let c = champs();
        let mut s = Sandbox::default();
        // Slot 1 is Top, slot 3 is Mid by default.
        s.set_player(&c, 1, Role::Mid, None).unwrap();
        let roles: Vec<core_model::Role> = s.state.our_players.iter().map(|p| p.role).collect();
        assert_eq!(roles[0], core_model::Role::Mid);
        assert_eq!(roles[2], core_model::Role::Top);
        let mut unique = roles.clone();
        unique.sort_by_key(|r| format!("{r:?}"));
        unique.dedup();
        assert_eq!(unique.len(), 5);
    }

    #[test]
    fn pools_are_validated_deduplicated_and_empty_means_any() {
        let c = champs();
        let mut s = Sandbox::default();
        s.set_player(
            &c,
            2,
            Role::Jungle,
            Some(vec!["LeeSin".into(), "LeeSin".into()]),
        )
        .unwrap();
        assert_eq!(
            s.state.our_players[1].pool,
            Some(vec![ChampionId("LeeSin".into())])
        );
        s.set_player(&c, 2, Role::Jungle, Some(vec![])).unwrap();
        assert_eq!(s.state.our_players[1].pool, None);
        assert!(s
            .set_player(&c, 2, Role::Jungle, Some(vec!["Nope".into()]))
            .is_err());
        assert!(s.set_player(&c, 9, Role::Jungle, None).is_err());
    }
}
