//! Read-only HTTP client for the League client's local API.
//!
//! Every request goes through [`LcuClient::get`]: there is no code path that can
//! send POST/PATCH/PUT/DELETE, and the host is always `127.0.0.1`. The client's
//! self-signed certificate is accepted only because of that fixed host.

use crate::lockfile::{credentials_or, lockfile_candidates, Credentials};
use crate::session::{map_session, LiveDraft};
use crate::LcuError;
use core_model::ChampionId;
use std::path::Path;
use std::time::Duration;

const SESSION_PATH: &str = "/lol-champ-select/v1/session";
const HOST: &str = "127.0.0.1";

pub struct LcuClient {
    base: String,
    authorization: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for LcuClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LcuClient")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl LcuClient {
    /// Find the running client (default lockfile paths, else the client
    /// process's command line) and connect.
    pub fn connect() -> Result<Self, LcuError> {
        Self::connect_with(None)
    }

    /// Like [`connect`](Self::connect), trying a user-set lockfile path first.
    pub fn connect_with(lockfile: Option<&Path>) -> Result<Self, LcuError> {
        let creds = credentials_or(
            &lockfile_candidates(lockfile),
            crate::process::running_client_credentials,
        )?;
        Ok(Self::from_credentials(&creds))
    }

    /// `https://127.0.0.1:{port}` with basic auth `riot:{password}`.
    pub fn from_credentials(creds: &Credentials) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            // The League client uses a self-signed certificate; safe only
            // because the host is always 127.0.0.1 (see `HOST`).
            .disable_verification(true)
            .build();
        Self::build(
            format!("https://{HOST}:{}", creds.port),
            &creds.password,
            tls,
        )
    }

    /// Plain-HTTP client on 127.0.0.1 (tests use it against a mock server).
    #[cfg(test)]
    pub(crate) fn plain_http(port: u16, password: &str) -> Self {
        Self::build(
            format!("http://{HOST}:{port}"),
            password,
            ureq::tls::TlsConfig::default(),
        )
    }

    fn build(base: String, password: &str, tls: ureq::tls::TlsConfig) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(3)))
            .build();
        Self {
            base,
            authorization: format!("Basic {}", base64(format!("riot:{password}").as_bytes())),
            agent: config.into(),
        }
    }

    /// The only network call: `GET {path}`. `Ok(None)` on 404 (e.g. no champ
    /// select in progress).
    fn get(&self, path: &str) -> Result<Option<String>, LcuError> {
        let mut res = self
            .agent
            .get(format!("{}{path}", self.base))
            .header("Authorization", &self.authorization)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| LcuError::Http(e.to_string()))?;
        match res.status().as_u16() {
            404 => Ok(None),
            200..=299 => res
                .body_mut()
                .read_to_string()
                .map(Some)
                .map_err(|e| LcuError::Http(e.to_string())),
            code => Err(LcuError::Http(format!("{path}: HTTP {code}"))),
        }
    }

    /// The current champ select, or `None` outside champ select.
    pub fn session(
        &self,
        resolve: impl Fn(u32) -> Option<ChampionId>,
    ) -> Result<Option<LiveDraft>, LcuError> {
        self.get(SESSION_PATH)?
            .map(|json| map_session(&json, resolve))
            .transpose()
    }
}

/// Standard base64 (for the basic-auth header; avoids a dependency).
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(ALPHABET[idx]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// What the mock server saw: request line and Authorization header.
    type Seen = Arc<Mutex<Vec<(String, String)>>>;

    /// Serve `responses` (status, body) to successive connections on 127.0.0.1.
    fn mock_server(responses: Vec<(u16, String)>) -> (u16, Seen) {
        let listener = TcpListener::bind((HOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Seen = Arc::default();
        let log = Arc::clone(&seen);
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream);
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut auth = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line
                        .strip_prefix("authorization: ")
                        .or_else(|| line.strip_prefix("Authorization: "))
                    {
                        auth = v.trim().to_string();
                    }
                }
                log.lock()
                    .unwrap()
                    .push((request_line.trim().to_string(), auth));
                let mut stream = reader.into_inner();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (port, seen)
    }

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    fn resolve(key: u32) -> Option<ChampionId> {
        Some(ChampionId(format!("C{key}")))
    }

    #[test]
    fn reads_the_session_with_basic_auth_using_get_only() {
        let (port, seen) = mock_server(vec![
            (200, fixture("ban_phase.json")),
            (404, "{\"message\":\"No active delegate\"}".into()),
            (200, fixture("finalization.json")),
        ]);
        let client = LcuClient::plain_http(port, "pw");

        let d = client.session(resolve).unwrap().unwrap();
        // Two bans and a skipped one (kept, with no champion).
        assert_eq!(d.actions.len(), 3);
        assert!(client.session(resolve).unwrap().is_none());
        assert_eq!(client.session(resolve).unwrap().unwrap().actions.len(), 20); // 10 bans (one skipped) + 10 picks

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        for (line, auth) in seen.iter() {
            assert_eq!(line, "GET /lol-champ-select/v1/session HTTP/1.1");
            assert_eq!(auth, &format!("Basic {}", base64(b"riot:pw")));
        }
    }

    #[test]
    fn server_errors_are_errors() {
        let (port, _) = mock_server(vec![(500, "{}".into())]);
        let client = LcuClient::plain_http(port, "pw");
        assert!(matches!(client.session(resolve), Err(LcuError::Http(_))));
    }

    #[test]
    fn https_base_is_always_localhost() {
        let c = LcuClient::from_credentials(&Credentials {
            port: 1234,
            password: "pw".into(),
        });
        assert_eq!(c.base, "https://127.0.0.1:1234");
        assert!(!format!("{c:?}").contains("pw"));
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"riot:pw"), "cmlvdDpwdw==");
    }

    /// The source must never contain a non-GET request: the agent is only ever
    /// asked for `.get(`.
    #[test]
    fn source_never_builds_a_non_get_request() {
        // Library code only (before the test module), whitespace removed.
        let code: String = include_str!("client.rs")
            .split("mod tests {")
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        for verb in [
            ".post(",
            ".put(",
            ".patch(",
            ".delete(",
            ".head(",
            ".request(",
        ] {
            assert!(!code.contains(verb), "client.rs uses {verb}");
        }
        assert_eq!(code.matches("self.agent.get(").count(), 1);
        assert_eq!(code.matches(".agent").count(), 1);
    }
}
