//! Tauri backend for Breaking League (App agent, specs/06-app.md).
//!
//! Foundation scaffold: one command, `app_info`, proves the frontend ↔ backend ↔
//! engine-crate wiring. The App agent adds the real commands.

use serde::Serialize;

/// What the header shows. Mirrored by `AppInfo` in `ui/src/lib/appInfo.ts`.
#[derive(Serialize, Debug, PartialEq)]
pub struct AppInfo {
    pub version: String,
    pub data_dragon: String,
    pub champions: usize,
    pub rift_items: usize,
}

/// Pure function behind the `app_info` command, so it can be tested without a window.
pub fn app_info() -> Result<AppInfo, String> {
    let base = champions::Champions::load_bundled().map_err(|e| e.to_string())?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dragon: base.version().to_string(),
        champions: base.all().count(),
        rift_items: base.rift_items().count(),
    })
}

/// Tauri commands. The function name is the name the frontend invokes.
mod commands {
    #[tauri::command]
    pub fn app_info() -> Result<super::AppInfo, String> {
        super::app_info()
    }
}

/// Start the desktop app.
pub fn run() {
    let result = tauri::Builder::default()
        // Video agent: file dialog for recordings, sync store in the app data dir.
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| Ok(video::commands::manage(app)?))
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            video::commands::video_pick,
            video::commands::sync_state,
            video::commands::sync_add_anchor,
            video::commands::sync_remove_anchor,
            video::commands::sync_set_minimap,
            video::commands::sync_game_to_video,
            video::commands::sync_video_to_game,
            video::commands::sync_candidates,
            video::commands::overlay_norm_rect,
            video::commands::overlay_layout,
            video::commands::overlay_card_position,
            lesson::commands::lesson_new_run,
            lesson::commands::lesson_apply,
            lesson::commands::lesson_score,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("Breaking League failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_the_bundled_data_dragon() {
        let info = app_info().unwrap();
        assert_eq!(info.data_dragon, "16.23.1");
        assert_eq!(info.champions, 173);
        assert_eq!(info.rift_items, 221);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn app_info_serializes_with_the_field_names_the_frontend_reads() {
        let json = serde_json::to_value(app_info().unwrap()).unwrap();
        for key in ["version", "data_dragon", "champions", "rift_items"] {
            assert!(json.get(key).is_some(), "{key} missing");
        }
    }
}
