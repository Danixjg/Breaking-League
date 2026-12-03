//! Saving the sync per (video file, game) in the app data dir.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::GameId;
use std::path::PathBuf;
use video::geometry::NormRect;
use video::store::{fingerprint, SyncRecord, SyncStore, VideoId};
use video::VideoSync;

/// A fresh directory under the target dir (never in the source tree).
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("breaking-league-video-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn fingerprint_depends_on_content_and_size_not_name() {
    let dir = temp_dir("fingerprint");
    let a = dir.join("a.bin");
    let b = dir.join("renamed.bin");
    let c = dir.join("c.bin");
    let bytes: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&a, &bytes).unwrap();
    std::fs::write(&b, &bytes).unwrap();
    let mut other = bytes.clone();
    *other.last_mut().unwrap() ^= 0xff; // differs only in the tail
    std::fs::write(&c, &other).unwrap();

    let fa = fingerprint(&a).unwrap();
    assert_eq!(fa, fingerprint(&b).unwrap());
    assert_ne!(fa, fingerprint(&c).unwrap());
    assert_eq!(fa.0.len(), 16, "64-bit hex");
}

#[test]
fn fingerprint_of_a_small_file() {
    let dir = temp_dir("small");
    let a = dir.join("tiny.bin");
    std::fs::write(&a, b"abc").unwrap();
    assert!(fingerprint(&a).is_ok());
    assert!(fingerprint(&dir.join("missing.bin")).is_err());
}

#[test]
fn records_round_trip_per_video_and_game() {
    let store = SyncStore::new(temp_dir("roundtrip").join("sync"));
    let video = VideoId("00112233aabbccdd".into());
    let game = GameId("2980509-1".into());
    assert_eq!(store.load(&video, &game).unwrap(), None);

    let mut sync = VideoSync::default();
    sync.add_anchor(95.5, 0).unwrap();
    let record = SyncRecord {
        video: video.clone(),
        game: game.clone(),
        sync,
        minimap: Some(NormRect {
            x: 0.86,
            y: 0.74,
            w: 0.14,
            h: 0.26,
        }),
    };
    store.save(&record).unwrap();
    assert_eq!(store.load(&video, &game).unwrap(), Some(record.clone()));

    // Another game on the same recording is stored separately.
    assert_eq!(store.load(&video, &GameId("other".into())).unwrap(), None);
}

#[test]
fn odd_game_ids_stay_inside_the_store_dir() {
    let root = temp_dir("odd");
    let store = SyncStore::new(root.join("sync"));
    let video = VideoId("00112233aabbccdd".into());
    for raw in ["../../escape", "a/b\\c:d", "", "ünïcode"] {
        let path = store.path_for(&video, &GameId(raw.into()));
        assert_eq!(path.parent().unwrap(), root.join("sync"), "{raw:?}");
    }
    // Two ids that sanitise to the same text don't collide.
    assert_ne!(
        store.path_for(&video, &GameId("a/b".into())),
        store.path_for(&video, &GameId("a_b".into()))
    );
}

#[test]
fn a_corrupt_file_is_an_error_not_a_panic() {
    let store = SyncStore::new(temp_dir("corrupt").join("sync"));
    let video = VideoId("00112233aabbccdd".into());
    let game = GameId("g".into());
    let path = store.path_for(&video, &game);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{not json").unwrap();
    assert!(store.load(&video, &game).is_err());
}
