//! One positive and at least one negative case per tag, on synthetic games.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use core_model::{Objective, Side, Tag, Timeline};
use moments::tags;
use moments::triggers::{detect_fights, solo_deaths, ObjectiveTaken};
use moments::{detect, GameContext, ReviewConfig};

const DRAGON_PIT: (f32, f32) = (9800.0, 4400.0);
const BARON_PIT: (f32, f32) = (5000.0, 10400.0);

fn obj_at(tl: &Timeline, t: u32) -> ObjectiveTaken {
    tl.events
        .iter()
        .filter_map(ObjectiveTaken::from_event)
        .find(|o| o.t == t)
        .expect("objective")
}

fn with_ctx<R>(tl: &Timeline, f: impl FnOnce(&GameContext, &ReviewConfig) -> R) -> R {
    let rec = record();
    let ctx = GameContext::new(tl, &rec);
    f(&ctx, &ReviewConfig::default())
}

// ---------- DIED_BEFORE_OBJECTIVE ----------

fn baron_after_jungler_death(death_t: u32) -> Builder {
    Builder::new(1500)
        .event(kill(death_t, "b2", "r2", v(5500.0, 9800.0)))
        .event(objective(
            1218,
            Objective::Baron,
            Side::Blue,
            v(BARON_PIT.0, BARON_PIT.1),
        ))
}

#[test]
fn died_before_objective_when_still_dead() {
    // Frame at 1260 says r2 is still dead and there's no later death: dead at 1218.
    let tl = baron_after_jungler_death(1200).dead(1260, "r2").build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::died_before_objective(ctx, &obj_at(&tl, 1218), cfg)
    })
    .expect("tag");
    assert_eq!(tag.code, "DIED_BEFORE_OBJECTIVE");
    assert_eq!(tag.side, Side::Red);
    assert_eq!(tag.players, vec![pid("r2")]);
    assert!(tag.detail.contains("18 s"), "{}", tag.detail);
    assert!(tag.detail.contains("R2"), "{}", tag.detail);
}

#[test]
fn died_before_objective_uses_minimum_respawn_time() {
    // Level 16: respawn takes at least ~47 s, so a death 30 s before is still dead.
    let tl = Builder::new(1500)
        .level(1140, "r2", 16)
        .level(1200, "r2", 16)
        .event(kill(1188, "b2", "r2", v(5500.0, 9800.0)))
        .event(objective(
            1218,
            Objective::Baron,
            Side::Blue,
            v(BARON_PIT.0, BARON_PIT.1),
        ))
        .dead(1200, "r2")
        .build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::died_before_objective(ctx, &obj_at(&tl, 1218), cfg)
    });
    assert!(tag.is_some());
}

#[test]
fn died_before_objective_not_when_respawned() {
    // Died at 1150, frame at 1200 shows alive again.
    let tl = baron_after_jungler_death(1150).build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::died_before_objective(ctx, &obj_at(&tl, 1218), cfg)
    });
    assert_eq!(tag, None);
}

#[test]
fn died_before_objective_not_when_alive_state_unknown() {
    // Died at 1200 (level 6), next frame at 1260 shows alive: respawn time unknown.
    let tl = baron_after_jungler_death(1200).build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::died_before_objective(ctx, &obj_at(&tl, 1218), cfg)
    });
    assert_eq!(tag, None);
}

#[test]
fn died_before_objective_not_for_the_team_that_took_it() {
    let tl = Builder::new(1500)
        .event(kill(1200, "r2", "b2", v(5500.0, 9800.0)))
        .dead(1260, "b2")
        .event(objective(
            1218,
            Objective::Baron,
            Side::Blue,
            v(BARON_PIT.0, BARON_PIT.1),
        ))
        .build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::died_before_objective(ctx, &obj_at(&tl, 1218), cfg)
    });
    assert_eq!(tag, None);
}

// ---------- OUTNUMBERED_FIGHT ----------

fn fight_red_loses() -> Builder {
    Builder::new(1500)
        .pos_all(900, &["b1", "b2", "b3", "b4"], 7000.0, 7000.0, 2)
        .pos_all(900, &["r1", "r2"], 7200.0, 7000.0, 2)
        .event(kill(900, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(905, "b2", "r2", v(7300.0, 7000.0)))
}

fn outnumbered(tl: &Timeline) -> Option<Tag> {
    let fights = detect_fights(tl, &ReviewConfig::default());
    assert_eq!(fights.len(), 1);
    with_ctx(tl, |ctx, cfg| tags::outnumbered_fight(ctx, &fights[0], cfg))
}

#[test]
fn outnumbered_fight_when_two_short() {
    let tl = fight_red_loses()
        .pos_all(900, &["r3", "r4", "r5"], 1000.0, 13000.0, 2)
        .build();
    let tag = outnumbered(&tl).expect("tag");
    assert_eq!(tag.code, "OUTNUMBERED_FIGHT");
    assert_eq!(tag.side, Side::Red);
    assert!(tag.detail.contains("2 v 4"), "{}", tag.detail);
}

#[test]
fn outnumbered_fight_not_when_one_short() {
    let tl = fight_red_loses()
        .pos(900, "r3", 7400.0, 7100.0, 2)
        .pos_all(900, &["r4", "r5"], 1000.0, 13000.0, 2)
        .build();
    assert_eq!(outnumbered(&tl), None);
}

#[test]
fn outnumbered_fight_not_when_loser_positions_unknown() {
    // r3's position is unknown: they might have been there, so don't guess.
    let tl = fight_red_loses()
        .pos_all(900, &["r4", "r5"], 1000.0, 13000.0, 2)
        .build();
    assert_eq!(outnumbered(&tl), None);
}

#[test]
fn outnumbered_fight_skips_stale_positions() {
    // r3's position is 30 s old: treated as unknown.
    let tl = fight_red_loses()
        .pos(900, "r3", 1000.0, 13000.0, 30)
        .pos_all(900, &["r4", "r5"], 1000.0, 13000.0, 2)
        .build();
    assert_eq!(outnumbered(&tl), None);
}

// ---------- NO_SETUP_OBJECTIVE ----------

fn dragon_taken_by_blue() -> Builder {
    // Frames every 10 s (the default `max_position_age_s`), so positions can cover a window.
    Builder::every(1500, 10).event(objective(
        1000,
        Objective::Dragon("Infernal".into()),
        Side::Blue,
        v(DRAGON_PIT.0, DRAGON_PIT.1),
    ))
}

/// Red seen far from the pit at each of `times`.
fn red_far(mut b: Builder, times: &[u32]) -> Builder {
    for t in times {
        b = b.pos_all(*t, &RED, 3000.0, 12000.0, 0);
    }
    b
}

fn no_setup(tl: &Timeline) -> Option<Tag> {
    with_ctx(tl, |ctx, cfg| {
        tags::no_setup_objective(ctx, &obj_at(tl, 1000), cfg)
    })
}

#[test]
fn no_setup_when_nobody_near_the_pit() {
    let tl = red_far(dragon_taken_by_blue(), &[970, 980, 990, 1000]).build();
    let tag = no_setup(&tl).expect("tag");
    assert_eq!(tag.code, "NO_SETUP_OBJECTIVE");
    assert_eq!(tag.side, Side::Red);
    assert!(tag.detail.contains("3,000"), "{}", tag.detail);
    assert!(tag.detail.contains("16:40"), "{}", tag.detail);
    assert!(tag.detail.contains("30 s"), "{}", tag.detail);
    assert!(tag.detail.contains("10,198 units"), "{}", tag.detail);
}

#[test]
fn no_setup_not_when_someone_was_near() {
    let tl = red_far(dragon_taken_by_blue(), &[970, 980, 990, 1000])
        .pos(990, "r2", 9500.0, 4500.0, 0)
        .build();
    assert_eq!(no_setup(&tl), None);
}

#[test]
fn no_setup_not_when_a_position_is_unknown() {
    let four = ["r1", "r2", "r3", "r4"];
    let tl = dragon_taken_by_blue()
        .pos_all(970, &four, 3000.0, 12000.0, 0)
        .pos_all(980, &four, 3000.0, 12000.0, 0)
        .pos_all(990, &four, 3000.0, 12000.0, 0)
        .pos_all(1000, &four, 3000.0, 12000.0, 0)
        .build();
    assert_eq!(no_setup(&tl), None);
}

#[test]
fn no_setup_not_when_one_far_sighting_leaves_the_window_uncovered() {
    // Seen far once, 40 s before the take: they could have walked to the pit since.
    let tl = red_far(dragon_taken_by_blue(), &[960]).build();
    assert_eq!(no_setup(&tl), None);
}

#[test]
fn no_setup_not_when_a_gap_in_sightings_is_longer_than_the_position_age() {
    // r3 is not seen between 970 and 1000.
    let others = ["r1", "r2", "r4", "r5"];
    let tl = red_far(dragon_taken_by_blue(), &[970, 1000])
        .pos_all(980, &others, 3000.0, 12000.0, 0)
        .pos_all(990, &others, 3000.0, 12000.0, 0)
        .build();
    assert_eq!(no_setup(&tl), None);
}

#[test]
fn no_setup_ignores_a_near_sighting_replaced_before_the_window() {
    // r2 was at the pit at 960, but seen far from 970 (the window start) on.
    let tl = red_far(dragon_taken_by_blue(), &[970, 980, 990, 1000])
        .pos(960, "r2", 9500.0, 4500.0, 0)
        .build();
    assert!(no_setup(&tl).is_some());
}

#[test]
fn no_setup_not_when_a_near_sighting_is_still_current_at_the_window_start() {
    // r2 at the pit at 960 and not seen again until 980: still there at 970 as far as we know.
    let tl = red_far(dragon_taken_by_blue(), &[970, 980, 990, 1000])
        .pos(960, "r2", 9500.0, 4500.0, 0)
        .pos(970, "r2", 9500.0, 4500.0, 10)
        .build();
    assert_eq!(no_setup(&tl), None);
}

#[test]
fn no_setup_not_for_towers() {
    let tl = Builder::new(1500)
        .event(objective(
            1000,
            Objective::Tower,
            Side::Blue,
            v(DRAGON_PIT.0, DRAGON_PIT.1),
        ))
        .pos_all(960, &RED, 3000.0, 12000.0, 0)
        .build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::no_setup_objective(ctx, &obj_at(&tl, 1000), cfg)
    });
    assert_eq!(tag, None);
}

// ---------- CROSS_MAP_TRADE ----------

fn trade(second_t: u32, second_side: Side) -> Timeline {
    Builder::new(1800)
        .event(objective(
            1500,
            Objective::Baron,
            Side::Red,
            v(BARON_PIT.0, BARON_PIT.1),
        ))
        .event(objective(
            second_t,
            Objective::Tower,
            second_side,
            v(12000.0, 3000.0),
        ))
        .build()
}

#[test]
fn cross_map_trade_reports_both_sides() {
    let tl = trade(1520, Side::Blue);
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::cross_map_trade(ctx, &obj_at(&tl, 1520), cfg)
    })
    .expect("tag");
    assert_eq!(tag.code, "CROSS_MAP_TRADE");
    // Blue got the smaller side of the trade.
    assert_eq!(tag.side, Side::Blue);
    assert!(tag.detail.contains("1,500"), "{}", tag.detail);
    assert!(tag.detail.contains("650"), "{}", tag.detail);
}

#[test]
fn cross_map_trade_not_when_too_far_apart_in_time() {
    let tl = trade(1540, Side::Blue);
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::cross_map_trade(ctx, &obj_at(&tl, 1540), cfg)
    });
    assert_eq!(tag, None);
}

#[test]
fn cross_map_trade_not_when_same_team_takes_both() {
    let tl = trade(1520, Side::Red);
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::cross_map_trade(ctx, &obj_at(&tl, 1520), cfg)
    });
    assert_eq!(tag, None);
}

#[test]
fn cross_map_trade_not_when_both_teams_split_one_camp() {
    // Seen on real games: Blue and Red each take a Void Grub from the same pit.
    let tl = Builder::new(900)
        .event(objective(
            366,
            Objective::VoidGrub,
            Side::Blue,
            v(4600.0, 9800.0),
        ))
        .event(objective(
            371,
            Objective::VoidGrub,
            Side::Red,
            v(4150.0, 9700.0),
        ))
        .build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::cross_map_trade(ctx, &obj_at(&tl, 371), cfg)
    });
    assert_eq!(tag, None);
    assert_eq!(ReviewConfig::default().cross_map_min_distance, 3000.0);
}

#[test]
fn cross_map_trade_ignores_a_same_place_objective_but_keeps_a_far_one() {
    // Red takes a grub at 1000. Blue took a grub from the same pit at 985 (a split)
    // and a bot tower at 990 (a real trade): only the tower counts.
    let tl = Builder::new(1500)
        .event(objective(
            985,
            Objective::VoidGrub,
            Side::Blue,
            v(4600.0, 9800.0),
        ))
        .event(objective(
            990,
            Objective::Tower,
            Side::Blue,
            v(12000.0, 3000.0),
        ))
        .event(objective(
            1000,
            Objective::VoidGrub,
            Side::Red,
            v(4700.0, 9900.0),
        ))
        .build();
    let tag = with_ctx(&tl, |ctx, cfg| {
        tags::cross_map_trade(ctx, &obj_at(&tl, 1000), cfg)
    })
    .expect("tag");
    assert!(tag.detail.contains("Tower"), "{}", tag.detail);
}

// ---------- THROW_AFTER_LEAD ----------

fn blue_loses_fight(
    blue_before: u32,
    red_before: u32,
    blue_after: u32,
    red_after: u32,
) -> Timeline {
    Builder::new(1500)
        .gold(1200, blue_before, red_before)
        .gold(1260, blue_after, red_after)
        .event(kill(1210, "r1", "b1", v(7000.0, 7000.0)))
        .event(kill(1214, "r1", "b2", v(7100.0, 7000.0)))
        .event(kill(1220, "r2", "b3", v(7200.0, 7000.0)))
        .build()
}

fn throw(tl: &Timeline) -> Option<Tag> {
    let fights = detect_fights(tl, &ReviewConfig::default());
    assert_eq!(fights.len(), 1);
    with_ctx(tl, |ctx, cfg| tags::throw_after_lead(ctx, &fights[0], cfg))
}

#[test]
fn throw_after_lead_when_leader_loses_big_fight() {
    let tl = blue_loses_fight(30000, 27000, 30500, 29500);
    let tag = throw(&tl).expect("tag");
    assert_eq!(tag.code, "THROW_AFTER_LEAD");
    assert_eq!(tag.side, Side::Blue);
    assert!(tag.detail.contains("3,000"), "{}", tag.detail);
    assert!(tag.detail.contains("2,000"), "{}", tag.detail);
}

#[test]
fn throw_after_lead_not_without_a_lead() {
    assert_eq!(throw(&blue_loses_fight(28000, 27000, 28000, 29000)), None);
}

#[test]
fn throw_after_lead_not_when_swing_is_small() {
    assert_eq!(throw(&blue_loses_fight(30000, 27000, 31000, 28500)), None);
}

// ---------- ISOLATED_DEATH ----------

fn b3_dies_alone() -> Builder {
    Builder::new(1500)
        .event(kill_assisted(785, "r1", "b3", &["r2"], v(2000.0, 12000.0)))
        .pos_all(780, &["b1", "b2", "b4"], 10000.0, 3000.0, 0)
}

fn isolated(tl: &Timeline) -> Option<Tag> {
    let solo = solo_deaths(tl, &ReviewConfig::default());
    assert_eq!(solo.len(), 1);
    with_ctx(tl, |ctx, cfg| tags::isolated_death(ctx, &solo[0], cfg))
}

#[test]
fn isolated_death_when_far_from_all_teammates() {
    let tl = b3_dies_alone().pos(780, "b5", 11000.0, 2000.0, 0).build();
    let tag = isolated(&tl).expect("tag");
    assert_eq!(tag.code, "ISOLATED_DEATH");
    assert_eq!(tag.side, Side::Blue);
    assert_eq!(tag.players, vec![pid("b3")]);
    assert!(tag.detail.contains("B3"), "{}", tag.detail);
    assert!(tag.detail.contains("13:05"), "{}", tag.detail);
    // Nearest teammates b1/b2/b4 at (10000, 3000): sqrt(8000² + 9000²) = 12,041.
    assert!(tag.detail.contains("12,041 units"), "{}", tag.detail);
}

#[test]
fn isolated_death_reports_how_many_enemies_caught_them() {
    let tl = b3_dies_alone().pos(780, "b5", 11000.0, 2000.0, 0).build();
    let tag = isolated(&tl).expect("tag");
    assert!(tag.detail.contains("to 2 enemies"), "{}", tag.detail);
}

#[test]
fn isolated_death_not_for_a_lost_duel() {
    // Seen on real games: a 1v1 solo kill in a side lane is a lost duel, not being
    // caught alone. Teammate b2 on the victim's side in the assists doesn't count.
    let tl = Builder::new(1500)
        .event(kill_assisted(785, "r1", "b3", &["b2"], v(2000.0, 12000.0)))
        .pos_all(780, &["b1", "b2", "b4", "b5"], 10000.0, 3000.0, 0)
        .build();
    assert_eq!(isolated(&tl), None);
    assert_eq!(ReviewConfig::default().isolated_min_attackers, 2);
}

#[test]
fn isolated_death_not_when_a_teammate_is_close() {
    let tl = b3_dies_alone().pos(780, "b5", 3000.0, 11000.0, 0).build();
    assert_eq!(isolated(&tl), None);
}

#[test]
fn isolated_death_not_when_a_teammate_is_unknown() {
    let tl = b3_dies_alone().build();
    assert_eq!(isolated(&tl), None);
}

#[test]
fn isolated_death_skips_stale_positions() {
    let tl = b3_dies_alone().pos(780, "b5", 11000.0, 2000.0, 25).build();
    assert_eq!(isolated(&tl), None);
}

// ---------- LATE_ROTATION ----------

fn red_fight(r3_x: f32, r3_y: f32, with_r3: bool) -> Timeline {
    let mut b = Builder::new(1500)
        .pos_all(1200, &["r1", "r2"], 7000.0, 7000.0, 0)
        .event(kill(1200, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(1206, "b2", "r2", v(7100.0, 7000.0)))
        .event(kill(1210, "r3", "b1", v(7300.0, 7000.0)));
    if with_r3 {
        b = b.pos(1200, "r3", r3_x, r3_y, 0);
    }
    b.build()
}

fn late(tl: &Timeline) -> Option<Tag> {
    let fights = detect_fights(tl, &ReviewConfig::default());
    assert_eq!(fights.len(), 1);
    with_ctx(tl, |ctx, cfg| tags::late_rotation(ctx, &fights[0], cfg))
}

#[test]
fn late_rotation_when_player_joins_after_first_kill() {
    let tag = late(&red_fight(11000.0, 11000.0, true)).expect("tag");
    assert_eq!(tag.code, "LATE_ROTATION");
    assert_eq!(tag.side, Side::Red);
    assert_eq!(tag.players, vec![pid("r3")]);
    assert!(tag.detail.contains("R3"), "{}", tag.detail);
    assert!(
        tag.detail.contains("at the first kill (20:00)"),
        "{}",
        tag.detail
    );
    assert!(tag.detail.contains("joined at 20:10"), "{}", tag.detail);
}

#[test]
fn late_rotation_not_when_already_there() {
    assert_eq!(late(&red_fight(7500.0, 7000.0, true)), None);
}

#[test]
fn late_rotation_not_when_the_sighting_is_too_old_to_place_them_outside() {
    // Seen on real games: r3 was 3,400 units out 5 s before the first kill. At up to
    // 400 units/s they could have been inside the 2,500 radius by then.
    let tl = Builder::new(1500)
        .pos_all(1200, &["r1", "r2"], 7000.0, 7000.0, 0)
        .pos(1200, "r3", 10533.0, 7000.0, 5)
        .event(kill(1200, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(1206, "b2", "r2", v(7100.0, 7000.0)))
        .event(kill(1210, "r3", "b1", v(7300.0, 7000.0)))
        .build();
    assert_eq!(late(&tl), None);
    assert_eq!(ReviewConfig::default().max_move_speed, 400.0);
}

#[test]
fn late_rotation_not_when_position_unknown() {
    assert_eq!(late(&red_fight(0.0, 0.0, false)), None);
}

#[test]
fn late_rotation_skips_stale_positions() {
    // r3 was last seen far away 25 s ago: too old to say where they were.
    let tl = Builder::new(1500)
        .pos_all(1200, &["r1", "r2"], 7000.0, 7000.0, 0)
        .pos(1200, "r3", 11000.0, 11000.0, 25)
        .event(kill(1200, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(1206, "b2", "r2", v(7100.0, 7000.0)))
        .event(kill(1210, "r3", "b1", v(7300.0, 7000.0)))
        .build();
    assert_eq!(late(&tl), None);
}

// ---------- tags reach the moments ----------

#[test]
fn detect_attaches_tags_to_moments() {
    let tl = red_far(dragon_taken_by_blue(), &[970, 980, 990, 1000]).build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 1);
    assert!(m[0].tags.iter().any(|t| t.code == "NO_SETUP_OBJECTIVE"));
}

#[test]
fn isolated_death_counts_dead_teammates_as_far() {
    // b5 (level 10, respawn takes at least 32 s) died 13 s earlier: still dead at 785.
    let tl = b3_dies_alone()
        .level(720, "b5", 10)
        .dead(780, "b5")
        .event(kill(772, "r4", "b5", v(3000.0, 11000.0)))
        .build();
    let solo = solo_deaths(&tl, &ReviewConfig::default());
    let b3 = solo.iter().find(|k| k.victim == pid("b3"));
    // 772 and 785 are 13 s apart: both solo deaths.
    let tag = with_ctx(&tl, |ctx, cfg| tags::isolated_death(ctx, b3.unwrap(), cfg)).expect("tag");
    assert!(tag.detail.contains("1 teammates dead"), "{}", tag.detail);
}
