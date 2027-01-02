//! «Перевірити цей комп'ютер» on the settings page: what works on this computer for streaming,
//! line by line, and a short report to copy. The report names no person, address, token or
//! device, only what kind of thing works, so it can be pasted anywhere.

use iced::Task;

use super::{App, Message};
use crate::api::{Client, FaceView, Link, Snapshot};
use crate::i18n::t;
use crate::widgets::Tone;

/// What the checkup found beyond the snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// The server's version, when it answers.
    pub server: Option<String>,
    /// `x11`, `wayland`, or empty when the session does not say.
    pub session: String,
    /// The desktop's own name, like KDE or Hyprland.
    pub desktop: String,
    /// An X server takes the pult's keys.
    pub x11: bool,
    /// The GlobalShortcuts portal's version.
    pub portal: Option<u32>,
    pub face: Option<FaceView>,
    /// Cameras the server finds; `None` when it could not look.
    pub cameras: Option<usize>,
    /// The page for OBS opens.
    pub overlay: bool,
    /// Gamepads and MIDI controllers plugged in.
    pub pads: usize,
    pub midi: usize,
}

/// One line of the checkup: what was looked at, how it went, and in a few words.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub what: String,
    pub tone: Tone,
    pub text: String,
}

/// The checkup's state on the settings page.
#[derive(Debug, Default)]
pub struct Checkup {
    pub running: bool,
    pub found: Option<Found>,
}

#[derive(Debug, Clone)]
pub enum CheckupMsg {
    Run,
    Found(Box<Found>),
    Copy,
}

/// Looks at everything that needs asking.
pub async fn look(client: Client) -> Found {
    let session = session_kind();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let x11 =
        std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) && x11rb::connect(None).is_ok();
    let found = crate::controllers::devices();
    let count = |k| found.iter().filter(|(_, kind)| *kind == k).count();
    let (pads, midi) = (
        count(crate::controllers::Kind::Pad),
        count(crate::controllers::Kind::Midi),
    );
    let (server, portal, face, cameras, overlay) = futures_util::join!(
        client.health(),
        crate::portal_keys::version(),
        client.clone().face(),
        client.clone().camera_count(),
        client.clone().overlay_opens(),
    );
    Found {
        server: server.ok(),
        session,
        desktop,
        x11,
        portal,
        face: face.ok(),
        cameras: cameras.ok(),
        overlay,
        pads,
        midi,
    }
}

fn session_kind() -> String {
    if cfg!(windows) {
        return "windows".into();
    }
    let said = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if said == "x11" || said == "wayland" {
        return said;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()) {
        "wayland".into()
    } else if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
        "x11".into()
    } else {
        String::new()
    }
}

fn line(what: String, tone: Tone, text: String) -> Line {
    Line { what, tone, text }
}

/// The lines to show, from what was found and the window's last snapshot.
pub fn lines(found: &Found, data: Option<&Snapshot>) -> Vec<Line> {
    let mut out = Vec::new();
    out.push(match &found.server {
        Some(v) => line(
            t!("pc-server"),
            Tone::Good,
            t!("pc-server-ok", version = v.clone()),
        ),
        None => line(t!("pc-server"), Tone::Bad, t!("pc-server-off")),
    });
    let name = match found.session.as_str() {
        "x11" => "X11".to_owned(),
        "wayland" => "Wayland".to_owned(),
        "windows" => "Windows".to_owned(),
        _ => t!("pc-session-unknown"),
    };
    let session = if found.desktop.is_empty() {
        name
    } else {
        format!("{name} ({})", found.desktop)
    };
    out.push(line(t!("pc-session"), Tone::Quiet, session));
    out.push(keys(found));
    out.push(match (found.pads, found.midi) {
        (0, 0) => line(t!("pc-controllers"), Tone::Quiet, t!("pc-controllers-none")),
        (pads, midi) => line(
            t!("pc-controllers"),
            Tone::Good,
            t!("pc-controllers-ok", pads = pads, midi = midi),
        ),
    });
    if found.server.is_none() {
        return out;
    }
    out.push(line(
        t!("pc-obs"),
        if found.overlay { Tone::Good } else { Tone::Bad },
        if found.overlay {
            t!("pc-obs-ok")
        } else {
            t!("pc-obs-off")
        },
    ));
    if let Some(data) = data {
        out.push(mic(data));
        out.push(fluxer(data));
        out.push(key_link(data));
    }
    out.extend(camera(found));
    out
}

fn keys(found: &Found) -> Line {
    let what = t!("pc-keys");
    if found.session == "wayland" {
        return match found.portal {
            Some(v) => line(what, Tone::Good, t!("pc-keys-portal", version = v)),
            None => line(what, Tone::Wait, t!("pc-keys-no-portal")),
        };
    }
    if found.session == "windows" {
        return line(what, Tone::Good, t!("pc-keys-windows"));
    }
    if found.x11 {
        line(what, Tone::Good, t!("pc-keys-x11"))
    } else {
        line(what, Tone::Wait, t!("pc-keys-none"))
    }
}

fn mic(data: &Snapshot) -> Line {
    let what = t!("pc-mic");
    let m = &data.local_mic;
    if !m.available {
        return line(what, Tone::Quiet, t!("pc-mic-not-built"));
    }
    if let Some(e) = &m.status.error {
        return line(what, Tone::Bad, t!("pc-mic-error", detail = e.clone()));
    }
    match m.devices.len() {
        0 => line(what, Tone::Bad, t!("pc-mic-none")),
        n => line(what, Tone::Good, t!("pc-mic-ok", n = n)),
    }
}

fn fluxer(data: &Snapshot) -> Line {
    let what = t!("pc-fluxer");
    if !data.fluxer.has_token {
        return line(what, Tone::Quiet, t!("pc-fluxer-no-token"));
    }
    match &data.fluxer.bot.link {
        Link::Connected { .. } => line(what, Tone::Good, t!("pc-fluxer-ok")),
        Link::Connecting if data.fluxer.bot.unreachable => {
            line(what, Tone::Wait, t!("pc-fluxer-unreachable"))
        }
        Link::Connecting | Link::Pairing { .. } => {
            line(what, Tone::Wait, t!("pc-fluxer-connecting"))
        }
        Link::NeedsSetup { .. } | Link::Off => line(what, Tone::Bad, t!("pc-fluxer-off")),
    }
}

fn key_link(data: &Snapshot) -> Line {
    let what = t!("pc-key-link");
    let s = &data.collab.p2p.status;
    match (s.running, s.relay.is_some(), s.relay_connected) {
        (false, ..) => line(what, Tone::Quiet, t!("pc-key-link-off")),
        (true, true, false) => line(what, Tone::Wait, t!("pc-key-link-no-relay")),
        (true, ..) => line(what, Tone::Good, t!("pc-key-link-ok")),
    }
}

fn camera(found: &Found) -> Vec<Line> {
    let what = t!("pc-camera");
    let Some(face) = &found.face else {
        return vec![line(what, Tone::Bad, t!("pc-camera-unknown"))];
    };
    if !face.camera_built_in {
        return vec![line(what, Tone::Quiet, t!("pc-camera-not-built"))];
    }
    let cameras = match found.cameras {
        None => line(what, Tone::Bad, t!("pc-camera-unknown")),
        Some(0) => line(what, Tone::Wait, t!("pc-camera-none")),
        Some(n) => line(what, Tone::Good, t!("pc-camera-ok", n = n)),
    };
    let m = &face.models;
    let models = match (m.ready, m.gaze_ready) {
        (false, _) => line(t!("pc-models"), Tone::Wait, t!("pc-models-none")),
        (true, false) => line(t!("pc-models"), Tone::Good, t!("pc-models-no-gaze")),
        (true, true) => line(t!("pc-models"), Tone::Good, t!("pc-models-ok")),
    };
    vec![cameras, models]
}

/// The lines as text to paste: one per line, with a mark for how it went.
pub fn report(lines: &[Line]) -> String {
    let mut out = t!("pc-report-title");
    for l in lines {
        let mark = match l.tone {
            Tone::Good => "✓",
            Tone::Wait => "!",
            Tone::Bad => "✗",
            Tone::Quiet => "·",
        };
        out.push_str(&format!("\n{mark} {}: {}", l.what, l.text));
    }
    // Fluent wraps each number in marks that keep its direction; pasted, they only get in the way.
    out.replace(['\u{2068}', '\u{2069}'], "")
}

impl App {
    pub(super) fn update_checkup(&mut self, message: CheckupMsg) -> Task<Message> {
        match message {
            CheckupMsg::Run => {
                self.checkup.running = true;
                Task::perform(look(self.client.clone()), |f| {
                    Message::Checkup(CheckupMsg::Found(Box::new(f)))
                })
            }
            CheckupMsg::Found(found) => {
                self.checkup.running = false;
                self.checkup.found = Some(*found);
                Task::none()
            }
            CheckupMsg::Copy => match &self.checkup.found {
                Some(found) => {
                    self.notice = Some(t!("pc-copied"));
                    iced::clipboard::write(report(&lines(found, self.data.as_ref())))
                }
                None => Task::none(),
            },
        }
    }
}

#[cfg(test)]
mod tests;
