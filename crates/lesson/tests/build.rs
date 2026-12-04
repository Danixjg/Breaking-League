//! `build_lesson` on synthetic moments.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use core_model::MacroAction;
use lesson::{build_lesson, LessonConfig, DEFAULT_LEAD_IN_S};
use std::collections::HashSet;

fn build(max_steps: usize) -> lesson::Lesson {
    build_lesson(
        &moments(),
        &FakePredictor,
        &timeline(),
        &record(),
        &pid("b2"),
        max_steps,
    )
}

#[test]
fn picks_only_moments_involving_the_focus_player() {
    let l = build(10);
    let ts: Vec<u32> = l.steps.iter().map(|s| s.moment.t).collect();
    assert_eq!(ts, vec![300, 420, 905, 1200, 1500]);
    assert_eq!(l.focus, pid("b2"));
    assert_eq!(l.game, game());
}

#[test]
fn respects_max_steps_keeping_the_most_severe_in_time_order() {
    let l = build(3);
    let ts: Vec<u32> = l.steps.iter().map(|s| s.moment.t).collect();
    // THROW_AFTER_LEAD and DIED_BEFORE_OBJECTIVE are the heaviest tags, then
    // LATE_ROTATION; the untagged kills drop out.
    assert_eq!(ts, vec![420, 905, 1200]);
    assert!(build(0).steps.is_empty());
}

#[test]
fn gold_swing_breaks_ties_between_equally_tagged_moments() {
    // 300 and 1500 are both untagged kills; 300's window has no gold change, 1500's
    // neither, so they tie on swing too and the earlier one wins. Put a swing on a
    // copy of 1500 by moving it across the 15:00 throw.
    let mut ms = moments();
    ms.retain(|m| m.tags.is_empty() && m.focus.contains(&pid("b2")));
    assert_eq!(ms.len(), 2);
    ms[1].t = 890;
    ms[1].window = (845, 905);
    let l = build_lesson(&ms, &FakePredictor, &timeline(), &record(), &pid("b2"), 1);
    assert_eq!(l.steps[0].moment.t, 890);
}

#[test]
fn choices_are_three_or_four_unique_and_include_the_actual_action() {
    for s in build(10).steps {
        let q = s
            .question
            .as_ref()
            .expect("a question when the model knows something");
        assert!((3..=4).contains(&q.choices.len()), "{:?}", q.choices);
        let unique: HashSet<_> = q.choices.iter().collect();
        assert_eq!(
            unique.len(),
            q.choices.len(),
            "duplicates in {:?}",
            q.choices
        );
        let (actual, _) = s.reveal.actual.unwrap();
        assert!(
            q.choices.contains(&actual),
            "{actual:?} not in {:?}",
            q.choices
        );
    }
}

#[test]
fn the_actual_action_is_not_always_the_first_choice() {
    let l = build(10);
    let firsts: HashSet<_> = l
        .steps
        .iter()
        .map(|s| {
            let q = s.question.as_ref().unwrap();
            q.choices
                .iter()
                .position(|c| *c == s.reveal.actual.unwrap().0)
                .unwrap()
        })
        .collect();
    assert!(firsts.len() > 1, "always at position {firsts:?}");
}

#[test]
fn choice_order_is_deterministic() {
    assert_eq!(build(10), build(10));
}

#[test]
fn lead_in_defaults_to_20_s_and_never_starts_before_the_game() {
    assert_eq!(DEFAULT_LEAD_IN_S, 20);
    let l = build(10);
    assert!(l.steps.iter().all(|s| s.lead_in_s == 20));
    let early = vec![moment(8, kill(8, "b2", "r2"), vec![], &["b2"])];
    let l = build_lesson(
        &early,
        &FakePredictor,
        &timeline(),
        &record(),
        &pid("b2"),
        6,
    );
    assert_eq!(l.steps[0].lead_in_s, 8);
    assert_eq!(l.steps[0].play_from(), 0);
}

#[test]
fn config_can_change_the_lead_in() {
    let cfg = LessonConfig {
        lead_in_s: 30,
        ..LessonConfig::default()
    };
    let l = lesson::build_lesson_with(
        &moments(),
        &FakePredictor,
        &timeline(),
        &record(),
        &pid("b2"),
        &cfg,
    );
    assert!(l.steps.iter().all(|s| s.lead_in_s == 30));
    assert_eq!(LessonConfig::default().max_steps, 6);
}

#[test]
fn reveal_carries_prediction_tags_and_template_text() {
    let l = build(10);
    let s = l.steps.iter().find(|s| s.moment.t == 905).unwrap();
    assert_eq!(s.reveal.tags.len(), 1);
    assert_eq!(s.reveal.cards[0].title, "Threw a lead");
    let p = s.reveal.predicted.as_ref().unwrap();
    assert_eq!(p.probs[0].0, MacroAction::Rotate);
    // 905 s → minute 15 → 15 % 3 == 0 → Farm.
    assert_eq!(s.reveal.actual.unwrap().0, MacroAction::Farm);
    let text = &s.reveal.text;
    assert!(text.contains("Pros in this spot rotated (62%)."), "{text}");
    assert!(text.contains("In this game, Blue2 kept farming."), "{text}");
    assert!(text.contains("Blue led by 3,000 gold"), "{text}");
    // The arrow starts where the focus player stood.
    assert!(s.reveal.focus_at.is_some());
    assert_eq!(s.reveal.portraits.len(), 10);
    assert_eq!(s.reveal.portraits.iter().filter(|p| p.focus).count(), 1);
}

#[test]
fn prompts_are_templates_naming_the_moment() {
    let l = build(10);
    let p = |t: u32| {
        l.steps
            .iter()
            .find(|s| s.moment.t == t)
            .unwrap()
            .question
            .clone()
            .unwrap()
            .prompt
    };
    assert_eq!(
        p(300),
        "5:00 · You (Blue2) kill Red2. What would you do in the next minute?"
    );
    assert_eq!(
        p(905),
        "15:05 · Red3 kills you (Blue2). What would you do in the next minute?"
    );
    assert_eq!(
        p(420),
        "7:00 · Red Herons take the Ocean Dragon. What would you do in the next minute?"
    );
}

#[test]
fn wording_never_claims_a_right_answer() {
    let l = build(10);
    let json = serde_json::to_string(&l).unwrap().to_lowercase();
    for banned in ["right answer", "correct", "wrong", "should have", "mistake"] {
        assert!(!json.contains(banned), "found {banned:?}");
    }
    assert!(json.contains("pros in this spot"));
}

#[test]
fn without_a_model_steps_have_no_question_but_still_reveal_tags() {
    let l = build_lesson(&moments(), &Blind, &timeline(), &record(), &pid("b2"), 10);
    assert_eq!(l.steps.len(), 5);
    for s in &l.steps {
        assert!(s.question.is_none());
        assert!(s.reveal.predicted.is_none() && s.reveal.actual.is_none());
    }
    let s = l.steps.iter().find(|s| s.moment.t == 420).unwrap();
    assert!(
        s.reveal.text.contains("Ocean Dragon taken 18 s"),
        "{}",
        s.reveal.text
    );
}

#[test]
fn lesson_round_trips_through_json() {
    let l = build(10);
    let back: lesson::Lesson = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
    assert_eq!(back, l);
}
