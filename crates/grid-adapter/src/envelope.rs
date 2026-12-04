//! Envelopes and events as GRID writes them, one envelope per line.
//!
//! `seriesState` and entity `state` are kept as raw JSON so only the parts a
//! caller needs get parsed (a full state can be hundreds of KB).

use crate::error::GridError;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
    pub id: String,
    #[serde(default)]
    pub correlation_id: Option<String>,
    #[serde(default)]
    pub occurred_at: Option<String>,
    #[serde(default)]
    pub series_id: Option<String>,
    pub sequence_number: u64,
    pub events: Vec<Event>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    /// `actor.type-action-target.type`, e.g. `team-picked-character`.
    #[serde(rename = "type")]
    pub kind: String,
    pub actor: Entity,
    pub action: String,
    pub target: Entity,
    #[serde(default)]
    pub series_state: Option<Box<RawValue>>,
    #[serde(default)]
    pub includes_full_state: bool,
}

impl Event {
    /// GRID's invariant `type == actor.type-action-target.type`.
    pub fn invariant_holds(&self) -> bool {
        self.kind == format!("{}-{}-{}", self.actor.kind, self.action, self.target.kind)
    }
}

#[derive(Debug, Deserialize)]
pub struct Entity {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub state: Option<Box<RawValue>>,
    /// What this event changed on the entity (e.g. the assisters of a kill).
    #[serde(default, rename = "stateDelta")]
    pub state_delta: Option<Box<RawValue>>,
}

/// Iterates `(session, envelope)`. Sessions count from 1 and advance at every
/// `grid-started-feed` (where `sequenceNumber` restarts).
pub struct FeedReader<R> {
    lines: std::io::Lines<R>,
    line: usize,
    session: u8,
}

impl<R: BufRead> FeedReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: reader.lines(),
            line: 0,
            session: 0,
        }
    }
}

/// The decoder type behind [`open_feed`].
pub type ZstdLines = BufReader<zstd::Decoder<'static, BufReader<File>>>;

/// Opens a `.jsonl.zst` feed for streaming.
pub fn open_feed(path: &Path) -> Result<FeedReader<ZstdLines>, GridError> {
    let open_err = |source| GridError::Open {
        path: path.to_path_buf(),
        source,
    };
    let file = File::open(path).map_err(open_err)?;
    let decoder = zstd::Decoder::new(file).map_err(open_err)?;
    Ok(FeedReader::new(BufReader::with_capacity(1 << 20, decoder)))
}

impl<R: BufRead> Iterator for FeedReader<R> {
    type Item = Result<(u8, Envelope), GridError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let text = match self.lines.next()? {
                Ok(t) => t,
                Err(source) => {
                    return Some(Err(GridError::Read {
                        line: self.line + 1,
                        source,
                    }))
                }
            };
            self.line += 1;
            if text.trim().is_empty() {
                continue;
            }
            let env: Envelope = match serde_json::from_str(&text) {
                Ok(e) => e,
                Err(source) => {
                    return Some(Err(GridError::Json {
                        line: self.line,
                        source,
                    }))
                }
            };
            if env.events.iter().any(|e| e.kind == "grid-started-feed") {
                self.session = self.session.saturating_add(1);
            }
            for e in &env.events {
                debug_assert!(e.invariant_holds(), "type invariant broken: {}", e.kind);
            }
            return Some(Ok((self.session.max(1), env)));
        }
    }
}
