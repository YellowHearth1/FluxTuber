//! Remix's advanced lip sync (`advanced_lipsync`): a mouth drawn as one strip of 14 frames.
//! Remix shows the frame of the sound its lip sync hears, in the phoneme order of the
//! godot-lip-sync code it ships (`phonemes.gd`: tS, s, t, e, v, I, O, b, r, u, A, g, l), and the
//! last frame while silent (`sprite_object.gd`, `advanced_lipsyc`). Read from those files; no
//! Remix code is used.
//!
//! FluxTuber's own vowel mouths take the five vowel frames, and the silent frame stays as the
//! closed mouth. The consonant frames have no FluxTuber mouth to go to.

use fluxtuber_format::Sheet;
use fluxtuber_format::manifest::{Part, Visibility, Vowel};

use super::Builder;
use crate::error::WarningCode;
use crate::rig::Draft;

/// Frames in a lip sync strip, side by side, as Remix cuts it.
pub(super) const FRAMES: u32 = 14;
/// The frame Remix shows while the person is silent.
const SILENT: u32 = 13;
/// Where FluxTuber's vowels are in the strip.
const VOWELS: [(Vowel, u32, &str); 5] = [
    (Vowel::A, 10, "a"),
    (Vowel::I, 5, "i"),
    (Vowel::U, 9, "u"),
    (Vowel::E, 3, "e"),
    (Vowel::O, 6, "o"),
];

/// The strip, standing on one frame.
pub(super) fn sheet(frame: u32) -> Sheet {
    Sheet {
        columns: FRAMES,
        rows: 1,
        fps: 0.0,
        once: false,
        restart: false,
        frame,
    }
}

/// The strip standing on its silent frame, for a lip sync mouth that can not be split.
pub(super) fn silent() -> Sheet {
    sheet(SILENT)
}

/// One lip sync mouth as FluxTuber mouths: the closed mouth on the silent frame, with the
/// part's own id, and a talking mouth for each vowel beside it, with the same place.
pub(super) fn mouths(part: &Part) -> Vec<Part> {
    let mut closed = part.clone();
    closed.sheet = Some(silent());
    closed.mouth = Visibility::Closed;
    let mut out = vec![closed];
    for (vowel, frame, letter) in VOWELS {
        let mut open = part.clone();
        open.id = format!("{}-{letter}", part.id);
        open.name = format!("{} ({letter})", part.name);
        open.sheet = Some(sheet(frame));
        open.mouth = Visibility::Open;
        open.vowel = Some(vowel);
        out.push(open);
    }
    out
}

impl Builder<'_, '_> {
    /// Keeps one part. A mouth from Remix's advanced lip sync becomes a closed mouth and a
    /// mouth for each vowel (see [`lips`]), unless it shows whether talking or not as set in
    /// Remix, or has parts hanging from it, which would hide with each mouth: then it stands on
    /// its silent frame, and the report says so.
    pub(super) fn push(
        &mut self,
        part: Part,
        size: Option<(u32, u32)>,
        visible: &[bool],
        lips: bool,
        has_children: bool,
        name: &str,
    ) {
        let mouths = if lips && part.image.is_some() {
            if part.mouth == Visibility::Any && !has_children {
                // The consonants' frames have no FluxTuber mouth to go to.
                self.warnings
                    .add(WarningCode::ExtraMouthShapesIgnored, name);
                mouths(&part)
            } else {
                self.warnings.add(WarningCode::AnimationIgnored, name);
                vec![part]
            }
        } else {
            vec![part]
        };
        for part in mouths {
            self.shown_in.push((part.id.clone(), visible.to_vec()));
            self.drafts.push(Draft { part, size });
        }
    }
}
