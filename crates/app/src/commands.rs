//! Thin `#[tauri::command]` wrappers: read the state, call a pure function, return
//! a serde type. No logic lives here. Errors are plain strings for the UI.

use crate::draft_view::{draft_view, DraftSource, DraftView};
use crate::vm::{DraftFormat, Role, Side};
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

fn sandbox_view(state: &AppState, role: Option<Role>) -> Result<DraftView, String> {
    let champions = state.champions()?;
    let models = state.models()?;
    state.with_sandbox(|s| {
        draft_view(
            &s.state,
            &models.draft,
            &champions,
            DraftSource::Sandbox,
            role,
            !models.draft_trained,
        )
    })
}

/// The sandbox draft with suggestions for the side to move. `role` filters pick
/// suggestions (default: the role of our next picker).
#[tauri::command]
#[specta::specta]
pub fn draft_suggest(state: State<'_, AppState>, role: Option<Role>) -> Result<DraftView, String> {
    sandbox_view(&state, role)
}

/// Add a pick or ban for the side to move (Ranked bans: `side` chooses the team).
#[tauri::command]
#[specta::specta]
pub fn draft_apply(
    state: State<'_, AppState>,
    champion: String,
    side: Option<Side>,
) -> Result<DraftView, String> {
    let champions = state.champions()?;
    state.with_sandbox(|s| s.apply(&champions, &champion, side))??;
    sandbox_view(&state, None)
}

#[tauri::command]
#[specta::specta]
pub fn draft_undo(state: State<'_, AppState>) -> Result<DraftView, String> {
    state.with_sandbox(|s| s.undo())?;
    sandbox_view(&state, None)
}

/// Start a new sandbox draft (keeps players' roles and pools).
#[tauri::command]
#[specta::specta]
pub fn draft_reset(
    state: State<'_, AppState>,
    format: DraftFormat,
    our_side: Side,
) -> Result<DraftView, String> {
    state.with_sandbox(|s| s.reset(format, our_side))?;
    sandbox_view(&state, None)
}

/// Set one of our players' role and champion pool (empty pool = anything).
#[tauri::command]
#[specta::specta]
pub fn draft_set_player(
    state: State<'_, AppState>,
    pick_slot: u8,
    role: Role,
    pool: Option<Vec<String>>,
) -> Result<DraftView, String> {
    let champions = state.champions()?;
    state.with_sandbox(|s| s.set_player(&champions, pick_slot, role, pool))??;
    sandbox_view(&state, None)
}

/// League client connection status (Live mode).
#[tauri::command]
#[specta::specta]
pub fn lcu_status(state: State<'_, AppState>) -> Result<crate::live::LcuStatus, String> {
    Ok(state.live()?.0)
}

/// The live champ select with suggestions, or `None` outside champ select.
/// Read-only: Live mode never sends anything to the League client.
#[tauri::command]
#[specta::specta]
pub fn draft_live(
    state: State<'_, AppState>,
    role: Option<Role>,
) -> Result<Option<DraftView>, String> {
    let Some(live) = state.live()?.1 else {
        return Ok(None);
    };
    let champions = state.champions()?;
    let models = state.models()?;
    Ok(Some(crate::live::live_view(
        &live,
        &models.draft,
        &champions,
        role,
        !models.draft_trained,
    )))
}

/// Each trained model, whether it loaded and how to build it, plus the startup
/// banner line when any is missing.
#[tauri::command]
#[specta::specta]
pub fn models_status(state: State<'_, AppState>) -> Result<crate::models::ModelsReport, String> {
    Ok(crate::models::report(&state.models()?.status))
}
