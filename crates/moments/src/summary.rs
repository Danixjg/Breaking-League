//! Optional one-paragraph summary of a game's moments (feature `llm-summary`, off by default).
//!
//! One LLM call per game, cached by game id in `.cache/summaries/` (see [`SummaryCache::path_for`]); later calls
//! read the cache and never call again. The crate only builds the prompt and handles the
//! cache: the caller supplies the model through [`LlmClient`], so no HTTP client or API key
//! lives here, and nothing else in the crate depends on this module.

use crate::context::{clock, side_name};
use crate::triggers::objective_name;
use core_model::{GameEvent, GameId, Moment};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

#[derive(Debug, thiserror::Error)]
pub enum SummaryError {
    #[error("no moments to summarise")]
    NoMoments,
    #[error("moments come from more than one game")]
    MixedGames,
    #[error("LLM client: {0}")]
    Client(String),
    #[error("summary cache {path}: {source}")]
    Cache {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// The model behind the summary. One `complete` call per uncached game.
pub trait LlmClient {
    fn complete(&self, prompt: &str) -> Result<String, SummaryError>;
}

/// Folder of cached summaries, one text file per game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryCache {
    dir: PathBuf,
}

impl Default for SummaryCache {
    /// `.cache/summaries` under the current directory (the workspace root when run from it).
    fn default() -> Self {
        SummaryCache::new(PathBuf::from(".cache").join("summaries"))
    }
}

impl SummaryCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        SummaryCache { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Cache file for a game: `{readable}-{hash}.txt`. In the readable part, characters
    /// other than ASCII letters, digits, `-` and `_` become `_`, so an id can never point
    /// outside the cache folder; the hash of the exact id keeps ids that differ only by
    /// punctuation or case (Windows file names ignore case) in separate files.
    pub fn path_for(&self, game: &GameId) -> PathBuf {
        let readable: String = game
            .0
            .chars()
            .take(64)
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir
            .join(format!("{readable}-{:016x}.txt", fnv1a(game.0.as_bytes())))
    }

    fn read(&self, game: &GameId) -> Result<Option<String>, SummaryError> {
        let path = self.path_for(game);
        match std::fs::read_to_string(&path) {
            Ok(text) if !text.trim().is_empty() => Ok(Some(text)),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SummaryError::Cache { path, source }),
        }
    }

    /// Writes through a temporary file so a crash never leaves half a summary behind.
    fn write(&self, game: &GameId, text: &str) -> Result<(), SummaryError> {
        let path = self.path_for(game);
        let err = |source| SummaryError::Cache {
            path: path.clone(),
            source,
        };
        std::fs::create_dir_all(&self.dir).map_err(err)?;
        // A temporary name of its own per write, so two writers (other processes included)
        // never collide; the rename then swaps the whole file in at once.
        static WRITES: AtomicU64 = AtomicU64::new(0);
        let n = WRITES.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
        std::fs::write(&tmp, text).map_err(err)?;
        std::fs::rename(&tmp, &path).map_err(err)
    }
}

/// 64-bit FNV-1a: stable across Rust versions and platforms (unlike `DefaultHasher`).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn describe(event: &GameEvent) -> String {
    match event {
        GameEvent::Kill { killer, victim, .. } => match killer {
            Some(k) => format!("{} killed {}", k.0, victim.0),
            None => format!("{} died", victim.0),
        },
        GameEvent::Objective { kind, side, .. } => {
            format!("{} took {}", side_name(*side), objective_name(kind))
        }
        GameEvent::ItemPurchased { player, .. } | GameEvent::ItemUndone { player, .. } => {
            format!("{} item change", player.0)
        }
        GameEvent::Paused { .. } => "game paused".into(),
        GameEvent::Resumed { .. } => "game resumed".into(),
    }
}

/// The prompt for one game: instructions, then one line per moment in time order with its
/// trigger and every tag's code, side, players and detail. Deterministic.
pub fn prompt(moments: &[Moment]) -> String {
    let mut sorted: Vec<&Moment> = moments.iter().collect();
    sorted.sort_by_key(|m| m.t);
    let game = sorted.first().map_or("", |m| m.game.game_id.0.as_str());
    let mut out = format!(
        "You are a League of Legends coach. Summarise this game's key moments for the player \
         in one short paragraph (at most 5 sentences). Use only the facts below; do not invent \
         numbers. Name the mistakes that cost the most and what to do differently.\n\nGame {game}:\n"
    );
    for m in sorted {
        out.push_str(&format!("- {} {}", clock(m.t), describe(&m.trigger)));
        for t in &m.tags {
            let players: Vec<&str> = t.players.iter().map(|p| p.0.as_str()).collect();
            out.push_str(&format!(
                " | {} ({}: {}): {}",
                t.code,
                side_name(t.side),
                players.join(", "),
                t.detail
            ));
        }
        out.push('\n');
    }
    out
}

/// The lock for one cache file, shared by every caller in this process.
fn in_flight(path: PathBuf) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(path).or_default())
}

/// Summary of one game's moments: from the cache if present, else one `client` call whose
/// answer is cached. Client errors are returned and nothing is cached. Safe to call from
/// several threads at once: only one of them calls the client for a given game.
pub fn summarise(
    moments: &[Moment],
    client: &dyn LlmClient,
    cache: &SummaryCache,
) -> Result<String, SummaryError> {
    let game = &moments.first().ok_or(SummaryError::NoMoments)?.game.game_id;
    if moments.iter().any(|m| &m.game.game_id != game) {
        return Err(SummaryError::MixedGames);
    }
    if let Some(text) = cache.read(game)? {
        return Ok(text);
    }
    // One call per game in this process: callers for the same cache file wait for the first
    // one, then read what it saved. (Separate processes may still both call; their writes
    // can't clash, and the last complete summary wins.)
    let lock = in_flight(cache.path_for(game));
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(text) = cache.read(game)? {
        return Ok(text);
    }
    let text = client.complete(&prompt(moments))?;
    cache.write(game, &text)?;
    Ok(text)
}
