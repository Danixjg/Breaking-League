//! `LessonRun`: where the player is in a lesson, and what the UI should do next.
//!
//! Per step: `Playing` (from `t − lead_in` at 1× or 0.5×) → the UI reports
//! `ReachedPause` at `t` → `Question` → `Answer` → `Reveal` → `Next`. Replay, back
//! and skip work from any step phase. Every transition returns a [`Cue`] telling the
//! UI what to do; invalid events are rejected and leave the run unchanged.

use crate::Lesson;
use core_model::MacroAction;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Phase {
    Ready,
    Playing,
    Question,
    Reveal,
    Finished,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind")]
pub enum RunEvent {
    Start,
    /// Playback reached the step's moment.
    ReachedPause,
    Answer {
        choice: MacroAction,
    },
    Next,
    Back,
    Replay,
    Skip,
    /// 1× ↔ 0.5×.
    ToggleSlow,
    Restart,
}

/// What the UI does after a transition. Times are game seconds; the UI maps them
/// to video time through the sync (or runs a game clock without a video).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "cue")]
pub enum Cue {
    Play {
        from_t: u32,
        pause_at_t: u32,
        speed: f32,
    },
    SetSpeed {
        speed: f32,
    },
    ShowQuestion,
    ShowReveal,
    Finished,
}

#[derive(Debug, Error, PartialEq)]
pub enum RunError {
    #[error("{event:?} can't happen while {phase:?}")]
    InvalidEvent { phase: Phase, event: RunEvent },
    #[error("{0:?} isn't one of this step's choices")]
    NotAChoice(MacroAction),
    #[error("this progress belongs to a different lesson")]
    LessonMismatch,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LessonRun {
    /// [`Lesson::id`] of the lesson this progress belongs to.
    pub lesson_id: String,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub step: usize,
    pub phase: Phase,
    /// One per step; `None` = not answered (or skipped).
    pub answers: Vec<Option<MacroAction>>,
    pub slow: bool,
}

/// Shown at the end.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Score {
    /// Answers that match what happened (or, without that, what pros did most).
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub matched: usize,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub answered: usize,
    /// Steps that asked a question.
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub questions: usize,
    /// Steps with a question that were skipped or answered differently.
    #[cfg_attr(feature = "specta", specta(type = Vec<u32>))]
    pub rewatch: Vec<usize>,
}

impl LessonRun {
    pub fn new(lesson: &Lesson) -> Self {
        LessonRun {
            lesson_id: lesson.id(),
            step: 0,
            phase: Phase::Ready,
            answers: vec![None; lesson.steps.len()],
            slow: false,
        }
    }

    fn speed(&self) -> f32 {
        if self.slow {
            0.5
        } else {
            1.0
        }
    }

    /// Start playing step `i`, or finish past the last one.
    fn play(&mut self, lesson: &Lesson, i: usize) -> Cue {
        match lesson.steps.get(i) {
            Some(s) => {
                self.step = i;
                self.phase = Phase::Playing;
                Cue::Play {
                    from_t: s.play_from(),
                    pause_at_t: s.moment.t,
                    speed: self.speed(),
                }
            }
            None => {
                self.step = lesson.steps.len();
                self.phase = Phase::Finished;
                Cue::Finished
            }
        }
    }

    pub fn apply(&mut self, lesson: &Lesson, event: RunEvent) -> Result<Cue, RunError> {
        if self.lesson_id != lesson.id() || self.answers.len() != lesson.steps.len() {
            return Err(RunError::LessonMismatch);
        }
        use Phase::*;
        let in_step = matches!(self.phase, Playing | Question | Reveal);
        let invalid = RunError::InvalidEvent {
            phase: self.phase,
            event,
        };
        match event {
            RunEvent::Start if self.phase == Ready => Ok(self.play(lesson, 0)),
            RunEvent::Restart => {
                self.answers = vec![None; lesson.steps.len()];
                Ok(self.play(lesson, 0))
            }
            RunEvent::ReachedPause if self.phase == Playing => {
                let step = lesson.steps.get(self.step).ok_or(invalid)?;
                let answered = self.answers.get(self.step).copied().flatten().is_some();
                if step.question.is_some() && !answered {
                    self.phase = Question;
                    Ok(Cue::ShowQuestion)
                } else {
                    self.phase = Reveal;
                    Ok(Cue::ShowReveal)
                }
            }
            RunEvent::Answer { choice } if self.phase == Question => {
                let q = lesson
                    .steps
                    .get(self.step)
                    .and_then(|s| s.question.as_ref())
                    .ok_or(invalid)?;
                if !q.choices.contains(&choice) {
                    return Err(RunError::NotAChoice(choice));
                }
                if let Some(slot) = self.answers.get_mut(self.step) {
                    *slot = Some(choice);
                }
                self.phase = Reveal;
                Ok(Cue::ShowReveal)
            }
            RunEvent::Next if self.phase == Reveal => Ok(self.play(lesson, self.step + 1)),
            RunEvent::Skip if in_step => Ok(self.play(lesson, self.step + 1)),
            RunEvent::Replay if in_step => Ok(self.play(lesson, self.step)),
            RunEvent::Back if in_step => Ok(self.play(lesson, self.step.saturating_sub(1))),
            RunEvent::Back if self.phase == Finished && !lesson.steps.is_empty() => {
                Ok(self.play(lesson, lesson.steps.len() - 1))
            }
            RunEvent::ToggleSlow if self.phase != Finished => {
                self.slow = !self.slow;
                Ok(Cue::SetSpeed {
                    speed: self.speed(),
                })
            }
            _ => Err(invalid),
        }
    }

    pub fn score(&self, lesson: &Lesson) -> Score {
        let mut s = Score {
            matched: 0,
            answered: 0,
            questions: 0,
            rewatch: Vec::new(),
        };
        for (i, step) in lesson.steps.iter().enumerate() {
            if step.question.is_none() {
                continue;
            }
            s.questions += 1;
            let answer = self.answers.get(i).copied().flatten();
            if answer.is_some() {
                s.answered += 1;
            }
            if answer.is_some() && answer == step.expected() {
                s.matched += 1;
            } else {
                s.rewatch.push(i);
            }
        }
        s
    }
}
