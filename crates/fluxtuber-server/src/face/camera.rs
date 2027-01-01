//! FluxTuber's own face tracking: pictures from a camera (V4L2, also the OBS virtual camera)
//! go through OpenSeeFace's models in Rust, with no OpenSeeFace running beside FluxTuber.
//!
//! The camera is read on a thread of its own, as reading waits for the next picture. What it
//! sees goes to the same smoothing and overlays as what OpenSeeFace sends.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fluxtuber_face::Look;
use serde::Serialize;

use super::openseeface::Seen;
use super::{Status, follow};
use crate::http::AppState;

/// Reading a camera through V4L2 is Linux's; elsewhere no camera is found yet (Windows would
/// use Media Foundation: docs/PLAN-PNGTUBER.md, Stage I).
#[cfg(target_os = "linux")]
mod v4l2;
#[cfg(not(target_os = "linux"))]
mod v4l2 {
    /// No camera is found on this system yet.
    pub fn list() -> Vec<super::Camera> {
        Vec::new()
    }

    pub fn read(
        _device: &std::path::Path,
        _models: &std::path::Path,
        _exact: bool,
        _stop: &std::sync::atomic::AtomicBool,
        _tx: &tokio::sync::mpsc::Sender<super::Seen>,
    ) -> Result<(), String> {
        Err("FluxTuber reads cameras only on Linux for now".into())
    }
}

pub use v4l2::list;
use v4l2::read;

/// A camera the system has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Camera {
    /// Its device, such as `/dev/video0`.
    pub path: String,
    /// Its name, as the driver gives it.
    pub name: String,
}

/// The face seen by the camera, as OpenSeeFace would have sent it: its angles as OpenSeeFace's,
/// which [`super::Pose::of_tracker`] turns back.
pub fn as_seen(look: &Look) -> Seen {
    Seen {
        eyes: look.eyes,
        euler: [look.pitch - 180.0, look.yaw, look.roll + 90.0],
        mouth: look.mouth,
        fitted: true,
        gaze: look.gaze,
    }
}

/// A camera being read; dropping it stops the reading.
#[derive(Debug)]
pub struct Reading {
    stop: Arc<AtomicBool>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts reading `device` for `person`'s avatar with the models in `models`. Needs a Tokio
/// runtime.
pub fn start(
    state: Arc<AppState>,
    person: String,
    device: PathBuf,
    models: PathBuf,
    exact: bool,
) -> (Reading, tokio::task::JoinHandle<()>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Seen>(4);
    {
        let (state, stop) = (state.clone(), stop.clone());
        std::thread::Builder::new()
            .name("fluxtuber-camera".into())
            .spawn(move || {
                if let Err(e) = read(&device, &models, exact, &stop, &tx) {
                    tracing::warn!("face tracking: camera {}: {e}", device.display());
                    // Settings changed meanwhile: the new reading tells its own story.
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    state.face.set_status(Status {
                        listening: false,
                        error: Some(e),
                        seen_ms_ago: None,
                    });
                }
            })
            .ok();
    }
    let task = tokio::spawn(async move {
        let mut follower = follow::Follower::default();
        while let Some(seen) = rx.recv().await {
            follower.seen(&state, &person, &seen);
        }
    });
    (Reading { stop }, task)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_angles_come_back_as_they_were() {
        let look = Look {
            eyes: [1.0, 0.5],
            mouth: 0.3,
            pitch: 10.0,
            yaw: -20.0,
            roll: 5.0,
            gaze: Some((0.1, 0.2)),
        };
        let seen = as_seen(&look);
        let pose = super::super::Pose::of_tracker(seen.euler);
        assert!((pose.pitch - 10.0).abs() < 1e-4);
        assert!((pose.yaw + 20.0).abs() < 1e-4);
        assert!((pose.roll - 5.0).abs() < 1e-4);
        assert!(seen.fitted);
        assert_eq!(seen.gaze, Some((0.1, 0.2)));
    }
}
