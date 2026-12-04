//! Optional LLM summary (feature `llm-summary`): prompt, one call per game, cache.
//! Run: `cargo test -p moments --features llm-summary --test summary`
#![cfg(feature = "llm-summary")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use core_model::{GameId, Moment, Objective, Side, Tag};
use moments::summary::{prompt, summarise, LlmClient, SummaryCache, SummaryError};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

/// Fake client: counts calls, remembers the last prompt, answers a fixed text or fails.
struct Fake {
    calls: Cell<u32>,
    last: RefCell<String>,
    fail: bool,
}

impl Fake {
    fn ok() -> Self {
        Fake {
            calls: Cell::new(0),
            last: RefCell::new(String::new()),
            fail: false,
        }
    }
    fn failing() -> Self {
        Fake {
            fail: true,
            ..Fake::ok()
        }
    }
}

impl LlmClient for Fake {
    fn complete(&self, prompt: &str) -> Result<String, SummaryError> {
        self.calls.set(self.calls.get() + 1);
        *self.last.borrow_mut() = prompt.to_string();
        if self.fail {
            Err(SummaryError::Client("offline".into()))
        } else {
            Ok("Blue lost Baron with their jungler dead.".into())
        }
    }
}

/// A fresh, empty cache folder under the system temp dir.
fn temp_cache(name: &str) -> SummaryCache {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bl-moments-summary-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    SummaryCache::new(dir)
}

fn tag(code: &str, detail: &str) -> Tag {
    Tag {
        code: code.into(),
        side: Side::Blue,
        players: vec![pid("b2")],
        detail: detail.into(),
    }
}

fn moments() -> Vec<Moment> {
    vec![
        Moment {
            game: game_ref(),
            t: 312,
            window: (267, 327),
            trigger: kill(312, "r1", "b3", v(1000.0, 1000.0)),
            tags: vec![tag(
                "ISOLATED_DEATH",
                "B3 died 5,200 units from the nearest ally",
            )],
            focus: vec![pid("b3")],
        },
        Moment {
            game: game_ref(),
            t: 1218,
            window: (1173, 1233),
            trigger: objective(1218, Objective::Baron, Side::Red, v(5000.0, 10000.0)),
            tags: vec![tag(
                "DIED_BEFORE_OBJECTIVE",
                "Baron taken 18 s after jungler died, 3 of 5 alive",
            )],
            focus: vec![pid("b2")],
        },
    ]
}

#[test]
fn prompt_lists_each_moment_with_time_trigger_and_tag_details() {
    let p = prompt(&moments());
    assert!(p.contains("g-test"));
    assert!(p.contains("5:12"), "{p}");
    assert!(p.contains("20:18"), "{p}");
    assert!(p.contains("Baron"), "{p}");
    assert!(p.contains("DIED_BEFORE_OBJECTIVE"));
    assert!(p.contains("Baron taken 18 s after jungler died, 3 of 5 alive"));
    assert!(p.contains("ISOLATED_DEATH"));
    assert!(p.find("5:12") < p.find("20:18"), "time order");
    assert_eq!(p, prompt(&moments()), "deterministic");
}

#[test]
fn makes_one_call_per_game_then_reads_the_cache() {
    let cache = temp_cache("once");
    let client = Fake::ok();
    let first = summarise(&moments(), &client, &cache).unwrap();
    assert_eq!(first, "Blue lost Baron with their jungler dead.");
    assert_eq!(client.calls.get(), 1);
    assert_eq!(*client.last.borrow(), prompt(&moments()));

    let offline = Fake::failing();
    let second = summarise(&moments(), &offline, &cache).unwrap();
    assert_eq!(second, first);
    assert_eq!(offline.calls.get(), 0, "cached: no second call");
    assert!(cache.path_for(&GameId("g-test".into())).is_file());
}

#[test]
fn client_errors_propagate_and_nothing_is_cached() {
    let cache = temp_cache("error");
    let err = summarise(&moments(), &Fake::failing(), &cache).unwrap_err();
    assert!(matches!(err, SummaryError::Client(_)), "{err}");
    assert!(!cache.path_for(&GameId("g-test".into())).exists());
}

#[test]
fn no_moments_means_no_call() {
    let client = Fake::ok();
    let err = summarise(&[], &client, &temp_cache("empty")).unwrap_err();
    assert!(matches!(err, SummaryError::NoMoments));
    assert_eq!(client.calls.get(), 0);
}

#[test]
fn moments_from_several_games_are_refused() {
    let mut ms = moments();
    ms[1].game.game_id = GameId("g-other".into());
    let client = Fake::ok();
    let err = summarise(&ms, &client, &temp_cache("mixed")).unwrap_err();
    assert!(matches!(err, SummaryError::MixedGames), "{err}");
    assert_eq!(client.calls.get(), 0);
}

#[test]
fn cache_file_stays_inside_the_cache_dir() {
    let cache = temp_cache("escape");
    let p = cache.path_for(&GameId("../../etc/passwd".into()));
    assert_eq!(p.parent(), Some(cache.dir()));
    let name = p.file_name().unwrap().to_string_lossy().to_string();
    assert!(!name.contains('/') && !name.contains('\\') && !name.starts_with('.'));
}

#[test]
fn default_cache_is_dot_cache_summaries() {
    let c = SummaryCache::default();
    assert!(c.dir().ends_with(PathBuf::from(".cache").join("summaries")));
}

#[test]
fn ids_differing_only_by_punctuation_get_their_own_cache_files() {
    let cache = temp_cache("collide");
    let a = cache.path_for(&GameId("g:1".into()));
    let b = cache.path_for(&GameId("g_1".into()));
    let c = cache.path_for(&GameId("g/1".into()));
    assert_ne!(a, b);
    assert_ne!(a, c);
    assert_ne!(b, c);
    assert_eq!(a, cache.path_for(&GameId("g:1".into())), "stable");

    // And end to end: the second game makes its own call.
    let mut other = moments();
    for m in &mut other {
        m.game.game_id = GameId("g:test".into());
    }
    let client = Fake::ok();
    summarise(&moments(), &client, &cache).unwrap();
    let mut renamed = moments();
    for m in &mut renamed {
        m.game.game_id = GameId("g_test".into());
    }
    summarise(&renamed, &client, &cache).unwrap();
    summarise(&other, &client, &cache).unwrap();
    assert_eq!(client.calls.get(), 3);
}

/// Thread-safe fake: slow enough that two callers overlap.
struct Slow {
    calls: std::sync::atomic::AtomicU32,
}

impl LlmClient for Slow {
    fn complete(&self, _prompt: &str) -> Result<String, SummaryError> {
        let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        std::thread::sleep(std::time::Duration::from_millis(150));
        Ok(format!("summary #{n}"))
    }
}

#[test]
fn concurrent_callers_for_one_game_share_a_single_call() {
    let cache = temp_cache("concurrent");
    let client = Slow {
        calls: std::sync::atomic::AtomicU32::new(0),
    };
    let ms = moments();
    let results: Vec<Result<String, SummaryError>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..4)
            .map(|_| s.spawn(|| summarise(&ms, &client, &cache)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(client.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    for r in results {
        assert_eq!(r.unwrap(), "summary #1");
    }
}
