//! Tauri commands (feature `tauri`): thin wrappers over [`VideoService`] and
//! [`crate::overlay`]. Errors reach the frontend as plain messages.
//!
//! The App wires them into its own builder (it owns the single invoke handler
//! and `.setup`): `tauri_plugin_dialog::init()` as a plugin,
//! `video::commands::manage(app)?` inside its setup closure, and the commands in
//! its tauri-specta `collect_commands!`.

use crate::calibration::{candidates, AnchorCandidate};
use crate::geometry::{contain_viewport, MapBounds, NormRect, Point, Rect, Size};
use crate::overlay::{self, MapArrow, MapMarker, OverlayLayout, OverlayTarget};
use crate::service::{SyncState, VideoInfo, VideoService};
use crate::store::VideoId;
use core_model::{GameId, Timeline};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Debug builds only: open this file instead of showing the dialog (end-to-end tests).
pub const E2E_VIDEO_ENV: &str = "BREAKING_LEAGUE_E2E_VIDEO";

/// Puts the [`VideoService`] in Tauri state, saving syncs under `<app data dir>/sync`.
pub fn manage(app: &tauri::App) -> Result<(), tauri::Error> {
    let dir = app.path().app_data_dir()?.join("sync");
    app.manage(VideoService::new(dir));
    Ok(())
}

fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Shows the file dialog and opens the chosen recording. The asset protocol is
/// allowed to serve that one file only. `None` if the user cancelled.
#[tauri::command]
#[specta::specta]
pub async fn video_pick(
    app: AppHandle,
    svc: State<'_, VideoService>,
) -> Result<Option<VideoInfo>, String> {
    let path: Option<PathBuf> = match std::env::var_os(E2E_VIDEO_ENV) {
        Some(p) if cfg!(debug_assertions) => Some(PathBuf::from(p)),
        // Async commands run off the main thread, so blocking here is fine.
        _ => app
            .dialog()
            .file()
            .set_title("Attach a recording of this game")
            .add_filter("Recordings", &["mp4", "webm", "mkv", "m4v"])
            .blocking_pick_file()
            .map(|f| f.into_path().map_err(msg))
            .transpose()?,
    };
    let Some(path) = path else {
        return Ok(None);
    };
    let info = svc.open(&path).map_err(msg)?;
    app.asset_protocol_scope().allow_file(&path).map_err(msg)?;
    Ok(Some(info))
}

#[tauri::command]
#[specta::specta]
pub fn sync_state(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
) -> Result<SyncState, String> {
    svc.state(&video_id, &game_id).map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn sync_add_anchor(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
    video_s: f64,
    game_t: u32,
) -> Result<SyncState, String> {
    svc.add_anchor(&video_id, &game_id, video_s, game_t)
        .map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn sync_remove_anchor(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
    index: u32,
) -> Result<SyncState, String> {
    let index = usize::try_from(index).map_err(msg)?;
    svc.remove_anchor(&video_id, &game_id, index).map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn sync_set_minimap(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
    rect: Option<NormRect>,
) -> Result<SyncState, String> {
    svc.set_minimap(&video_id, &game_id, rect).map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn sync_game_to_video(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
    game_t: f64,
) -> Result<f64, String> {
    svc.game_to_video(&video_id, &game_id, game_t).map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn sync_video_to_game(
    svc: State<'_, VideoService>,
    video_id: VideoId,
    game_id: GameId,
    video_s: f64,
) -> Result<f64, String> {
    svc.video_to_game(&video_id, &game_id, video_s).map_err(msg)
}

/// Known events the user can pick as anchors.
#[tauri::command]
#[specta::specta]
pub fn sync_candidates(timeline: Timeline) -> Vec<AnchorCandidate> {
    candidates(&timeline)
}

/// A drag over the displayed video → the rect to save, relative to the frame.
#[tauri::command]
#[specta::specta]
pub fn overlay_norm_rect(
    element: Size,
    video: Size,
    a: Point,
    b: Point,
) -> Result<Option<NormRect>, String> {
    let viewport = contain_viewport(element, video).ok_or("the video size isn't known yet")?;
    Ok(NormRect::from_px(Rect::from_corners(a, b), viewport))
}

/// Pixel geometry for arrows and markers in one target. `bounds` defaults to the
/// bounds seen in GRID data until the timeline carries them.
#[tauri::command]
#[specta::specta]
pub fn overlay_layout(
    bounds: Option<MapBounds>,
    target: OverlayTarget,
    arrows: Vec<MapArrow>,
    markers: Vec<MapMarker>,
) -> Result<OverlayLayout, String> {
    overlay::layout(
        bounds.unwrap_or_else(MapBounds::grid_seen),
        &target,
        &arrows,
        &markers,
    )
    .map_err(msg)
}

#[tauri::command]
#[specta::specta]
pub fn overlay_card_position(
    element: Size,
    video: Size,
    minimap: Option<NormRect>,
    card: Size,
) -> Result<Point, String> {
    overlay::card_position(element, video, minimap, card).map_err(msg)
}
