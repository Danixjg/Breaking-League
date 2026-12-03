//! Turning games into labelled samples.

use crate::features::features;
use crate::labels::{class_index, label, label_times};
use crate::view::{Roster, View};
use crate::zones::Zones;
use core_model::{split::is_test, GameRecord, GameRef, MatchSource, PlayerId, Role, Timeline};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sample {
    pub game: GameRef,
    pub player: PlayerId,
    pub t: u32,
    pub role: Option<Role>,
    /// Features at `t`.
    pub x: Vec<f32>,
    /// Label class of `(t, t + 60]` (index into `labels::CLASSES`).
    pub y: usize,
    /// Label class of `(t - 60, t]`, for the "same as last minute" baseline.
    pub prev: Option<usize>,
    /// Held-out series.
    pub test: bool,
}

/// Every labelled sample of one game (all players, every frame from 2:00 to end − 60 s).
pub fn game_samples(tl: &Timeline, rec: &GameRecord, zones: &Zones) -> Vec<Sample> {
    let view = View::full(tl);
    let roster = Roster::new(rec);
    let test = is_test(&rec.game.series_id);
    let mut out = Vec::new();
    for t in label_times(tl) {
        for p in &rec.participants {
            let Some(l) = label(&view, &roster, zones, &p.player, t) else {
                continue;
            };
            let Some(y) = class_index(l.action) else {
                continue;
            };
            let Some(x) = features(tl, rec, zones, &p.player, t) else {
                continue;
            };
            let prev = t
                .checked_sub(60)
                .and_then(|pt| label(&view, &roster, zones, &p.player, pt))
                .and_then(|l| class_index(l.action));
            out.push(Sample {
                game: rec.game.clone(),
                player: p.player.clone(),
                t,
                role: p.role,
                x,
                y,
                prev,
                test,
            });
        }
    }
    out
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct CollectStats {
    pub games_seen: usize,
    pub games_used: usize,
    pub skipped_invalid: usize,
    pub failed: usize,
}

/// Samples from every valid game of `src`. Games whose timeline fails to load
/// are counted in `failed` and skipped.
pub fn collect<S: MatchSource>(src: &S, zones: &Zones) -> (Vec<Sample>, CollectStats) {
    let mut stats = CollectStats::default();
    let mut out = Vec::new();
    for rec in src.games() {
        stats.games_seen += 1;
        let Ok(rec) = rec else {
            stats.failed += 1;
            continue;
        };
        if !rec.game.valid {
            stats.skipped_invalid += 1;
            continue;
        }
        let Ok(tl) = src.timeline(&rec.game) else {
            stats.failed += 1;
            continue;
        };
        out.extend(game_samples(&tl, &rec, zones));
        stats.games_used += 1;
    }
    (out, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth;

    #[test]
    fn samples_cover_labelled_frames_and_carry_the_split() {
        let tl = synth::busy_timeline("s1", 20, 1);
        let rec = synth::record("s1");
        let s = game_samples(&tl, &rec, &Zones::default());
        assert!(s.len() > 50, "{}", s.len());
        assert!(s.iter().all(|x| x.t >= 120 && x.t <= 19 * 60));
        assert!(s
            .iter()
            .all(|x| x.test == is_test(&core_model::SeriesId("s1".into()))));
        // prev exists for most samples after the first labelled minute.
        assert!(s.iter().filter(|x| x.t > 180).any(|x| x.prev.is_some()));
    }
}
