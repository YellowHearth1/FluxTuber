//! Listening to a microphone with `cpal` (ALSA on Linux). The stream lives on a thread of its
//! own, because a `cpal` stream may not move between threads; the audio callback only sums
//! squares and sends one loudness value, with the window's first channel for the vowel ear,
//! every [`WINDOW_MS`] milliseconds.

use std::sync::mpsc as std_mpsc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample as _, SampleFormat, SizedSample};
use tokio::sync::mpsc;

use super::Window;

/// How much sound one loudness value covers.
const WINDOW_MS: u32 = 20;

/// How long opening a microphone may take. A sound server with no session manager can keep
/// an ALSA device from opening for ever; the streamer then hears why instead of waiting.
const OPEN_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// A microphone the system offers.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Device {
    /// Stays the same across restarts where the system allows; saved in the settings.
    pub id: String,
    /// What the system calls it.
    pub name: String,
}

/// The microphones the system offers now; none when it offers no sound system.
pub fn devices() -> Vec<Device> {
    let host = cpal::default_host();
    let Ok(list) = host.input_devices() else {
        return Vec::new();
    };
    list.filter_map(|d| {
        let id = d.id().ok()?.to_string();
        let name = d
            .description()
            .map(|desc| desc.name().to_owned())
            .unwrap_or_else(|_| id.clone());
        Some(Device { id, name })
    })
    .collect()
}

/// Keeps the microphone open; dropping it closes the microphone.
pub struct Listening {
    _stop: std_mpsc::Sender<()>,
}

/// Opens a microphone (`None`: the system's default) and sends every [`WINDOW_MS`]
/// milliseconds of sound. Returns the device's name, or why it could not open.
pub fn start(
    device: Option<&str>,
    out: mpsc::Sender<Window>,
) -> Result<(Listening, String), String> {
    let (stop, stopped) = std_mpsc::channel::<()>();
    let (ready, opened) = std_mpsc::channel::<Result<String, String>>();
    let wanted = device.map(str::to_owned);
    std::thread::Builder::new()
        .name("fluxtuber-mic".into())
        .spawn(move || match open(wanted.as_deref(), out) {
            Ok((stream, name)) => {
                let _ = ready.send(Ok(name));
                // Waits until the sender is dropped; then the stream closes with this thread.
                let _ = stopped.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    let name = opened.recv_timeout(OPEN_WAIT).map_err(|e| match e {
        std_mpsc::RecvTimeoutError::Timeout => {
            "the microphone did not open within 5 seconds; is the sound server running?".to_owned()
        }
        std_mpsc::RecvTimeoutError::Disconnected => "the microphone thread stopped".to_owned(),
    })??;
    Ok((Listening { _stop: stop }, name))
}

fn open(device: Option<&str>, out: mpsc::Sender<Window>) -> Result<(cpal::Stream, String), String> {
    let host = cpal::default_host();
    let device = match device {
        Some(id) => {
            let id = id
                .parse()
                .map_err(|_| format!("unknown microphone {id:?}"))?;
            host.device_by_id(&id)
        }
        None => host.default_input_device(),
    }
    .ok_or_else(|| "no such microphone".to_owned())?;
    let name = device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_default();
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    let window = (config.sample_rate * WINDOW_MS / 1000).max(1) as usize
        * usize::from(config.channels.max(1));
    let stream = match format {
        SampleFormat::I16 => build::<i16>(&device, config, window, out),
        SampleFormat::I32 => build::<i32>(&device, config, window, out),
        SampleFormat::U16 => build::<u16>(&device, config, window, out),
        SampleFormat::F32 => build::<f32>(&device, config, window, out),
        other => {
            return Err(format!(
                "the microphone gives {other} samples, which FluxTuber does not read"
            ));
        }
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, name))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    window: usize,
    out: mpsc::Sender<Window>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut sum = 0.0_f64;
    let mut count = 0_usize;
    let channels = usize::from(config.channels.max(1));
    let rate = config.sample_rate;
    let mut mono = Vec::with_capacity(window / channels + 1);
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            for &s in data {
                let v = f32::from_sample(s);
                if count.is_multiple_of(channels) {
                    mono.push(v);
                }
                sum += f64::from(v) * f64::from(v);
                count += 1;
                if count >= window {
                    let full =
                        std::mem::replace(&mut mono, Vec::with_capacity(window / channels + 1));
                    // A full queue means the server is behind; this window is dropped.
                    let _ = out.try_send(Window {
                        rms: (sum / count as f64).sqrt() as f32,
                        mono: full,
                        rate,
                    });
                    sum = 0.0;
                    count = 0;
                }
            }
        },
        |e| tracing::warn!("microphone: {e}"),
        None,
    )
}
