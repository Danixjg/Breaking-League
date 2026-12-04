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

/// [`collect`] on `threads` workers: timelines load and samples build in
/// parallel, and the result is identical (same order) to the sequential one.
/// `progress(done, total)` is called after each game.
pub fn collect_par<S: MatchSource + Sync>(
    src: &S,
    zones: &Zones,
    threads: usize,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> (Vec<Sample>, CollectStats) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let mut stats = CollectStats::default();
    let mut recs = Vec::new();
    for rec in src.games() {
        stats.games_seen += 1;
        match rec {
            Err(_) => stats.failed += 1,
            Ok(r) if !r.game.valid => stats.skipped_invalid += 1,
            Ok(r) => recs.push(r),
        }
    }
    let results: Mutex<Vec<Option<Vec<Sample>>>> = Mutex::new(vec![None; recs.len()]);
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(rec) = recs.get(i) else { break };
                let out = src
                    .timeline(&rec.game)
                    .ok()
                    .map(|tl| game_samples(&tl, rec, zones));
                if let Some(slot) = results.lock().unwrap_or_else(|e| e.into_inner()).get_mut(i) {
                    *slot = out;
                }
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, recs.len());
            });
        }
    });
    let mut out = Vec::new();
    for r in results.into_inner().unwrap_or_else(|e| e.into_inner()) {
        match r {
            Some(s) => {
                stats.games_used += 1;
                out.extend(s);
            }
            None => stats.failed += 1,
        }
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

    #[test]
    fn parallel_collect_matches_sequential() {
        let src = crate::cli::SyntheticSource::new(7);
        let z = Zones::default();
        let seq = collect(&src, &z);
        assert_eq!(seq.1.games_used, 7);
        for threads in [1, 3, 8] {
            let calls = std::sync::atomic::AtomicUsize::new(0);
            let par = collect_par(&src, &z, threads, &|_, total| {
                assert_eq!(total, 7);
                calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            });
            assert_eq!(par, seq, "threads {threads}");
            assert_eq!(calls.into_inner(), 7);
        }
    }
}
