//! Web addresses the window opens in the desktop's browser.

use std::process::{Command, Stdio};

/// Opens a web address with the desktop's default program.
pub fn in_browser(url: &str) {
    if !is_web_address(url) {
        return;
    }
    let mut command = opener(url);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Only plain web addresses are opened; anything else could start a program.
fn is_web_address(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(|c| c.is_control() || c == '"')
}

/// The desktop's own opener: `xdg-open` on Linux and the BSDs. On Windows the shell's URL
/// handler, called without `cmd.exe`, which would read `&` in an address as a second command.
fn opener(url: &str) -> Command {
    if cfg!(windows) {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler").arg(url);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_opened() {
        assert!(is_web_address("https://example.org/a?b=1&c=2"));
        assert!(is_web_address("http://127.0.0.1:7878/"));
        assert!(!is_web_address("file:///etc/passwd"));
        assert!(!is_web_address("javascript:alert(1)"));
        assert!(!is_web_address("https://x.org/\nrm"));
        assert!(!is_web_address("https://x.org/\" evil"));
    }

    #[test]
    fn the_address_is_one_argument() {
        let command = opener("https://example.org/a?b=1&c=2");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args.last().and_then(|a| a.to_str()),
            Some("https://example.org/a?b=1&c=2")
        );
    }
}
