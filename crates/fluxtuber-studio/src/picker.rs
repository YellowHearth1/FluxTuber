//! The desktop's own "open file" and "save file" windows, through `zenity` (GNOME and most
//! others) or `kdialog` (KDE Plasma) when one of them is installed. Both work on Wayland and
//! X11. On Windows the system's own windows are shown by PowerShell, which every Windows has.
//! No library is linked for this: the window works without any of them, through a path field,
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
    /// Windows' own file windows, through `powershell.exe`.
    Windows,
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
        if cfg!(windows) {
            return on_path(Self::Windows.program()).then_some(Self::Windows);
        }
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
            Self::Windows => "powershell.exe",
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
            Self::Windows => {
                windows_dialog(&mut cmd, title);
                cmd.env("FT_PICK_FILTER", windows_filter(patterns));
                cmd.env("FT_PICK_MANY", if many { "1" } else { "0" });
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
            Self::Windows => {
                windows_dialog(&mut cmd, title);
                cmd.env("FT_PICK_SAVE", "1");
                cmd.env("FT_PICK_NAME", suggested);
            }
        }
        lines(&mut cmd).into_iter().next().map(PathBuf::from)
    }
}

/// What PowerShell runs to show Windows' own file window. Everything that changes comes in
/// environment variables, never in the script, so no title or file name can change what runs.
const WINDOWS_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
if ($env:FT_PICK_SAVE -eq '1') {
  $d = New-Object System.Windows.Forms.SaveFileDialog
  $d.FileName = $env:FT_PICK_NAME
  $d.OverwritePrompt = $true
} else {
  $d = New-Object System.Windows.Forms.OpenFileDialog
  $d.Multiselect = ($env:FT_PICK_MANY -eq '1')
  $d.Filter = $env:FT_PICK_FILTER
}
$d.Title = $env:FT_PICK_TITLE
if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  if ($env:FT_PICK_SAVE -eq '1') { $d.FileName } else { $d.FileNames }
}
"#;

/// PowerShell with [`WINDOWS_SCRIPT`] as an encoded command: that runs whatever the computer's
/// script policy, and needs no quoting. Windows Forms want a single-threaded apartment.
fn windows_dialog(cmd: &mut Command, title: &str) {
    cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-EncodedCommand"]);
    cmd.arg(encoded_command(WINDOWS_SCRIPT));
    cmd.env("FT_PICK_TITLE", title);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // No console window flashes up behind the file window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

/// A Windows file window's filter: the patterns as their own label, like
/// `*.png;*.gif|*.png;*.gif`.
fn windows_filter(patterns: &[&str]) -> String {
    let joined = patterns.join(";");
    format!("{joined}|{joined}")
}

/// What `-EncodedCommand` takes: the script as UTF-16, little end first, in base64.
fn encoded_command(script: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if i <= chunk.len() {
                char::from(ALPHABET[(n >> shift) as usize & 63])
            } else {
                '='
            });
        }
    }
    out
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
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map_or_else(|| PathBuf::from("/"), PathBuf::from)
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

/// On Windows a program is any file by its name; only `powershell.exe` is looked for there.
#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_encoded_command_is_utf16_base64() {
        // What PowerShell's documentation gives for `dir "c:\program files" `.
        assert_eq!(
            encoded_command("dir \"c:\\program files\" "),
            "ZABpAHIAIAAiAGMAOgBcAHAAcgBvAGcAcgBhAG0AIABmAGkAbABlAHMAIgAgAA=="
        );
        assert_eq!(encoded_command("a"), "YQA=");
        assert_eq!(encoded_command("ab"), "YQBiAA==");
        assert_eq!(encoded_command("abc"), "YQBiAGMA");
        assert_eq!(encoded_command("ї"), "VwQ=");
    }

    #[test]
    fn the_windows_filter_names_its_patterns() {
        assert_eq!(
            windows_filter(&PICTURES),
            "*.png;*.gif;*.webp|*.png;*.gif;*.webp"
        );
    }

    #[test]
    fn nothing_the_person_types_goes_into_the_script() {
        for name in [
            "FT_PICK_TITLE",
            "FT_PICK_FILTER",
            "FT_PICK_MANY",
            "FT_PICK_SAVE",
            "FT_PICK_NAME",
        ] {
            assert!(WINDOWS_SCRIPT.contains(&format!("$env:{name}")), "{name}");
        }
        assert!(!WINDOWS_SCRIPT.contains("Invoke-Expression"));
    }
}
