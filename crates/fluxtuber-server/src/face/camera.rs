//! FluxTuber's own face tracking: pictures from a camera (V4L2, also the OBS virtual camera)
//! go through OpenSeeFace's models in Rust, with no OpenSeeFace running beside FluxTuber.
//!
//! The camera is read on a thread of its own, as reading waits for the next picture. What it
//! sees goes to the same smoothing and overlays as what OpenSeeFace sends.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fluxtuber_face::{Frame, Look, Tracker};
use linuxvideo::format::{PixFormat, PixelFormat};
use linuxvideo::{BufType, Device};
use serde::Serialize;

use super::openseeface::Seen;
use super::{Status, follow, is_camera_path};
use crate::http::AppState;

/// The size asked of the camera; the models look at 224 × 224 anyway.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;

/// At most this many pictures a second go through the models, to spare the processor; the
/// rest are read and dropped.
const PER_SECOND: u32 = 24;

/// A camera the system has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Camera {
    /// Its device, such as `/dev/video0`.
    pub path: String,
    /// Its name, as the driver gives it.
    pub name: String,
}

/// The cameras that can give pictures.
pub fn list() -> Vec<Camera> {
    let Ok(devices) = linuxvideo::list() else {
        return Vec::new();
    };
    let mut cameras: Vec<Camera> = devices
        .flatten()
        .filter(|d| {
            d.supported_buf_types()
                .contains(linuxvideo::BufTypes::VIDEO_CAPTURE)
        })
        .filter_map(|d| {
            let path = d.path().ok()?.to_str()?.to_owned();
            let name = d.capabilities().ok()?.card().to_owned();
            is_camera_path(&path).then_some(Camera { path, name })
        })
        .collect();
    cameras.sort_by(|a, b| a.path.cmp(&b.path));
    cameras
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

/// The camera's pixel format FluxTuber can read, best first.
const FORMATS: [PixelFormat; 2] = [PixelFormat::YUYV, PixelFormat::RGB3];

fn read(
    device: &Path,
    models: &Path,
    exact: bool,
    stop: &AtomicBool,
    tx: &tokio::sync::mpsc::Sender<Seen>,
) -> Result<(), String> {
    let mut tracker = Tracker::open(models, exact).map_err(|e| e.to_string())?;
    let camera = Device::open(device).map_err(|e| format!("cannot open the camera: {e}"))?;
    let offered: Vec<PixelFormat> = camera
        .formats(BufType::VIDEO_CAPTURE)
        .flatten()
        .map(|f| f.pixel_format())
        .collect();
    let Some(format) = FORMATS.into_iter().find(|f| offered.contains(f)) else {
        return Err(format!(
            "the camera gives none of the picture formats FluxTuber reads (YUYV, RGB24); it gives {offered:?}"
        ));
    };
    let capture = camera
        .video_capture(PixFormat::new(WIDTH, HEIGHT, format))
        .map_err(|e| format!("the camera refused the picture size: {e}"))?;
    let got = capture.format();
    let (width, height, line) = (got.width(), got.height(), got.bytes_per_line());
    let mut stream = capture
        .into_stream()
        .map_err(|e| format!("the camera does not start: {e}"))?;
    let gap = Duration::from_secs(1) / PER_SECOND;
    let mut last: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let bytes = stream
            .dequeue(|buf| Ok(buf.to_vec()))
            .map_err(|e| format!("the camera stopped: {e}"))?;
        if last.is_some_and(|at| at.elapsed() < gap) {
            continue;
        }
        last = Some(Instant::now());
        let Some(frame) = picture(format, width, height, line, &bytes) else {
            continue;
        };
        match tracker.track(&frame) {
            Ok(Some(seen)) => {
                if tx.blocking_send(as_seen(&seen.look)).is_err() {
                    break;
                }
            }
            Ok(None) => {}
            Err(e) => return Err(format!("the face models failed: {e}")),
        }
    }
    Ok(())
}

/// One picture from the camera's bytes, row padding taken out.
pub fn picture(
    format: PixelFormat,
    width: u32,
    height: u32,
    line: u32,
    bytes: &[u8],
) -> Option<Frame> {
    let per_pixel = if format == PixelFormat::YUYV { 2 } else { 3 };
    let row = width as usize * per_pixel;
    let line = (line as usize).max(row);
    if bytes.len() < line * (height as usize - 1) + row {
        return None;
    }
    let mut packed = Vec::with_capacity(row * height as usize);
    for r in 0..height as usize {
        packed.extend_from_slice(&bytes[r * line..r * line + row]);
    }
    if format == PixelFormat::YUYV {
        Frame::from_yuyv(width, height, &packed)
    } else {
        Frame::new(width, height, packed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_video_devices_are_cameras() {
        use super::super::is_camera_path;
        assert!(is_camera_path("/dev/video0"));
        assert!(is_camera_path("/dev/video12"));
        for bad in [
            "/dev/video",
            "/dev/videoX",
            "/dev/video0/../sda",
            "/etc/passwd",
            "/dev/video1234",
        ] {
            assert!(!is_camera_path(bad), "{bad}");
        }
    }

    #[test]
    fn rows_lose_their_padding() {
        // Two RGB pixels a row, padded to 8 bytes.
        let bytes = [1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12];
        let f = picture(PixelFormat::RGB3, 2, 2, 8, &bytes);
        assert_eq!(f.map(|f| f.rgb), Some((1..=12).collect()));
        assert!(picture(PixelFormat::RGB3, 2, 2, 8, &bytes[..13]).is_none());
        let grey = picture(PixelFormat::YUYV, 2, 1, 4, &[126, 128, 126, 128]);
        assert_eq!(grey.map(|f| f.rgb.len()), Some(6));
    }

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
