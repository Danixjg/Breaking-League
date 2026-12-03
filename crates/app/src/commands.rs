//! Thin `#[tauri::command]` wrappers: read the state, call a pure function, return
//! a serde type. No logic lives here. Errors are plain strings for the UI.

use crate::{ddragon, icons, AppInfo, AppState};
use core_model::ChampionId;
use tauri::State;

#[tauri::command]
#[specta::specta]
pub fn app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(crate::app_info(&*state.champions()?))
}

/// Where every icon sits on the sprite sheets (load once per session).
#[tauri::command]
#[specta::specta]
pub fn icon_index(state: State<'_, AppState>) -> Result<icons::IconIndex, String> {
    Ok(icons::icon_index(&*state.champions()?))
}

/// Cached sprite sheets with their sizes, and the ones still downloading.
#[tauri::command]
#[specta::specta]
pub fn icon_sheets(state: State<'_, AppState>) -> Result<icons::IconSheets, String> {
    Ok(icons::icon_sheets(
        &*state.champions()?,
        &state.cache_dir()?,
    ))
}

/// Path of a champion's 120×120 square (for portraits ≥ 64 px), downloaded on first use.
#[tauri::command]
#[specta::specta]
pub async fn champion_square(
    state: State<'_, AppState>,
    champion: String,
) -> Result<String, String> {
    let base = state.champions()?;
    let cache = state.cache_dir()?;
    let id = ChampionId(champion);
    if base.by_id(&id).is_none() {
        return Err(format!("unknown champion {id}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        ddragon::ensure_square(&base, &cache, &id, &ddragon::http_get)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Every champion and Summoner's Rift item for the library screen.
#[tauri::command]
#[specta::specta]
pub fn library(state: State<'_, AppState>) -> Result<crate::library::Library, String> {
    Ok(crate::library::library(
        &*state.champions()?,
        &std::collections::BTreeMap::new(),
    ))
}
