//! The pult's key combinations while another window is in front (a game, OBS), on an X11
//! session: each combination is grabbed on the root window, so X sends it here wherever the
//! focus is. Only combinations that typing never uses go this far: with Ctrl, Alt or Super,
//! or on F1 to F24, the number pad, Pause and Scroll Lock. A bare letter stays in the window,
//! or nobody could type it anywhere else.
//!
//! Wayland lets no program read keys meant for another window; there the desktop's
//! GlobalShortcuts portal is asked (portal_keys.rs), and the desktop's own hotkeys run the
//! commands of docs/guide/control.md where it has none. Windows registers the same
//! combinations with the system instead (win_keys.rs).

// On Windows only the shared parts are used (Heard, goes_far, the key names); the X11 grab is
// built there too but never started.
#![cfg_attr(windows, allow(dead_code))]

use std::time::Duration;

use iced::futures::channel::mpsc;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, KeyButMask, ModMask};

use crate::deck::Combo;

/// How often the listening thread looks for keys, and whether the window still wants them.
const POLL: Duration = Duration::from_millis(15);

/// What the grabs report to the window.
#[derive(Debug, Clone)]
pub enum Heard {
    /// A grabbed combination went down.
    Down(Combo),
    /// A key of a grabbed combination came up, by its name (`KeyV`).
    Up(String),
    /// Another program holds this combination, or the desktop did not give it: it works only
    /// in the window.
    Taken(Combo),
    /// The desktop has no portal for global shortcuts (Wayland): the tiles' commands remain.
    NoPortal,
}

/// The session lets this program hear keys meant for another window: X11, not Wayland (where an
/// X11 connection reaches only the XWayland windows), or Windows (win_keys.rs).
pub fn available() -> bool {
    if cfg!(windows) {
        return true;
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"));
    let x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    x11 && !wayland
}

/// Whether a combination may work outside the window (see the module text).
pub fn goes_far(combo: &Combo) -> bool {
    let key = combo.key.as_str();
    let own_key = key.starts_with('F')
        && key[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
        || key.starts_with("Numpad")
        || key == "Pause"
        || key == "ScrollLock";
    // A gamepad's or a MIDI controller's input is heard on its own (crate::controllers).
    (combo.ctrl || combo.alt || combo.logo || own_key)
        && !crate::controllers::is_controller(key)
        && evdev(key).is_some()
}

/// The Linux input code of a key, by the name the window toolkit gives it. X adds 8.
pub fn evdev(key: &str) -> Option<u8> {
    const LETTERS: &[u8; 26] = &[
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    if let Some(letter) = key.strip_prefix("Key") {
        let b = *letter.as_bytes().first()?;
        return (letter.len() == 1 && b.is_ascii_uppercase())
            .then(|| LETTERS[usize::from(b - b'A')]);
    }
    if let Some(d) = key.strip_prefix("Digit") {
        let n: u8 = d.parse().ok().filter(|n| *n <= 9)?;
        return Some(if n == 0 { 11 } else { n + 1 });
    }
    if let Some(f) = key.strip_prefix('F').and_then(|f| f.parse::<u8>().ok()) {
        return match f {
            1..=10 => Some(58 + f),
            11 => Some(87),
            12 => Some(88),
            13..=24 => Some(170 + f),
            _ => None,
        };
    }
    Some(match key {
        "Numpad0" => 82,
        "Numpad1" => 79,
        "Numpad2" => 80,
        "Numpad3" => 81,
        "Numpad4" => 75,
        "Numpad5" => 76,
        "Numpad6" => 77,
        "Numpad7" => 71,
        "Numpad8" => 72,
        "Numpad9" => 73,
        "NumpadAdd" => 78,
        "NumpadSubtract" => 74,
        "NumpadMultiply" => 55,
        "NumpadDivide" => 98,
        "NumpadDecimal" => 83,
        "NumpadEnter" => 96,
        "Minus" => 12,
        "Equal" => 13,
        "Backspace" => 14,
        "Tab" => 15,
        "BracketLeft" => 26,
        "BracketRight" => 27,
        "Enter" => 28,
        "Semicolon" => 39,
        "Quote" => 40,
        "Backquote" => 41,
        "Backslash" => 43,
        "Comma" => 51,
        "Period" => 52,
        "Slash" => 53,
        "Space" => 57,
        "IntlBackslash" => 86,
        "ScrollLock" => 70,
        "Pause" => 119,
        "Home" => 102,
        "ArrowUp" => 103,
        "PageUp" => 104,
        "ArrowLeft" => 105,
        "ArrowRight" => 106,
        "End" => 107,
        "ArrowDown" => 108,
        "PageDown" => 109,
        "Insert" => 110,
        "Delete" => 111,
        _ => return None,
    })
}

/// X's modifier bits for a combination.
fn mask(combo: &Combo) -> u16 {
    let mut m = 0;
    for (on, bit) in [
        (combo.shift, ModMask::SHIFT),
        (combo.ctrl, ModMask::CONTROL),
        (combo.alt, ModMask::M1),
        (combo.logo, ModMask::M4),
    ] {
        if on {
            m |= u16::from(bit);
        }
    }
    m
}

/// Caps Lock and Num Lock change nothing: each combination is grabbed with and without them.
const IGNORED: [u16; 4] = [0, 2, 16, 18];

/// The combinations, heard from anywhere on the X11 screen, until the receiver is dropped.
// iced's `Subscription::run_with` hands its data over as `&Vec`, so a slice does not fit.
#[allow(clippy::ptr_arg)]
pub fn listen(combos: &Vec<Combo>) -> mpsc::UnboundedReceiver<Heard> {
    let combos: Vec<Combo> = combos.iter().filter(|c| goes_far(c)).cloned().collect();
    let (tx, rx) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("fluxtuber-keys".into())
        .spawn(move || run(&combos, &tx));
    // With no thread the receiver simply never hears anything: the keys still work in the window.
    drop(started);
    rx
}

fn run(combos: &[Combo], tx: &mpsc::UnboundedSender<Heard>) {
    let Ok((conn, screen)) = x11rb::connect(None) else {
        return;
    };
    let Some(root) = conn.setup().roots.get(screen).map(|s| s.root) else {
        return;
    };
    let mut grabbed: Vec<(u8, u16, &Combo)> = Vec::new();
    for combo in combos {
        let Some(code) = evdev(&combo.key).map(|c| c + 8) else {
            continue;
        };
        let m = mask(combo);
        let ok = IGNORED.iter().all(|extra| {
            conn.grab_key(
                false,
                root,
                ModMask::from(m | extra),
                code,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .ok()
            .and_then(|cookie| cookie.check().ok())
            .is_some()
        });
        if ok {
            grabbed.push((code, m, combo));
        } else {
            let _ = tx.unbounded_send(Heard::Taken(combo.clone()));
        }
    }
    let _ = conn.flush();
    let relevant =
        u16::from(KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4);
    let mut pending_up: Option<(u8, u32)> = None;
    while !tx.is_closed() {
        let event = match conn.poll_for_event() {
            Ok(Some(event)) => event,
            Ok(None) => {
                // A let-go with no press at the same moment is a real one, not key repeat.
                if let Some((code, _)) = pending_up.take() {
                    send_up(&grabbed, code, tx);
                }
                std::thread::sleep(POLL);
                continue;
            }
            Err(_) => break,
        };
        match event {
            Event::KeyPress(e) => {
                // Key repeat sends a let-go and a press at the same time: neither counts.
                match pending_up.take() {
                    Some((code, time)) if code == e.detail && time == e.time => continue,
                    Some((code, _)) => send_up(&grabbed, code, tx),
                    None => {}
                }
                let state = u16::from(e.state) & relevant;
                if let Some((_, _, combo)) = grabbed
                    .iter()
                    .find(|(c, m, _)| *c == e.detail && *m == state)
                {
                    let _ = tx.unbounded_send(Heard::Down((*combo).clone()));
                }
            }
            Event::KeyRelease(e) => {
                if let Some((code, _)) = pending_up.replace((e.detail, e.time)) {
                    send_up(&grabbed, code, tx);
                }
            }
            _ => {}
        }
    }
    for (code, m, _) in &grabbed {
        for extra in IGNORED {
            let _ = conn.ungrab_key(*code, root, ModMask::from(m | extra));
        }
    }
    let _ = conn.flush();
}

fn send_up(grabbed: &[(u8, u16, &Combo)], code: u8, tx: &mpsc::UnboundedSender<Heard>) {
    if let Some((_, _, combo)) = grabbed.iter().find(|(c, _, _)| *c == code) {
        let _ = tx.unbounded_send(Heard::Up(combo.key.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(key: &str, ctrl: bool) -> Combo {
        Combo {
            key: key.into(),
            ctrl,
            shift: false,
            alt: false,
            logo: false,
        }
    }

    #[test]
    fn keys_have_their_linux_codes() {
        assert_eq!(evdev("KeyQ"), Some(16));
        assert_eq!(evdev("KeyA"), Some(30));
        assert_eq!(evdev("KeyZ"), Some(44));
        assert_eq!(evdev("KeyM"), Some(50));
        assert_eq!(evdev("Digit1"), Some(2));
        assert_eq!(evdev("Digit0"), Some(11));
        assert_eq!(evdev("F1"), Some(59));
        assert_eq!(evdev("F10"), Some(68));
        assert_eq!(evdev("F12"), Some(88));
        assert_eq!(evdev("F13"), Some(183));
        assert_eq!(evdev("F24"), Some(194));
        assert_eq!(evdev("Numpad7"), Some(71));
        assert_eq!(evdev("Space"), Some(57));
        assert_eq!(evdev("KeyQQ"), None);
        assert_eq!(evdev("F25"), None);
        assert_eq!(evdev("Lang1"), None);
    }

    #[test]
    fn only_keys_typing_never_uses_go_beyond_the_window() {
        assert!(goes_far(&combo("Digit1", true)));
        assert!(goes_far(&combo("F5", false)));
        assert!(goes_far(&combo("Numpad3", false)));
        assert!(
            !goes_far(&combo("KeyV", false)),
            "a bare letter would stop typing"
        );
        let mut shifted = combo("KeyV", false);
        shifted.shift = true;
        assert!(!goes_far(&shifted), "Shift alone makes a capital letter");
        assert!(!goes_far(&combo("Lang1", true)), "a key with no known code");
        assert_eq!(mask(&combo("KeyV", true)), 4);
    }
}
