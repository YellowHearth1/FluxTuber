//! Starting FluxTuber at login through the XDG autostart folder.
//!
//! Every common Linux desktop (KDE Plasma, GNOME, Xfce, LXQt, Cinnamon, MATE, Budgie) starts the
//! programs listed as `.desktop` files in `$XDG_CONFIG_HOME/autostart` when the user logs in.
//! That works whatever init system the computer uses (dinit, OpenRC, runit, s6 or systemd), which
//! matters on Artix. Rules: freedesktop.org Desktop Application Autostart Specification 0.5 and
//! Desktop Entry Specification 1.5 (RESEARCH §6).

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::Args;

/// File name inside the autostart folder.
pub const FILE_NAME: &str = "fluxtuber.desktop";

/// Line that marks a file as written by FluxTuber, so `off` never removes a file the user wrote.
const MARKER: &str = "X-FluxTuber-Autostart=1";

/// Set in the container image; autostart makes no sense inside a container.
pub const CONTAINER_ENV: &str = "FLUXTUBER_IN_CONTAINER";

/// Characters that force an `Exec` argument into double quotes (Desktop Entry Spec, "The Exec
/// key").
const RESERVED: &[char] = &[
    ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')',
    '`',
];

/// Characters escaped with a backslash inside a quoted `Exec` argument.
const ESCAPED_IN_QUOTES: &[char] = &['"', '`', '$', '\\'];

/// Linux adds this to `/proc/self/exe` when the program file was replaced while running, for
/// example by a package upgrade. The new file at the old path is the one to start next time.
const DELETED_SUFFIX: &str = " (deleted)";

/// Why autostart can not be offered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    /// Running in a container; the container engine starts it instead.
    Container,
    /// Neither `XDG_CONFIG_HOME` nor `HOME` is set.
    NoHome,
    /// The program or data folder path can not be written into a `.desktop` file.
    Path,
    /// Not a desktop that reads the XDG autostart folder: on Windows a file there would be
    /// written and never read.
    NotHere,
}

/// What the autostart folder holds right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Status {
    /// A `fluxtuber.desktop` file is there.
    pub on: bool,
    /// FluxTuber wrote it (so `off` may remove it).
    pub ours: bool,
    /// It starts this program with these options. False after the program was moved or the
    /// options changed; turning autostart on again fixes it.
    pub current: bool,
}

/// Errors while changing the autostart file.
#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    /// The file was written by someone else; it is left alone.
    #[error("{0} was not written by FluxTuber; remove it by hand if you want")]
    NotOurs(PathBuf),
    /// Reading or writing failed.
    #[error("{path}: {source}")]
    Io {
        /// File or folder involved.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
}

/// The autostart file for one way of starting FluxTuber.
#[derive(Debug, Clone)]
pub struct Autostart {
    file: PathBuf,
    command: Vec<String>,
}

impl Autostart {
    /// Autostart for this very program with the given options, or why it is not possible.
    pub fn for_this_program(args: &Args) -> Result<Self, Unavailable> {
        if std::env::var_os(CONTAINER_ENV).is_some() {
            return Err(Unavailable::Container);
        }
        if cfg!(windows) {
            return Err(Unavailable::NotHere);
        }
        let folder = config_home().ok_or(Unavailable::NoHome)?.join("autostart");
        let program = std::env::current_exe().map_err(|_| Unavailable::Path)?;
        let program = program.to_str().ok_or(Unavailable::Path)?;
        let program = program.strip_suffix(DELETED_SUFFIX).unwrap_or(program);
        let data_dir =
            std::path::absolute(args.resolved_data_dir()).map_err(|_| Unavailable::Path)?;
        let mut command = vec![
            program.to_owned(),
            "--listen".to_owned(),
            args.listen.to_string(),
            "--data-dir".to_owned(),
            data_dir.to_str().ok_or(Unavailable::Path)?.to_owned(),
        ];
        if let Some(host) = &args.public_host {
            command.extend(["--public-host".to_owned(), host.clone()]);
        }
        if let Some(door) = args.public_listen {
            command.extend(["--public-listen".to_owned(), door.to_string()]);
        }
        if let Some(proxy) = args.trusted_proxy {
            command.extend(["--trusted-proxy".to_owned(), proxy.to_string()]);
        }
        Self::new(folder.join(FILE_NAME), command)
    }

    /// Autostart that writes `file` and starts `command` (program first).
    pub fn new(file: PathBuf, command: Vec<String>) -> Result<Self, Unavailable> {
        if command.is_empty() || command.iter().any(|a| exec_arg(a).is_none()) {
            return Err(Unavailable::Path);
        }
        Ok(Self { file, command })
    }

    /// Path of the `.desktop` file.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// What the folder holds now. A file that can not be read counts as missing.
    pub fn status(&self) -> Status {
        match std::fs::read_to_string(&self.file) {
            Ok(text) => Status {
                on: true,
                ours: text.lines().any(|l| l.trim() == MARKER),
                current: text == self.entry(),
            },
            Err(_) => Status {
                on: self.file.exists(),
                ours: false,
                current: false,
            },
        }
    }

    /// Writes the file (replacing an older FluxTuber one).
    pub fn enable(&self) -> Result<Status, AutostartError> {
        let status = self.status();
        if status.on && !status.ours {
            return Err(AutostartError::NotOurs(self.file.clone()));
        }
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| AutostartError::Io { path, source }
        };
        let folder = self.file.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).map_err(io(folder))?;
        // Written under a name desktops ignore, then renamed, so a half-written file is never
        // started.
        let temp = folder.join(format!(".{FILE_NAME}.tmp"));
        std::fs::write(&temp, self.entry()).map_err(io(&temp))?;
        std::fs::rename(&temp, &self.file).map_err(io(&self.file))?;
        Ok(self.status())
    }

    /// Removes the file if FluxTuber wrote it.
    pub fn disable(&self) -> Result<Status, AutostartError> {
        let status = self.status();
        if !status.on {
            return Ok(status);
        }
        if !status.ours {
            return Err(AutostartError::NotOurs(self.file.clone()));
        }
        std::fs::remove_file(&self.file).map_err(|source| AutostartError::Io {
            path: self.file.clone(),
            source,
        })?;
        Ok(self.status())
    }

    /// The whole `.desktop` file.
    pub fn entry(&self) -> String {
        let exec: Vec<String> = self.command.iter().filter_map(|a| exec_arg(a)).collect();
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Version=1.5\n\
             Name=FluxTuber\n\
             Comment=Self-hosted PNGTuber suite\n\
             Comment[uk]=Селфхост-програма для PNGTubing\n\
             Exec={}\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n\
             {MARKER}\n",
            exec.join(" ")
        )
    }
}

/// `$XDG_CONFIG_HOME`, or `~/.config` when it is unset or not absolute (Base Directory Spec).
fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

/// One argument as written after `Exec=`, or `None` if it can not be written safely: control
/// characters, or a `%` in an argument that needs quotes (the spec leaves `%%` inside quotes
/// undefined, so desktops may read it differently).
pub fn exec_arg(arg: &str) -> Option<String> {
    let needs_quotes = arg.is_empty() || arg.contains(RESERVED);
    if arg.chars().any(char::is_control) || (needs_quotes && arg.contains('%')) {
        return None;
    }
    let quoted = if needs_quotes {
        let mut out = String::from("\"");
        for c in arg.chars() {
            if ESCAPED_IN_QUOTES.contains(&c) {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    } else {
        arg.to_owned()
    };
    // `%` starts a field code; the value is then a string, where a backslash is written twice.
    Some(quoted.replace('%', "%%").replace('\\', "\\\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads an `Exec` value back the way the spec describes, written separately from
    /// [`exec_arg`]: undo the string escapes, then split on unquoted spaces.
    fn parse_exec(value: &str) -> Vec<String> {
        let mut unescaped = String::new();
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next().expect("escape") {
                    's' => unescaped.push(' '),
                    'n' => unescaped.push('\n'),
                    't' => unescaped.push('\t'),
                    'r' => unescaped.push('\r'),
                    other => unescaped.push(other),
                }
            } else {
                unescaped.push(c);
            }
        }
        let mut args = Vec::new();
        let mut current: Option<String> = None;
        let mut chars = unescaped.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                ' ' => args.extend(current.take()),
                '"' => {
                    let arg = current.get_or_insert_with(String::new);
                    loop {
                        match chars.next().expect("closing quote") {
                            '"' => break,
                            '\\' => arg.push(chars.next().expect("escaped")),
                            other => arg.push(other),
                        }
                    }
                }
                '%' => {
                    assert_eq!(chars.next(), Some('%'), "only %% is used");
                    current.get_or_insert_with(String::new).push('%');
                }
                other => current.get_or_insert_with(String::new).push(other),
            }
        }
        args.extend(current);
        args
    }

    #[test]
    fn exec_arguments_follow_the_spec() {
        assert_eq!(
            exec_arg("/usr/bin/fluxtuber").as_deref(),
            Some("/usr/bin/fluxtuber")
        );
        assert_eq!(exec_arg("a b").as_deref(), Some("\"a b\""));
        assert_eq!(exec_arg("").as_deref(), Some("\"\""));
        assert_eq!(exec_arg("100%").as_deref(), Some("100%%"));
        // A quote inside quotes is \" and the backslash is doubled at the string level.
        assert_eq!(exec_arg("say \"hi\"").as_deref(), Some(r#""say \\"hi\\"""#));
        // A literal backslash needs four.
        assert_eq!(exec_arg(r"a\b").as_deref(), Some(r#""a\\\\b""#));
        assert_eq!(exec_arg("line\nbreak"), None);
        assert_eq!(exec_arg("50% off"), None);
    }

    #[test]
    fn exec_line_reads_back() {
        let command = [
            "/home/Оля/my apps/fluxtuber",
            "--listen",
            "127.0.0.1:7878",
            "--data-dir",
            r#"/home/Оля/$weird `name` "x" \y ~#;"#,
            "100%",
        ];
        let line: Vec<String> = command.iter().filter_map(|a| exec_arg(a)).collect();
        assert_eq!(parse_exec(&line.join(" ")), command);
    }

    #[test]
    fn on_off_and_foreign_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("autostart").join(FILE_NAME);
        let command = vec!["/opt/flux tuber".to_owned(), "--listen".to_owned()];
        let auto = Autostart::new(file.clone(), command).expect("autostart");
        assert_eq!(
            auto.status(),
            Status {
                on: false,
                ours: false,
                current: false
            }
        );
        let on = auto.enable().expect("enable");
        assert!(on.on && on.ours && on.current);
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(text.contains("Exec=\"/opt/flux tuber\" --listen\n"));
        assert!(
            !dir.path()
                .join("autostart")
                .join(".fluxtuber.desktop.tmp")
                .exists()
        );

        let other =
            Autostart::new(file.clone(), vec!["/usr/bin/fluxtuber".to_owned()]).expect("autostart");
        assert!(!other.status().current);
        assert!(other.enable().expect("replace").current);
        assert!(!other.disable().expect("disable").on);
        assert!(!other.disable().expect("already off").on);

        std::fs::write(&file, "[Desktop Entry]\nExec=mine\n").expect("write");
        assert!(matches!(other.enable(), Err(AutostartError::NotOurs(_))));
        assert!(matches!(other.disable(), Err(AutostartError::NotOurs(_))));
        assert!(file.exists());
    }

    #[test]
    fn control_characters_make_it_unavailable() {
        let bad = vec!["/usr/bin/fluxtuber".to_owned(), "a\u{7}".to_owned()];
        assert!(matches!(
            Autostart::new(PathBuf::from("x"), bad),
            Err(Unavailable::Path)
        ));
        assert!(Autostart::new(PathBuf::from("x"), Vec::new()).is_err());
    }
}
