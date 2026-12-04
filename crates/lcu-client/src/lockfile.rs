//! Finding the League client: its `lockfile`, or (Windows fallback) the
//! `LeagueClientUx.exe` command line.

use crate::LcuError;
use std::path::{Path, PathBuf};

/// Port and password of the running client's local API.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub port: u16,
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the password.
        f.debug_struct("Credentials")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// Parse `name:pid:port:password:protocol`.
pub fn parse_lockfile(text: &str) -> Result<Credentials, LcuError> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    let [_name, _pid, port, password, _protocol] = parts.as_slice() else {
        return Err(LcuError::Lockfile(format!(
            "expected 5 fields, found {}",
            parts.len()
        )));
    };
    let port = port
        .parse()
        .map_err(|_| LcuError::Lockfile(format!("bad port {port:?}")))?;
    if password.is_empty() {
        return Err(LcuError::Lockfile("empty password".into()));
    }
    Ok(Credentials {
        port,
        password: (*password).to_string(),
    })
}

/// Parse `--app-port=` and `--remoting-auth-token=` from `LeagueClientUx.exe`'s
/// command line (arguments may be quoted).
pub fn parse_command_line<S: AsRef<str>>(args: &[S]) -> Option<Credentials> {
    let value = |flag: &str| {
        args.iter().find_map(|a| {
            a.as_ref()
                .trim_matches('"')
                .strip_prefix(flag)
                .map(|v| v.trim_matches('"').to_string())
        })
    };
    let port = value("--app-port=")?.parse().ok()?;
    let password = value("--remoting-auth-token=").filter(|p| !p.is_empty())?;
    Some(Credentials { port, password })
}

/// Default lockfile locations, then a user-set path (checked first when given).
pub fn lockfile_candidates(user_path: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = user_path.map(Path::to_path_buf).into_iter().collect();
    if cfg!(windows) {
        out.push(
            ["C:\\", "Riot Games", "League of Legends", "lockfile"]
                .iter()
                .collect(),
        );
    } else if cfg!(target_os = "macos") {
        out.push(
            [
                "/",
                "Applications",
                "League of Legends.app",
                "Contents",
                "LoL",
                "lockfile",
            ]
            .iter()
            .collect(),
        );
    }
    out
}

/// The first readable, valid lockfile among `candidates`. The file exists only
/// while the client runs, so "none found" means the client isn't running.
pub fn find_credentials(candidates: &[PathBuf]) -> Result<Credentials, LcuError> {
    for path in candidates {
        // The client keeps the file open; on Windows reading it still works.
        if let Ok(text) = std::fs::read_to_string(path) {
            return parse_lockfile(&text);
        }
    }
    Err(LcuError::NotRunning)
}

/// The lockfile's credentials, else `from_process` (the running client's
/// command line) when no lockfile is found or it's unreadable; the lockfile's
/// error when both fail.
pub fn credentials_or(
    candidates: &[PathBuf],
    from_process: impl FnOnce() -> Option<Credentials>,
) -> Result<Credentials, LcuError> {
    find_credentials(candidates).or_else(|e| from_process().ok_or(e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_lockfile() {
        let c = parse_lockfile("LeagueClient:12345:54321:s3cr3t-token:https\n").unwrap();
        assert_eq!(c.port, 54321);
        assert_eq!(c.password, "s3cr3t-token");
    }

    #[test]
    fn rejects_malformed_lockfiles() {
        assert!(parse_lockfile("LeagueClient:1:2:3").is_err());
        assert!(parse_lockfile("LeagueClient:1:notaport:pw:https").is_err());
        assert!(parse_lockfile("LeagueClient:1:2::https").is_err());
    }

    #[test]
    fn debug_never_shows_the_password() {
        let c = parse_lockfile("LeagueClient:1:2999:hunter2:https").unwrap();
        assert!(!format!("{c:?}").contains("hunter2"));
    }

    #[test]
    fn parses_the_client_command_line() {
        let args = [
            "\"C:/Games/LoL/LeagueClientUx.exe\"",
            "\"--riotclient-auth-token=abc\"",
            "\"--app-port=60123\"",
            "\"--remoting-auth-token=tok_en\"",
        ];
        let c = parse_command_line(&args).unwrap();
        assert_eq!((c.port, c.password.as_str()), (60123, "tok_en"));
        assert!(parse_command_line(&["--app-port=1"]).is_none());
    }

    #[test]
    fn finds_the_first_readable_lockfile_and_reports_not_running_otherwise() {
        let dir = std::env::temp_dir().join(format!("lcu-lockfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing");
        let present = dir.join("lockfile");
        std::fs::write(&present, "LeagueClient:1:4242:pw:https").unwrap();
        let c = find_credentials(&[missing.clone(), present]).unwrap();
        assert_eq!(c.port, 4242);
        assert!(matches!(
            find_credentials(&[missing]),
            Err(LcuError::NotRunning)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_process_command_line_is_the_fallback() {
        let dir = std::env::temp_dir().join(format!("lcu-fallback-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing");
        let present = dir.join("lockfile");
        std::fs::write(&present, "LeagueClient:1:4242:pw:https").unwrap();
        let from_process = || {
            Some(Credentials {
                port: 5555,
                password: "proc".into(),
            })
        };
        // A lockfile wins; the process list isn't read.
        let c = credentials_or(std::slice::from_ref(&present), || unreachable!()).unwrap();
        assert_eq!(c.port, 4242);
        // No lockfile: the running client's command line.
        let c = credentials_or(std::slice::from_ref(&missing), from_process).unwrap();
        assert_eq!(c.port, 5555);
        // Neither: not running.
        assert!(matches!(
            credentials_or(&[missing], || None),
            Err(LcuError::NotRunning)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn user_path_is_tried_first() {
        let user = PathBuf::from("custom").join("lockfile");
        assert_eq!(lockfile_candidates(Some(&user)).first(), Some(&user));
    }
}
