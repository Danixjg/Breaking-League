//! `ReviewConfig::default()` carries every threshold from `specs/04-review.md`.

#![allow(clippy::unwrap_used)]

use moments::ReviewConfig;

#[test]
fn defaults_match_the_spec() {
    let c = ReviewConfig::default();
    assert_eq!((c.window_before_s, c.window_after_s), (45, 15));
    assert_eq!(c.fight_gap_s, 15);
    assert_eq!(c.fight_radius, 2000.0);
    assert_eq!(c.fight_min_kills, 2);
    assert_eq!(c.solo_isolation_s, 10);
    assert_eq!(c.max_position_age_s, 10);
    assert_eq!(c.died_before_objective_s, 60);
    assert_eq!(c.outnumbered_radius, 2500.0);
    assert_eq!(c.outnumbered_margin, 2);
    assert_eq!(c.setup_radius, 3000.0);
    assert_eq!(c.setup_window_s, 30);
    assert_eq!(c.cross_map_window_s, 30);
    assert_eq!(c.throw_lead_gold, 2000);
    assert_eq!(c.throw_swing_gold, 1500);
    assert_eq!(c.isolated_radius, 4000.0);
    assert_eq!(c.rotation_radius, 2500.0);
}

#[test]
fn respawn_floor_never_decreases_with_level() {
    let r = ReviewConfig::default().min_respawn_s;
    assert!(r.windows(2).all(|w| w[0] <= w[1]), "{r:?}");
}

#[test]
fn config_round_trips_through_json() {
    let c = ReviewConfig::default();
    let back: ReviewConfig = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back, c);
}
