//! Fallback when the lockfile isn't where we look (the game is installed
//! elsewhere): read the running `LeagueClientUx` process's command line for
//! `--app-port=` and `--remoting-auth-token=`. Reads process names and one
//! command line; never touches the process otherwise.

use crate::lockfile::{parse_command_line, Credentials};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const CLIENT_UX: &str = "LeagueClientUx";

/// The client's UI process: `LeagueClientUx.exe` on Windows, `LeagueClientUx`
/// on macOS. Not its `LeagueClientUxRender` helpers.
pub fn is_client_ux(name: &str) -> bool {
    let stem = name
        .get(name.len().saturating_sub(4)..)
        .filter(|ext| ext.eq_ignore_ascii_case(".exe"))
        .map_or(name, |_| &name[..name.len() - 4]);
    stem.eq_ignore_ascii_case(CLIENT_UX)
}

/// Credentials from the first client UI process among `(name, arguments)`.
pub fn credentials_from_processes<I>(processes: I) -> Option<Credentials>
where
    I: IntoIterator<Item = (String, Vec<String>)>,
{
    processes
        .into_iter()
        .filter(|(name, _)| is_client_ux(name))
        .find_map(|(_, args)| parse_command_line(&args))
}

/// Credentials of the running client, from its command line; `None` when it
/// isn't running (or its command line can't be read).
pub fn running_client_credentials() -> Option<Credentials> {
    let mut sys = System::new().ok()?;
    // Names only first (cheap), then the command line of the client alone.
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let pids: Vec<_> = sys
        .processes()
        .iter()
        .filter(|(_, p)| is_client_ux(&p.name().to_string_lossy()))
        .map(|(pid, _)| *pid)
        .collect();
    if pids.is_empty() {
        return None;
    }
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        false,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    credentials_from_processes(pids.iter().filter_map(|pid| {
        let p = sys.process(*pid)?;
        Some((
            p.name().to_string_lossy().into_owned(),
            p.cmd()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
        ))
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn proc(name: &str, args: &[&str]) -> (String, Vec<String>) {
        (
            name.to_string(),
            args.iter().map(ToString::to_string).collect(),
        )
    }

    #[test]
    fn only_the_client_ui_process_counts() {
        assert!(is_client_ux("LeagueClientUx.exe"));
        assert!(is_client_ux("leagueclientux.EXE"));
        assert!(is_client_ux("LeagueClientUx"));
        assert!(!is_client_ux("LeagueClientUxRender.exe"));
        assert!(!is_client_ux("LeagueClient.exe"));
        assert!(!is_client_ux(".exe"));
        assert!(!is_client_ux(""));
    }

    #[test]
    fn reads_port_and_token_from_the_client_command_line() {
        let c = credentials_from_processes([
            proc(
                "LeagueClientUxRender.exe",
                &["--app-port=1", "--remoting-auth-token=render"],
            ),
            proc("explorer.exe", &[]),
            proc(
                "LeagueClientUx.exe",
                &[
                    "D:/Games/Riot/LeagueClientUx.exe",
                    "--app-port=61234",
                    "--remoting-auth-token=tok",
                ],
            ),
        ])
        .unwrap();
        assert_eq!((c.port, c.password.as_str()), (61234, "tok"));
        assert!(
            credentials_from_processes([proc("LeagueClientUx.exe", &["--app-port=1"])]).is_none()
        );
        assert!(credentials_from_processes(Vec::new()).is_none());
    }

    /// Smoke test against this machine's real process list: never panics, and
    /// finds nothing unless the League client is running.
    #[test]
    fn scanning_running_processes_does_not_fail() {
        let _ = running_client_credentials();
    }
}
