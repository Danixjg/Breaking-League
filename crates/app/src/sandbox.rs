//! Draft sandbox: click to add picks/bans, undo, reset, switch format, set each
//! player's role and pool. Plain data around `DraftState`; no engine state.

use crate::draft_view::{default_players, name_of, LockedView, SeriesView};
use crate::engines::draft::{DraftState, Fearless, Series};
use crate::vm::{DraftFormat, Role, Side};
use champions::Champions;
use core_model::ChampionId;

#[derive(Clone, Debug, PartialEq)]
pub struct Sandbox {
    pub state: DraftState,
    /// The best-of series the current draft belongs to, if one was started.
    pub series: Option<Series>,
}

impl Default for Sandbox {
    fn default() -> Self {
        Self::new(DraftFormat::RankedSolo, Side::Blue)
    }
}

impl Sandbox {
    pub fn new(format: DraftFormat, our_side: Side) -> Self {
        Self {
            state: DraftState::new(format, our_side).with_players(default_players()),
            series: None,
        }
    }

    /// Replace the draft with `next`, keeping our players' roles and pools.
    fn replace_state(&mut self, next: DraftState) {
        let players = std::mem::take(&mut self.state.our_players);
        self.state = next.with_players(players);
    }

    /// Start the current game over with a format and side, keeping our players.
    /// Inside an undecided series of the same format the Fearless locks stay;
    /// another format, or a decided series, ends the series.
    pub fn reset(&mut self, format: DraftFormat, our_side: Side) {
        if self
            .series
            .as_ref()
            .is_some_and(|s| s.format() != format || s.is_over())
        {
            self.series = None;
        }
        let next = match &self.series {
            Some(series) => series.next_game(our_side),
            None => DraftState::new(format, our_side),
        };
        self.replace_state(next);
    }

    /// Start a best-of-`best_of` series in the current format and side, from an
    /// empty draft (game 1).
    pub fn start_series(&mut self, best_of: u8, fearless: Fearless) -> Result<(), String> {
        let series =
            Series::new(self.state.format, best_of, fearless).map_err(|e| e.to_string())?;
        let next = series.next_game(self.state.our_side);
        self.series = Some(series);
        self.replace_state(next);
        Ok(())
    }

    /// Record the finished draft (and its result, if known) and start the next
    /// game on `our_side`, with the series' locks. If that game decided the
    /// series, its draft stays: there is no next game.
    pub fn next_game(&mut self, we_won: Option<bool>, our_side: Side) -> Result<(), String> {
        let series = self
            .series
            .as_mut()
            .ok_or_else(|| "no series in progress".to_string())?;
        series
            .finish_game(&self.state, we_won)
            .map_err(|e| e.to_string())?;
        if !series.is_over() {
            let next = series.next_game(our_side);
            self.replace_state(next);
        }
        Ok(())
    }

    /// Leave the series: the current draft stays, without Fearless locks.
    pub fn end_series(&mut self) {
        self.series = None;
        self.state.locked.clear();
    }

    /// The series as the Draft screen shows it.
    pub fn series_view(&self, champions: &Champions) -> Option<SeriesView> {
        let series = self.series.as_ref()?;
        let (wins, losses) = series.score();
        let over = series.is_over();
        // The locks of the game on screen, in game and draft order.
        let locked = series
            .used()
            .into_iter()
            .filter(|u| self.state.locked.contains(&u.champion))
            .map(|u| LockedView {
                name: name_of(champions, &u.champion),
                champion: u.champion.0,
                game: u.game,
                ours: u.ours,
            })
            .collect();
        // Once decided, the screen shows the last game played.
        let game = if over {
            u8::try_from(series.games().len()).unwrap_or(u8::MAX)
        } else {
            series.game_number()
        };
        Some(SeriesView {
            game,
            best_of: series.best_of(),
            fearless: series.fearless().into(),
            wins,
            losses,
            locked,
            can_next: !over && self.state.next_turn().is_none(),
            over,
        })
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

    /// `true` when [`Sandbox::undo`] would change something.
    pub fn can_undo(&self) -> bool {
        !self.state.actions.is_empty()
            || self.series.as_ref().is_some_and(|s| !s.games().is_empty())
    }

    /// Undo the last action; on an empty draft inside a series, reopen the
    /// previous game as it was finished. In a decided series, the draft on
    /// screen is the last game: undo first takes its result back.
    pub fn undo(&mut self) -> bool {
        if let Some(series) = self.series.as_mut().filter(|s| s.is_over()) {
            if let Some(last) = series.reopen_last_game() {
                self.replace_state(last);
                return true;
            }
        }
        if self.state.undo().is_some() {
            return true;
        }
        match self.series.as_mut().and_then(Series::reopen_last_game) {
            Some(previous) => {
                self.replace_state(previous);
                true
            }
            None => false,
        }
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
        let new_role: core_model::Role = role;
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
    use crate::draft_view::FearlessMode;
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

    /// Fill the rest of the draft with the first available champions.
    fn finish_draft(s: &mut Sandbox, c: &Champions) {
        let ids: Vec<String> = c.all().map(|x| x.id.0.clone()).collect();
        let mut i = 0;
        while s.state.next_turn().is_some() {
            if !s.state.is_unavailable(&ChampionId(ids[i].clone())) {
                s.apply(c, &ids[i], None).unwrap();
            }
            i += 1;
        }
    }

    fn our_picks(s: &Sandbox) -> Vec<ChampionId> {
        s.state
            .picks(s.state.our_side)
            .into_iter()
            .cloned()
            .collect()
    }

    #[test]
    fn a_fearless_series_locks_earlier_picks_in_the_next_game() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(3, Fearless::Hard).unwrap();
        assert!(s.state.locked.is_empty());
        finish_draft(&mut s, &c);
        let game1 = our_picks(&s);
        s.next_game(Some(true), Side::Red).unwrap();
        assert!(s.state.actions.is_empty());
        assert_eq!(s.state.our_side, core_model::Side::Red);
        assert_eq!(s.state.locked.len(), 10);
        assert!(game1.iter().all(|p| s.state.locked.contains(p)));
        // A locked champion can't be banned or picked.
        assert!(s.apply(&c, &game1[0].0, None).is_err());
        // Our players and their pools stay.
        assert_eq!(s.state.our_players.len(), 5);
    }

    #[test]
    fn the_next_game_needs_a_finished_draft_and_a_series() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        assert!(s.next_game(None, Side::Blue).is_err(), "no series");
        s.start_series(3, Fearless::Hard).unwrap();
        s.apply(&c, "Ahri", None).unwrap();
        assert!(s.next_game(None, Side::Blue).is_err(), "draft not finished");
        assert_eq!(s.state.actions.len(), 1);
        assert!(s.start_series(2, Fearless::Hard).is_err());
    }

    #[test]
    fn reset_restarts_the_game_but_keeps_the_series_locks() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(3, Fearless::Hard).unwrap();
        finish_draft(&mut s, &c);
        s.next_game(None, Side::Blue).unwrap();
        s.apply(&c, "Zyra", None).unwrap();
        s.reset(DraftFormat::Tournament, Side::Red);
        assert!(s.state.actions.is_empty());
        assert_eq!(s.state.locked.len(), 10);
        assert!(s.series.is_some());
        // Another format ends the series.
        s.reset(DraftFormat::RankedSolo, Side::Red);
        assert!(s.series.is_none());
        assert!(s.state.locked.is_empty());
    }

    #[test]
    fn undo_on_an_empty_game_reopens_the_previous_one() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(3, Fearless::Hard).unwrap();
        finish_draft(&mut s, &c);
        let game1 = s.state.actions.clone();
        s.next_game(None, Side::Red).unwrap();
        assert!(s.can_undo(), "an empty game 2 can still go back to game 1");
        assert!(s.undo());
        assert_eq!(s.state.actions, game1);
        assert_eq!(s.state.our_side, core_model::Side::Blue);
        assert!(s.state.locked.is_empty());
        assert_eq!(s.series.as_ref().unwrap().game_number(), 1);
    }

    #[test]
    fn ending_the_series_clears_the_locks() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(3, Fearless::Hard).unwrap();
        finish_draft(&mut s, &c);
        s.next_game(None, Side::Blue).unwrap();
        s.end_series();
        assert!(s.series.is_none());
        assert!(s.state.locked.is_empty());
    }

    #[test]
    fn the_series_view_names_locked_champions_and_who_played_them() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        assert!(s.series_view(&c).is_none());
        s.start_series(3, Fearless::Hard).unwrap();
        let v = s.series_view(&c).unwrap();
        assert_eq!((v.game, v.best_of, v.fearless), (1, 3, FearlessMode::Hard));
        assert!(v.locked.is_empty() && !v.can_next && !v.over);
        finish_draft(&mut s, &c);
        assert!(s.series_view(&c).unwrap().can_next);
        let game1 = our_picks(&s);
        s.next_game(Some(true), Side::Blue).unwrap();
        let v = s.series_view(&c).unwrap();
        assert_eq!((v.game, v.wins, v.losses), (2, 1, 0));
        assert_eq!(v.locked.len(), 10);
        let first = v.locked.iter().find(|l| l.champion == game1[0].0).unwrap();
        assert!(first.ours);
        assert_eq!(first.game, 1);
        assert_eq!(
            first.name,
            c.by_id(&game1[0]).unwrap().name,
            "locked champions show their names"
        );
        assert_eq!(v.locked.iter().filter(|l| l.ours).count(), 5);
    }

    #[test]
    fn a_decided_series_offers_no_next_game() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(1, Fearless::Off).unwrap();
        finish_draft(&mut s, &c);
        s.next_game(Some(false), Side::Blue).unwrap();
        let v = s.series_view(&c).unwrap();
        assert!(v.over);
        assert!(!v.can_next);
        assert!(s.next_game(None, Side::Blue).is_err());
    }

    #[test]
    fn the_deciding_game_stays_on_screen_instead_of_an_empty_next_game() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(3, Fearless::Hard).unwrap();
        finish_draft(&mut s, &c);
        s.next_game(Some(true), Side::Red).unwrap();
        finish_draft(&mut s, &c);
        let game2 = s.state.actions.clone();
        s.next_game(Some(true), Side::Blue).unwrap();
        // 2–0 in a best of 3: no game 3. The finished game 2 stays.
        assert_eq!(s.state.actions, game2);
        assert_eq!(s.state.our_side, Side::Red);
        let v = s.series_view(&c).unwrap();
        assert!(v.over && !v.can_next);
        assert_eq!((v.game, v.wins, v.losses), (2, 2, 0));
        // Game 2's own picks aren't shown as locked; game 1's are.
        assert_eq!(v.locked.len(), 10);
        assert!(v.locked.iter().all(|l| l.game == 1));
    }

    #[test]
    fn undo_after_the_deciding_game_takes_its_result_back() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(1, Fearless::Off).unwrap();
        finish_draft(&mut s, &c);
        let game1 = s.state.actions.clone();
        s.next_game(Some(false), Side::Blue).unwrap();
        // The decided game is on screen, not an empty next one.
        assert_eq!(s.state.actions, game1);
        assert!(s.series_view(&c).unwrap().over);
        assert!(s.can_undo());
        assert!(s.undo());
        // The same draft, unrecorded: the result can be entered again.
        assert_eq!(s.state.actions, game1);
        let v = s.series_view(&c).unwrap();
        assert!(!v.over && v.can_next);
        assert_eq!((v.game, v.wins, v.losses), (1, 0, 0));
    }

    #[test]
    fn reset_after_the_series_is_decided_ends_it() {
        let c = champs();
        let mut s = Sandbox::new(DraftFormat::Tournament, Side::Blue);
        s.start_series(1, Fearless::Hard).unwrap();
        finish_draft(&mut s, &c);
        s.next_game(Some(true), Side::Blue).unwrap();
        s.reset(DraftFormat::Tournament, Side::Blue);
        assert!(s.series.is_none());
        assert!(s.state.actions.is_empty() && s.state.locked.is_empty());
    }
}
