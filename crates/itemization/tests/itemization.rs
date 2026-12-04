//! Composition features and the item model on synthetic data.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod synth;

use champions::Champions;
use core_model::{ChampionId, GameRef, Role, Timeline};
use itemization::{
    damage_profile, Bucket, DamageClass, DamageTable, ItemModel, ItemReason, PlanNote,
};
use synth::*;

fn base() -> Champions {
    Champions::load_bundled().unwrap()
}

fn comp(names: &[&str]) -> Vec<ChampionId> {
    names.iter().map(|x| c(x)).collect()
}

fn train(games: &[core_model::GameRecord]) -> ItemModel {
    let tl =
        |r: &GameRef| -> Option<Timeline> { games.iter().find(|g| &g.game == r).map(timeline) };
    ItemModel::train(games, &tl, &base())
}

#[test]
fn bundled_damage_table_covers_every_champion() {
    let table = DamageTable::bundled().unwrap();
    let champs = base();
    for ch in champs.all() {
        assert!(table.class(&ch.id).is_some(), "{} missing", ch.id);
    }
    assert_eq!(table.class(&c("Syndra")), Some(DamageClass::Magic));
    assert_eq!(table.class(&c("Zed")), Some(DamageClass::Physical));
    assert_eq!(table.class(&c("Milio")), Some(DamageClass::Utility));
}

#[test]
fn damage_profile_buckets_hand_made_comps() {
    let p = damage_profile(&comp(&["Syndra", "Gwen", "Lucian", "XinZhao", "Milio"]));
    assert_eq!((p.magic_threats, p.physical_threats, p.utility), (2, 2, 1));
    assert_eq!(p.bucket(), Bucket::MagicHeavy);
    assert!(p.crit_carry);
    let p = damage_profile(&comp(&["Renekton", "Viego", "Zed", "Jinx", "Nautilus"]));
    assert_eq!(p.bucket(), Bucket::PhysicalHeavy);
    assert_eq!(p.tank_count, 1);
    let p = damage_profile(&comp(&["Rell", "Viego", "Syndra", "Jinx", "Nautilus"]));
    assert_eq!(p.bucket(), Bucket::Mixed);
    let p = damage_profile(&comp(&[
        "Aatrox", "Warwick", "Vladimir", "Ezreal", "Soraka",
    ]));
    assert!(p.healing_heavy);
    assert!(!damage_profile(&comp(&["Zed"])).healing_heavy);
    // Partial and unknown champions are fine.
    let p = damage_profile(&comp(&["Syndra", "NotAChampion"]));
    assert_eq!((p.magic_threats, p.known), (1, 1));
    assert_eq!(damage_profile(&[]).bucket(), Bucket::Mixed);
}

#[test]
fn comp_specific_item_only_vs_magic_heavy() {
    let m = train(&dataset(40, 40));
    let vs_magic = m.plan(&c("KSante"), Role::Top, &comp(&MAGIC_COMP), None);
    let vs_phys = m.plan(&c("KSante"), Role::Top, &comp(&PHYSICAL_COMP), None);
    let items = |p: &itemization::BuildPlan| -> Vec<_> {
        p.core
            .iter()
            .chain(&p.situational)
            .map(|x| x.item)
            .collect()
    };
    assert!(items(&vs_magic).contains(&KAENIC), "{vs_magic:?}");
    assert!(!items(&vs_phys).contains(&KAENIC), "{vs_phys:?}");
    assert!(items(&vs_phys).contains(&RANDUIN));
    let kaenic = vs_magic
        .core
        .iter()
        .chain(&vs_magic.situational)
        .find(|x| x.item == KAENIC)
        .unwrap();
    assert!((kaenic.rate - 1.0).abs() < 1e-6);
    assert!((kaenic.overall_rate - 0.5).abs() < 1e-6);
    assert_eq!(kaenic.sample, 40);
    // Core items always bought are there and in purchase order.
    assert_eq!(
        vs_phys
            .core
            .iter()
            .map(|x| x.item)
            .take(2)
            .collect::<Vec<_>>(),
        vec![SUNFIRE, THORNMAIL]
    );
    assert!(vs_phys.core[0].median_t.unwrap() < vs_phys.core[1].median_t.unwrap());
    assert!(vs_phys.core.iter().all(|x| x.reason == ItemReason::Core));
    // Components and unknown ids never show up; boots are separate.
    for p in [&vs_magic, &vs_phys] {
        assert!(!items(p).contains(&TEAR));
        assert!(!items(p).contains(&itemization_bogus()));
        assert!(!items(p).contains(&MERCS) && !items(p).contains(&STEELCAPS));
    }
}

fn itemization_bogus() -> core_model::ItemId {
    BOGUS
}

#[test]
fn boots_follow_the_composition() {
    let m = train(&dataset(40, 40));
    let p = m.plan(&c("KSante"), Role::Top, &comp(&MAGIC_COMP), None);
    assert_eq!(p.boots.as_ref().unwrap().item, MERCS);
    let p = m.plan(&c("KSante"), Role::Top, &comp(&PHYSICAL_COMP), None);
    assert_eq!(p.boots.as_ref().unwrap().item, STEELCAPS);
}

#[test]
fn minimum_sample_fallback_below_twenty_games() {
    // Only 15 magic-heavy games: not enough for the bucket, fall back to overall.
    let m = train(&dataset(15, 40));
    let p = m.plan(&c("KSante"), Role::Top, &comp(&MAGIC_COMP), None);
    assert!(p.notes.iter().any(|n| matches!(
        n,
        PlanNote::BucketFallback {
            bucket: Bucket::MagicHeavy,
            sample: 15
        }
    )));
    assert!(p
        .core
        .iter()
        .chain(&p.situational)
        .all(|x| x.reason != ItemReason::VsMagicHeavy));
    assert_eq!(p.boots.as_ref().unwrap().item, STEELCAPS);
    assert_eq!(p.boots.as_ref().unwrap().sample, 55);
    // With enough games no fallback note.
    let m = train(&dataset(20, 40));
    let p = m.plan(&c("KSante"), Role::Top, &comp(&MAGIC_COMP), None);
    assert!(!p
        .notes
        .iter()
        .any(|n| matches!(n, PlanNote::BucketFallback { .. })));
}

#[test]
fn partial_enemy_team_still_plans_and_magic_carry_changes_boots() {
    let m = train(&dataset(40, 40));
    // 2 of 5: one magic threat, one physical: no bucket yet.
    let two = comp(&["Syndra", "Jinx"]);
    let p = m.plan(&c("KSante"), Role::Top, &two, None);
    assert_eq!(p.profile.known, 2);
    assert!(!p.core.is_empty());
    let before = p.boots.unwrap().item;
    // A second magic carry locks in: magic-heavy, and the data says Mercs.
    let three = comp(&["Syndra", "Jinx", "Gwen"]);
    let after = m
        .plan(&c("KSante"), Role::Top, &three, None)
        .boots
        .unwrap()
        .item;
    assert_eq!(after, MERCS);
    assert_ne!(before, after);
}

#[test]
fn lane_opponent_view_needs_ten_games() {
    let mut games = dataset(30, 30);
    // 12 extra games vs Gwen top (magic comp) where KSante also builds Spirit Visage.
    let extra = train_series(200);
    for s in extra.iter().skip(60).take(12) {
        games.push(game(
            s,
            1,
            MAGIC_COMP,
            &[MERCS, SUNFIRE, KAENIC, itemization_visage(), JAKSHO],
        ));
    }
    let m = train(&games);
    let p = m.plan(
        &c("KSante"),
        Role::Top,
        &comp(&MAGIC_COMP),
        Some(&c("Gwen")),
    );
    let sv = p
        .situational
        .iter()
        .chain(&p.core)
        .find(|x| x.item == itemization_visage());
    assert!(
        matches!(sv.map(|x| &x.reason), Some(ItemReason::VsLaneOpponent(ch)) if ch == &c("Gwen")),
        "{p:?}"
    );
}

fn itemization_visage() -> core_model::ItemId {
    core_model::ItemId(3065)
}

#[test]
fn pro_example_is_the_most_similar_held_in_game() {
    let mut games = dataset(20, 20);
    let held = test_series(1);
    // A held-out game must never be the example.
    games.push(game(&held[0], 1, MAGIC_COMP, &[MERCS, KAENIC]));
    let m = train(&games);
    let p = m.plan(
        &c("KSante"),
        Role::Top,
        &comp(&["Gwen", "XinZhao", "Syndra"]),
        None,
    );
    let (game_ref, player, items) = p.pro_example.expect("example");
    assert!(!core_model::split::is_test(&game_ref.series_id));
    assert_eq!(player.0, "Blue-0");
    assert!(items.iter().any(|(_, i)| *i == KAENIC));
    assert!(items.windows(2).all(|w| w[0].0 <= w[1].0));
}

#[test]
fn unknown_champion_gives_an_empty_plan_with_a_note() {
    let m = train(&dataset(20, 20));
    let p = m.plan(&c("Zed"), Role::Mid, &comp(&MAGIC_COMP), None);
    assert!(p.core.is_empty() && p.boots.is_none());
    assert!(p.notes.contains(&PlanNote::NoData));
}

#[test]
fn model_round_trips_and_training_is_deterministic() {
    let g = dataset(25, 25);
    let a = train(&g);
    let b = train(&g);
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).unwrap();
    let back: ItemModel = serde_json::from_str(&json).unwrap();
    assert_eq!(back, a);
}

#[test]
fn comp_aware_plan_beats_overall_top_items_on_held_out_games() {
    let m = train(&dataset(40, 40));
    let held = test_series(10);
    let games: Vec<_> = held
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i % 2 == 0 {
                game(s, 1, MAGIC_COMP, &[MERCS, SUNFIRE, KAENIC, THORNMAIL])
            } else {
                game(
                    s,
                    1,
                    PHYSICAL_COMP,
                    &[STEELCAPS, SUNFIRE, RANDUIN, THORNMAIL],
                )
            }
        })
        .collect();
    let metrics = m.evaluate(games.iter().filter(|g| itemization::is_test_game(g)));
    assert_eq!(metrics.players, 10);
    assert_eq!(metrics.items, 30);
    assert_eq!(metrics.boots_hits, 10);
    assert!(
        metrics.model_rate() > metrics.baseline_rate(),
        "{metrics:?}"
    );
}
