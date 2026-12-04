//! Read-only live champ select client (App agent, specs/06-app.md).
//!
//! Finds the running League client (lockfile, or the `LeagueClientUx.exe`
//! command line), reads `GET /lol-champ-select/v1/session` and maps it to
//! [`LiveDraft`] in `core-model` terms. It never automates the client: GET only,
//! to 127.0.0.1 only (tested).
//!
//! Updates: [`LcuClient::subscribe`] opens the client's WebSocket and
//! subscribes (WAMP) to champ select changes; [`LcuClient::session`] reads the
//! current state once (and is the fallback if the socket can't be opened).

mod client;
mod events;
mod lockfile;
mod process;
mod session;

pub use client::LcuClient;
pub use events::{parse_event, subscribe_message, SessionEvent, Subscription, SESSION_EVENT};
pub use lockfile::{
    credentials_or, find_credentials, lockfile_candidates, parse_command_line, parse_lockfile,
    Credentials,
};
pub use process::{credentials_from_processes, is_client_ux, running_client_credentials};
pub use session::{
    is_unknown_champion, map_session, unknown_champion, LiveDraft, LivePlayer, LiveTurn, Phase,
    SKIPPED_BAN,
};

#[derive(Debug, thiserror::Error)]
pub enum LcuError {
    #[error("the League client isn't running")]
    NotRunning,
    #[error("bad lockfile: {0}")]
    Lockfile(String),
    #[error("League client request failed: {0}")]
    Http(String),
    #[error("unexpected champ select JSON: {0}")]
    Json(#[from] serde_json::Error),
}
