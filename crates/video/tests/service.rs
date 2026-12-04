//! `VideoService`: what the Tauri commands do, tested without a window.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::GameId;
use std::path::PathBuf;
use video::probe::Playability;
use video::service::VideoService;
use video::store::VideoId;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("breaking-league-video-tests")
        .join(format!("svc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A few bytes that sniff as an H.264 MP4. Not a real video, never committed.
fn fake_mp4(dir: &std::path::Path, name: &str) -> PathBuf {
    let mut b = vec![0, 0, 0, 0x20];
    b.extend_from_slice(b"ftypisom");
    b.extend_from_slice(&[0; 20]);
    b.extend_from_slice(b"moov stsd avc1");
    let path = dir.join(name);
    std::fs::write(&path, b).unwrap();
    path
}

#[test]
fn open_fingerprints_and_probes_the_file() {
    let dir = temp_dir("open");
    let svc = VideoService::new(dir.join("sync"));
    let info = svc.open(&fake_mp4(&dir, "game1.mp4")).unwrap();
    assert_eq!(info.file_name, "game1.mp4");
    assert_eq!(info.playability, Playability::Supported);
    assert_eq!(info.video_id.0.len(), 16);
    assert!(svc.open(&dir.join("missing.mp4")).is_err());
}

#[test]
fn anchors_persist_across_service_restarts() {
    let dir = temp_dir("persist");
    let video = VideoId("0011223344556677".into());
    let game = GameId("g1".into());
    {
        let svc = VideoService::new(dir.join("sync"));
        assert!(svc.state(&video, &game).unwrap().anchors.is_empty());
        svc.add_anchor(&video, &game, 95.5, 0).unwrap();
        let st = svc.add_anchor(&video, &game, 700.0, 600).unwrap();
        assert_eq!(st.anchors.len(), 2);
        assert_eq!(st.residuals.len(), 2);
        assert_eq!(st.segments.len(), 3);
    }
    let svc = VideoService::new(dir.join("sync"));
    let st = svc.state(&video, &game).unwrap();
    assert_eq!(st.anchors, vec![(95.5, 0), (700.0, 600)]);
    assert!((svc.game_to_video(&video, &game, 300.0).unwrap() - 397.75).abs() < 1e-9);
    assert!((svc.video_to_game(&video, &game, 397.75).unwrap() - 300.0).abs() < 1e-9);

    let st = svc.remove_anchor(&video, &game, 0).unwrap();
    assert_eq!(st.anchors, vec![(700.0, 600)]);
}

#[test]
fn a_rejected_anchor_is_reported_and_not_saved() {
    let dir = temp_dir("reject");
    let svc = VideoService::new(dir.join("sync"));
    let video = VideoId("0011223344556677".into());
    let game = GameId("g1".into());
    svc.add_anchor(&video, &game, 100.0, 0).unwrap();
    svc.add_anchor(&video, &game, 500.0, 400).unwrap();
    let err = svc.add_anchor(&video, &game, 300.0, 450).unwrap_err();
    assert!(err.to_string().contains("backwards"), "{err}");
    let svc = VideoService::new(dir.join("sync"));
    assert_eq!(svc.state(&video, &game).unwrap().anchors.len(), 2);
}

#[test]
fn minimap_rect_is_saved_with_the_sync() {
    let dir = temp_dir("minimap");
    let svc = VideoService::new(dir.join("sync"));
    let video = VideoId("0011223344556677".into());
    let game = GameId("g1".into());
    let rect = video::geometry::NormRect {
        x: 0.85,
        y: 0.74,
        w: 0.15,
        h: 0.26,
    };
    svc.set_minimap(&video, &game, Some(rect)).unwrap();
    let svc = VideoService::new(dir.join("sync"));
    assert_eq!(svc.state(&video, &game).unwrap().minimap, Some(rect));
}

#[test]
fn conversions_without_anchors_explain_what_to_do() {
    let dir = temp_dir("empty");
    let svc = VideoService::new(dir.join("sync"));
    let err = svc
        .game_to_video(
            &VideoId("0011223344556677".into()),
            &GameId("g".into()),
            10.0,
        )
        .unwrap_err();
    assert!(err.to_string().contains("no anchors"), "{err}");
}
