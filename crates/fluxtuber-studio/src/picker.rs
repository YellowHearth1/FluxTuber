//! The desktop's own "open file" and "save file" windows, through `zenity` (GNOME and most
//! others) or `kdialog` (KDE Plasma) when one of them is installed. Both work on Wayland and
//! X11. No library is linked for this: the window works without either, through a path field,
//! and on X11 files can also be dropped on it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A program that shows file windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// `zenity`.
    Zenity,
    /// `kdialog`.
    Kdialog,
}

/// Picture files the editor takes.
const PICTURES: [&str; 3] = ["*.png", "*.gif", "*.webp"];
/// Files the avatar library imports.
const AVATAR_FILES: [&str; 8] = [
    "*.fluxtuber",
    "*.pngRemix",
    "*.save",
    "*.kra",
    "*.ora",
    "*.psd",
    "*.xml",
    "*.zip",
];
/// Effect files.
const EFFECT_FILES: [&str; 1] = ["*.fluxtuber-effect"];
/// Sounds an effect may play.
const SOUNDS: [&str; 4] = ["*.ogg", "*.opus", "*.mp3", "*.wav"];

/// Whether files dropped on the window reach it. The windowing library (winit 0.30) has no
/// drag and drop on Wayland, and it picks Wayland whenever a Wayland session is running, so
/// there the window offers its buttons and the path field instead of a drop hint.
pub fn drop_works() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none_or(|d| d.is_empty())
}

impl Picker {
    /// The installed picker, looked up once per run.
    pub fn installed() -> Option<Self> {
        static FOUND: std::sync::OnceLock<Option<Picker>> = std::sync::OnceLock::new();
        *FOUND.get_or_init(Self::find)
    }

    /// The installed picker, KDE's first on Plasma, otherwise whichever is found.
    pub fn find() -> Option<Self> {
        let on_plasma = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|d| d.to_ascii_lowercase().contains("kde"));
        let order = if on_plasma {
            [Self::Kdialog, Self::Zenity]
        } else {
            [Self::Zenity, Self::Kdialog]
        };
        order.into_iter().find(|p| on_path(p.program()))
    }

    fn program(self) -> &'static str {
        match self {
            Self::Zenity => "zenity",
            Self::Kdialog => "kdialog",
        }
    }

    /// Asks for one or more pictures. An empty list means the person closed the window.
    /// Blocks until they choose, so call it off the window's thread.
    pub fn open_pictures(self, title: &str, many: bool) -> Vec<PathBuf> {
        self.open(title, &PICTURES, many)
    }

    /// Asks for one avatar file to import (`.fluxtuber`, a Remix save, a RahiTuber file).
    pub fn open_avatar_file(self, title: &str) -> Option<PathBuf> {
        self.open(title, &AVATAR_FILES, false).into_iter().next()
    }

    /// Asks for one sound file for an effect.
    pub fn open_sound(self, title: &str) -> Option<PathBuf> {
        self.open(title, &SOUNDS, false).into_iter().next()
    }

    /// Asks for one effect file (`.fluxtuber-effect`).
    pub fn open_effect_file(self, title: &str) -> Option<PathBuf> {
        self.open(title, &EFFECT_FILES, false).into_iter().next()
    }

    fn open(self, title: &str, patterns: &[&str], many: bool) -> Vec<PathBuf> {
        let mut cmd = Command::new(self.program());
        match self {
            Self::Zenity => {
                cmd.args(["--file-selection", "--title", title]);
                cmd.arg(format!("--file-filter={}", patterns.join(" ")));
                if many {
                    cmd.args(["--multiple", "--separator=\n"]);
                }
            }
            Self::Kdialog => {
                cmd.args(["--title", title, "--getopenfilename", "."]);
                cmd.arg(patterns.join(" "));
                if many {
                    cmd.args(["--multiple", "--separate-output"]);
                }
            }
        }
        lines(&mut cmd)
            .into_iter()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .collect()
    }

    /// Asks where to save a file, offering `suggested` as its name.
    pub fn save_as(self, title: &str, suggested: &str) -> Option<PathBuf> {
        let mut cmd = Command::new(self.program());
        match self {
            Self::Zenity => {
                cmd.args(["--file-selection", "--save", "--confirm-overwrite"]);
                cmd.args(["--title", title, "--filename", suggested]);
            }
            Self::Kdialog => {
                cmd.args(["--title", title, "--getsavefilename", suggested]);
            }
        }
        lines(&mut cmd).into_iter().next().map(PathBuf::from)
    }
}

/// Runs the picker and returns the lines it printed; nothing when it was closed or failed.
fn lines(cmd: &mut Command) -> Vec<String> {
    // The pickers read their arguments in the locale's encoding. With no locale set at all,
    // as under some service managers, a Ukrainian title makes zenity refuse to start.
    let unset = |name: &str| std::env::var_os(name).is_none_or(|v| v.is_empty());
    if ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().all(unset) {
        cmd.env("LC_CTYPE", "C.UTF-8");
    }
    let output = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .current_dir(home())
        .output();
    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| is_executable(&dir.join(program)))
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// zenity and kdialog are Linux desktop programs, so elsewhere none is looked for.
#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    false
}
