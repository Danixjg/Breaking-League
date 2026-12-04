//! `VideoSync`: piecewise-linear mapping between video seconds and game seconds.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use video::{SyncError, VideoSync};

fn sync(anchors: &[(f64, u32)]) -> VideoSync {
    let mut s = VideoSync::default();
    for &(v, g) in anchors {
        s.add_anchor(v, g).unwrap();
    }
    s
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn no_anchor_is_an_error_not_a_guess() {
    let s = VideoSync::default();
    assert_eq!(s.video_to_game(10.0), Err(SyncError::Empty));
    assert_eq!(s.game_to_video(10), Err(SyncError::Empty));
}

#[test]
fn one_anchor_is_a_plain_offset() {
    // Game start (0:00) appears 95.5 s into the recording.
    let s = sync(&[(95.5, 0)]);
    assert!(close(s.game_to_video(0).unwrap(), 95.5));
    assert!(close(s.game_to_video(600).unwrap(), 695.5));
    assert_eq!(s.video_to_game(695.5).unwrap(), 600);
    assert!(close(s.video_to_game_f(195.5).unwrap(), 100.0));
}

#[test]
fn anchor_not_at_zero_still_offsets_with_slope_one() {
    let s = sync(&[(400.0, 300)]);
    assert!(close(s.game_to_video(0).unwrap(), 100.0));
    assert!(close(s.video_to_game_f(100.0).unwrap(), 0.0));
}

#[test]
fn video_before_game_start_clamps_to_zero_in_whole_seconds() {
    let s = sync(&[(95.5, 0)]);
    assert_eq!(s.video_to_game(10.0).unwrap(), 0);
    assert!(close(s.video_to_game_f(10.0).unwrap(), -85.5));
}

#[test]
fn two_anchors_interpolate() {
    // Game time ran at 0.9x video time between the anchors.
    let s = sync(&[(100.0, 0), (1100.0, 900)]);
    assert!(close(s.video_to_game_f(600.0).unwrap(), 450.0));
    assert!(close(s.game_to_video(450).unwrap(), 600.0));
}

#[test]
fn outside_the_anchors_extrapolates_with_the_nearest_segment_slope() {
    // Two segments: slope 1 then slope 0.5.
    let s = sync(&[(0.0, 0), (100.0, 100), (300.0, 200)]);
    // Before the first anchor: first segment's slope (1).
    assert!(close(s.video_to_game_f(-50.0).unwrap(), -50.0));
    // After the last anchor: last segment's slope (0.5).
    assert!(close(s.video_to_game_f(500.0).unwrap(), 300.0));
    assert!(close(s.game_to_video(300).unwrap(), 500.0));
}

#[test]
fn a_trailing_pause_segment_does_not_freeze_extrapolation() {
    // The last segment is flat (a pause); after it the game runs again at the last
    // real slope instead of staying frozen forever.
    let s = sync(&[(100.0, 0), (400.0, 300), (460.0, 300)]);
    assert!(close(s.video_to_game_f(500.0).unwrap(), 340.0));
}

#[test]
fn round_trip_is_within_rounding() {
    let s = sync(&[(95.5, 0), (700.0, 600), (760.0, 600), (1500.0, 1340)]);
    for v in [96.0, 300.25, 699.0, 761.0, 1200.0, 2000.0] {
        let back = s.game_to_video(s.video_to_game(v).unwrap()).unwrap();
        // video_to_game rounds to whole game seconds: at slope 1 that's ±0.5 s.
        assert!((back - v).abs() <= 0.5 + 1e-9, "v={v} back={back}");
        let exact = s.game_to_video_f(s.video_to_game_f(v).unwrap()).unwrap();
        assert!((exact - v).abs() < 1e-6, "v={v} exact={exact}");
    }
}

#[test]
fn adding_a_pause_anchor_bends_the_mapping_only_after_it() {
    let before = sync(&[(100.0, 0), (400.0, 300)]);
    // Game paused at 5:00 (video 400 s) and resumed at video 460 s.
    let after = sync(&[(100.0, 0), (400.0, 300), (460.0, 300)]);
    for v in [0.0, 100.0, 250.0, 399.0, 400.0] {
        assert!(
            close(
                before.video_to_game_f(v).unwrap(),
                after.video_to_game_f(v).unwrap()
            ),
            "changed at {v}"
        );
    }
    // During the pause the game clock stands still.
    assert!(close(after.video_to_game_f(430.0).unwrap(), 300.0));
    // After it everything is 60 s later in the video.
    assert!(close(after.video_to_game_f(560.0).unwrap(), 400.0));
    assert!(close(before.video_to_game_f(560.0).unwrap(), 460.0));
    // An event at the paused game second maps to where the pause began.
    assert!(close(after.game_to_video(300).unwrap(), 400.0));
    assert!(close(after.game_to_video(301).unwrap(), 461.0));
}

#[test]
fn anchors_stay_sorted_and_same_video_time_replaces() {
    let mut s = sync(&[(500.0, 400), (100.0, 0)]);
    assert_eq!(s.anchors(), &[(100.0, 0), (500.0, 400)]);
    s.add_anchor(500.0, 401).unwrap();
    assert_eq!(s.anchors(), &[(100.0, 0), (500.0, 401)]);
}

#[test]
fn anchors_that_make_game_time_run_backwards_are_rejected() {
    let mut s = sync(&[(100.0, 0), (500.0, 400)]);
    assert!(matches!(
        s.add_anchor(300.0, 450),
        Err(SyncError::NotMonotonic { .. })
    ));
    assert!(matches!(
        s.add_anchor(600.0, 399),
        Err(SyncError::NotMonotonic { .. })
    ));
    assert_eq!(s.anchors().len(), 2, "rejected anchors are not kept");
}

#[test]
fn invalid_video_times_are_rejected() {
    let mut s = VideoSync::default();
    for bad in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(matches!(
            s.add_anchor(bad, 0),
            Err(SyncError::InvalidVideoTime(_))
        ));
    }
}

#[test]
fn remove_anchor_by_index() {
    let mut s = sync(&[(100.0, 0), (500.0, 400)]);
    assert_eq!(s.remove_anchor(0).unwrap(), (100.0, 0));
    assert_eq!(s.anchors(), &[(500.0, 400)]);
    assert_eq!(s.remove_anchor(5), Err(SyncError::NoSuchAnchor(5)));
}

#[test]
fn residuals_are_zero_for_consistent_anchors_and_flag_the_odd_one() {
    let s = sync(&[(100.0, 0), (400.0, 300), (700.0, 600)]);
    let r = s.residuals();
    assert_eq!(r.len(), 3);
    assert!(r.iter().all(|x| x.residual_s.abs() < 1e-9));

    // The middle anchor is 20 s off from what the others predict.
    let s = sync(&[(100.0, 0), (420.0, 300), (700.0, 600)]);
    let r = s.residuals();
    assert!((r[1].residual_s - 20.0).abs() < 1e-9, "{r:?}");
}

#[test]
fn residuals_need_at_least_two_anchors() {
    assert!(sync(&[(100.0, 0)]).residuals().is_empty());
    assert!(VideoSync::default().residuals().is_empty());
}

#[test]
fn segments_cover_the_whole_line_and_agree_with_video_to_game() {
    let s = sync(&[(95.5, 0), (700.0, 600), (760.0, 600), (1500.0, 1340)]);
    let segs = s.segments();
    assert!(segs.first().unwrap().v_from.is_none());
    assert!(segs.last().unwrap().v_to.is_none());
    for v in [-10.0, 95.5, 400.0, 730.0, 760.0, 1000.0, 1500.0, 3000.0] {
        let seg = segs
            .iter()
            .find(|seg| seg.v_from.is_none_or(|a| v >= a) && seg.v_to.is_none_or(|b| v < b))
            .unwrap();
        let g = seg.g_ref + (v - seg.v_ref) * seg.slope;
        assert!(close(g, s.video_to_game_f(v).unwrap()), "v={v}");
    }
}

#[test]
fn serde_round_trip_and_invalid_json_is_rejected() {
    let s = sync(&[(95.5, 0), (700.0, 600)]);
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(json, r#"{"anchors":[[95.5,0],[700.0,600]]}"#);
    assert_eq!(serde_json::from_str::<VideoSync>(&json).unwrap(), s);
    // Unsorted or backwards anchors can't sneak in through a file.
    assert!(serde_json::from_str::<VideoSync>(r#"{"anchors":[[700.0,600],[95.5,700]]}"#).is_err());
}
