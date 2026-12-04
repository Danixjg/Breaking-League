//! Live champ select updates over the League client's WebSocket (WAMP 1).
//!
//! The only message ever sent is the WAMP subscribe (`[5, topic]`) to
//! [`SESSION_EVENT`]; the client then pushes `[8, topic, {data, eventType, uri}]`
//! whenever the session changes. Read-only like the HTTP side: nothing else is
//! written to the socket (tungstenite's automatic pong replies aside).

use crate::session::{map_session, LiveDraft};
use crate::LcuError;
use core_model::ChampionId;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

/// The WAMP topic for `/lol-champ-select/v1/session`.
pub const SESSION_EVENT: &str = "OnJsonApiEvent_lol-champ-select_v1_session";

/// WAMP 1 message types used here.
const WAMP_SUBSCRIBE: u64 = 5;
const WAMP_EVENT: u64 = 8;

/// The subscribe message: the only thing this crate sends on the socket.
pub fn subscribe_message() -> String {
    format!("[{WAMP_SUBSCRIBE},\"{SESSION_EVENT}\"]")
}

/// A champ select change pushed by the client.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// The session was created or changed: its JSON (as `GET …/session` returns it).
    Updated(String),
    /// Champ select ended (or was dodged).
    Ended,
}

/// Parse one WebSocket text message; `None` for anything that isn't a champ
/// select session event.
pub fn parse_event(text: &str) -> Option<SessionEvent> {
    let v: Value = serde_json::from_str(text).ok()?;
    let msg = v.as_array()?;
    if msg.first()?.as_u64()? != WAMP_EVENT || msg.get(1)?.as_str()? != SESSION_EVENT {
        return None;
    }
    let payload = msg.get(2)?;
    match payload.get("eventType")?.as_str()? {
        "Delete" => Some(SessionEvent::Ended),
        _ => Some(SessionEvent::Updated(payload.get("data")?.to_string())),
    }
}

trait Stream: Read + Write + Send {}
impl<S: Read + Write + Send> Stream for S {}

/// An open subscription. Each [`Subscription::next_draft`] blocks until the
/// client pushes a change, and fails once the client closes the socket (it quit).
pub struct Subscription {
    socket: WebSocket<Box<dyn Stream>>,
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subscription").finish_non_exhaustive()
    }
}

fn ws_error(e: impl std::fmt::Display) -> LcuError {
    LcuError::Http(format!("WebSocket: {e}"))
}

impl Subscription {
    /// Connect to `127.0.0.1:port` (TLS when `tls`, accepting the client's
    /// self-signed certificate), authenticate and subscribe.
    pub(crate) fn open(port: u16, tls: bool, authorization: &str) -> Result<Self, LcuError> {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(ws_error)?;
        let stream: Box<dyn Stream> = if tls {
            let name = ServerName::from(IpAddr::V4(Ipv4Addr::LOCALHOST));
            let conn = ClientConnection::new(local_client_tls()?, name).map_err(ws_error)?;
            Box::new(StreamOwned::new(conn, tcp))
        } else {
            Box::new(tcp)
        };
        let scheme = if tls { "wss" } else { "ws" };
        let mut request = format!("{scheme}://127.0.0.1:{port}/")
            .into_client_request()
            .map_err(ws_error)?;
        request
            .headers_mut()
            .insert("Authorization", authorization.parse().map_err(ws_error)?);
        let (mut socket, _) = tungstenite::client(request, stream).map_err(ws_error)?;
        socket
            .send(Message::text(subscribe_message()))
            .map_err(ws_error)?;
        Ok(Self { socket })
    }

    /// The next champ select change.
    pub fn next_event(&mut self) -> Result<SessionEvent, LcuError> {
        loop {
            match self.socket.read().map_err(ws_error)? {
                Message::Text(text) => {
                    if let Some(e) = parse_event(text.as_str()) {
                        return Ok(e);
                    }
                }
                Message::Close(_) => {
                    return Err(ws_error("the League client closed the connection"))
                }
                _ => {}
            }
        }
    }

    /// The next change as a draft: `None` when champ select ended.
    pub fn next_draft(
        &mut self,
        resolve: impl Fn(u32) -> Option<ChampionId>,
    ) -> Result<Option<LiveDraft>, LcuError> {
        match self.next_event()? {
            SessionEvent::Updated(json) => map_session(&json, resolve).map(Some),
            SessionEvent::Ended => Ok(None),
        }
    }
}

/// TLS for the League client on 127.0.0.1: its certificate is self-signed, so
/// the chain isn't checked (the host is fixed to 127.0.0.1); the handshake
/// signatures still are.
fn local_client_tls() -> Result<Arc<ClientConfig>, LcuError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(ws_error)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LocalClientCert(provider)))
        .with_no_client_auth();
    Ok(Arc::new(config))
}

#[derive(Debug)]
struct LocalClientCert(Arc<CryptoProvider>);

impl ServerCertVerifier for LocalClientCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Library code writes to the socket in one place: the subscribe.
    #[test]
    fn the_only_message_sent_is_the_subscribe() {
        let code: String = include_str!("events.rs")
            .split("mod tests {")
            .next()
            .unwrap()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        assert_eq!(code.matches(".send(").count(), 1);
        assert!(code.contains(".send(Message::text(subscribe_message()))"));
        assert!(!code.contains(".write(") && !code.contains(".write_all("));
    }

    #[test]
    fn the_subscribe_message_names_the_session_topic() {
        assert_eq!(
            subscribe_message(),
            "[5,\"OnJsonApiEvent_lol-champ-select_v1_session\"]"
        );
    }

    #[test]
    fn session_events_are_parsed_and_others_ignored() {
        let update = format!(
            r#"[8,"{SESSION_EVENT}",{{"data":{{"localPlayerCellId":3}},"eventType":"Update","uri":"/lol-champ-select/v1/session"}}]"#
        );
        assert_eq!(
            parse_event(&update),
            Some(SessionEvent::Updated(r#"{"localPlayerCellId":3}"#.into()))
        );
        let create = update.replace("Update", "Create");
        assert!(matches!(
            parse_event(&create),
            Some(SessionEvent::Updated(_))
        ));
        let delete = format!(
            r#"[8,"{SESSION_EVENT}",{{"data":null,"eventType":"Delete","uri":"/lol-champ-select/v1/session"}}]"#
        );
        assert_eq!(parse_event(&delete), Some(SessionEvent::Ended));
        // Other topics, other message types, junk.
        assert_eq!(
            parse_event(r#"[8,"OnJsonApiEvent_lol-lobby",{"data":{},"eventType":"Update"}]"#),
            None
        );
        assert_eq!(parse_event(&format!(r#"[3,"{SESSION_EVENT}"]"#)), None);
        assert_eq!(parse_event("not json"), None);
        assert_eq!(parse_event("{}"), None);
    }
}
