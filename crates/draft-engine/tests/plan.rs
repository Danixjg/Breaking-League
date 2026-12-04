//! Pick order and RankedSolo trades on synthetic data.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{ActionKind, DraftFormat, Role, Side};
use draft_engine::{DraftModel, DraftState, EvidenceKind, PlayerSlot};
use synth::*;

fn model() -> DraftModel {
    DraftModel::train(&games(400, 7, &meta()), &Champions::load_bundled().unwrap())
}

fn player(slot: u8, role: Role, pool: &[&str]) -> PlayerSlot {
    PlayerSlot {
        pick_slot: slot,
        role,
        pool: Some(pool.iter().map(|x| c(x)).collect()),
    }
}

fn with_bans(format: DraftFormat, side: Side, bans: &[&str]) -> DraftState {
    let mut s = DraftState::new(format, side);
    for b in bans {
        let t = s.next_turn().unwrap();
        assert_eq!(t.kind, ActionKind::Ban);
        s.apply(t.side, t.kind, c(b)).unwrap();
    }
    s
}

#[test]
fn contested_champion_is_locked_before_flex() {
    let m = model();
    assert!(m.presence(&c("Azir")) > m.presence(&c("Poppy")));
    assert_eq!(m.flex(&c("Poppy")), 3);
    let s = with_bans(
        DraftFormat::Tournament,
        Side::Blue,
        &["Renekton", "Gnar", "Jax", "Viego", "XinZhao", "Syndra"],
    )
    .with_players(vec![
        player(1, Role::Top, &["Poppy"]),
        player(2, Role::Mid, &["Azir"]),
    ]);
    let plan = m.plan_pick_order(&s);
    assert_eq!(plan.assignments, vec![(1, c("Azir")), (2, c("Poppy"))]);
    assert!(plan.trades.is_empty());
    assert!(plan
        .rationale
        .iter()
        .any(|e| e.kind == EvidenceKind::Contested));
}

#[test]
fn ranked_trade_secures_a_contested_champion_early() {
    let m = model();
    let bans = [
        "Renekton", "Gnar", "Jax", "Viego", "XinZhao", "Syndra", "Ahri", "Kaisa", "Ezreal", "Rakan",
    ];
    let s = with_bans(DraftFormat::RankedSolo, Side::Blue, &bans).with_players(vec![
        player(1, Role::Top, &["Aatrox"]),
        player(2, Role::Jungle, &["Taliyah", "Azir"]),
        player(3, Role::Bot, &["Jinx"]),
        player(4, Role::Support, &["Nautilus"]),
        player(5, Role::Mid, &["Azir", "Taliyah"]),
    ]);
    let plan = m.plan_pick_order(&s);
    assert!(plan.assignments.contains(&(2, c("Azir"))), "{plan:?}");
    assert!(plan.assignments.contains(&(5, c("Taliyah"))), "{plan:?}");
    assert_eq!(plan.trades, vec![(2, 5)]);
    let final_mid = plan
        .picks
        .iter()
        .find(|p| p.role == Role::Mid)
        .map(|p| p.champion.clone());
    assert_eq!(final_mid, Some(c("Azir")));
}

#[test]
fn no_trade_without_shared_pool() {
    let m = model();
    let bans = [
        "Renekton", "Gnar", "Jax", "Viego", "XinZhao", "Syndra", "Ahri", "Kaisa", "Ezreal", "Rakan",
    ];
    // The jungler doesn't own Azir: nobody can lock it for the mid early.
    let s = with_bans(DraftFormat::RankedSolo, Side::Blue, &bans).with_players(vec![
        player(1, Role::Top, &["Aatrox"]),
        player(2, Role::Jungle, &["Vi"]),
        player(3, Role::Bot, &["Jinx"]),
        player(4, Role::Support, &["Nautilus"]),
        player(5, Role::Mid, &["Azir", "Orianna"]),
    ]);
    let plan = m.plan_pick_order(&s);
    assert!(plan.trades.is_empty());
    assert!(plan.assignments.contains(&(2, c("Vi"))));
    assert_eq!(plan.assignments.len(), 5);
}

#[test]
fn plan_never_uses_unavailable_champions_and_fills_open_roles() {
    let m = model();
    let mut s = with_bans(
        DraftFormat::Tournament,
        Side::Red,
        &["Azir", "Varus", "Nautilus", "Vi", "Aatrox", "Jinx"],
    );
    s.apply(Side::Blue, ActionKind::Pick, c("Orianna")).unwrap();
    s.locked.insert(c("Sejuani"));
    let plan = m.plan_pick_order(&s);
    assert_eq!(plan.assignments.len(), 5);
    let mut roles: Vec<_> = plan.picks.iter().map(|p| p.role).collect();
    roles.sort_by_key(|r| *r as u8);
    roles.dedup();
    assert_eq!(roles.len(), 5);
    for (_, champ) in &plan.assignments {
        assert!(!s.is_unavailable(champ), "{champ}");
    }
    // Picks carry evidence with samples.
    assert!(plan
        .picks
        .iter()
        .all(|p| p.evidence.iter().any(|e| e.kind == EvidenceKind::Presence)));
}
