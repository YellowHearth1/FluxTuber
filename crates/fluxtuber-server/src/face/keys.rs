//! Parts that look where the streamer steers with W A S D or the arrow keys (`LookAt::Keys`),
//! as in a game: on an X11 desktop a thread asks about 30 times a second which of these eight
//! keys are held, whichever window is in front, and tells the overlays when that changed. Only
//! these keys are looked at, and nothing is kept. Wayland tells no program which keys are held
//! for another window, so there it hears nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, Keycode, Keysym};

use super::pointer::Watch;
use crate::http::AppState;

/// How often the keys are read.
const EVERY: Duration = Duration::from_millis(33);

/// The keys looked at, and where each points: (across, up and down).
const KEYS: [(Keysym, f32, f32); 8] = [
    (0x0077, 0.0, -1.0), // w
    (0x0061, -1.0, 0.0), // a
    (0x0073, 0.0, 1.0),  // s
    (0x0064, 1.0, 0.0),  // d
    (0xff52, 0.0, -1.0), // Up
    (0xff51, -1.0, 0.0), // Left
    (0xff54, 0.0, 1.0),  // Down
    (0xff53, 1.0, 0.0),  // Right
];

/// Where the held keys point, -1 to 1 each way: left and right held together cancel out, and
/// W with Up counts once.
pub fn place(held: &[bool; 8]) -> (f32, f32) {
    let (mut x, mut y) = (0.0_f32, 0.0_f32);
    for (on, (_, kx, ky)) in held.iter().zip(KEYS) {
        if *on {
            x += kx;
            y += ky;
        }
    }
    (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))
}

/// Whether a key is held, from the 32 bytes X11 gives for all keys, one bit each.
pub fn held(keymap: &[u8], code: Keycode) -> bool {
    keymap
        .get(usize::from(code / 8))
        .is_some_and(|byte| byte & (1 << (code % 8)) != 0)
}

/// Starts following the keys for this person's avatar.
pub fn watch(state: Arc<AppState>, person: String) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let started = std::thread::Builder::new()
        .name("fluxtuber-keys".into())
        .spawn(move || run(&state, &person, &stopped));
    // Without a thread nothing follows the keys; everything else works.
    drop(started);
    Watch::new(stop)
}

/// The key codes that make each of [`KEYS`] on this desktop's keyboard layout.
fn codes(conn: &impl Connection) -> Option<[Vec<Keycode>; 8]> {
    let setup = conn.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = conn
        .get_keyboard_mapping(first, last - first + 1)
        .ok()?
        .reply()
        .ok()?;
    let per = usize::from(map.keysyms_per_keycode.max(1));
    let mut out: [Vec<Keycode>; 8] = Default::default();
    for (i, syms) in map.keysyms.chunks(per).enumerate() {
        let Ok(code) = Keycode::try_from(usize::from(first) + i) else {
            break;
        };
        for (slot, (sym, ..)) in out.iter_mut().zip(KEYS) {
            if syms.contains(&sym) {
                slot.push(code);
            }
        }
    }
    Some(out)
}

fn run(state: &AppState, person: &str, stop: &AtomicBool) {
    let Ok((conn, _)) = x11rb::connect(None) else {
        tracing::info!("face tracking: no X11 desktop, so no keys to follow");
        return;
    };
    let Some(codes) = codes(&conn) else {
        return;
    };
    let mut last: Option<(f32, f32)> = None;
    while !stop.load(Ordering::Relaxed) {
        let keymap = conn
            .query_keymap()
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        if let Some(keymap) = keymap {
            let mut on = [false; 8];
            for (slot, keys) in on.iter_mut().zip(&codes) {
                *slot = keys.iter().any(|&code| held(&keymap.keys, code));
            }
            let now = place(&on);
            if last != Some(now) {
                state.hub.look(person, now.0, now.1);
                last = Some(now);
            }
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_point_the_look() {
        let mut keys = [false; 8];
        assert_eq!(place(&keys), (0.0, 0.0));
        keys[3] = true; // d
        keys[0] = true; // w
        assert_eq!(place(&keys), (1.0, -1.0));
        keys[4] = true; // Up with W counts once
        assert_eq!(place(&keys), (1.0, -1.0));
        keys[5] = true; // Left with D cancels out
        assert_eq!(place(&keys), (0.0, -1.0));
    }

    #[test]
    fn a_key_is_one_bit_of_the_keymap() {
        let mut map = [0_u8; 32];
        map[3] = 0b0000_0100; // key code 26
        assert!(held(&map, 26));
        assert!(!held(&map, 25));
        assert!(!held(&map[..2], 26), "a short reply holds no key");
    }
}
