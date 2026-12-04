//! Local tool for the precision run on real games (licensed data, never committed).
//!
//! `cargo run -p moments --example real_games -- dump <series_id>...`
//!   writes `.cache/fixtures/moments/{game_id}.json` (`{ record, timeline }`) for every
//!   valid game of each series and prints its moments, for hand-labelling.
//! `cargo run -p moments --example real_games -- stats <n_series>`
//!   runs `detect` over the first `n_series` series and prints how often each tag fires.
//! `cargo run -p moments --example real_games -- find <CODE> <n_series>`
//!   prints every moment carrying tag `CODE` in the first `n_series` series.
#![allow(clippy::print_stdout)]

use core_model::{GameEvent, Moment, SeriesId};
use grid_adapter::GridSource;
use moments::{detect, ReviewConfig};
use std::collections::BTreeMap;
use std::path::PathBuf;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".cache")
        .join("fixtures")
        .join("moments")
}

fn clock(t: u32) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}

fn trigger_name(e: &GameEvent) -> String {
    match e {
        GameEvent::Kill { killer, victim, .. } => format!("kill {killer:?} -> {victim:?}"),
        GameEvent::Objective { kind, side, .. } => format!("{kind:?} by {side:?}"),
        other => format!("{other:?}"),
    }
}

fn print_moments(ms: &[Moment]) {
    for m in ms {
        println!(
            "  t={} ({}) window {}-{}  {}",
            m.t,
            clock(m.t),
            clock(m.window.0),
            clock(m.window.1),
            trigger_name(&m.trigger)
        );
        for tag in &m.tags {
            println!("      {} [{:?}] {}", tag.code, tag.side, tag.detail);
        }
    }
}

fn dump(src: &GridSource, ids: &[String]) -> Res<()> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir)?;
    let cfg = ReviewConfig::default();
    for id in ids {
        let series = src.series(&SeriesId(id.clone()))?;
        let games: Vec<_> = series.into_games().filter(|g| g.game.valid).collect();
        let refs: Vec<_> = games.iter().map(|g| g.game.clone()).collect();
        let timelines = src.timelines(&refs)?;
        for (record, timeline) in games.iter().zip(timelines) {
            let path = dir.join(format!("{}.json", record.game.game_id.0));
            let json = serde_json::json!({ "record": record, "timeline": timeline });
            std::fs::write(&path, serde_json::to_string(&json)?)?;
            let ms = detect(&timeline, record, &cfg);
            println!(
                "== game {} (series {} g{}), {} frames, {} events, {} moments -> {}",
                record.game.game_id.0,
                id,
                record.game.game_number,
                timeline.frames.len(),
                timeline.events.len(),
                ms.len(),
                path.display()
            );
            print_moments(&ms);
        }
    }
    Ok(())
}

fn stats(src: &GridSource, n: usize, find: Option<&str>) -> Res<()> {
    let cfg = ReviewConfig::default();
    let mut fired: BTreeMap<String, u32> = BTreeMap::new();
    let (mut games, mut moments) = (0u32, 0u32);
    for e in src.index().entries.iter().take(n) {
        let series = src.series(&e.series_id)?;
        let recs: Vec<_> = series.into_games().filter(|g| g.game.valid).collect();
        let refs: Vec<_> = recs.iter().map(|g| g.game.clone()).collect();
        for (r, tl) in recs.iter().zip(src.timelines(&refs)?) {
            let ms = detect(&tl, r, &cfg);
            if let Some(code) = find {
                let hits: Vec<Moment> = ms
                    .iter()
                    .filter(|m| m.tags.iter().any(|t| t.code == code))
                    .cloned()
                    .collect();
                if !hits.is_empty() {
                    println!("== game {} (series {})", r.game.game_id.0, e.series_id.0);
                    print_moments(&hits);
                }
            }
            games += 1;
            moments += ms.len() as u32;
            for m in &ms {
                for t in &m.tags {
                    *fired.entry(t.code.clone()).or_default() += 1;
                }
            }
        }
    }
    println!("{games} games, {moments} moments");
    for (code, n) in fired {
        println!("  {code:<22} {n}");
    }
    Ok(())
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let src = GridSource::from_env()?;
    match args.first().map(String::as_str) {
        Some("dump") => dump(&src, &args[1..]),
        Some("stats") => stats(
            &src,
            args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10),
            None,
        ),
        Some("find") => stats(
            &src,
            args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10),
            args.get(1).map(String::as_str),
        ),
        _ => Err("usage: real_games dump <series_id>... | stats <n> | find <CODE> <n>".into()),
    }
}
