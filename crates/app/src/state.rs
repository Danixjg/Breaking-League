//! Process-wide state owned by the Tauri app and the startup sequence.

use crate::games::{grid_first_objectives, load_games, GameStore, GamesReady};
use crate::live::LcuStatus;
use crate::models::{load_models, Models};
use crate::review::LoadedGame;
use crate::sandbox::Sandbox;
use crate::settings::{Settings, SETTINGS_FILE};
use crate::{ddragon, paths};
use champions::Champions;
use lcu_client::{LcuClient, LiveDraft};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tauri::Manager;
use tauri_specta::Event;

/// Sent when the background download of sprite sheets finishes; the UI reloads
/// `icon_sheets` and the initials are replaced by icons.
#[derive(Serialize, Deserialize, specta::Type, tauri_specta::Event, Clone, Debug)]
pub struct SheetsReady {
    /// Downloads that failed (empty when everything is cached).
    pub errors: Vec<String>,
}

/// Sent when the League client status or its champ select changes; the Draft
/// screen's Live mode reloads `draft_live`.
#[derive(Serialize, Deserialize, specta::Type, tauri_specta::Event, Clone, Debug)]
pub struct LiveDraftChanged {
    pub status: LcuStatus,
}

pub struct AppState {
    champions: RwLock<Arc<Champions>>,
    paths: RwLock<paths::ResolvedPaths>,
    models: RwLock<Arc<Models>>,
    sandbox: Mutex<Sandbox>,
    /// Environment and directories, without the user's settings.
    inputs: paths::PathInputs,
    settings_file: PathBuf,
    live: Mutex<(LcuStatus, Option<LiveDraft>)>,
    games: GameStore,
    /// The game open on the Review screen.
    review: Mutex<Option<Arc<LoadedGame>>>,
}

impl AppState {
    /// `inputs` without the user's settings; they are read from `settings_file`.
    pub fn new(champions: Champions, inputs: paths::PathInputs, settings_file: PathBuf) -> Self {
        let paths = paths::resolve(&with_settings(&inputs, &Settings::load(&settings_file)));
        let models = load_models(&paths.cache_dir, &champions);
        Self {
            champions: RwLock::new(Arc::new(champions)),
            paths: RwLock::new(paths),
            models: RwLock::new(Arc::new(models)),
            sandbox: Mutex::new(Sandbox::default()),
            inputs,
            settings_file,
            live: Mutex::new((LcuStatus::not_running(), None)),
            games: GameStore::default(),
            review: Mutex::new(None),
        }
    }

    /// The current champion/item base (shared, cheap to clone).
    pub fn champions(&self) -> Result<Arc<Champions>, String> {
        self.champions
            .read()
            .map(|c| Arc::clone(&c))
            .map_err(|_| "champion data lock poisoned".to_string())
    }

    pub fn paths(&self) -> Result<paths::ResolvedPaths, String> {
        self.paths
            .read()
            .map(|p| p.clone())
            .map_err(|_| "paths lock poisoned".to_string())
    }

    pub fn cache_dir(&self) -> Result<PathBuf, String> {
        Ok(self.paths()?.cache_dir)
    }

    /// The trained models (loaded once at startup; untrained fallbacks if missing).
    pub fn models(&self) -> Result<Arc<Models>, String> {
        self.models
            .read()
            .map(|m| Arc::clone(&m))
            .map_err(|_| "models lock poisoned".to_string())
    }

    /// The pro games (loaded in the background; see [`load_games_in_background`]).
    pub fn games(&self) -> &GameStore {
        &self.games
    }

    /// The Review game `game`, loaded (timeline + moments) on first use.
    pub fn review_game(&self, game: &core_model::GameRef) -> Result<Arc<LoadedGame>, String> {
        let mut slot = self
            .review
            .lock()
            .map_err(|_| "review lock poisoned".to_string())?;
        if let Some(g) = slot.as_ref().filter(|g| &g.record.game == game) {
            return Ok(Arc::clone(g));
        }
        let data_dir = self
            .paths()?
            .data_dir
            .ok_or("No GRID data folder is set (see Settings).")?;
        let loaded = Arc::new(crate::review::load_game(&self.games.games(), game, &|g| {
            crate::review::grid_timeline(&data_dir, g)
        })?);
        *slot = Some(Arc::clone(&loaded));
        Ok(loaded)
    }

    pub fn close_review_game(&self) {
        if let Ok(mut slot) = self.review.lock() {
            *slot = None;
        }
    }

    pub fn settings(&self) -> Settings {
        Settings::load(&self.settings_file)
    }

    /// Save new settings, resolve the paths again and reload the models from
    /// the (possibly new) cache.
    pub fn apply_settings(&self, settings: Settings) -> Result<paths::ResolvedPaths, String> {
        let settings = settings.normalized();
        settings.save(&self.settings_file)?;
        let resolved = paths::resolve(&with_settings(&self.inputs, &settings));
        let models = load_models(&resolved.cache_dir, &*self.champions()?);
        *self
            .paths
            .write()
            .map_err(|_| "paths lock poisoned".to_string())? = resolved.clone();
        *self
            .models
            .write()
            .map_err(|_| "models lock poisoned".to_string())? = Arc::new(models);
        Ok(resolved)
    }

    /// Latest League client status and champ select (updated by the poller).
    pub fn live(&self) -> Result<(LcuStatus, Option<LiveDraft>), String> {
        self.live
            .lock()
            .map(|l| l.clone())
            .map_err(|_| "live lock poisoned".to_string())
    }

    /// Store a poll result; true when it differs from the previous one.
    pub fn set_live(&self, status: LcuStatus, draft: Option<LiveDraft>) -> Result<bool, String> {
        let mut guard = self
            .live
            .lock()
            .map_err(|_| "live lock poisoned".to_string())?;
        let next = (status, draft);
        let changed = *guard != next;
        *guard = next;
        Ok(changed)
    }

    /// Run `f` on the sandbox while holding its lock.
    pub fn with_sandbox<T>(&self, f: impl FnOnce(&mut Sandbox) -> T) -> Result<T, String> {
        let mut guard = self
            .sandbox
            .lock()
            .map_err(|_| "sandbox lock poisoned".to_string())?;
        Ok(f(&mut guard))
    }
}

/// Environment and Tauri directories → resolved paths.
fn path_inputs(app: &tauri::App) -> paths::PathInputs {
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    let mut search_from = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        search_from.push(cwd);
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        search_from.push(exe_dir);
    }
    paths::PathInputs {
        env_data_dir: env_path("STL_DATA_DIR"),
        env_cache_dir: env_path("BL_CACHE_DIR"),
        setting_data_dir: None,
        setting_cache_dir: None,
        search_from,
        app_data_dir: app.path().app_local_data_dir().ok(),
    }
}

fn with_settings(inputs: &paths::PathInputs, s: &Settings) -> paths::PathInputs {
    paths::PathInputs {
        setting_data_dir: s.data_path(),
        setting_cache_dir: s.cache_path(),
        ..inputs.clone()
    }
}

/// Let the webview load cached Data Dragon images through the asset protocol.
pub fn allow_assets(app: &tauri::AppHandle, cache_dir: &Path) -> Result<(), String> {
    let dir = cache_dir.join("ddragon");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    app.asset_protocol_scope()
        .allow_directory(&dir, true)
        .map_err(|e| e.to_string())
}

/// Download missing sprite sheets and the minimap off the main thread.
pub fn download_missing_assets(app: tauri::AppHandle, base: Arc<Champions>, cache_dir: PathBuf) {
    std::thread::spawn(move || {
        let plan = ddragon::missing_assets(&base, &cache_dir);
        let errors = if plan.is_empty() {
            Vec::new()
        } else {
            ddragon::fetch_all(&plan, &ddragon::http_get)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        for e in &errors {
            eprintln!("Data Dragon: {e}");
        }
        if let Err(e) = (SheetsReady { errors }).emit(&app) {
            eprintln!("could not notify the UI: {e}");
        }
    });
}

/// Follow the League client and notify the UI on change: connect (lockfile,
/// else the client process), read the session once (GET), then follow the
/// client's WebSocket pushes. If the socket can't be opened, poll once a second
/// instead. Reconnects when the client restarts (new port and password).
pub fn follow_league_client(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let publish = |result: Result<Option<LiveDraft>, lcu_client::LcuError>| {
            let state = app.state::<AppState>();
            let status = LcuStatus::from_poll(&result);
            if let Ok(true) = state.set_live(status.clone(), result.ok().flatten()) {
                if let Err(e) = (LiveDraftChanged { status }).emit(&app) {
                    eprintln!("could not notify the UI: {e}");
                }
            }
        };
        let resolve = |key: u32| {
            let base = app.state::<AppState>().champions().ok()?;
            base.by_key(key).map(|c| c.id.clone())
        };
        let pause = || std::thread::sleep(std::time::Duration::from_secs(1));
        loop {
            let Ok(client) = LcuClient::connect() else {
                publish(Err(lcu_client::LcuError::NotRunning));
                pause();
                continue;
            };
            let first = client.session(resolve);
            let connected = first.is_ok();
            publish(first);
            if !connected {
                pause();
                continue;
            }
            match client.subscribe() {
                Ok(mut sub) => {
                    // Until the client quits or the socket drops; then reconnect.
                    while let Ok(draft) = sub.next_draft(resolve) {
                        publish(Ok(draft));
                    }
                }
                Err(e) => {
                    eprintln!("League client WebSocket unavailable, polling instead: {e}");
                    loop {
                        pause();
                        let result = client.session(resolve);
                        let failed = result.is_err();
                        publish(result);
                        if failed {
                            break;
                        }
                    }
                }
            }
            pause();
        }
    });
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let base = Champions::load_bundled()?;
    let settings_file = app.path().app_config_dir()?.join(SETTINGS_FILE);
    let state = AppState::new(base, path_inputs(app), settings_file);
    let cache_dir = state.cache_dir()?;
    let champions = state.champions()?;
    app.manage(state);

    let handle = app.handle().clone();
    allow_assets(&handle, &cache_dir)?;
    download_missing_assets(handle.clone(), champions, cache_dir);
    load_games_in_background(handle.clone());
    follow_league_client(handle);
    Ok(())
}

/// (Re)load the pro games from the current data path on a background thread;
/// `GamesReady` fires when done.
pub fn load_games_in_background(app: tauri::AppHandle) {
    let state = app.state::<AppState>();
    let data_dir = state.paths().ok().and_then(|p| p.data_dir);
    let generation = state.games().begin(data_dir.is_some());
    // A game opened from the old data path is gone with it.
    state.close_review_game();
    let Some(dir) = data_dir else {
        return;
    };
    std::thread::spawn(move || {
        let notify = |status| {
            if let Err(e) = (GamesReady { status }).emit(&app) {
                eprintln!("could not notify the UI: {e}");
            }
        };
        let result = load_games(&dir);
        let state = app.state::<AppState>();
        let Some(status) = state.games().finish(generation, result) else {
            return;
        };
        notify(status);
        // Then first-objective timings, which read every timeline (slow).
        let (games, any) = grid_first_objectives(&dir, state.games().games().to_vec());
        if any {
            if let Some(status) = state.games().update(generation, games) {
                notify(status);
            }
        }
    });
}
