//! Parts that look where a gamepad's left stick points (`LookAt::Gamepad`). A thread reads
//! Linux's joystick device files (`/dev/input/js0` and on) about 60 times a second and tells the
//! overlays when the stick moved. It works the same on X11 and Wayland, as the device file is
//! read straight, with no desktop in between and no library.
//!
//! Each event on a joystick file is 8 bytes: a time (4), the value (2, signed), the kind (1:
//! 1 a button, 2 an axis, with 0x80 added for the state sent on opening) and the number (1).
//! Axis 0 is the left stick across, axis 1 up and down.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::pointer::Watch;
use crate::http::AppState;

/// How often the stick is read.
const EVERY: Duration = Duration::from_millis(15);
/// How often FluxTuber looks for a gamepad while none is open.
const SCAN: Duration = Duration::from_secs(2);
/// Joystick files tried, `/dev/input/js0` to this.
const FILES: u8 = 16;
/// A stick this near the middle, of the -1 to 1 range, counts as let go: sticks rarely rest
/// at exactly 0.
const DEAD: f32 = 0.15;
/// A move smaller than this is not sent.
const STEP: f32 = 0.01;

/// One axis moved: its number and value.
pub fn axis(event: [u8; 8]) -> Option<(u8, i16)> {
    let value = i16::from_le_bytes([event[4], event[5]]);
    (event[6] & !0x80 == 2).then_some((event[7], value))
}

/// Where the stick points, -1 to 1 each way, 0 near the middle.
pub fn place(x: i16, y: i16) -> (f32, f32) {
    let one = |v: i16| {
        let v = (f32::from(v) / 32767.0).clamp(-1.0, 1.0);
        if v.abs() < DEAD {
            0.0
        } else {
            // What is left past the dead zone, spread over the whole range.
            v.signum() * (v.abs() - DEAD) / (1.0 - DEAD)
        }
    };
    (one(x), one(y))
}

/// Starts following the stick for this person's avatar.
pub fn watch(state: Arc<AppState>, person: String) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let started = std::thread::Builder::new()
        .name("fluxtuber-stick".into())
        .spawn(move || run(&state, &person, &stopped));
    // Without a thread nothing follows the stick; everything else works.
    drop(started);
    Watch::new(stop)
}

#[cfg(target_os = "linux")]
fn open() -> Option<File> {
    use std::os::unix::fs::OpenOptionsExt;
    /// Opens without waiting (`O_NONBLOCK`), so reading never stops the thread.
    const NONBLOCK: i32 = 0o4000;
    (0..FILES).find_map(|n| {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(NONBLOCK)
            .open(format!("/dev/input/js{n}"))
            .ok()
    })
}

/// Other systems have no joystick files, so no gamepad is found there yet (Windows would read
/// XInput: docs/PLAN-PNGTUBER.md, Stage I).
#[cfg(not(target_os = "linux"))]
fn open() -> Option<File> {
    let _ = FILES;
    None
}

fn run(state: &AppState, person: &str, stop: &AtomicBool) {
    let mut pad: Option<File> = None;
    let mut looked: Option<Instant> = None;
    let (mut x, mut y) = (0_i16, 0_i16);
    let mut last: Option<(f32, f32)> = None;
    while !stop.load(Ordering::Relaxed) {
        if pad.is_none() && looked.is_none_or(|at| at.elapsed() >= SCAN) {
            pad = open();
            looked = Some(Instant::now());
            if pad.is_some() {
                tracing::info!("face tracking: following a gamepad's left stick");
            }
        }
        if let Some(file) = pad.as_mut() {
            let mut event = [0_u8; 8];
            loop {
                match file.read_exact(&mut event) {
                    Ok(()) => match axis(event) {
                        Some((0, v)) => x = v,
                        Some((1, v)) => y = v,
                        _ => {}
                    },
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        // Unplugged: look again later, and let the parts go back.
                        pad = None;
                        (x, y) = (0, 0);
                        break;
                    }
                }
            }
        }
        let now = place(x, y);
        let moved =
            last.is_none_or(|(lx, ly)| (now.0 - lx).abs() >= STEP || (now.1 - ly).abs() >= STEP);
        if moved && (pad.is_some() || last.is_some()) {
            let round = |v: f32| (v * 100.0).round() / 100.0;
            state.hub.look(person, round(now.0), round(now.1));
            last = Some(now);
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u8, number: u8, value: i16) -> [u8; 8] {
        let v = value.to_le_bytes();
        [0, 0, 0, 0, v[0], v[1], kind, number]
    }

    #[test]
    fn only_axes_move_the_look() {
        assert_eq!(axis(event(2, 1, -300)), Some((1, -300)));
        assert_eq!(
            axis(event(0x82, 0, 5)),
            Some((0, 5)),
            "the state sent on opening"
        );
        assert_eq!(axis(event(1, 0, 1)), None, "a button");
    }

    #[test]
    fn a_stick_near_the_middle_rests() {
        assert_eq!(place(0, 0), (0.0, 0.0));
        assert_eq!(
            place(3000, -4000),
            (0.0, 0.0),
            "a worn stick that drifts a little"
        );
        assert_eq!(place(32767, -32768), (1.0, -1.0));
        let (half, _) = place(i16::MAX / 2, 0);
        assert!((half - 0.41).abs() < 0.01, "{half}");
    }
}
