//! Window settings kept between runs in `$XDG_CONFIG_HOME/fluxtuber/studio.json`. No secrets
//! live here: the bot token goes straight to the server.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Address of a `fluxtuber` program started with its default options.
pub const DEFAULT_SERVER: &str = "http://127.0.0.1:7878";

/// Colours of the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Dark, the default.
    #[default]
    Dark,
    /// Light.
    Light,
}

/// "Просто" shows guided steps; "Вручну" shows every setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Guided steps for beginners.
    #[default]
    Simple,
    /// Every setting.
    Manual,
}

/// How the streamer streams, which decides the steps on the start page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// With friends in a Fluxer voice channel: the bot hears who talks.
    #[default]
    Fluxer,
    /// Alone, without Fluxer: the microphone in the program or the page in the browser hears
    /// the streamer.
    Solo,
    /// With friends in the room, without a Fluxer voice channel: everyone's own microphone.
    Room,
}

/// What the window remembers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    /// "uk" or "en"; `None` follows the system.
    #[serde(default)]
    pub language: Option<String>,
    /// Window colours.
    #[serde(default)]
    pub theme: ThemeChoice,
    /// Simple or manual.
    #[serde(default)]
    pub mode: Mode,
    /// Where the `fluxtuber` program answers.
    #[serde(default = "default_server")]
    pub server: String,
    /// The streamer copied the OBS link at least once.
    #[serde(default)]
    pub obs_link_copied: bool,
    /// The scene layout the copied OBS link uses (`layout=…`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obs_layout: Option<String>,
    /// Choices that go into the OBS link.
    #[serde(default)]
    pub obs: ObsOptions,
    /// How the streamer streams.
    #[serde(default)]
    pub way: Way,
    /// The pult's key combinations.
    #[serde(default)]
    pub keys: crate::deck::Keys,
    /// Combinations with Ctrl, Alt, Super or their own keys work while another window is in
    /// front, where the desktop allows it (X11).
    #[serde(default = "yes")]
    pub keys_everywhere: bool,
    /// On Wayland: the combinations are offered to the desktop's portal, which asks the
    /// streamer first. Off until switched on, so no dialog comes unasked.
    #[serde(default)]
    pub keys_portal: bool,
    /// Gamepad buttons and MIDI pads work the pult's tiles too. Off until switched on, as a
    /// MIDI device read here is one other programs can not open at the same time.
    #[serde(default)]
    pub controllers: bool,
}

fn yes() -> bool {
    true
}

/// Choices that go into the OBS link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObsOptions {
    /// Show everyone on the list, also people outside the voice channel (`all=1`).
    #[serde(default)]
    pub everyone: bool,
    /// Mark people who muted their microphone or turned sound off (`marks=1`).
    #[serde(default)]
    pub marks: bool,
    /// Leave out the Fluxer profile picture of people who are not on the list (`pictures=0`).
    #[serde(default)]
    pub no_pictures: bool,
    /// No effect sounds on this overlay (`sound=0`).
    #[serde(default)]
    pub no_sound: bool,
    /// Effect sounds quieter than they are made, in percent (`volume=0.5`); `None` is 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_pct: Option<u8>,
    /// Each person's name under their avatar (`labels=1`).
    #[serde(default)]
    pub labels: bool,
    /// Where the row of avatars stands at the bottom of the scene (`align=left|right`).
    #[serde(default)]
    pub align: Align,
    /// How pictures swap when someone talks or blinks (`fade=…`).
    #[serde(default)]
    pub fade: Fade,
    /// How animated pictures play (`gif=restart|once`).
    #[serde(default)]
    pub gif: Gif,
    /// Whose people the scene shows when the room is linked with others (`room=…`).
    #[serde(default)]
    pub room: RoomShown,
}

/// Whose people an OBS scene shows when the room is linked with other rooms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomShown {
    /// This room's and the linked rooms'.
    #[default]
    All,
    /// Only this room's own.
    Local,
    /// Only people from linked rooms.
    Linked,
}

impl RoomShown {
    pub const ALL: [RoomShown; 3] = [RoomShown::All, RoomShown::Local, RoomShown::Linked];

    /// The value in the overlay link; `None` for the overlay's own default.
    pub fn query(self) -> Option<&'static str> {
        match self {
            RoomShown::All => None,
            RoomShown::Local => Some("local"),
            RoomShown::Linked => Some("linked"),
        }
    }
}

/// How animated GIF, WebP and APNG pictures play in the overlay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gif {
    /// Round and round, as the browser plays them.
    #[default]
    Loop,
    /// From the first frame each time the picture appears.
    Restart,
    /// From the first frame each time, once, then still on the last frame.
    Once,
}

impl Gif {
    pub const ALL: [Gif; 3] = [Gif::Loop, Gif::Restart, Gif::Once];

    /// The value in the overlay link; `None` for the overlay's own default.
    pub fn query(self) -> Option<&'static str> {
        match self {
            Gif::Loop => None,
            Gif::Restart => Some("restart"),
            Gif::Once => Some("once"),
        }
    }
}

/// How an avatar's pictures swap when someone talks, blinks or changes expression.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fade {
    /// At once, like a drawn PNGTuber.
    #[default]
    Off,
    Quick,
    Soft,
    Slow,
}

impl Fade {
    pub const ALL: [Fade; 4] = [Fade::Off, Fade::Quick, Fade::Soft, Fade::Slow];

    /// The cross-fade in milliseconds for the overlay link; `None` swaps at once.
    pub fn ms(self) -> Option<u16> {
        match self {
            Fade::Off => None,
            Fade::Quick => Some(80),
            Fade::Soft => Some(150),
            Fade::Slow => Some(300),
        }
    }
}

/// Where the row of avatars stands at the bottom of the OBS scene.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Centre,
    Right,
}

impl Align {
    pub const ALL: [Align; 3] = [Align::Left, Align::Centre, Align::Right];

    /// The value in the overlay link; `None` for the overlay's own default.
    pub fn query(self) -> Option<&'static str> {
        match self {
            Align::Left => Some("left"),
            Align::Centre => None,
            Align::Right => Some("right"),
        }
    }
}

fn default_server() -> String {
    DEFAULT_SERVER.to_owned()
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: None,
            theme: ThemeChoice::default(),
            mode: Mode::default(),
            server: default_server(),
            obs_link_copied: false,
            obs_layout: None,
            obs: ObsOptions::default(),
            way: Way::default(),
            keys: crate::deck::Keys::default(),
            keys_everywhere: true,
            keys_portal: false,
            controllers: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    // On Windows the user's roaming application data.
    #[cfg(windows)]
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        return Some(roaming.join("FluxTuber").join("studio.json"));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("fluxtuber").join("studio.json"))
}

impl Prefs {
    /// Reads the saved settings; anything unreadable gives the defaults.
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Saves the settings; a failure only loses them for the next run.
    pub fn save(&self) {
        let Some(path) = path() else { return };
        let Ok(text) = serde_json::to_vec_pretty(self) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}
