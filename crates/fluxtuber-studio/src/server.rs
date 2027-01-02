//! Finds the `fluxtuber` program or starts it. It runs as its own process in its own process
//! group, so closing this window (or Ctrl+C in a terminal) never stops the overlay on stream.

use std::io::Read as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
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
    let exited = start(&listen).map_err(|e| ApiError {
        code: "cannot_start".into(),
        detail: e.to_string(),
    })?;
    let deadline = tokio::time::Instant::now() + START_WAIT;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if client.health().await.is_ok() {
            return Ok(Found::Started);
        }
        // It stopped at once: say why, rather than wait the whole time.
        if let Ok(said) = exited.try_recv() {
            return Err(why_it_stopped(&said, &listen));
        }
    }
    Err(ApiError {
        code: "start_timeout".into(),
        detail: listen,
    })
}

/// What the server said before it stopped, turned into what the window shows: another program
/// on the port is the usual case, and has its own message.
fn why_it_stopped(said: &str, listen: &str) -> ApiError {
    let plain = without_colours(said);
    if plain.contains("cannot listen on") {
        return ApiError {
            code: "port_taken".into(),
            detail: listen.to_owned(),
        };
    }
    let last = plain
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    // The log line starts with the time, the level and the program's name.
    let reason = last.split_once("fluxtuber: ").map_or(last, |(_, r)| r);
    ApiError {
        code: "server_stopped".into(),
        detail: reason.to_owned(),
    }
}

/// Takes out the terminal colour codes a log line may carry.
fn without_colours(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Starts the server. The receiver gets the end of its log if it stops while the window runs;
/// nothing while it runs.
fn start(listen: &str) -> std::io::Result<mpsc::Receiver<String>> {
    let mut command = Command::new(program());
    command
        .args(["--listen", listen])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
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
    // Its log goes to standard output.
    let mut errors = child.stdout.take();
    let (tell, exited) = mpsc::channel();
    // Reads its log (keeping the last 4 KiB, so the pipe never fills) and reaps it if it ever
    // exits while the window is open, so no zombie is left behind.
    std::thread::spawn(move || {
        let mut said = Vec::new();
        if let Some(errors) = errors.as_mut() {
            let mut chunk = [0_u8; 1024];
            while let Ok(n) = errors.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                said.extend_from_slice(&chunk[..n]);
                if said.len() > 4096 {
                    said.drain(..said.len() - 4096);
                }
            }
        }
        let _ = child.wait();
        let _ = tell.send(String::from_utf8_lossy(&said).into_owned());
    });
    Ok(exited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_the_server_stopped() {
        let taken = "\u{1b}[2m2027-01-02T15:58:04Z\u{1b}[0m \u{1b}[31mERROR\u{1b}[0m \u{1b}[2mfluxtuber\u{1b}[0m\u{1b}[2m:\u{1b}[0m cannot listen on 127.0.0.1:7878: Address already in use (os error 98)\n";
        let e = why_it_stopped(taken, "127.0.0.1:7878");
        assert_eq!(
            (e.code.as_str(), e.detail.as_str()),
            ("port_taken", "127.0.0.1:7878")
        );
        let other = "2027-01-02T15:58:04Z ERROR fluxtuber: cannot read the instance key: denied\n";
        let e = why_it_stopped(other, "127.0.0.1:7878");
        assert_eq!(
            (e.code.as_str(), e.detail.as_str()),
            ("server_stopped", "cannot read the instance key: denied")
        );
    }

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
