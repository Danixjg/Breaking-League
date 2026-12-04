//! Scoring core, bans and picks on synthetic data.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{ActionKind, DraftFormat, Role, Side};
use draft_engine::{is_validation_draft, DraftModel, DraftState, EvidenceKind, PlayerSlot, NO_BAN};
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

fn model() -> DraftModel {
    DraftModel::train(&games(400, 7, &meta()), &base())
}

fn as_side(s: &DraftState, side: Side) -> DraftState {
    let mut s = s.clone();
    s.our_side = side;
    s
}

/// Plays `n` actions, each side taking its own top suggestion.
fn tournament_after(n: usize, model: &DraftModel) -> DraftState {
    let mut s = DraftState::new(DraftFormat::Tournament, Side::Blue);
    for _ in 0..n {
        let t = s.next_turn().unwrap();
        let pick = match t.kind {
            ActionKind::Ban => model.suggest_bans(&as_side(&s, t.side), 1),
            ActionKind::Pick => model.suggest_picks(&as_side(&s, t.side), None, 1),
        };
        s.apply(t.side, t.kind, pick[0].champion.clone()).unwrap();
    }
    s
}

#[test]
fn train_counts_only_valid_game_one_training_series() {
    let mut rng = Rng::new(1);
    let mut all = games(50, 3, &meta());
    let zed = vec![spec("Zed", Role::Mid, 1000, 1000)];
    for s in test_series(5) {
        all.push(game(&s, 1, true, &zed, &mut rng));
    }
    let tr = train_series(60);
    all.push(game(&tr[55], 2, true, &zed, &mut rng));
    all.push(game(&tr[56], 1, false, &zed, &mut rng));
    let m = DraftModel::train(&all, &base());
    assert_eq!(m.games(), 50);
    assert_eq!(m.presence(&c("Zed")), 0.0);
    assert!(m.presence(&c("Azir")) > 0.0);
}

#[test]
fn skipped_bans_are_not_champions() {
    let mut g = games(40, 3, &meta());
    for x in g.iter_mut() {
        x.draft.actions[0].champion = c(NO_BAN);
    }
    let m = DraftModel::train(&g, &base());
    assert!(m.stats(&c(NO_BAN)).is_none());
    assert!(!m.candidates().contains(&c(NO_BAN)));
    let s = DraftState::new(DraftFormat::Tournament, Side::Blue);
    assert!(m
        .suggest_bans(&s, 200)
        .iter()
        .all(|x| x.champion != c(NO_BAN)));
    // A skipped ban is no decision to score.
    let metrics = m.evaluate(&g, 5);
    let bans: usize = g
        .iter()
        .map(|x| {
            x.draft
                .actions
                .iter()
                .filter(|a| a.kind == ActionKind::Ban)
                .count()
        })
        .sum();
    assert_eq!(metrics.ban_model.total as usize, bans - g.len());
}

#[test]
fn presence_and_win_follow_the_formulas() {
    let g = games(200, 11, &meta());
    let m = DraftModel::train(&g, &base());
    let azir = c("Azir");
    let actions = || g.iter().flat_map(|g| &g.draft.actions);
    let picks = actions()
        .filter(|a| a.champion == azir && a.kind == ActionKind::Pick)
        .count() as f32;
    let taken = actions().filter(|a| a.champion == azir).count() as f32;
    assert!((m.presence(&azir) - taken / 200.0).abs() < 1e-6);
    let wins = g
        .iter()
        .filter(|g| {
            g.draft.actions.iter().any(|a| {
                a.champion == azir && a.kind == ActionKind::Pick && Some(a.side) == g.winner
            })
        })
        .count() as f32;
    assert!((m.win(&azir) - (wins + 2.5) / (picks + 5.0)).abs() < 1e-6);
    assert!(m.role_share(&c("Poppy"), Role::Support) > 0.2);
    assert_eq!(m.flex(&c("Poppy")), 3);
    assert_eq!(m.flex(&c("Azir")), 1);
}

#[test]
fn never_suggests_picked_banned_or_locked() {
    let m = model();
    let mut s = tournament_after(9, &m);
    s.locked.insert(c("Orianna"));
    s.locked.insert(c("Jinx"));
    let gone: Vec<_> = s.actions.iter().map(|a| a.champion.clone()).collect();
    for sug in m
        .suggest_bans(&s, 50)
        .into_iter()
        .chain(m.suggest_picks(&s, None, 50))
        .chain(m.suggest_picks(&s, Some(Role::Mid), 50))
    {
        assert!(!gone.contains(&sug.champion), "{} was taken", sug.champion);
        assert!(
            !s.locked.contains(&sug.champion),
            "{} is locked",
            sug.champion
        );
    }
}

#[test]
fn every_suggestion_has_evidence_with_samples() {
    let m = model();
    let s = tournament_after(8, &m);
    let all: Vec<_> = m
        .suggest_bans(&s, 5)
        .into_iter()
        .chain(m.suggest_picks(&s, None, 5))
        .collect();
    assert_eq!(all.len(), 10);
    for sug in all {
        assert!(sug
            .evidence
            .iter()
            .any(|e| e.kind == EvidenceKind::Presence && e.sample == 400));
        assert!(sug.evidence.iter().any(|e| e.kind == EvidenceKind::WinRate));
    }
}

#[test]
fn suggestions_are_sorted_and_truncated() {
    let m = model();
    let s = DraftState::new(DraftFormat::Tournament, Side::Red);
    let bans = m.suggest_bans(&s, 7);
    assert_eq!(bans.len(), 7);
    assert!(bans.windows(2).all(|w| w[0].score >= w[1].score));
}

#[test]
fn role_filter_only_returns_champions_played_in_role() {
    let m = model();
    let s = tournament_after(6, &m);
    let jg = m.suggest_picks(&s, Some(Role::Jungle), 10);
    assert!(!jg.is_empty());
    for sug in &jg {
        assert!(
            m.role_share(&sug.champion, Role::Jungle) > 0.0,
            "{}",
            sug.champion
        );
        assert!(sug
            .evidence
            .iter()
            .any(|e| e.kind == EvidenceKind::RoleShare));
    }
}

#[test]
fn pool_filter_restricts_picks_and_penalises_own_bans() {
    let m = model();
    let pool = vec![c("Syndra"), c("Ahri")];
    let mid = |pool: Vec<_>| {
        DraftState::new(DraftFormat::Tournament, Side::Blue).with_players(vec![PlayerSlot {
            pick_slot: 1,
            role: Role::Mid,
            pool: Some(pool),
        }])
    };
    let picks = m.suggest_picks(&mid(pool.clone()), Some(Role::Mid), 5);
    assert!(!picks.is_empty());
    assert!(picks.iter().all(|p| pool.contains(&p.champion)));
    // Azir is a top ban without pools, much lower when our mid plays it.
    let rank = |s: &DraftState| {
        m.suggest_bans(s, 30)
            .iter()
            .position(|x| x.champion == c("Azir"))
    };
    let open = DraftState::new(DraftFormat::Tournament, Side::Blue);
    assert!(rank(&open).unwrap() < rank(&mid(vec![c("Azir")])).unwrap_or(usize::MAX));
}

#[test]
fn bans_target_what_the_enemy_values() {
    let m = model();
    let s = DraftState::new(DraftFormat::Tournament, Side::Blue);
    let top5: Vec<_> = m
        .suggest_bans(&s, 5)
        .into_iter()
        .map(|x| x.champion)
        .collect();
    assert!(top5.contains(&c("Azir")), "{top5:?}");
}

#[test]
fn response_lift_shows_up_as_evidence() {
    // Whenever Blue picks Jinx, Red answers with Nautilus (and only then).
    let mut specs = meta();
    specs.retain(|s| s.champ != "Nautilus");
    let mut g = games(300, 5, &specs);
    for game in g.iter_mut() {
        let jinx_blue =
            game.draft.actions.iter().any(|a| {
                a.champion == c("Jinx") && a.side == Side::Blue && a.kind == ActionKind::Pick
            });
        if jinx_blue {
            if let Some(a) = game
                .draft
                .actions
                .iter_mut()
                .rev()
                .find(|a| a.side == Side::Red && a.kind == ActionKind::Pick)
            {
                a.champion = c("Nautilus");
            }
        }
    }
    let m = DraftModel::train(&g, &base());
    let mut s = DraftState::new(DraftFormat::Tournament, Side::Red);
    for x in ["Aatrox", "Vi", "Azir", "Varus", "Rell", "Gnar"] {
        let t = s.next_turn().unwrap();
        s.apply(t.side, t.kind, c(x)).unwrap();
    }
    s.apply(Side::Blue, ActionKind::Pick, c("Jinx")).unwrap();
    let picks = m.suggest_picks(&s, None, 60);
    let naut = picks
        .iter()
        .find(|p| p.champion == c("Nautilus"))
        .expect("Nautilus suggested");
    assert!(naut
        .evidence
        .iter()
        .any(|e| e.kind == EvidenceKind::ResponseTo(c("Jinx")) && e.value > 1.0 && e.sample >= 5));
}

#[test]
fn model_round_trips_and_training_is_deterministic() {
    let g = games(150, 9, &meta());
    let a = DraftModel::train(&g, &base());
    let b = DraftModel::train(&g, &base());
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).unwrap();
    let back: DraftModel = serde_json::from_str(&json).unwrap();
    assert_eq!(back, a);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
}

#[test]
fn evaluate_counts_every_real_action_and_tune_uses_train_only() {
    let mut rng = Rng::new(2);
    let train = games(80, 4, &meta());
    let held: Vec<_> = test_series(20)
        .iter()
        .map(|s| game(s, 1, true, &meta(), &mut rng))
        .collect();
    let mut m = DraftModel::train(&train, &base());
    let metrics = m.evaluate(&held, 5);
    assert_eq!(metrics.games, 20);
    let actions: usize = held.iter().map(|g| g.draft.actions.len()).sum();
    assert_eq!(
        (metrics.ban_model.total + metrics.pick_model.total) as usize,
        actions
    );
    assert_eq!(metrics.ban_model.total, metrics.ban_baseline.total);
    let mut all = train.clone();
    all.extend(held.clone());
    let tuned = m.tune(&all, &base(), 5);
    let validation = all.iter().filter(|g| is_validation_draft(g)).count();
    assert!(validation > 0);
    assert_eq!(tuned.games as usize, validation);
    // Choosing the weights never looks at test series.
    let mut again = DraftModel::train(&train, &base());
    again.tune(&train, &base(), 5);
    assert_eq!(again.weights, m.weights);
    // Role-aware picks beat raw presence on synthetic data with fixed roles.
    let after = m.evaluate(&held, 5);
    assert!(after.pick_model.rate() > after.pick_baseline.rate());
}
