//! Tauri commands (feature `tauri`). Stateless: the frontend holds the lesson and
//! the run and sends them with each event, so progress can be saved anywhere.
//! Building a lesson needs the game's moments, timeline and model, which the App
//! holds, so `lesson_build` lives in the App and calls [`crate::build_lesson`].

use crate::{Cue, Lesson, LessonRun, RunEvent, Score};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Transition {
    pub run: LessonRun,
    pub cue: Cue,
}

#[tauri::command]
#[specta::specta]
pub fn lesson_new_run(lesson: Lesson) -> LessonRun {
    LessonRun::new(&lesson)
}

#[tauri::command]
#[specta::specta]
pub fn lesson_apply(lesson: Lesson, run: LessonRun, event: RunEvent) -> Result<Transition, String> {
    let mut run = run;
    let cue = run.apply(&lesson, event).map_err(|e| e.to_string())?;
    Ok(Transition { run, cue })
}

#[tauri::command]
#[specta::specta]
pub fn lesson_score(lesson: Lesson, run: LessonRun) -> Score {
    run.score(&lesson)
}
