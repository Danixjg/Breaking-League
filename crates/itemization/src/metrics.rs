//! Core hit on held-out games: share of each player's real completed (non-boots)
//! items that appear in `plan(...).core ∪ situational`, against the champion's
//! overall top items with the same list length (composition ignored).

use crate::model::ItemModel;
use core_model::split::is_test;
use core_model::{ChampionId, GameRecord, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ItemMetrics {
    /// Players evaluated (known role, champion with data, at least one item).
    pub players: u32,
    /// Real completed non-boots items over all players.
    pub items: u32,
    pub model_hits: u32,
    pub baseline_hits: u32,
    /// Players whose boots matched the plan's boots.
    pub boots_hits: u32,
    pub boots_total: u32,
}

impl ItemMetrics {
    pub fn model_rate(&self) -> f32 {
        ratio(self.model_hits, self.items)
    }
    pub fn baseline_rate(&self) -> f32 {
        ratio(self.baseline_hits, self.items)
    }
    pub fn boots_rate(&self) -> f32 {
        ratio(self.boots_hits, self.boots_total)
    }
}

fn ratio(a: u32, b: u32) -> f32 {
    if b == 0 {
        0.0
    } else {
        a as f32 / b as f32
    }
}

/// Held-out games for item metrics: valid games of test series (every game number).
pub fn is_test_game(g: &GameRecord) -> bool {
    g.game.valid && is_test(&g.game.series_id)
}

impl ItemModel {
    /// Evaluates `plan` on the given games (normally `is_test_game` ones), with the
    /// full enemy team and the lane opponent known.
    pub fn evaluate<'a>(&self, games: impl IntoIterator<Item = &'a GameRecord>) -> ItemMetrics {
        let mut m = ItemMetrics::default();
        for g in games {
            for p in &g.participants {
                let Some(role) = p.role else { continue };
                let Some((_, items)) = g.final_items.iter().find(|(id, _)| id == &p.player) else {
                    continue;
                };
                let real: BTreeSet<ItemId> = items
                    .iter()
                    .filter(|i| self.is_completed_seen(i) && !self.is_boots(i))
                    .copied()
                    .collect();
                let enemy: Vec<ChampionId> = g
                    .participants
                    .iter()
                    .filter(|e| e.side != p.side)
                    .map(|e| e.champion.clone())
                    .collect();
                let opponent = g
                    .participants
                    .iter()
                    .find(|e| e.side != p.side && e.role == Some(role))
                    .map(|e| &e.champion);
                let plan = self.plan(&p.champion, role, &enemy, opponent);
                if plan.core.is_empty() {
                    continue;
                }
                if let Some(b) = &plan.boots {
                    if let Some(real_boots) = items.iter().find(|i| self.is_boots(i)) {
                        m.boots_total += 1;
                        m.boots_hits += u32::from(*real_boots == b.item);
                    }
                }
                if real.is_empty() {
                    continue;
                }
                let suggested: BTreeSet<ItemId> = plan
                    .core
                    .iter()
                    .chain(&plan.situational)
                    .map(|x| x.item)
                    .collect();
                let baseline: BTreeSet<ItemId> = self
                    .overall_top(&p.champion, role, suggested.len())
                    .into_iter()
                    .collect();
                m.players += 1;
                m.items += real.len() as u32;
                m.model_hits += real.intersection(&suggested).count() as u32;
                m.baseline_hits += real.intersection(&baseline).count() as u32;
            }
        }
        m
    }
}
