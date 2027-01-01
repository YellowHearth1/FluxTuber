//! Gamepads and MIDI controllers for the pult: a button, a pad or a knob turned past half way
//! works a tile like a key combination, whichever window is in front, on X11 and Wayland alike.
//!
//! Read straight from Linux's own device files, with no library: a gamepad from
//! `/dev/input/js*` (the joystick interface, eight bytes an event: time, value, type, number)
//! and a MIDI controller from ALSA's raw MIDI files `/dev/snd/midiC*D*` (MIDI 1.0 bytes). The
//! desktop session usually lets the person at the computer read both. A MIDI file is opened by
//! one program at a time, so this is off until the streamer switches it on.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::futures::channel::mpsc;

use crate::deck::Combo;
use crate::global_keys::Heard;

/// How often new devices are looked for.
const LOOK: Duration = Duration::from_secs(2);
/// Past this share of a stick's or a d-pad's travel it counts as pressed that way.
const AXIS_DOWN: i16 = 16_384;
/// A knob or a fader at this value or above counts as pressed, as MIDI takes a pedal.
const CC_DOWN: u8 = 64;

/// A combination with no modifiers for one controller input.
fn combo(key: String) -> Combo {
    Combo {
        key,
        ctrl: false,
        shift: false,
        alt: false,
        logo: false,
    }
}

/// Whether a key name is one of a controller's, which neither X11 nor a portal can take.
pub fn is_controller(key: &str) -> bool {
    key.starts_with("Pad") || key.starts_with("Midi")
}

/// A controller input as a person reads it: `Pad 3`, `Pad axis 7+`, `MIDI 60`, `MIDI CC 20`.
pub fn label(key: &str) -> Option<String> {
    if let Some(n) = key.strip_prefix("PadButton") {
        return Some(format!("Pad {n}"));
    }
    if let Some(rest) = key.strip_prefix("PadAxis") {
        return Some(format!("Pad axis {rest}"));
    }
    if let Some(n) = key.strip_prefix("MidiNote") {
        return Some(format!("MIDI {n}"));
    }
    if let Some(n) = key.strip_prefix("MidiCc") {
        return Some(format!("MIDI CC {n}"));
    }
    None
}

/// One gamepad's events, read eight bytes at a time.
#[derive(Debug, Default)]
pub struct Pad {
    /// Which way each axis was pressed last: -1, 0 or 1.
    axes: Vec<i8>,
}

impl Pad {
    /// What one event means, if anything: buttons count from 1, as gamepads print them.
    pub fn event(&mut self, e: [u8; 8]) -> Vec<Heard> {
        let value = i16::from_le_bytes([e[4], e[5]]);
        let (kind, number) = (e[6], e[7]);
        // The first events after opening only say how things stand.
        if kind & 0x80 != 0 {
            if kind & 0x7f == 2 {
                self.set_axis(number, value);
            }
            return Vec::new();
        }
        match kind {
            1 => {
                let key = format!("PadButton{}", u16::from(number) + 1);
                vec![if value != 0 {
                    Heard::Down(combo(key))
                } else {
                    Heard::Up(key)
                }]
            }
            2 => {
                let before = self.set_axis(number, value);
                let now = direction(value);
                if before == now {
                    return Vec::new();
                }
                let key = |d: i8| format!("PadAxis{number}{}", if d > 0 { '+' } else { '-' });
                let mut out = Vec::new();
                if before != 0 {
                    out.push(Heard::Up(key(before)));
                }
                if now != 0 {
                    out.push(Heard::Down(combo(key(now))));
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// Keeps where an axis points now; returns where it pointed before.
    fn set_axis(&mut self, number: u8, value: i16) -> i8 {
        let i = usize::from(number);
        if self.axes.len() <= i {
            self.axes.resize(i + 1, 0);
        }
        std::mem::replace(&mut self.axes[i], direction(value))
    }
}

fn direction(value: i16) -> i8 {
    if value >= AXIS_DOWN {
        1
    } else if value <= -AXIS_DOWN {
        -1
    } else {
        0
    }
}

/// A MIDI byte stream: notes and control changes on any channel, with running status.
#[derive(Debug, Default)]
pub struct Midi {
    status: Option<u8>,
    data: Vec<u8>,
}

impl Midi {
    /// What one byte means, once a message is whole.
    pub fn byte(&mut self, b: u8) -> Option<Heard> {
        if b >= 0xf8 {
            return None; // Clock and other real-time bytes may come anywhere.
        }
        if b & 0x80 != 0 {
            // A new status; system messages end running status.
            self.status = (b < 0xf0).then_some(b);
            self.data.clear();
            return None;
        }
        let status = self.status?;
        self.data.push(b);
        let needs = if matches!(status & 0xf0, 0xc0 | 0xd0) {
            1
        } else {
            2
        };
        if self.data.len() < needs {
            return None;
        }
        let data = std::mem::take(&mut self.data);
        match (status & 0xf0, data.as_slice()) {
            (0x90, [note, velocity]) if *velocity > 0 => {
                Some(Heard::Down(combo(format!("MidiNote{note}"))))
            }
            (0x80 | 0x90, [note, _]) => Some(Heard::Up(format!("MidiNote{note}"))),
            (0xb0, [cc, value]) => {
                let key = format!("MidiCc{cc}");
                Some(if *value >= CC_DOWN {
                    Heard::Down(combo(key))
                } else {
                    Heard::Up(key)
                })
            }
            _ => None,
        }
    }
}

/// Which kind of device a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Pad,
    Midi,
}

/// The controller files there are now.
pub fn devices() -> Vec<(PathBuf, Kind)> {
    let mut out = Vec::new();
    for (dir, prefix, kind) in [
        ("/dev/input", "js", Kind::Pad),
        ("/dev/snd", "midiC", Kind::Midi),
    ] {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name();
            if name.to_string_lossy().starts_with(prefix) {
                out.push((e.path(), kind));
            }
        }
    }
    out.sort();
    out
}

/// Linux's `O_NONBLOCK` (the same on x86 and Arm), so a reader can see the window stop
/// listening and let a MIDI device go for other programs.
const NONBLOCK: i32 = 0o4000;
/// Opens a device file so that reading never waits.
#[cfg(unix)]
fn open_nonblocking(path: &Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(NONBLOCK)
        .open(path)
        .ok()
}

/// Other systems have no such device files (Windows would read XInput and the Windows MIDI
/// API: docs/PLAN-PNGTUBER.md, Stage I).
#[cfg(not(unix))]
fn open_nonblocking(_path: &Path) -> Option<std::fs::File> {
    let _ = NONBLOCK;
    None
}

/// How long a reader waits when a device has nothing new.
const IDLE: Duration = Duration::from_millis(15);

/// Reads one device until it goes away or the window stops listening.
pub fn read(path: &Path, kind: Kind, tx: &mpsc::UnboundedSender<Heard>) {
    let Some(mut file) = open_nonblocking(path) else {
        return;
    };
    let mut pad = Pad::default();
    let mut midi = Midi::default();
    let mut buf = [0u8; 64];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if tx.is_closed() {
                    return;
                }
                std::thread::sleep(IDLE);
                continue;
            }
            Err(_) => return,
        };
        let heard: Vec<Heard> = match kind {
            Kind::Midi => buf[..n].iter().filter_map(|b| midi.byte(*b)).collect(),
            Kind::Pad => {
                carry.extend_from_slice(&buf[..n]);
                let whole = carry.len() / 8 * 8;
                let events: Vec<Heard> = carry[..whole]
                    .chunks_exact(8)
                    .flat_map(|c| pad.event(c.try_into().unwrap_or([0; 8])))
                    .collect();
                carry.drain(..whole);
                events
            }
        };
        for h in heard {
            if tx.unbounded_send(h).is_err() {
                return;
            }
        }
    }
}

/// Every controller there is and any plugged in later, until the receiver is dropped.
pub fn listen(_: &()) -> mpsc::UnboundedReceiver<Heard> {
    let (tx, rx) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("fluxtuber-controllers".into())
        .spawn(move || {
            let mut reading: Vec<(PathBuf, std::thread::JoinHandle<()>)> = Vec::new();
            while !tx.is_closed() {
                reading.retain(|(_, t)| !t.is_finished());
                for (path, kind) in devices() {
                    if reading.iter().any(|(p, _)| *p == path) {
                        continue;
                    }
                    let tx = tx.clone();
                    let at = path.clone();
                    if let Ok(t) = std::thread::Builder::new()
                        .name("fluxtuber-controller".into())
                        .spawn(move || read(&at, kind, &tx))
                    {
                        reading.push((path, t));
                    }
                }
                std::thread::sleep(LOOK);
            }
        });
    drop(started);
    rx
}

#[cfg(test)]
mod tests;
