//! Storing the streamer's own vowels for the microphone in the program, as the microphone page
//! does in the browser: press a vowel, say it long, and the middle F1 and F2 of about a second
//! of voice are kept with the microphone's settings.

use std::time::{Duration, Instant};

use fluxtuber_format::Vowel;
use serde::Serialize;

use super::{LocalMic, vowel};
use crate::library::LibraryError;

/// Frames of one vowel stored at a time: about a second of voice.
const FRAMES: usize = 40;
/// How long FluxTuber waits for the voice while storing a vowel.
const WAIT: Duration = Duration::from_secs(8);

/// A vowel being stored now.
#[derive(Debug)]
pub(super) struct Storing {
    vowel: Vowel,
    frames: Vec<(f64, f64)>,
    until: Instant,
}

/// How the last storing ended, for the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stored {
    pub vowel: Vowel,
    /// `false` when no voice came in time.
    pub ok: bool,
}

/// Where storing stands, for the window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct VowelView {
    /// The vowel being stored now.
    pub storing: Option<Vowel>,
    /// How the last one ended.
    pub last: Option<Stored>,
    /// The vowels stored so far.
    pub stored: Vec<Vowel>,
}

impl LocalMic {
    /// Starts storing a vowel from the next voice.
    pub fn store_vowel(&self, vowel: Vowel) {
        *self.storing.lock().unwrap_or_else(|p| p.into_inner()) = Some(Storing {
            vowel,
            frames: Vec::new(),
            until: Instant::now() + WAIT,
        });
    }

    /// Forgets every stored vowel.
    pub fn clear_vowels(&self) -> Result<(), LibraryError> {
        let mut settings = self.settings();
        settings.vowels.clear();
        self.set(settings)?;
        *self.storing.lock().unwrap_or_else(|p| p.into_inner()) = None;
        *self.last_stored.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    /// The streamer's own vowels.
    pub fn mine(&self) -> vowel::Mine {
        self.settings
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .vowels
            .clone()
    }

    /// One frame of voice with its formants, while a vowel is being stored. `true` when it was
    /// stored just now.
    pub(super) fn hear_for_store(&self, formants: Option<(f64, f64)>) -> bool {
        self.time_out();
        let done = {
            let mut storing = self.storing.lock().unwrap_or_else(|p| p.into_inner());
            let Some(s) = storing.as_mut() else {
                return false;
            };
            if let Some(f) = formants {
                s.frames.push(f);
            }
            if s.frames.len() < FRAMES {
                return false;
            }
            storing.take()
        };
        let Some(s) = done else { return false };
        let Some(middle) = vowel::middle(&s.frames).filter(|m| vowel::plausible(*m)) else {
            self.finish(s.vowel, false);
            return false;
        };
        let mut settings = self.settings();
        settings.vowels.insert(s.vowel, middle);
        let ok = self.set(settings).is_ok();
        self.finish(s.vowel, ok);
        ok
    }

    /// Where storing stands.
    pub fn vowel_view(&self) -> VowelView {
        self.time_out();
        VowelView {
            storing: self
                .storing
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
                .map(|s| s.vowel),
            last: *self.last_stored.lock().unwrap_or_else(|p| p.into_inner()),
            stored: self.mine().into_keys().collect(),
        }
    }

    /// Ends a storing that waited too long for the voice.
    fn time_out(&self) {
        let late = {
            let mut storing = self.storing.lock().unwrap_or_else(|p| p.into_inner());
            match storing.as_ref() {
                Some(s) if Instant::now() >= s.until => storing.take(),
                _ => None,
            }
        };
        if let Some(s) = late {
            self.finish(s.vowel, false);
        }
    }

    fn finish(&self, vowel: Vowel, ok: bool) {
        *self.last_stored.lock().unwrap_or_else(|p| p.into_inner()) = Some(Stored { vowel, ok });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_of_voice_stores_the_vowel_and_silence_runs_out() {
        let mic = LocalMic::default();
        mic.store_vowel(Vowel::A);
        assert_eq!(mic.vowel_view().storing, Some(Vowel::A));
        for i in 0..FRAMES {
            let f1 = if i == 0 { 1000.0 } else { 650.0 };
            assert_eq!(mic.hear_for_store(Some((f1, 1150.0))), i + 1 == FRAMES);
        }
        let view = mic.vowel_view();
        assert_eq!(view.storing, None);
        assert_eq!(view.stored, [Vowel::A]);
        assert_eq!(
            view.last,
            Some(Stored {
                vowel: Vowel::A,
                ok: true
            })
        );
        assert_eq!(
            mic.mine()[&Vowel::A],
            [650.0, 1150.0],
            "the middle, not one odd frame"
        );

        // Nothing heard in time.
        *mic.storing.lock().expect("storing") = Some(Storing {
            vowel: Vowel::O,
            frames: Vec::new(),
            until: Instant::now(),
        });
        assert!(!mic.hear_for_store(Some((500.0, 900.0))));
        assert_eq!(
            mic.vowel_view().last,
            Some(Stored {
                vowel: Vowel::O,
                ok: false
            })
        );
        assert_eq!(mic.vowel_view().stored, [Vowel::A]);

        mic.clear_vowels().expect("clear");
        assert_eq!(mic.vowel_view(), VowelView::default());
    }
}
