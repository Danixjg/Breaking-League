//! Series drafts and Fearless rules (specs/03-draft.md, "Series and Fearless").
#![allow(clippy::expect_used, clippy::unwrap_used)]

use core_model::{ActionKind, ChampionId, DraftFormat, Side};
use draft_engine::{DraftError, DraftState, Fearless, Series, SeriesError};

fn c(id: &str) -> ChampionId {
    ChampionId(id.into())
}

/// A complete draft: every action follows `next_turn()`. Champions are
/// `"{prefix}{i}"`.
fn complete(mut s: DraftState, prefix: &str) -> DraftState {
    let mut i = 0;
    while let Some(t) = s.next_turn() {
        s.apply(t.side, t.kind, c(&format!("{prefix}{i}"))).unwrap();
        i += 1;
    }
    s
}

fn picks(s: &DraftState) -> Vec<ChampionId> {
    s.actions
        .iter()
        .filter(|a| a.kind == ActionKind::Pick)
        .map(|a| a.champion.clone())
        .collect()
}

fn bans(s: &DraftState) -> Vec<ChampionId> {
    s.actions
        .iter()
        .filter(|a| a.kind == ActionKind::Ban)
        .map(|a| a.champion.clone())
        .collect()
}

#[test]
fn only_odd_series_lengths_up_to_five_are_allowed() {
    for n in [1, 3, 5] {
        assert!(Series::new(DraftFormat::Tournament, n, Fearless::Hard).is_ok());
    }
    for n in [0, 2, 4, 7] {
        assert_eq!(
            Series::new(DraftFormat::Tournament, n, Fearless::Hard).unwrap_err(),
            SeriesError::BestOf(n)
        );
    }
}

#[test]
fn the_first_game_has_nothing_locked() {
    let s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    assert_eq!(s.game_number(), 1);
    let g1 = s.next_game(Side::Blue);
    assert_eq!(g1.format, DraftFormat::Tournament);
    assert_eq!(g1.our_side, Side::Blue);
    assert!(g1.locked.is_empty());
    assert!(g1.actions.is_empty());
}

#[test]
fn hard_fearless_locks_every_earlier_pick_for_both_teams_but_not_bans() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    let g1 = complete(s.next_game(Side::Blue), "A");
    s.finish_game(&g1, Some(true)).unwrap();
    assert_eq!(s.game_number(), 2);

    let g2 = s.next_game(Side::Red);
    assert_eq!(g2.our_side, Side::Red);
    for p in picks(&g1) {
        assert!(g2.locked.contains(&p), "{p} should be locked");
        assert!(g2.is_unavailable(&p));
    }
    for b in bans(&g1) {
        assert!(!g2.locked.contains(&b), "ban {b} should not carry over");
    }
    assert_eq!(g2.locked.len(), 10);

    // Neither team can pick a game-1 champion: the first ban is fine, but a
    // locked champion is refused for any action.
    let mut g2 = g2;
    let t = g2.next_turn().unwrap();
    let locked = picks(&g1)[0].clone();
    assert_eq!(
        g2.apply(t.side, t.kind, locked.clone()),
        Err(DraftError::Unavailable(locked))
    );

    // Game 3 locks the picks of games 1 and 2.
    let g2 = complete(g2, "B");
    s.finish_game(&g2, Some(false)).unwrap();
    let g3 = s.next_game(Side::Blue);
    assert_eq!(g3.locked.len(), 20);
    assert!(picks(&g2).iter().all(|p| g3.locked.contains(p)));
}

#[test]
fn without_fearless_nothing_carries_over() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Off).unwrap();
    let g1 = complete(s.next_game(Side::Blue), "A");
    s.finish_game(&g1, None).unwrap();
    assert!(s.next_game(Side::Blue).locked.is_empty());
    assert!(s.locked().is_empty());
}

#[test]
fn locked_champions_remember_which_side_of_us_played_them() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    // We are red in game 1: red's picks are ours.
    let g1 = complete(s.next_game(Side::Red), "A");
    s.finish_game(&g1, Some(true)).unwrap();
    let used = s.used();
    assert_eq!(used.len(), 10);
    let ours: Vec<_> = used
        .iter()
        .filter(|u| u.ours)
        .map(|u| u.champion.clone())
        .collect();
    assert_eq!(
        ours,
        g1.picks(Side::Red).into_iter().cloned().collect::<Vec<_>>()
    );
    assert!(used.iter().all(|u| u.game == 1));
}

#[test]
fn a_game_can_only_be_finished_when_its_draft_is_complete() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    let mut g1 = s.next_game(Side::Blue);
    let t = g1.next_turn().unwrap();
    g1.apply(t.side, t.kind, c("Ahri")).unwrap();
    assert_eq!(s.finish_game(&g1, None), Err(SeriesError::DraftIncomplete));
    assert_eq!(s.game_number(), 1);
}

#[test]
fn a_finished_draft_must_belong_to_this_series() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    let other = complete(DraftState::new(DraftFormat::RankedSolo, Side::Blue), "A");
    assert_eq!(s.finish_game(&other, None), Err(SeriesError::WrongFormat));
}

#[test]
fn the_series_ends_when_a_team_wins_the_majority_or_all_games_are_played() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    for (n, won) in [(1, true), (2, true)] {
        assert!(!s.is_over());
        let g = complete(s.next_game(Side::Blue), &format!("G{n}x"));
        s.finish_game(&g, Some(won)).unwrap();
    }
    assert!(s.is_over());
    assert_eq!(s.score(), (2, 0));
    let g = complete(s.next_game(Side::Blue), "G3x");
    assert_eq!(s.finish_game(&g, Some(true)), Err(SeriesError::Over));

    // Without results, it ends after best_of games.
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Off).unwrap();
    for n in 1..=3 {
        assert!(!s.is_over());
        let g = complete(s.next_game(Side::Blue), &format!("H{n}x"));
        s.finish_game(&g, None).unwrap();
    }
    assert!(s.is_over());
    assert_eq!(s.score(), (0, 0));
}

#[test]
fn undoing_the_last_game_unlocks_its_picks() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    let g1 = complete(s.next_game(Side::Blue), "A");
    s.finish_game(&g1, Some(true)).unwrap();
    let back = s.reopen_last_game().unwrap();
    assert_eq!(back.actions, g1.actions);
    assert!(back.locked.is_empty());
    assert_eq!(s.game_number(), 1);
    assert!(s.reopen_last_game().is_none());
}

#[test]
fn a_series_round_trips_through_json() {
    let mut s = Series::new(DraftFormat::Tournament, 5, Fearless::Hard).unwrap();
    let g1 = complete(s.next_game(Side::Blue), "A");
    s.finish_game(&g1, Some(false)).unwrap();
    let json = serde_json::to_string(&s).unwrap();
    let back: Series = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
}

#[test]
fn suggestions_never_offer_a_champion_locked_by_fearless() {
    let champions = champions::Champions::load_bundled().unwrap();
    let model = draft_engine::DraftModel::train(&[], &champions);
    let all = model.candidates().len();
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    // Game 1 picks real champions so they are model candidates.
    let real: Vec<ChampionId> = model.candidates().iter().take(20).cloned().collect();
    let mut g1 = s.next_game(Side::Blue);
    for id in &real {
        let t = g1.next_turn().unwrap();
        g1.apply(t.side, t.kind, id.clone()).unwrap();
    }
    s.finish_game(&g1, Some(true)).unwrap();
    let g2 = s.next_game(Side::Blue);
    let locked = s.locked();
    assert_eq!(locked.len(), 10);
    let bans = model.suggest_bans(&g2, all);
    let picks = model.suggest_picks(&g2, None, all);
    assert!(!bans.is_empty() && !picks.is_empty());
    for sug in bans.iter().chain(&picks) {
        assert!(
            !locked.contains(&sug.champion),
            "{} is locked",
            sug.champion
        );
    }
}

#[test]
fn a_series_exposes_its_settings_read_only() {
    let s = Series::new(DraftFormat::Tournament, 5, Fearless::Off).unwrap();
    assert_eq!(s.format(), DraftFormat::Tournament);
    assert_eq!(s.best_of(), 5);
    assert_eq!(s.fearless(), Fearless::Off);
    assert!(s.games().is_empty());
}

#[test]
fn a_saved_series_round_trips_and_a_bad_one_is_refused() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Hard).unwrap();
    s.finish_game(&complete(s.next_game(Side::Blue), "g1-"), Some(true))
        .unwrap();
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Series>(&json).unwrap(), s);

    // `new()`'s rule holds for deserialised series too: best of 2 is refused.
    let bad = json.replace("\"best_of\":3", "\"best_of\":2");
    assert_ne!(bad, json);
    assert!(serde_json::from_str::<Series>(&bad).is_err());
}

#[test]
fn a_saved_series_with_games_after_its_end_is_refused() {
    let mut s = Series::new(DraftFormat::Tournament, 1, Fearless::Off).unwrap();
    s.finish_game(&complete(s.next_game(Side::Blue), "g1-"), Some(true))
        .unwrap();
    let json = serde_json::to_string(&s).unwrap();
    // Best of 1 with the same game stored twice: the series was over after one.
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let game = v["games"][0].clone();
    let mut two = v.clone();
    two["games"] = serde_json::Value::Array(vec![game.clone(), game]);
    assert!(serde_json::from_value::<Series>(two).is_err());
}

#[test]
fn a_saved_series_decided_by_wins_refuses_a_later_game() {
    let mut s = Series::new(DraftFormat::Tournament, 3, Fearless::Off).unwrap();
    for g in ["g1-", "g2-"] {
        s.finish_game(&complete(s.next_game(Side::Blue), g), Some(true))
            .unwrap();
    }
    assert!(s.is_over(), "2–0 decides a best of 3");
    let mut v: serde_json::Value = serde_json::to_value(&s).unwrap();
    let extra = v["games"][1].clone();
    v["games"].as_array_mut().unwrap().push(extra);
    // Three games fit a best of 3, but the series was already over.
    assert!(serde_json::from_value::<Series>(v).is_err());
}
