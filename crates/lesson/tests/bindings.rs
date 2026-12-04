//! With the `tauri` feature, every lesson command carries tauri-specta metadata, so
//! the App can list it in `collect_commands!` and generate `bindings.ts`.
#![cfg(feature = "tauri")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use lesson::commands::*;

#[test]
fn every_command_and_its_types_reach_the_typescript_bindings() {
    let builder = tauri_specta::Builder::<tauri::Wry>::new()
        .disable_serde_phases()
        .commands(tauri_specta::collect_commands![
            lesson_new_run,
            lesson_apply,
            lesson_score,
        ]);
    let dir = std::env::temp_dir().join(format!("lesson-bindings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bindings.ts");
    builder
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    let ts = std::fs::read_to_string(&path).unwrap();
    for name in ["lessonNewRun", "lessonApply", "lessonScore"] {
        assert!(ts.contains(name), "missing command {name}");
    }
    for ty in [
        "Lesson",
        "Step",
        "Reveal",
        "LessonRun",
        "RunEvent",
        "Cue",
        "Score",
        "Transition",
        "Moment",
    ] {
        assert!(
            ts.contains(&format!("export type {ty}")),
            "missing type {ty}"
        );
    }
}
