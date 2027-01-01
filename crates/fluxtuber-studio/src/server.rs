//! Finds the `fluxtuber` program or starts it. It runs as its own process in its own process
//! group, so closing this window (or Ctrl+C in a terminal) never stops the overlay on stream.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::api::{ApiError, Client};

/// How the window found the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// It was already running.
    Running,
    /// The window started it.
    Started,
}

/// How long a freshly started server may take to answer.
const START_WAIT: Duration = Duration::from_secs(10);

/// The `host:port` to listen on for a local base address, or `None` for a server elsewhere,
/// which the window must not try to start.
pub fn local_listen_address(base: &str) -> Option<String> {
    let rest = base.strip_prefix("http://")?;
    let host_port = rest.split('/').next()?;
    let (host, port) = host_port.rsplit_once(':')?;
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return None;
    }
    let port: u16 = port.parse().ok()?;
    let host = if host == "localhost" {
        "127.0.0.1"
    } else {
        host
    };
    Some(format!("{host}:{port}"))
}

/// The server program: next to this one first (installed together), else from `PATH`.
fn program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent().map(|dir| {
                dir.join("fluxtuber")
                    .with_extension(std::env::consts::EXE_EXTENSION)
            })
        })
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("fluxtuber"))
}

/// Makes sure a server answers at the client's address, starting one if needed.
pub async fn ensure(client: Client) -> Result<Found, ApiError> {
    if client.health().await.is_ok() {
        return Ok(Found::Running);
    }
    let Some(listen) = local_listen_address(client.base()) else {
        return Err(ApiError {
            code: "offline".into(),
            detail: client.base().to_owned(),
        });
    };
    start(&listen).map_err(|e| ApiError {
        code: "cannot_start".into(),
        detail: e.to_string(),
    })?;
    let deadline = tokio::time::Instant::now() + START_WAIT;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if client.health().await.is_ok() {
            return Ok(Found::Started);
        }
    }
    Err(ApiError {
        code: "start_timeout".into(),
        detail: listen,
    })
}

fn start(listen: &str) -> std::io::Result<()> {
    let mut command = Command::new(program());
    command
        .args(["--listen", listen])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group: signals sent to the window's group do not reach it.
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Its own process group, as on Linux, and no console window of its own.
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    // Reap it if it ever exits while the window is open, so no zombie is left behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_only_local_servers() {
        assert_eq!(
            local_listen_address("http://127.0.0.1:7878").as_deref(),
            Some("127.0.0.1:7878")
        );
        assert_eq!(
            local_listen_address("http://localhost:9000/").as_deref(),
            Some("127.0.0.1:9000")
        );
        assert_eq!(local_listen_address("https://127.0.0.1:7878"), None);
        assert_eq!(local_listen_address("http://192.168.1.10:7878"), None);
        assert_eq!(local_listen_address("http://example.com:7878"), None);
    }
}
