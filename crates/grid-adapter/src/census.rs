//! Corpus-wide counts, written by the `census` binary to `.cache/census.json`.

use crate::record::SeriesData;
use core_model::Role;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Census {
    pub series: usize,
    pub sessions: usize,
    pub invalid_sessions: usize,
    /// Series whose feed has more than one session.
    pub multi_session_series: Vec<String>,
    /// Games in all sessions (rolled-back games excluded).
    pub games: usize,
    pub games_in_valid_sessions: usize,
    /// Games with a winner.
    pub finished_games: usize,
    /// `series/session/game_id: N actions` for games without exactly 20 draft actions.
    pub incomplete_drafts: Vec<String>,
    /// Same, restricted to games with a winner (should be empty).
    pub incomplete_drafts_finished: Vec<String>,
    pub event_types: usize,
    pub event_counts: BTreeMap<String, u64>,
    pub unresolved_champions: BTreeMap<String, u64>,
    pub unresolved_items: BTreeMap<String, u64>,
    /// Disagreements with `meta/games.csv` / `meta/rosters.csv`.
    pub meta_mismatches: Vec<String>,
    pub roles: RoleCensus,
    /// Series that failed to parse.
    pub errors: Vec<String>,
    pub elapsed_s: f64,
}

/// How role inference went over the corpus ([`crate::roles`]).
#[derive(Clone, Debug, Default, Serialize)]
pub struct RoleCensus {
    /// Team-games (two per game).
    pub teams: usize,
    /// Team-games without exactly five participants (no roles).
    pub teams_without_roles: usize,
    /// Team-games by confidence: `[0.0, 0.1)`, `[0.1, 0.2)`, ..., `[0.9, 1.0]`.
    pub confidence_deciles: [usize; 10],
    pub mean_confidence: f64,
    /// Distinct players with at least one inferred role.
    pub players: usize,
    /// Player-games whose role isn't the player's most frequent one. Pros rarely
    /// change role, so this is a lower bound on the error rate.
    pub player_games_off_main_role: usize,
    /// 1 − off-main-role player-games / player-games with a role.
    pub consistency: f64,
    #[serde(skip)]
    confidence_sum: f64,
    #[serde(skip)]
    by_player: HashMap<String, [usize; 5]>,
}

fn role_index(r: Role) -> usize {
    match r {
        Role::Top => 0,
        Role::Jungle => 1,
        Role::Mid => 2,
        Role::Bot => 3,
        Role::Support => 4,
    }
}

fn add_counts(into: &mut BTreeMap<String, u64>, from: &BTreeMap<String, u64>) {
    for (k, v) in from {
        *into.entry(k.clone()).or_default() += v;
    }
}

impl Census {
    pub fn add(&mut self, s: &SeriesData, meta_mismatches: Vec<String>) {
        self.series += 1;
        self.sessions += s.sessions.len();
        self.invalid_sessions += s.sessions.iter().filter(|x| !x.valid).count();
        if s.sessions.len() > 1 {
            self.multi_session_series.push(s.series_id.0.clone());
        }
        for g in s.games() {
            self.games += 1;
            if g.game.valid {
                self.games_in_valid_sessions += 1;
            }
            if g.winner.is_some() {
                self.finished_games += 1;
            }
            let n = g.draft.actions.len();
            if n != 20 {
                let line = format!(
                    "{}/{}/{}: {n} actions",
                    g.game.series_id, g.game.session, g.game.game_id
                );
                if g.winner.is_some() {
                    self.incomplete_drafts_finished.push(line.clone());
                }
                self.incomplete_drafts.push(line);
            }
        }
        for session in &s.sessions {
            self.roles.teams += 2 * session.games.len();
            self.roles.teams_without_roles +=
                (2 * session.games.len()).saturating_sub(session.role_confidence.len());
            for c in &session.role_confidence {
                let bucket = ((c.confidence.clamp(0.0, 1.0) * 10.0) as usize).min(9);
                self.roles.confidence_deciles[bucket] += 1;
                self.roles.confidence_sum += f64::from(c.confidence);
            }
        }
        for g in s.games() {
            for p in &g.participants {
                if let Some(r) = p.role {
                    self.roles.by_player.entry(p.player.0.clone()).or_default()[role_index(r)] += 1;
                }
            }
        }
        add_counts(&mut self.event_counts, &s.event_counts);
        self.event_types = self.event_counts.len();
        add_counts(&mut self.unresolved_champions, &s.unresolved_champions);
        add_counts(&mut self.unresolved_items, &s.unresolved_items);
        self.meta_mismatches.extend(meta_mismatches);
    }

    /// Computes the derived role figures; call once after the last [`Census::add`].
    pub fn finish(&mut self) {
        let r = &mut self.roles;
        let scored: usize = r.confidence_deciles.iter().sum();
        r.mean_confidence = if scored > 0 {
            r.confidence_sum / scored as f64
        } else {
            0.0
        };
        r.players = r.by_player.len();
        let total: usize = r.by_player.values().flatten().sum();
        let main: usize = r
            .by_player
            .values()
            .map(|c| c.iter().copied().max().unwrap_or(0))
            .sum();
        r.player_games_off_main_role = total - main;
        r.consistency = if total > 0 {
            main as f64 / total as f64
        } else {
            0.0
        };
    }

    /// Short human summary for the terminal / PR description.
    pub fn summary(&self) -> String {
        format!(
            "series {} | sessions {} (invalid {}, multi-session series {}) | games {} (valid sessions {}, finished {}) | \
             incomplete drafts {} (finished {}) | event types {} | unresolved champions {} items {} | \
             meta mismatches {} | roles: mean confidence {:.2}, consistency {:.4} ({} off-role player-games), teams without roles {} | errors {} | {:.1}s",
            self.series,
            self.sessions,
            self.invalid_sessions,
            self.multi_session_series.len(),
            self.games,
            self.games_in_valid_sessions,
            self.finished_games,
            self.incomplete_drafts.len(),
            self.incomplete_drafts_finished.len(),
            self.event_types,
            self.unresolved_champions.len(),
            self.unresolved_items.len(),
            self.meta_mismatches.len(),
            self.roles.mean_confidence,
            self.roles.consistency,
            self.roles.player_games_off_main_role,
            self.roles.teams_without_roles,
            self.errors.len(),
            self.elapsed_s,
        )
    }
}
