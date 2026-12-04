//! Recorded-shape (synthetic) champ select sessions → `LiveDraft`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use champions::Champions;
use core_model::{ActionKind, ChampionId, DraftFormat, Role, Side};
use lcu_client::{is_unknown_champion, map_session, unknown_champion, LiveDraft, LiveTurn, Phase};

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn map(name: &str) -> LiveDraft {
    let base = Champions::load_bundled().unwrap();
    map_session(&fixture(name), |key| base.by_key(key).map(|c| c.id.clone())).unwrap()
}

fn id(s: &str) -> ChampionId {
    ChampionId(s.to_string())
}

fn summary(d: &LiveDraft) -> Vec<(Side, ActionKind, String)> {
    d.actions
        .iter()
        .map(|a| (a.side, a.kind, a.champion.0.clone()))
        .collect()
}

#[test]
fn ban_phase_keeps_completed_and_skipped_bans_and_ignores_hovers() {
    let d = map("ban_phase.json");
    assert_eq!(d.phase, Phase::BanPick);
    assert_eq!(d.format, DraftFormat::RankedSolo);
    assert_eq!(d.our_side, Side::Blue);
    assert_eq!(d.local_cell, 2);
    assert_eq!(
        summary(&d),
        vec![
            (Side::Blue, ActionKind::Ban, "Aatrox".to_string()),
            // A completed ban with champion 0: skipped, kept in its slot.
            (
                Side::Blue,
                ActionKind::Ban,
                lcu_client::SKIPPED_BAN.to_string()
            ),
            (Side::Red, ActionKind::Ban, "Akali".to_string()),
        ]
    );
    // seq follows completion order in the session.
    assert_eq!(
        d.actions.iter().map(|a| a.seq).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    // The local player is banning right now.
    assert_eq!(
        d.turn,
        Some(LiveTurn {
            side: Side::Blue,
            kind: ActionKind::Ban,
            actor_cell: 2,
            ours: true
        })
    );
    let me = d.players.iter().find(|p| p.is_local).unwrap();
    assert_eq!(me.role, Some(Role::Mid));
    assert_eq!(me.champion, None);
    assert!(d
        .players
        .iter()
        .filter(|p| p.side == Side::Red)
        .all(|p| p.role.is_none()));
    assert_eq!(d.players.len(), 10);
}

#[test]
fn mid_pick_from_red_side() {
    let d = map("mid_pick.json");
    assert_eq!(d.our_side, Side::Red);
    let picks: Vec<_> = summary(&d)
        .into_iter()
        .filter(|(_, k, _)| *k == ActionKind::Pick)
        .collect();
    assert_eq!(
        picks,
        vec![
            (Side::Blue, ActionKind::Pick, "KSante".to_string()),
            (Side::Red, ActionKind::Pick, "Darius".to_string()),
            (Side::Red, ActionKind::Pick, "Vi".to_string()),
        ]
    );
    // 10 bans (cell 1 skipped its ban: kept, with no champion) + 3 picks.
    assert_eq!(d.actions.len(), 13);
    let skipped: Vec<_> = d
        .actions
        .iter()
        .filter(|a| a.champion.0 == lcu_client::SKIPPED_BAN)
        .collect();
    assert_eq!(skipped.len(), 1);
    assert_eq!(
        (skipped[0].side, skipped[0].kind),
        (Side::Blue, ActionKind::Ban)
    );
    // Actions keep their place in the sequence.
    assert!(d
        .actions
        .iter()
        .enumerate()
        .all(|(i, a)| usize::from(a.seq) == i));
    // Blue's B2 hover (Lee Sin) is not a pick yet.
    assert!(!d.actions.iter().any(|a| a.champion == id("LeeSin")));
    assert_eq!(
        d.turn,
        Some(LiveTurn {
            side: Side::Blue,
            kind: ActionKind::Pick,
            actor_cell: 1,
            ours: false
        })
    );
    let blue_top = d.players.iter().find(|p| p.cell == 0).unwrap();
    assert_eq!(blue_top.side, Side::Blue);
    assert_eq!(blue_top.champion, Some(id("KSante")));
}

#[test]
fn finalization_has_all_ten_picks_and_no_turn() {
    let d = map("finalization.json");
    assert_eq!(d.phase, Phase::Finalization);
    assert_eq!(d.turn, None);
    let picks = d
        .actions
        .iter()
        .filter(|a| a.kind == ActionKind::Pick)
        .count();
    assert_eq!(picks, 10);
    let last = d.actions.last().unwrap();
    assert_eq!((last.side, last.champion.clone()), (Side::Red, id("Lux")));
    assert!(d.unknown_champion_keys.is_empty());
}

#[test]
fn unknown_champion_keys_are_reported_and_keep_their_place() {
    let base = Champions::load_bundled().unwrap();
    let resolve = |key| base.by_key(key).map(|c| c.id.clone());
    let known = map_session(&fixture("finalization.json"), resolve).unwrap();
    let json = fixture("finalization.json").replace("\"championId\": 99,", "\"championId\": 9999,");
    let d = map_session(&json, resolve).unwrap();
    assert_eq!(d.unknown_champion_keys, vec![9999]);
    // Same actions in the same places; only the unknown one has a placeholder id.
    assert_eq!(d.actions.len(), known.actions.len());
    let changed: Vec<_> = d
        .actions
        .iter()
        .zip(&known.actions)
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 1);
    let (a, b) = changed[0];
    assert_eq!((a.seq, a.side, a.kind), (b.seq, b.side, b.kind));
    assert_eq!(a.champion, unknown_champion(9999));
    assert!(is_unknown_champion(&a.champion));
    assert!(!is_unknown_champion(&b.champion));
}

#[test]
fn malformed_json_is_an_error() {
    assert!(map_session("{not json", |_| None).is_err());
}
