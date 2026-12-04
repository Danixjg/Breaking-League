//! Arguments and helpers for `cargo run --release -p predict --bin train`.
//!
//! Kept in the library so they can be tested; the binary only wires them up.

use crate::forest::ForestParams;
use crate::metrics::Metrics;
use core_model::{GameRecord, GameRef, MatchSource, SeriesId, Timeline};
use std::collections::HashSet;
use std::path::PathBuf;

pub const USAGE: &str = "\
Train the next-minute macro model and write .cache/models/predict.bin and
.cache/metrics/predict.json (GRID-derived: never commit them).

USAGE: cargo run --release -p predict --bin train -- [OPTIONS]

OPTIONS:
  --data DIR         GRID data clone (default: $STL_DATA_DIR, else ../stl-hackathon-2026-grid-starter)
  --synthetic N      Train on N invented games instead of GRID (smoke test)
  --max-series N     Only use the first N series of the source
  --out DIR          Write under DIR/.cache (default: workspace root)
  --trees N          Number of trees (default 100)
  --depth N          Max tree depth (default 14)
  --min-leaf N       Min samples per leaf (default 20)
  --seed N           Random seed (default fixed)
  --threads N        Worker threads (default: all cores)
  -h, --help         Show this help";

#[derive(Debug, Clone, PartialEq)]
pub enum SourceArg {
    /// GRID data; `None` = the default location.
    Grid(Option<PathBuf>),
    /// `n` synthetic games.
    Synthetic(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrainArgs {
    pub source: SourceArg,
    pub max_series: Option<usize>,
    /// `None` = the workspace root.
    pub out_root: Option<PathBuf>,
    pub params: ForestParams,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CliError {
    #[error("help requested")]
    Help,
    #[error("{0} needs a value")]
    Missing(String),
    #[error("{flag}: {value:?} is not a valid number")]
    BadNumber { flag: String, value: String },
    #[error("unknown argument {0:?}")]
    Unknown(String),
    #[error("--data and --synthetic can't be used together")]
    Conflict,
}

/// Parses the arguments after the program name.
pub fn parse<I: IntoIterator<Item = String>>(
    args: I,
    default_threads: usize,
) -> Result<TrainArgs, CliError> {
    let mut data = None;
    let mut synthetic = None;
    let mut out = TrainArgs {
        source: SourceArg::Grid(None),
        max_series: None,
        out_root: None,
        params: ForestParams {
            threads: default_threads.max(1),
            ..ForestParams::default()
        },
    };
    let mut it = args.into_iter();
    while let Some(flag) = it.next() {
        if flag == "-h" || flag == "--help" {
            return Err(CliError::Help);
        }
        let known = [
            "--data",
            "--synthetic",
            "--max-series",
            "--out",
            "--trees",
            "--depth",
            "--min-leaf",
            "--seed",
            "--threads",
        ];
        if !known.contains(&flag.as_str()) {
            return Err(CliError::Unknown(flag));
        }
        let value = it.next().ok_or_else(|| CliError::Missing(flag.clone()))?;
        let num = |v: &str| -> Result<u64, CliError> {
            v.parse::<u64>().map_err(|_| CliError::BadNumber {
                flag: flag.clone(),
                value: v.to_string(),
            })
        };
        let positive = |v: &str| -> Result<usize, CliError> {
            match num(v)? {
                0 => Err(CliError::BadNumber {
                    flag: flag.clone(),
                    value: v.to_string(),
                }),
                n => Ok(n as usize),
            }
        };
        match flag.as_str() {
            "--data" => data = Some(PathBuf::from(value)),
            "--synthetic" => synthetic = Some(positive(&value)?),
            "--max-series" => out.max_series = Some(positive(&value)?),
            "--out" => out.out_root = Some(PathBuf::from(value)),
            "--trees" => out.params.n_trees = positive(&value)?,
            "--depth" => out.params.max_depth = positive(&value)?,
            "--min-leaf" => out.params.min_samples_leaf = positive(&value)?,
            "--seed" => out.params.seed = num(&value)?,
            _ => out.params.threads = positive(&value)?,
        }
    }
    out.source = match (data, synthetic) {
        (Some(_), Some(_)) => return Err(CliError::Conflict),
        (None, Some(n)) => SourceArg::Synthetic(n),
        (d, None) => SourceArg::Grid(d),
    };
    Ok(out)
}

/// Games from the first `max` series of `inner` (all of them if `None`).
pub struct FirstSeries<'a, S> {
    pub inner: &'a S,
    pub max: Option<usize>,
}

impl<S: MatchSource> MatchSource for FirstSeries<'_, S> {
    type Error = S::Error;

    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, S::Error>> + '_> {
        let Some(max) = self.max else {
            return self.inner.games();
        };
        let mut seen: HashSet<SeriesId> = HashSet::new();
        Box::new(self.inner.games().take_while(move |g| match g {
            Ok(r) => {
                if seen.contains(&r.game.series_id) {
                    true
                } else if seen.len() < max {
                    seen.insert(r.game.series_id.clone());
                    true
                } else {
                    false
                }
            }
            Err(_) => true,
        }))
    }

    fn timeline(&self, game: &GameRef) -> Result<Timeline, S::Error> {
        self.inner.timeline(game)
    }
}

/// `n` invented games with distinct numeric series ids (both sides of the split).
pub struct SyntheticSource {
    games: Vec<(GameRecord, Timeline)>,
}

#[derive(Debug, thiserror::Error)]
#[error("no synthetic game {0}")]
pub struct NoSuchGame(String);

impl SyntheticSource {
    pub fn new(n: usize) -> Self {
        let games = (0..n)
            .map(|i| {
                let s = format!("{}", 9_000_000 + i);
                (
                    crate::synth::record(&s),
                    crate::synth::busy_timeline(&s, 22 + (i % 12) as u32, i as u64),
                )
            })
            .collect();
        SyntheticSource { games }
    }
}

impl MatchSource for SyntheticSource {
    type Error = NoSuchGame;

    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, NoSuchGame>> + '_> {
        Box::new(self.games.iter().map(|(r, _)| Ok(r.clone())))
    }

    fn timeline(&self, game: &GameRef) -> Result<Timeline, NoSuchGame> {
        self.games
            .iter()
            .find(|(r, _)| &r.game == game)
            .map(|(_, t)| t.clone())
            .ok_or_else(|| NoSuchGame(game.game_id.0.clone()))
    }
}

/// Human-readable summary of `m` for the terminal.
pub fn summary(m: &Metrics) -> String {
    let mut s = format!(
        "train {} samples, test {} samples, majority class {}\n",
        m.n_train, m.n_test, m.majority_class
    );
    let row = |name: &str, b: &crate::metrics::Breakdown| {
        format!(
            "{name:<10} model acc {:.3} F1 {:.3} | majority acc {:.3} F1 {:.3} | last-minute acc {:.3} F1 {:.3} (n={})\n",
            b.model.accuracy,
            b.model.macro_f1,
            b.majority.accuracy,
            b.majority.macro_f1,
            b.last_minute.accuracy,
            b.last_minute.macro_f1,
            b.model.n
        )
    };
    s.push_str(&row("overall", &m.overall));
    for (k, b) in m.by_phase.iter().chain(m.by_role.iter()) {
        s.push_str(&row(k, b));
    }
    s.push_str(&format!(
        "beats both baselines: {}\n",
        if m.beats_baselines() { "yes" } else { "NO" }
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn defaults_read_grid_from_the_default_place() {
        let a = parse(args(""), 6).unwrap();
        assert_eq!(a.source, SourceArg::Grid(None));
        assert_eq!(a.max_series, None);
        assert_eq!(a.out_root, None);
        assert_eq!(
            a.params,
            ForestParams {
                threads: 6,
                ..ForestParams::default()
            }
        );
    }

    #[test]
    fn every_flag() {
        let a = parse(
            args("--data D --max-series 3 --out O --trees 7 --depth 5 --min-leaf 2 --seed 9 --threads 2"),
            6,
        )
        .unwrap();
        assert_eq!(a.source, SourceArg::Grid(Some(PathBuf::from("D"))));
        assert_eq!(a.max_series, Some(3));
        assert_eq!(a.out_root, Some(PathBuf::from("O")));
        assert_eq!(a.params.n_trees, 7);
        assert_eq!(a.params.max_depth, 5);
        assert_eq!(a.params.min_samples_leaf, 2);
        assert_eq!(a.params.seed, 9);
        assert_eq!(a.params.threads, 2);
        assert_eq!(
            parse(args("--synthetic 4"), 1).unwrap().source,
            SourceArg::Synthetic(4)
        );
    }

    #[test]
    fn bad_arguments() {
        assert_eq!(parse(args("--help"), 1), Err(CliError::Help));
        assert_eq!(parse(args("-h"), 1), Err(CliError::Help));
        assert_eq!(
            parse(args("--trees"), 1),
            Err(CliError::Missing("--trees".into()))
        );
        assert!(matches!(
            parse(args("--trees x"), 1),
            Err(CliError::BadNumber { .. })
        ));
        assert!(matches!(
            parse(args("--trees 0"), 1),
            Err(CliError::BadNumber { .. })
        ));
        assert_eq!(
            parse(args("--what"), 1),
            Err(CliError::Unknown("--what".into()))
        );
        assert_eq!(
            parse(args("--data D --synthetic 2"), 1),
            Err(CliError::Conflict)
        );
    }

    #[test]
    fn first_series_keeps_whole_series() {
        let src = SyntheticSource::new(5);
        let all: Vec<GameRecord> = FirstSeries {
            inner: &src,
            max: None,
        }
        .games()
        .map(|g| g.unwrap())
        .collect();
        assert_eq!(all.len(), 5);
        let two: Vec<GameRecord> = FirstSeries {
            inner: &src,
            max: Some(2),
        }
        .games()
        .map(|g| g.unwrap())
        .collect();
        assert_eq!(two, all[..2].to_vec());
        let lim = FirstSeries {
            inner: &src,
            max: Some(2),
        };
        assert!(lim.timeline(&all[4].game).is_ok());
    }

    #[test]
    fn synthetic_source_spans_the_split_and_serves_timelines() {
        let src = SyntheticSource::new(40);
        let recs: Vec<GameRecord> = src.games().map(|g| g.unwrap()).collect();
        let test = recs
            .iter()
            .filter(|r| core_model::split::is_test(&r.game.series_id))
            .count();
        assert!(test > 0 && test < recs.len(), "{test}");
        for r in &recs {
            assert_eq!(src.timeline(&r.game).unwrap().game, r.game);
        }
        let mut missing = recs[0].game.clone();
        missing.game_id = core_model::GameId("nope".into());
        assert!(src.timeline(&missing).is_err());
    }
}
