//! Top-k hit rates of real bans and picks, against a global-presence baseline,
//! and a grid search of the scoring weights on training games.

use crate::model::{is_training_draft, DraftModel, Weights};
use crate::state::{is_skipped_ban, DraftState};
use core_model::split::is_test;
use core_model::{ActionKind, ChampionId, GameRecord, Role, Side};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct HitRate {
    pub hits: u32,
    pub total: u32,
}

impl HitRate {
    pub fn rate(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.hits as f32 / self.total as f32
        }
    }

    fn add(&mut self, hit: bool) {
        self.total += 1;
        self.hits += u32::from(hit);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct DraftMetrics {
    pub k: usize,
    pub games: u32,
    pub ban_model: HitRate,
    /// Available champions ranked by global presence.
    pub ban_baseline: HitRate,
    pub pick_model: HitRate,
    /// Available champions ranked by global presence (no role filter).
    pub pick_baseline: HitRate,
    /// Stronger reference: presence ranking restricted to the picker's role.
    pub pick_baseline_role: HitRate,
}

/// Held-out games for draft metrics: valid game 1 of test series.
pub fn is_test_draft(g: &GameRecord) -> bool {
    g.game.valid && g.game.game_number == 1 && is_test(&g.game.series_id)
}

fn picker_role(g: &GameRecord, side: Side, c: &ChampionId) -> Option<Role> {
    g.participants
        .iter()
        .find(|p| p.side == side && &p.champion == c)
        .and_then(|p| p.role)
}

impl DraftModel {
    fn presence_top(&self, s: &DraftState, role: Option<Role>, k: usize) -> Vec<&ChampionId> {
        let mut v: Vec<(&ChampionId, f32)> = self
            .candidates()
            .iter()
            .filter(|c| !s.is_unavailable(c))
            .filter(|c| role.is_none_or(|r| self.role_share(c, r) > 0.0))
            .map(|c| (c, self.presence(c)))
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        v.into_iter().take(k).map(|x| x.0).collect()
    }

    /// Replays each game's draft; for every real ban/pick, checks whether it was in
    /// our top-`k` suggestions for that side (picks use the picker's inferred role).
    pub fn evaluate<'a>(
        &self,
        games: impl IntoIterator<Item = &'a GameRecord>,
        k: usize,
    ) -> DraftMetrics {
        self.evaluate_inner(games, k, true)
    }

    fn evaluate_inner<'a>(
        &self,
        games: impl IntoIterator<Item = &'a GameRecord>,
        k: usize,
        baseline: bool,
    ) -> DraftMetrics {
        let mut m = DraftMetrics {
            k,
            ..DraftMetrics::default()
        };
        for g in games {
            m.games += 1;
            let mut s = DraftState::new(g.draft.format, Side::Blue);
            for a in &g.draft.actions {
                if is_skipped_ban(a) {
                    s.actions.push(a.clone());
                    continue;
                }
                s.our_side = a.side;
                match a.kind {
                    ActionKind::Ban => {
                        let sug = self.suggest_bans(&s, k);
                        m.ban_model
                            .add(sug.iter().any(|x| x.champion == a.champion));
                        if baseline {
                            m.ban_baseline
                                .add(self.presence_top(&s, None, k).contains(&&a.champion));
                        }
                    }
                    ActionKind::Pick => {
                        let role = picker_role(g, a.side, &a.champion);
                        let sug = self.suggest_picks(&s, role, k);
                        m.pick_model
                            .add(sug.iter().any(|x| x.champion == a.champion));
                        if baseline {
                            m.pick_baseline
                                .add(self.presence_top(&s, None, k).contains(&&a.champion));
                            m.pick_baseline_role
                                .add(self.presence_top(&s, role, k).contains(&&a.champion));
                        }
                    }
                }
                // Real drafts are already legal; keep going even if a feed has a duplicate.
                s.actions.push(a.clone());
            }
        }
        m
    }

    /// Grid search of the weights on training games only (valid game 1, not test).
    /// Maximises ban + pick top-`k` hits. Returns the metrics of the chosen weights.
    pub fn tune(&mut self, games: &[GameRecord], k: usize) -> DraftMetrics {
        let train: Vec<&GameRecord> = games.iter().filter(|g| is_training_draft(g)).collect();
        let mut best: Option<(u32, Weights, DraftMetrics)> = None;
        for &win in &[0.0, 0.5, 1.0] {
            for &response in &[0.0, 0.1, 0.3, 1.0] {
                for &role_fit in &[0.0, 0.25, 0.5, 1.0] {
                    let w = Weights {
                        win,
                        response,
                        role_fit,
                        ..self.weights
                    };
                    let m = self.clone().with_weights(w).evaluate_inner(
                        train.iter().copied(),
                        k,
                        false,
                    );
                    let hits = m.ban_model.hits + m.pick_model.hits;
                    if best.as_ref().is_none_or(|b| hits > b.0) {
                        best = Some((hits, w, m));
                    }
                }
            }
        }
        match best {
            Some((_, w, m)) => {
                self.weights = w;
                m
            }
            None => DraftMetrics::default(),
        }
    }
}
