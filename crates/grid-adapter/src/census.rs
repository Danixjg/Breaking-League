//! Corpus-wide counts, written by the `census` binary to `.cache/census.json`.

use crate::record::SeriesData;
use serde::Serialize;
use std::collections::BTreeMap;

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
    /// Series that failed to parse.
    pub errors: Vec<String>,
    pub elapsed_s: f64,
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
        add_counts(&mut self.event_counts, &s.event_counts);
        self.event_types = self.event_counts.len();
        add_counts(&mut self.unresolved_champions, &s.unresolved_champions);
        add_counts(&mut self.unresolved_items, &s.unresolved_items);
        self.meta_mismatches.extend(meta_mismatches);
    }

    /// Short human summary for the terminal / PR description.
    pub fn summary(&self) -> String {
        format!(
            "series {} | sessions {} (invalid {}, multi-session series {}) | games {} (valid sessions {}, finished {}) | \
             incomplete drafts {} (finished {}) | event types {} | unresolved champions {} items {} | \
             meta mismatches {} | errors {} | {:.1}s",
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
            self.errors.len(),
            self.elapsed_s,
        )
    }
}
