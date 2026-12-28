//! Parts that look at the mouse pointer (`LookAt::Mouse`): on an X11 desktop a thread asks
//! where the pointer is about 30 times a second and tells the overlays when it moved. Wayland
//! tells no program where the pointer is outside its own windows, so there it hears nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt;

use crate::http::AppState;

/// How often the pointer is read.
const EVERY: Duration = Duration::from_millis(33);

/// A move smaller than this, of the -1 to 1 range, is not sent.
const STEP: f32 = 0.01;

/// The watch stops when this is dropped.
#[derive(Debug)]
pub struct Watch {
    stop: Arc<AtomicBool>,
}

impl Watch {
    /// A watch that ends when `stop` is set.
    pub fn new(stop: Arc<AtomicBool>) -> Self {
        Self { stop }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Where the pointer is on a screen this size, -1 to 1 each way, 0 in the middle.
pub fn place(x: i16, y: i16, width: u16, height: u16) -> (f32, f32) {
    let one = |at: i16, side: u16| {
        let side = f32::from(side.max(1));
        ((f32::from(at) / side) * 2.0 - 1.0).clamp(-1.0, 1.0)
    };
    (one(x, width), one(y, height))
}

/// Starts watching the pointer for this person's avatar.
pub fn watch(state: Arc<AppState>, person: String) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let started = std::thread::Builder::new()
        .name("fluxtuber-pointer".into())
        .spawn(move || run(&state, &person, &stopped));
    // Without a thread nothing follows the mouse; everything else works.
    drop(started);
    Watch { stop }
}

fn run(state: &AppState, person: &str, stop: &AtomicBool) {
    let Ok((conn, screen)) = x11rb::connect(None) else {
        tracing::info!("face tracking: no X11 desktop, so no mouse to follow");
        return;
    };
    let Some(root) = conn.setup().roots.get(screen).cloned() else {
        return;
    };
    let mut last: Option<(f32, f32)> = None;
    while !stop.load(Ordering::Relaxed) {
        let reply = conn
            .query_pointer(root.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        if let Some(p) = reply {
            let now = place(
                p.root_x,
                p.root_y,
                root.width_in_pixels,
                root.height_in_pixels,
            );
            let moved =
                last.is_none_or(|(x, y)| (now.0 - x).abs() >= STEP || (now.1 - y).abs() >= STEP);
            if moved {
                let round = |v: f32| (v * 100.0).round() / 100.0;
                state.hub.look(person, round(now.0), round(now.1));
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
    fn the_middle_of_the_screen_is_zero() {
        assert_eq!(place(960, 540, 1920, 1080), (0.0, 0.0));
        assert_eq!(place(0, 0, 1920, 1080), (-1.0, -1.0));
        assert_eq!(place(1920, 1080, 1920, 1080), (1.0, 1.0));
        assert_eq!(
            place(-50, 2000, 1920, 1080),
            (-1.0, 1.0),
            "off the screen stays at the edge"
        );
        assert_eq!(
            place(10, 10, 0, 0),
            (1.0, 1.0),
            "a screen of no size does not divide by 0"
        );
    }
}
