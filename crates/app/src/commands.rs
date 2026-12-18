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
        let mut view = draft_view(
            &s.state,
            &models.draft,
            &champions,
            DraftSource::Sandbox,
            role,
            !models.draft_trained,
        );
        view.series = s.series_view(&champions);
        view.can_undo = s.can_undo();
        view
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

/// Start a best-of series (1, 3 or 5) from an empty game 1, in the current
/// format and side. `Hard` Fearless: champions picked in earlier games are locked.
#[tauri::command]
#[specta::specta]
pub fn draft_series_start(
    state: State<'_, AppState>,
    best_of: u8,
    fearless: crate::draft_view::FearlessMode,
) -> Result<DraftView, String> {
    state.with_sandbox(|s| s.start_series(best_of, fearless.into()))??;
    sandbox_view(&state, None)
}

/// Finish the current game (with its result, if known) and start the next one
/// on `our_side`; if that game decided the series, its draft stays on screen.
#[tauri::command]
#[specta::specta]
pub fn draft_series_next(
    state: State<'_, AppState>,
    we_won: Option<bool>,
    our_side: Side,
) -> Result<DraftView, String> {
    state.with_sandbox(|s| s.next_game(we_won, our_side))??;
    sandbox_view(&state, None)
}

/// Leave the series; the current draft stays, without locks.
#[tauri::command]
#[specta::specta]
pub fn draft_series_end(state: State<'_, AppState>) -> Result<DraftView, String> {
    state.with_sandbox(|s| s.end_series())?;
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

/// The Builds screen: `champion` in `role` (default: its most played role) into
/// `enemy` (0–5 champions; the first one in the same role is the lane opponent).
#[tauri::command]
#[specta::specta]
pub fn build_plan(
    state: State<'_, AppState>,
    champion: String,
    role: Option<Role>,
    enemy: Vec<String>,
    lane_opponent: Option<String>,
) -> Result<crate::builds::BuildsView, String> {
    let champions = state.champions()?;
    let models = state.models()?;
    let me = ChampionId(champion);
    let role = role.unwrap_or_else(|| {
        draft_engine::ROLES
            .into_iter()
            .max_by(|a, b| {
                models
                    .draft
                    .role_share(&me, *a)
                    .total_cmp(&models.draft.role_share(&me, *b))
            })
            .unwrap_or(core_model::Role::Top)
    });
    let enemy: Vec<ChampionId> = enemy.into_iter().map(ChampionId).collect();
    let lane = lane_opponent.map(ChampionId);
    Ok(crate::builds::build_view(
        models.items.as_ref(),
        &champions,
        &me,
        role,
        &enemy,
        lane.as_ref(),
        &state.games().games(),
    ))
}

fn settings_view_of(state: &AppState) -> Result<crate::settings::SettingsView, String> {
    let champions = state.champions()?;
    let paths = state.paths()?;
    let (data_dir, cache_dir) = crate::settings::path_views(&paths);
    Ok(crate::settings::SettingsView {
        saved: state.settings(),
        data_dir,
        cache_dir,
        models: state.models()?.status.clone(),
        champion_data: crate::settings::champion_data(
            &champions,
            &icons::icon_sheets(&champions, &paths.cache_dir),
        ),
    })
}

/// The Settings screen: paths and where they come from, models, champion data.
#[tauri::command]
#[specta::specta]
pub fn settings_view(state: State<'_, AppState>) -> Result<crate::settings::SettingsView, String> {
    settings_view_of(&state)
}

/// Save the data and cache paths (blank = default), then reload the models and
/// let the webview read images from the new cache.
#[tauri::command]
#[specta::specta]
pub fn settings_save(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: crate::settings::Settings,
) -> Result<crate::settings::SettingsView, String> {
    let before = state.paths()?.data_dir;
    let resolved = state.apply_settings(settings)?;
    crate::state::allow_assets(&app, &resolved.cache_dir)?;
    if resolved.data_dir != before {
        crate::state::load_games_in_background(app.clone());
    }
    settings_view_of(&state)
}

/// Download any missing sprite sheets and the minimap now (in the background;
/// `SheetsReady` fires when done).
#[tauri::command]
#[specta::specta]
pub fn assets_download(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    crate::state::download_missing_assets(app, state.champions()?, state.cache_dir()?);
    Ok(())
}

/// The Scout screen's pickers: load status, teams (most games first), events.
#[tauri::command]
#[specta::specta]
pub fn scout_index(state: State<'_, AppState>) -> crate::scout::ScoutIndex {
    let games = state.games().games();
    crate::scout::ScoutIndex {
        status: state.games().status(),
        teams: crate::scout::teams(&games),
        events: crate::scout::events(&games),
    }
}

/// One team's picks, bans and first objectives over the filtered games
/// (`None` when the team has no games).
#[tauri::command]
#[specta::specta]
pub fn scout_team(
    state: State<'_, AppState>,
    team: String,
    filter: crate::scout::ScoutFilter,
) -> Result<Option<crate::scout::ScoutView>, String> {
    let champions = state.champions()?;
    Ok(crate::scout::scout_view(
        &state.games().games(),
        &team,
        &filter,
        &champions,
    ))
}

/// Most games `scout_puzzles` reads per call.
const MAX_PUZZLE_GAMES: u32 = 20;

/// "What would {team} do?" puzzles from the team's newest `games` games
/// (at most 20), for the Puzzles screen (specs/09-opponent-puzzles.md).
#[tauri::command]
#[specta::specta]
pub async fn scout_puzzles(
    state: State<'_, AppState>,
    team: String,
    games: u32,
) -> Result<Vec<crate::opponent_puzzles::Puzzle>, String> {
    let champions = state.champions()?;
    let all = state.games().games();
    let data_dir = state
        .paths()?
        .data_dir
        .ok_or("No GRID data folder is set (see Settings).")?;
    let limit = usize::try_from(games.min(MAX_PUZZLE_GAMES)).unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        let zones = predict::zones::Zones::new(predict::zones::Bounds::SUMMONERS_RIFT);
        crate::opponent_puzzles::team_puzzles(
            &all,
            &core_model::TeamId(team),
            limit,
            &|g| crate::review::grid_timeline(&data_dir, g),
            &zones,
            &champions,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// The Review screen's game picker: event → series → game.
#[tauri::command]
#[specta::specta]
pub fn review_games(state: State<'_, AppState>) -> crate::review::ReviewIndex {
    let state = &*state;
    crate::review::ReviewIndex {
        status: state.games().status(),
        events: crate::review::game_tree(&state.games().games()),
        minimap: minimap_file(state),
    }
}

/// The Puzzles screen's board: the minimap file and the map area it covers.
#[tauri::command]
#[specta::specta]
pub fn puzzle_board(state: State<'_, AppState>) -> crate::puzzles::PuzzleBoard {
    crate::puzzles::board(minimap_file(&state))
}

fn minimap_file(state: &AppState) -> Option<String> {
    let champions = state.champions().ok()?;
    let path = crate::ddragon::minimap_path(&champions, &state.cache_dir().ok()?);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// Open a game: timeline bar with moment markers and the players.
#[tauri::command(async)]
#[specta::specta]
pub fn review_moments(
    state: State<'_, AppState>,
    game: core_model::GameRef,
) -> Result<crate::review::ReviewGame, String> {
    let g = state.review_game(&game)?;
    Ok(crate::review::review_game(
        &g.timeline,
        &g.record,
        &g.moments,
    ))
}

/// The minimap at `t`: portraits, nearby events, and predicted/actual arrows for
/// `focus` (a player id).
#[tauri::command(async)]
#[specta::specta]
pub fn review_frame(
    state: State<'_, AppState>,
    game: core_model::GameRef,
    t: u32,
    focus: Option<String>,
) -> Result<crate::review::FrameView, String> {
    let g = state.review_game(&game)?;
    let models = state.models()?;
    let focus = focus.map(core_model::PlayerId);
    let view = match &models.predictor {
        Some(p) => crate::review::frame_view(
            &g.timeline,
            &g.record,
            t,
            focus.as_ref(),
            &crate::review::ModelPredictions(p),
        ),
        None => crate::review::frame_view(
            &g.timeline,
            &g.record,
            t,
            focus.as_ref(),
            &lesson::NoPredictions,
        ),
    };
    Ok(view)
}

/// The prediction model at `t` for `player` in an open Review game: every
/// action's odds, where pros went, and what the player did. `None` without a
/// trained model.
#[tauri::command(async)]
#[specta::specta]
pub fn predict_at(
    state: State<'_, AppState>,
    game: core_model::GameRef,
    t: u32,
    player: String,
) -> Result<Option<crate::review::PredictionView>, String> {
    let g = state.review_game(&game)?;
    let models = state.models()?;
    Ok(models.predictor.as_ref().and_then(|p| {
        crate::review::prediction_view(
            &g.timeline,
            &g.record,
            &core_model::PlayerId(player),
            t,
            &crate::review::ModelPredictions(p),
        )
    }))
}

/// "Start lesson": the focus player's most important moments as lesson steps
/// (question → reveal when a prediction model is loaded, tags only otherwise).
#[tauri::command(async)]
#[specta::specta]
pub fn lesson_build(
    state: State<'_, AppState>,
    game: core_model::GameRef,
    focus: String,
) -> Result<lesson::Lesson, String> {
    let g = state.review_game(&game)?;
    let models = state.models()?;
    let focus = core_model::PlayerId(focus);
    let max = lesson::DEFAULT_MAX_STEPS;
    Ok(match &models.predictor {
        Some(p) => lesson::build_lesson(
            &g.moments,
            &crate::review::ModelPredictions(p),
            &g.timeline,
            &g.record,
            &focus,
            max,
        ),
        None => lesson::build_lesson(
            &g.moments,
            &lesson::NoPredictions,
            &g.timeline,
            &g.record,
            &focus,
            max,
        ),
    })
}

/// Sync anchors for a recording of `game`: known events from its timeline.
#[tauri::command(async)]
#[specta::specta]
pub fn review_sync_candidates(
    state: State<'_, AppState>,
    game: core_model::GameRef,
) -> Result<Vec<video::calibration::AnchorCandidate>, String> {
    Ok(crate::review::sync_candidates(&*state.review_game(&game)?))
}
