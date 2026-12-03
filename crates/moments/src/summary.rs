//! Optional one-paragraph summary of a game's moments (feature `llm-summary`, off by default).
//!
//! One LLM call per game, cached by game id in `.cache/summaries/{game_id}.txt`; later calls
//! read the cache and never call again. The crate only builds the prompt and handles the
//! cache: the caller supplies the model through [`LlmClient`], so no HTTP client or API key
//! lives here, and nothing else in the crate depends on this module.

use crate::context::{clock, side_name};
use crate::triggers::objective_name;
use core_model::{GameEvent, GameId, Moment};
use std::path::{Path, PathBuf};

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

    /// Cache file for a game. Characters other than ASCII letters, digits, `-` and `_`
    /// become `_`, so an id can never point outside the cache folder.
    pub fn path_for(&self, game: &GameId) -> PathBuf {
        let mut name: String = game
            .0
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if name.is_empty() {
            name.push('_');
        }
        self.dir.join(format!("{name}.txt"))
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
        let tmp = path.with_extension("txt.tmp");
        std::fs::write(&tmp, text).map_err(err)?;
        std::fs::rename(&tmp, &path).map_err(err)
    }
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

/// Summary of one game's moments: from the cache if present, else one `client` call whose
/// answer is cached. Client errors are returned and nothing is cached.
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
    let text = client.complete(&prompt(moments))?;
    cache.write(game, &text)?;
    Ok(text)
}
