//! Every sentence a lesson shows, from templates. Wording rule: predictions are
//! "what pros did here", never "the right answer", and nothing calls the player's
//! choice wrong.

use core_model::{
    GameEvent, GameRecord, MacroAction, Moment, Objective, PlayerId, Prediction, Side, Tag,
};

/// How a pro's next minute reads in a sentence: "Pros in this spot {phrase}".
pub fn action_phrase(a: MacroAction) -> &'static str {
    match a {
        MacroAction::Farm => "kept farming",
        MacroAction::Objective => "played for the objective",
        MacroAction::Fight => "took a fight",
        MacroAction::Poke => "poked",
        MacroAction::Rotate => "rotated",
        MacroAction::Vision => "set up vision",
    }
}

/// Card title for a tag code; unknown codes are humanised ("SOME_TAG" → "Some tag").
pub fn tag_title(code: &str) -> String {
    let known = match code {
        "DIED_BEFORE_OBJECTIVE" => "Died before an objective",
        "OUTNUMBERED_FIGHT" => "Fought outnumbered",
        "NO_SETUP_OBJECTIVE" => "No setup for the objective",
        "CROSS_MAP_TRADE" => "Cross-map trade",
        "THROW_AFTER_LEAD" => "Threw a lead",
        "ISOLATED_DEATH" => "Caught alone",
        "LATE_ROTATION" => "Late to the fight",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let lower = code.replace('_', " ").to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn name(rec: &GameRecord, p: &PlayerId) -> String {
    rec.participants
        .iter()
        .find(|x| &x.player == p)
        .map(|x| x.name.clone())
        .unwrap_or_else(|| p.0.clone())
}

fn side_of(rec: &GameRecord, p: &PlayerId) -> Option<Side> {
    rec.participants
        .iter()
        .find(|x| &x.player == p)
        .map(|x| x.side)
}

fn objective_name(o: &Objective) -> String {
    match o {
        Objective::Dragon(kind) => format!("the {kind} Dragon"),
        Objective::ElderDragon => "the Elder Dragon".into(),
        Objective::Baron => "Baron Nashor".into(),
        Objective::RiftHerald => "the Rift Herald".into(),
        Objective::VoidGrub => "the Void Grubs".into(),
        Objective::Atakhan(kind) => format!("{kind} Atakhan"),
        Objective::Scuttle => "the Scuttle Crab".into(),
        Objective::Tower => "a tower".into(),
        Objective::TurretPlate => "a turret plate".into(),
        Objective::Inhibitor => "an inhibitor".into(),
        Objective::Nexus => "the Nexus".into(),
    }
}

/// What happened at the moment, in one sentence fragment.
fn trigger(m: &Moment, rec: &GameRecord, focus: &PlayerId) -> String {
    let you = format!("you ({})", name(rec, focus));
    let who = |p: &PlayerId| {
        if p == focus {
            you.clone()
        } else {
            name(rec, p)
        }
    };
    match &m.trigger {
        GameEvent::Kill {
            killer: Some(k),
            victim,
            ..
        } if k == focus => {
            format!("You ({}) kill {}", name(rec, focus), who(victim))
        }
        GameEvent::Kill {
            killer: Some(k),
            victim,
            ..
        } => format!("{} kills {}", who(k), who(victim)),
        GameEvent::Kill {
            killer: None,
            victim,
            ..
        } if victim == focus => {
            format!("You ({}) die", name(rec, focus))
        }
        GameEvent::Kill {
            killer: None,
            victim,
            ..
        } => format!("{} dies", who(victim)),
        GameEvent::Objective { kind, side, .. } => {
            if side_of(rec, focus) == Some(*side) {
                format!("Your team takes {}", objective_name(kind))
            } else {
                let team = rec
                    .teams
                    .iter()
                    .find(|t| t.2 == *side)
                    .map(|t| t.1.clone())
                    .unwrap_or_else(|| format!("{side:?}"));
                format!("{team} take {}", objective_name(kind))
            }
        }
        GameEvent::ItemPurchased { player, .. } | GameEvent::ItemUndone { player, .. } => {
            format!("{} goes shopping", capitalise(&who(player)))
        }
        GameEvent::Paused { .. } => "The game is paused".into(),
        GameEvent::Resumed { .. } => "The game resumes".into(),
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// `m:ss`.
fn clock(t: u32) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}

pub(crate) fn prompt(m: &Moment, rec: &GameRecord, focus: &PlayerId) -> String {
    format!(
        "{} · {}. What would you do in the next minute?",
        clock(m.t),
        trigger(m, rec, focus)
    )
}

fn pct(p: f32) -> String {
    format!("{:.0}%", (p * 100.0).clamp(0.0, 100.0))
}

pub(crate) fn reveal(
    rec: &GameRecord,
    focus: &PlayerId,
    actual: Option<(MacroAction, Option<core_model::Vec2>)>,
    predicted: Option<&Prediction>,
    tags: &[Tag],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(p) = predicted {
        let mut probs = p.probs.clone();
        probs.sort_by(|a, b| b.1.total_cmp(&a.1));
        if let Some(&(top, prob)) = probs.first() {
            let mut s = format!("Pros in this spot {} ({}).", action_phrase(top), pct(prob));
            if let Some(&(next, p2)) = probs.get(1).filter(|x| x.1 >= 0.2) {
                s.push_str(&format!(
                    " Next most often: {} ({}).",
                    action_phrase(next),
                    pct(p2)
                ));
            }
            parts.push(s);
        }
    }
    if let Some((a, _)) = actual {
        parts.push(format!(
            "In this game, {} {}.",
            name(rec, focus),
            action_phrase(a)
        ));
    }
    parts.extend(tags.iter().map(|t| t.detail.clone()));
    if parts.is_empty() {
        parts.push("No tags were triggered here: watch how the play unfolds.".into());
    }
    parts.join(" ")
}
