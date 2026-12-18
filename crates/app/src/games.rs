//! The pro games the Scout and Review screens browse: every `GameRecord` from the
//! GRID data, with the series' event and date, loaded once in the background
//! (reading every feed takes a while) and reloaded when the data path changes.

use crate::scout::{first_objectives, ScoutGame};
use crate::scout_macro::game_macro;
use core_model::{GameRef, Side, Timeline};
use grid_adapter::{GridSource, SeriesEntry};
use predict::zones::{Bounds, Zones};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Sent when a load of the games finishes (or fails); screens reload.
#[derive(Serialize, Deserialize, specta::Type, tauri_specta::Event, Clone, Debug)]
pub struct GamesReady {
    pub status: GamesStatus,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamesState {
    /// No GRID data folder is set or found.
    NoData,
    Loading,
    Ready,
    Failed,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct GamesStatus {
    pub state: GamesState,
    pub games: u32,
    /// What went wrong, or how many series could not be read.
    pub message: Option<String>,
}

#[derive(Default)]
struct Inner {
    /// Bumped on every load so an older load finishing late is ignored.
    generation: u64,
    status: Option<GamesStatus>,
    games: Arc<Vec<ScoutGame>>,
}

#[derive(Default)]
pub struct GameStore {
    inner: Mutex<Inner>,
}

impl GameStore {
    pub fn status(&self) -> GamesStatus {
        self.inner
            .lock()
            .ok()
            .and_then(|i| i.status.clone())
            .unwrap_or(GamesStatus {
                state: GamesState::NoData,
                games: 0,
                message: None,
            })
    }

    pub fn games(&self) -> Arc<Vec<ScoutGame>> {
        self.inner
            .lock()
            .map(|i| Arc::clone(&i.games))
            .unwrap_or_default()
    }

    /// Start a load; returns its generation, to pass to [`GameStore::finish`].
    pub fn begin(&self, has_data: bool) -> u64 {
        let Ok(mut i) = self.inner.lock() else {
            return 0;
        };
        i.generation += 1;
        i.games = Arc::default();
        i.status = Some(GamesStatus {
            state: if has_data {
                GamesState::Loading
            } else {
                GamesState::NoData
            },
            games: 0,
            message: None,
        });
        i.generation
    }

    /// Store a finished load unless a newer one started since. Returns the new
    /// status when it was stored.
    pub fn finish(
        &self,
        generation: u64,
        result: Result<(Vec<ScoutGame>, Vec<String>), String>,
    ) -> Option<GamesStatus> {
        let mut i = self.inner.lock().ok()?;
        if i.generation != generation {
            return None;
        }
        let status = match result {
            Ok((games, errors)) => {
                let status = GamesStatus {
                    state: GamesState::Ready,
                    games: u32::try_from(games.len()).unwrap_or(u32::MAX),
                    message: (!errors.is_empty()).then(|| {
                        format!(
                            "{} series could not be read (first: {})",
                            errors.len(),
                            errors[0]
                        )
                    }),
                };
                i.games = Arc::new(games);
                status
            }
            Err(e) => GamesStatus {
                state: GamesState::Failed,
                games: 0,
                message: Some(e),
            },
        };
        i.status = Some(status.clone());
        Some(status)
    }

    /// Replace the games of load `generation` (e.g. with timings added) unless a
    /// newer load started since. Returns the (unchanged) status when stored.
    pub fn update(&self, generation: u64, games: Vec<ScoutGame>) -> Option<GamesStatus> {
        let mut i = self.inner.lock().ok()?;
        if i.generation != generation {
            return None;
        }
        i.games = Arc::new(games);
        i.status.clone()
    }
}

/// `YYYY-MM-DD` from the series' scheduled start (ISO 8601 in `series.csv`).
pub fn date_of(scheduled_start: &str) -> String {
    scheduled_start.chars().take(10).collect()
}

fn scout_game(entry: &SeriesEntry, record: core_model::GameRecord) -> ScoutGame {
    ScoutGame {
        record,
        event: entry.event.clone(),
        date: date_of(&entry.scheduled_start),
        firsts: None,
        macros: None,
    }
}

/// Read every series (skipping, and reporting, the ones that fail). Records
/// only: timelines are read afterwards by [`with_first_objectives`].
pub fn load_games(data_dir: &Path) -> Result<(Vec<ScoutGame>, Vec<String>), String> {
    let source = GridSource::new(data_dir).map_err(|e| e.to_string())?;
    let mut games = Vec::new();
    let mut errors = Vec::new();
    for entry in &source.index().entries {
        match source.series(&entry.series_id) {
            Ok(series) => games.extend(series.into_games().map(|r| scout_game(entry, r))),
            Err(e) => errors.push(format!("{}: {e}", entry.series_id.0)),
        }
    }
    Ok((games, errors))
}

/// Reads the timelines of some games of one series.
pub type SeriesTimelines<'a, E> = dyn Fn(&[GameRef]) -> Result<Vec<Timeline>, E> + 'a;

/// The games with their first-objective timings, from each valid game's
/// timeline. `timelines` reads the given games of one series (one feed read
/// per series). If the very first series can't be read the source doesn't
/// provide timelines, and nothing more is read; later failures skip that
/// series. Slow (about a minute for the corpus): run it after the records are
/// shown.
pub fn with_first_objectives<E>(
    mut games: Vec<ScoutGame>,
    timelines: &SeriesTimelines<'_, E>,
) -> (Vec<ScoutGame>, bool) {
    // Valid games grouped by series, in order (indices into `games`).
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, g) in games
        .iter()
        .enumerate()
        .filter(|(_, g)| g.record.game.valid)
    {
        match groups.last_mut() {
            Some(last) if games[last[0]].record.game.series_id == g.record.game.series_id => {
                last.push(i)
            }
            _ => groups.push(vec![i]),
        }
    }
    let zones = Zones::new(Bounds::SUMMONERS_RIFT);
    let mut any = false;
    for (n, group) in groups.iter().enumerate() {
        let refs: Vec<GameRef> = group
            .iter()
            .map(|&i| games[i].record.game.clone())
            .collect();
        match timelines(&refs) {
            Ok(tls) => {
                for &i in group {
                    let g = &mut games[i];
                    if let Some(tl) = tls.iter().find(|tl| tl.game == g.record.game) {
                        g.firsts = Some(first_objectives(tl, &g.record));
                        // Map habits (specs/08-scout-macro.md), [blue, red].
                        let blue = game_macro(tl, &g.record, Side::Blue, &zones);
                        let red = game_macro(tl, &g.record, Side::Red, &zones);
                        g.macros = Some([blue, red]);
                        any = true;
                    }
                }
            }
            Err(_) if n == 0 => break,
            Err(_) => {}
        }
    }
    (games, any)
}

/// First-objective timings for games loaded from `data_dir`.
pub fn grid_first_objectives(data_dir: &Path, games: Vec<ScoutGame>) -> (Vec<ScoutGame>, bool) {
    match GridSource::new(data_dir) {
        Ok(source) => with_first_objectives(games, &|refs| source.timelines(refs)),
        Err(_) => (games, false),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::scout::tests::game;
    use core_model::Side;

    #[test]
    fn date_is_the_day_part_of_the_scheduled_start() {
        assert_eq!(date_of("2026-01-17T22:00:00Z"), "2026-01-17");
        assert_eq!(date_of("2026-01-17"), "2026-01-17");
        assert_eq!(date_of(""), "");
    }

    #[test]
    fn a_late_load_from_an_older_data_path_is_ignored() {
        let store = GameStore::default();
        assert_eq!(store.status().state, GamesState::NoData);
        let old = store.begin(true);
        let new = store.begin(true);
        assert_eq!(store.status().state, GamesState::Loading);
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        assert!(store
            .finish(old, Ok((vec![g.clone(), g.clone()], vec![])))
            .is_none());
        let s = store
            .finish(new, Ok((vec![g], vec!["s9: broken".into()])))
            .unwrap();
        assert_eq!((s.state, s.games), (GamesState::Ready, 1));
        assert!(s.message.unwrap().contains("s9: broken"));
        assert_eq!(store.games().len(), 1);
    }

    #[test]
    fn first_objectives_are_added_from_timelines_and_skipped_without_them() {
        let mut bad = game(9, "LCS", "2026-01-12", "C9", "TL", Side::Blue);
        bad.record.game.valid = false;
        // Two games of series s1 (read together), s2 unreadable, s3 fine.
        let mut g1b = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        g1b.record.game.game_id = core_model::GameId("g1b".into());
        g1b.record.game.game_number = 2;
        let games = vec![
            game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue),
            g1b,
            bad,
            game(2, "LCS", "2026-01-11", "C9", "TL", Side::Blue),
            game(3, "LCS", "2026-01-12", "C9", "TL", Side::Blue),
        ];
        let reads = std::cell::RefCell::new(Vec::new());
        let tl = |refs: &[GameRef]| -> Result<Vec<Timeline>, String> {
            reads.borrow_mut().push(refs.len());
            if refs[0].series_id.0 == "s2" {
                return Err("unreadable feed".into());
            }
            // Out of order on purpose: matched by game, not position.
            Ok(refs
                .iter()
                .rev()
                .map(|g| Timeline {
                    game: g.clone(),
                    frames: vec![],
                    events: vec![core_model::GameEvent::Objective {
                        t: 300,
                        kind: core_model::Objective::Tower,
                        side: Side::Red,
                        player: None,
                        at: None,
                    }],
                })
                .collect())
        };
        let (out, any) = with_first_objectives(games.clone(), &tl);
        assert!(any);
        let firsts: Vec<bool> = out.iter().map(|g| g.firsts.is_some()).collect();
        assert_eq!(firsts, vec![true, true, false, false, true]);
        // Map habits come from the same pass: wherever there is a timeline.
        let macros: Vec<bool> = out.iter().map(|g| g.macros.is_some()).collect();
        assert_eq!(macros, firsts);
        // One read per series; the invalid game isn't asked for.
        assert_eq!(*reads.borrow(), vec![2, 1, 1]);

        // The source can't read timelines at all: stop after the first try.
        let calls = std::cell::Cell::new(0);
        let none = |_: &[GameRef]| -> Result<Vec<Timeline>, String> {
            calls.set(calls.get() + 1);
            Err("not implemented".into())
        };
        let (out, any) = with_first_objectives(games, &none);
        assert!(!any && out.iter().all(|g| g.firsts.is_none() && g.macros.is_none()));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn updating_games_keeps_the_status_and_ignores_older_loads() {
        let store = GameStore::default();
        let g = game(1, "LCS", "2026-01-10", "C9", "TL", Side::Blue);
        let gen = store.begin(true);
        store.finish(gen, Ok((vec![g.clone()], vec![])));
        let mut timed = g.clone();
        timed.firsts = Some(vec![]);
        assert!(store.update(gen + 1, vec![]).is_none());
        let s = store.update(gen, vec![timed]).unwrap();
        assert_eq!((s.state, s.games), (GamesState::Ready, 1));
        assert!(store.games()[0].firsts.is_some());
    }

    #[test]
    fn no_data_and_failures_are_reported() {
        let store = GameStore::default();
        let g = store.begin(false);
        assert_eq!(store.status().state, GamesState::NoData);
        let s = store.finish(g, Err("no series.csv".into())).unwrap();
        assert_eq!(s.state, GamesState::Failed);
        assert_eq!(s.message.as_deref(), Some("no series.csv"));
        assert!(store.games().is_empty());
    }

    #[test]
    fn a_missing_data_folder_is_an_error_not_a_panic() {
        let dir = crate::test_support::temp_dir("games-missing");
        assert!(load_games(&dir.join("nope")).is_err());
    }

    /// Reads the real GRID data (`STL_DATA_DIR`); run locally with `--ignored`.
    #[test]
    #[ignore]
    fn loads_the_grid_games() {
        let (games, errors) = load_games(&grid_adapter::data_dir_from_env()).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert!(games.len() > 50);
        assert!(games
            .iter()
            .all(|g| g.date.len() == 10 && !g.event.is_empty()));
    }
}
