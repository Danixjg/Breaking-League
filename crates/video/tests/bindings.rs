//! With the `tauri` feature, every video command carries tauri-specta metadata, so
//! the App can list it in `collect_commands!` and generate `bindings.ts`.
#![cfg(feature = "tauri")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use video::commands::*;

fn export() -> String {
    let builder = tauri_specta::Builder::<tauri::Wry>::new()
        .disable_serde_phases()
        .commands(tauri_specta::collect_commands![
            video_pick,
            sync_state,
            sync_add_anchor,
            sync_remove_anchor,
            sync_set_minimap,
            sync_game_to_video,
            sync_video_to_game,
            sync_candidates,
            overlay_norm_rect,
            overlay_layout,
            overlay_card_position,
        ]);
    let dir = std::env::temp_dir().join(format!("video-bindings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bindings.ts");
    builder
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn every_command_and_its_types_reach_the_typescript_bindings() {
    let ts = export();
    for name in [
        "videoPick",
        "syncAddAnchor",
        "syncGameToVideo",
        "syncCandidates",
        "overlayLayout",
        "overlayCardPosition",
    ] {
        assert!(ts.contains(name), "missing command {name}");
    }
    for ty in [
        "VideoInfo",
        "SyncState",
        "NormRect",
        "OverlayLayout",
        "OverlayTarget",
        "MapArrow",
        "AnchorCandidate",
        "Vec2",
    ] {
        assert!(
            ts.contains(&format!("export type {ty}")),
            "missing type {ty}"
        );
    }
}
