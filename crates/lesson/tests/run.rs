//! `LessonRun` state machine.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use core_model::MacroAction;
use lesson::{build_lesson, Cue, Lesson, LessonRun, Phase, RunError, RunEvent};

fn lesson() -> Lesson {
    // Steps at 420, 905, 1200 (see build.rs).
    build_lesson(
        &moments(),
        &FakePredictor,
        &timeline(),
        &record(),
        &pid("b2"),
        3,
    )
}

fn actual(l: &Lesson, i: usize) -> MacroAction {
    l.steps[i].reveal.actual.unwrap().0
}

fn other(l: &Lesson, i: usize) -> MacroAction {
    let q = l.steps[i].question.as_ref().unwrap();
    *q.choices.iter().find(|c| **c != actual(l, i)).unwrap()
}

#[test]
fn play_pause_question_reveal_next() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    assert_eq!(run.phase, Phase::Ready);

    let cue = run.apply(&l, RunEvent::Start).unwrap();
    assert_eq!(
        cue,
        Cue::Play {
            from_t: 400,
            pause_at_t: 420,
            speed: 1.0
        }
    );
    assert_eq!((run.step, run.phase), (0, Phase::Playing));

    assert_eq!(
        run.apply(&l, RunEvent::ReachedPause).unwrap(),
        Cue::ShowQuestion
    );
    assert_eq!(run.phase, Phase::Question);

    let a = actual(&l, 0);
    assert_eq!(
        run.apply(&l, RunEvent::Answer { choice: a }).unwrap(),
        Cue::ShowReveal
    );
    assert_eq!(run.phase, Phase::Reveal);
    assert_eq!(run.answers[0], Some(a));

    let cue = run.apply(&l, RunEvent::Next).unwrap();
    assert_eq!(
        cue,
        Cue::Play {
            from_t: 885,
            pause_at_t: 905,
            speed: 1.0
        }
    );
    assert_eq!((run.step, run.phase), (1, Phase::Playing));
}

#[test]
fn the_last_next_finishes() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    for i in 0..3 {
        run.apply(&l, RunEvent::ReachedPause).unwrap();
        run.apply(
            &l,
            RunEvent::Answer {
                choice: actual(&l, i),
            },
        )
        .unwrap();
        let cue = run.apply(&l, RunEvent::Next).unwrap();
        if i == 2 {
            assert_eq!(cue, Cue::Finished);
        }
    }
    assert_eq!(run.phase, Phase::Finished);
    assert_eq!(run.score(&l).matched, 3);
}

#[test]
fn events_out_of_order_are_rejected_without_changing_state() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    assert!(matches!(
        run.apply(&l, RunEvent::Next),
        Err(RunError::InvalidEvent { .. })
    ));
    assert!(matches!(
        run.apply(&l, RunEvent::ReachedPause),
        Err(RunError::InvalidEvent { .. })
    ));
    run.apply(&l, RunEvent::Start).unwrap();
    let before = run.clone();
    assert!(run
        .apply(
            &l,
            RunEvent::Answer {
                choice: MacroAction::Farm
            }
        )
        .is_err());
    assert!(run.apply(&l, RunEvent::Start).is_err());
    assert_eq!(run, before);
}

#[test]
fn answers_must_be_one_of_the_choices() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    let q = l.steps[0].question.as_ref().unwrap();
    let missing = [
        MacroAction::Farm,
        MacroAction::Objective,
        MacroAction::Fight,
        MacroAction::Poke,
        MacroAction::Rotate,
        MacroAction::Vision,
    ]
    .into_iter()
    .find(|a| !q.choices.contains(a))
    .expect("at most 4 of 6 actions are offered");
    assert_eq!(
        run.apply(&l, RunEvent::Answer { choice: missing }),
        Err(RunError::NotAChoice(missing))
    );
    assert_eq!(run.phase, Phase::Question);
}

#[test]
fn replay_restarts_the_step_and_keeps_the_answer() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    run.apply(
        &l,
        RunEvent::Answer {
            choice: actual(&l, 0),
        },
    )
    .unwrap();

    let cue = run.apply(&l, RunEvent::Replay).unwrap();
    assert_eq!(
        cue,
        Cue::Play {
            from_t: 400,
            pause_at_t: 420,
            speed: 1.0
        }
    );
    assert_eq!((run.step, run.phase), (0, Phase::Playing));
    // Already answered: pausing again goes straight to the reveal.
    assert_eq!(
        run.apply(&l, RunEvent::ReachedPause).unwrap(),
        Cue::ShowReveal
    );
    assert_eq!(run.answers[0], Some(actual(&l, 0)));
}

#[test]
fn replay_is_allowed_while_playing_or_asking() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    assert!(matches!(
        run.apply(&l, RunEvent::Replay).unwrap(),
        Cue::Play { .. }
    ));
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    assert!(matches!(
        run.apply(&l, RunEvent::Replay).unwrap(),
        Cue::Play { .. }
    ));
    assert_eq!(run.phase, Phase::Playing);
}

#[test]
fn skip_moves_on_without_an_answer() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    let cue = run.apply(&l, RunEvent::Skip).unwrap();
    assert!(matches!(
        cue,
        Cue::Play {
            pause_at_t: 905,
            ..
        }
    ));
    assert_eq!(run.answers[0], None);
    run.apply(&l, RunEvent::Skip).unwrap();
    assert_eq!(run.apply(&l, RunEvent::Skip).unwrap(), Cue::Finished);
}

#[test]
fn back_goes_to_the_previous_step_and_from_the_end_to_the_last() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    // Back on the first step replays it.
    assert!(matches!(
        run.apply(&l, RunEvent::Back).unwrap(),
        Cue::Play {
            pause_at_t: 420,
            ..
        }
    ));
    run.apply(&l, RunEvent::Skip).unwrap();
    assert_eq!(run.step, 1);
    assert!(matches!(
        run.apply(&l, RunEvent::Back).unwrap(),
        Cue::Play {
            pause_at_t: 420,
            ..
        }
    ));
    assert_eq!(run.step, 0);
    for _ in 0..3 {
        run.apply(&l, RunEvent::Skip).unwrap();
    }
    assert_eq!(run.phase, Phase::Finished);
    assert!(matches!(
        run.apply(&l, RunEvent::Back).unwrap(),
        Cue::Play {
            pause_at_t: 1200,
            ..
        }
    ));
    assert_eq!((run.step, run.phase), (2, Phase::Playing));
}

#[test]
fn slow_mode_plays_at_half_speed_until_toggled_off() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    assert_eq!(
        run.apply(&l, RunEvent::ToggleSlow).unwrap(),
        Cue::SetSpeed { speed: 0.5 }
    );
    run.apply(&l, RunEvent::Skip).unwrap();
    assert_eq!(
        run.apply(&l, RunEvent::Replay).unwrap(),
        Cue::Play {
            from_t: 885,
            pause_at_t: 905,
            speed: 0.5
        }
    );
    assert_eq!(
        run.apply(&l, RunEvent::ToggleSlow).unwrap(),
        Cue::SetSpeed { speed: 1.0 }
    );
}

#[test]
fn score_counts_matches_and_lists_steps_to_rewatch() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    // Step 0: match. Step 1: different choice. Step 2: skipped.
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    run.apply(
        &l,
        RunEvent::Answer {
            choice: actual(&l, 0),
        },
    )
    .unwrap();
    run.apply(&l, RunEvent::Next).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    run.apply(
        &l,
        RunEvent::Answer {
            choice: other(&l, 1),
        },
    )
    .unwrap();
    run.apply(&l, RunEvent::Next).unwrap();
    run.apply(&l, RunEvent::Skip).unwrap();

    let s = run.score(&l);
    assert_eq!(s.matched, 1);
    assert_eq!(s.answered, 2);
    assert_eq!(s.questions, 3);
    assert_eq!(s.rewatch, vec![1, 2]);
}

#[test]
fn without_actual_the_top_prediction_is_what_answers_are_compared_with() {
    struct PredictOnly;
    impl lesson::PredictSource for PredictOnly {
        fn predict(
            &self,
            tl: &core_model::Timeline,
            rec: &core_model::GameRecord,
            p: &core_model::PlayerId,
            t: u32,
        ) -> Option<core_model::Prediction> {
            FakePredictor.predict(tl, rec, p, t)
        }
        fn actual(
            &self,
            _: &core_model::Timeline,
            _: &core_model::GameRecord,
            _: &core_model::PlayerId,
            _: u32,
        ) -> Option<(MacroAction, Option<core_model::Vec2>)> {
            None
        }
    }
    let l = build_lesson(
        &moments(),
        &PredictOnly,
        &timeline(),
        &record(),
        &pid("b2"),
        1,
    );
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    run.apply(
        &l,
        RunEvent::Answer {
            choice: MacroAction::Rotate,
        },
    )
    .unwrap();
    assert_eq!(run.score(&l).matched, 1);
}

#[test]
fn a_step_without_a_question_goes_from_pause_to_reveal() {
    let l = build_lesson(&moments(), &Blind, &timeline(), &record(), &pid("b2"), 2);
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    assert_eq!(
        run.apply(&l, RunEvent::ReachedPause).unwrap(),
        Cue::ShowReveal
    );
    assert_eq!(run.score(&l).questions, 0);
}

#[test]
fn an_empty_lesson_finishes_at_once() {
    let l = build_lesson(&[], &FakePredictor, &timeline(), &record(), &pid("b2"), 6);
    let mut run = LessonRun::new(&l);
    assert_eq!(run.apply(&l, RunEvent::Start).unwrap(), Cue::Finished);
    assert_eq!(run.phase, Phase::Finished);
}

#[test]
fn restart_clears_answers() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    run.apply(&l, RunEvent::ReachedPause).unwrap();
    run.apply(
        &l,
        RunEvent::Answer {
            choice: actual(&l, 0),
        },
    )
    .unwrap();
    assert!(matches!(
        run.apply(&l, RunEvent::Restart).unwrap(),
        Cue::Play {
            pause_at_t: 420,
            ..
        }
    ));
    assert_eq!(run.answers, vec![None, None, None]);
}

#[test]
fn run_and_events_round_trip_through_json_with_stable_tags() {
    let l = lesson();
    let mut run = LessonRun::new(&l);
    run.apply(&l, RunEvent::Start).unwrap();
    let back: LessonRun = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
    assert_eq!(back, run);
    let ev: RunEvent = serde_json::from_str(r#"{"kind":"Answer","choice":"Farm"}"#).unwrap();
    assert_eq!(
        ev,
        RunEvent::Answer {
            choice: MacroAction::Farm
        }
    );
    let cue = serde_json::to_string(&Cue::Play {
        from_t: 1,
        pause_at_t: 2,
        speed: 1.0,
    })
    .unwrap();
    assert_eq!(
        cue,
        r#"{"cue":"Play","from_t":1,"pause_at_t":2,"speed":1.0}"#
    );
}

#[test]
fn a_run_from_another_lesson_is_rejected() {
    let l = lesson();
    let mut run = LessonRun::new(&build_lesson(
        &moments(),
        &FakePredictor,
        &timeline(),
        &record(),
        &pid("b2"),
        1,
    ));
    assert_eq!(
        run.apply(&l, RunEvent::Start),
        Err(RunError::LessonMismatch)
    );
}

#[test]
fn a_run_from_another_lesson_with_the_same_number_of_steps_is_rejected() {
    let l = lesson();
    let mut other_player = l.clone();
    other_player.focus = pid("r1");
    let mut other_moments = l.clone();
    other_moments.steps[0].moment.t += 30;
    for other in [other_player, other_moments] {
        assert_eq!(other.steps.len(), l.steps.len());
        let mut run = LessonRun::new(&other);
        let before = run.clone();
        assert_eq!(
            run.apply(&l, RunEvent::Start),
            Err(RunError::LessonMismatch)
        );
        assert_eq!(run, before);
    }
    // The run's own lesson still works after a JSON round trip.
    let run = LessonRun::new(&l);
    let mut back: LessonRun = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
    assert!(back.apply(&l, RunEvent::Start).is_ok());
}
