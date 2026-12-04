//! Moment triggers, windows and merging on synthetic games.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use core_model::{GameEvent, Objective, Side};
use moments::triggers::{detect_fights, solo_deaths};
use moments::{detect, for_player, ReviewConfig};

const PIT: (f32, f32) = (9800.0, 4400.0);

#[test]
fn objective_creates_a_moment_with_window() {
    let tl = Builder::new(1200)
        .event(objective(
            600,
            Objective::Dragon("Ocean".into()),
            Side::Blue,
            v(PIT.0, PIT.1),
        ))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].t, 600);
    assert_eq!(m[0].window, (555, 615));
    assert!(matches!(m[0].trigger, GameEvent::Objective { .. }));
}

#[test]
fn every_major_objective_triggers() {
    let kinds = [
        Objective::Dragon("Fire".into()),
        Objective::ElderDragon,
        Objective::Baron,
        Objective::RiftHerald,
        Objective::VoidGrub,
        Objective::Atakhan("Ruinous".into()),
        Objective::Tower,
        Objective::Inhibitor,
        Objective::Nexus,
    ];
    let mut b = Builder::new(3000);
    for (i, k) in kinds.iter().enumerate() {
        b = b.event(objective(
            200 + 200 * i as u32,
            k.clone(),
            Side::Red,
            v(1.0, 1.0),
        ));
    }
    let m = detect(&b.build(), &record(), &ReviewConfig::default());
    assert_eq!(m.len(), kinds.len());
}

#[test]
fn scuttle_and_plates_do_not_trigger() {
    let tl = Builder::new(1200)
        .event(objective(300, Objective::Scuttle, Side::Blue, v(1.0, 1.0)))
        .event(objective(
            600,
            Objective::TurretPlate,
            Side::Red,
            v(1.0, 1.0),
        ))
        .build();
    assert!(detect(&tl, &record(), &ReviewConfig::default()).is_empty());
}

#[test]
fn window_saturates_at_game_start() {
    let tl = Builder::new(600)
        .event(objective(20, Objective::Tower, Side::Blue, v(1.0, 1.0)))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m[0].window, (0, 35));
}

#[test]
fn close_kills_form_a_fight() {
    let tl = Builder::new(1200)
        .event(kill(600, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(610, "r2", "b2", v(7500.0, 7200.0)))
        .event(kill(624, "b3", "r3", v(8500.0, 7000.0)))
        .build();
    let fights = detect_fights(&tl, &ReviewConfig::default());
    assert_eq!(fights.len(), 1);
    assert_eq!(fights[0].kills.len(), 3);
    assert_eq!((fights[0].start, fights[0].end), (600, 624));

    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].t, 600);
    assert_eq!(m[0].window, (555, 639));
    assert!(matches!(m[0].trigger, GameEvent::Kill { t: 600, .. }));
}

#[test]
fn kills_far_apart_or_late_are_not_a_fight() {
    let far = Builder::new(1200)
        .event(kill(600, "b1", "r1", v(1000.0, 1000.0)))
        .event(kill(605, "r2", "b2", v(13000.0, 13000.0)))
        .build();
    assert!(detect_fights(&far, &ReviewConfig::default()).is_empty());

    let late = Builder::new(1200)
        .event(kill(600, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(616, "r2", "b2", v(7000.0, 7000.0)))
        .build();
    assert!(detect_fights(&late, &ReviewConfig::default()).is_empty());
}

#[test]
fn concurrent_kill_elsewhere_does_not_split_a_fight() {
    let tl = Builder::new(1200)
        .event(kill(600, "b1", "r1", v(7000.0, 7000.0)))
        .event(kill(604, "b5", "r5", v(13000.0, 1000.0)))
        .event(kill(610, "r2", "b2", v(7200.0, 7000.0)))
        .build();
    let fights = detect_fights(&tl, &ReviewConfig::default());
    assert_eq!(fights.len(), 1);
    assert_eq!(fights[0].kills.len(), 2);
}

#[test]
fn lone_kill_is_a_solo_death() {
    let tl = Builder::new(1200)
        .event(kill(600, "r1", "b3", v(2000.0, 12000.0)))
        .build();
    let solo = solo_deaths(&tl, &ReviewConfig::default());
    assert_eq!(solo.len(), 1);
    assert_eq!(solo[0].victim, pid("b3"));
    assert_eq!(detect(&tl, &record(), &ReviewConfig::default()).len(), 1);
}

#[test]
fn kill_with_another_kill_nearby_in_time_is_not_solo() {
    let tl = Builder::new(1200)
        .event(kill(600, "r1", "b3", v(2000.0, 12000.0)))
        .event(kill(608, "b1", "r4", v(13000.0, 1000.0)))
        .build();
    assert!(solo_deaths(&tl, &ReviewConfig::default()).is_empty());
}

#[test]
fn overlapping_windows_merge_and_keep_the_larger_trigger() {
    let tl = Builder::new(1200)
        .event(kill(590, "b1", "r1", v(PIT.0, PIT.1)))
        .event(kill(595, "b2", "r2", v(PIT.0, PIT.1)))
        .event(objective(
            600,
            Objective::Baron,
            Side::Blue,
            v(PIT.0, PIT.1),
        ))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 1);
    assert!(matches!(
        m[0].trigger,
        GameEvent::Objective {
            kind: Objective::Baron,
            ..
        }
    ));
    assert_eq!(m[0].t, 600);
    assert_eq!(m[0].window, (545, 615));
    for p in ["b1", "b2", "r1", "r2"] {
        assert!(m[0].focus.contains(&pid(p)), "{p} missing from focus");
    }
}

#[test]
fn merged_moment_keeps_the_tags_of_every_trigger() {
    // Blue takes a tower at 600 and red takes one at 610: one merged window, one trade.
    let tl = Builder::new(1200)
        .event(objective(600, Objective::Tower, Side::Blue, v(1.0, 1.0)))
        .event(objective(
            610,
            Objective::Tower,
            Side::Red,
            v(14000.0, 14000.0),
        ))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 1);
    // CROSS_MAP_TRADE comes from both objectives; it appears once.
    let trades = m[0]
        .tags
        .iter()
        .filter(|t| t.code == "CROSS_MAP_TRADE")
        .count();
    assert_eq!(trades, 1, "{:?}", m[0].tags);
}

#[test]
fn windows_that_only_touch_do_not_merge() {
    // Windows (555, 615) and (615, 675): they meet at 615 but do not overlap.
    let tl = Builder::new(1200)
        .event(objective(600, Objective::Tower, Side::Blue, v(1.0, 1.0)))
        .event(objective(660, Objective::Tower, Side::Blue, v(2.0, 2.0)))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].window, (555, 615));
    assert_eq!(m[1].window, (615, 675));
}

#[test]
fn separate_windows_stay_separate() {
    let tl = Builder::new(1200)
        .event(objective(600, Objective::Tower, Side::Blue, v(1.0, 1.0)))
        .event(objective(700, Objective::Tower, Side::Blue, v(2.0, 2.0)))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 2);
    assert!(m[0].t < m[1].t);
}

#[test]
fn for_player_keeps_moments_that_involve_the_player() {
    let tl = Builder::new(1500)
        .event(kill(300, "r1", "b3", v(2000.0, 12000.0)))
        .event(kill(900, "b1", "r4", v(9000.0, 2000.0)))
        .build();
    let m = detect(&tl, &record(), &ReviewConfig::default());
    assert_eq!(m.len(), 2);
    let b3 = for_player(&m, &pid("b3"));
    assert_eq!(b3.len(), 1);
    assert_eq!(b3[0].t, 300);
    assert!(for_player(&m, &pid("r5")).is_empty());
}

#[test]
fn huge_window_after_saturates_instead_of_overflowing() {
    let tl = Builder::new(1200)
        .event(objective(600, Objective::Tower, Side::Blue, v(1.0, 1.0)))
        .event(objective(900, Objective::Tower, Side::Red, v(2.0, 2.0)))
        .build();
    let cfg = ReviewConfig {
        window_after_s: u32::MAX,
        ..ReviewConfig::default()
    };
    let m = detect(&tl, &record(), &cfg);
    // Both windows reach the end of time, so they merge into one; never wrap around.
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].window, (555, u32::MAX));
    assert!(m.iter().all(|m| m.window.0 <= m.window.1));
}
