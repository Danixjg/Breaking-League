//! Key moments and rule-based mistake tags (Review agent, `specs/04-review.md`).
//!
//! [`detect`] finds the moments of a game (major objectives, fights, solo deaths),
//! tags each with simple rules from [`tags`] and merges moments whose windows overlap.
//! No ML, no I/O: everything is a pure function of the `Timeline` and `GameRecord`.

pub mod config;
pub mod context;
pub mod precision;
#[cfg(feature = "llm-summary")]
pub mod summary;
pub mod tags;
pub mod triggers;

pub use config::{ObjectiveGold, ReviewConfig};
pub use context::{GameContext, Life};

use core_model::{GameRecord, Moment, PlayerId, Tag, Timeline};
use triggers::Trigger;

/// Tags that apply to one trigger.
pub fn tags_for(ctx: &GameContext, trigger: &Trigger, cfg: &ReviewConfig) -> Vec<Tag> {
    let found = match trigger {
        Trigger::Objective(o) => vec![
            tags::died_before_objective(ctx, o, cfg),
            tags::no_setup_objective(ctx, o, cfg),
            tags::cross_map_trade(ctx, o, cfg),
        ],
        Trigger::Fight(f) => vec![
            tags::outnumbered_fight(ctx, f, cfg),
            tags::throw_after_lead(ctx, f, cfg),
            tags::late_rotation(ctx, f, cfg),
        ],
        Trigger::SoloDeath(k) => vec![tags::isolated_death(ctx, k, cfg)],
    };
    found.into_iter().flatten().collect()
}

struct Pending {
    trigger: Trigger,
    window: (u32, u32),
    tags: Vec<Tag>,
    focus: Vec<PlayerId>,
}

/// Moments of one game, in time order.
pub fn detect(timeline: &Timeline, record: &GameRecord, cfg: &ReviewConfig) -> Vec<Moment> {
    let ctx = GameContext::new(timeline, record);
    let mut drafts: Vec<Pending> = triggers::triggers(timeline, cfg)
        .into_iter()
        .map(|trigger| {
            let tags = tags_for(&ctx, &trigger, cfg);
            let mut focus = trigger.players();
            focus.extend(tags.iter().flat_map(|t| t.players.iter().cloned()));
            Pending {
                window: trigger.window(cfg),
                trigger,
                tags,
                focus,
            }
        })
        .collect();
    drafts.sort_by_key(|d| (d.window.0, d.trigger.t()));

    let mut merged: Vec<Pending> = Vec::new();
    for d in drafts {
        match merged.last_mut() {
            Some(m) if d.window.0 < m.window.1 => {
                m.window.1 = m.window.1.max(d.window.1);
                m.tags.extend(d.tags);
                m.focus.extend(d.focus);
                if d.trigger.weight() > m.trigger.weight() {
                    m.trigger = d.trigger;
                }
            }
            _ => merged.push(d),
        }
    }

    merged
        .into_iter()
        .map(|mut d| {
            d.focus.sort();
            d.focus.dedup();
            let mut tags: Vec<Tag> = Vec::new();
            for t in d.tags {
                if !tags.contains(&t) {
                    tags.push(t);
                }
            }
            Moment {
                game: timeline.game.clone(),
                t: d.trigger.t(),
                window: d.window,
                trigger: d.trigger.to_event(),
                tags,
                focus: d.focus,
            }
        })
        .collect()
}

/// Moments that involve `player`: in the trigger, or named by a tag.
pub fn for_player<'a>(moments: &'a [Moment], player: &PlayerId) -> Vec<&'a Moment> {
    moments
        .iter()
        .filter(|m| m.focus.contains(player) || m.tags.iter().any(|t| t.players.contains(player)))
        .collect()
}
