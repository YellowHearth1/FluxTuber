//! Sprite sheets: one picture holding several frames of a part's animation in a grid, played
//! one frame at a time (docs/FORMAT.md, `sheet`).

use serde::{Deserialize, Serialize};

use super::is_false;

/// Most columns or rows in one sheet.
pub const MAX_SHEET_SIDE: u32 = 64;
/// Most frames in one sheet.
pub const MAX_SHEET_FRAMES: u32 = 256;
/// Fastest playback, in frames a second.
pub const MAX_SHEET_FPS: f32 = 60.0;

/// A part's picture cut into `columns` × `rows` equal frames, counted left to right, then
/// top to bottom. The part is placed by one frame: its pivot is inside a frame, not the whole
/// picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub columns: u32,
    #[serde(default = "one")]
    pub rows: u32,
    /// Frames a second; `0` shows `frame` and stands still.
    #[serde(default)]
    pub fps: f32,
    /// Plays once and stays on the last frame instead of starting again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub once: bool,
    /// Plays from the first frame again each time the part appears, like a mouth that opens
    /// when speech starts; otherwise the sheet keeps its own time while hidden.
    #[serde(default, skip_serializing_if = "is_false")]
    pub restart: bool,
    /// The frame shown when `fps` is `0`, counted from `0`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub frame: u32,
}

fn one() -> u32 {
    1
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Sheet {
    /// How many frames the sheet holds.
    pub fn frames(&self) -> u32 {
        self.columns.saturating_mul(self.rows)
    }

    /// The size of one frame of a picture this big.
    pub fn frame_size(&self, width: f32, height: f32) -> (f32, f32) {
        (
            width / self.columns.max(1) as f32,
            height / self.rows.max(1) as f32,
        )
    }

    /// Whether the numbers make a sheet that can be played.
    pub fn is_valid(&self) -> bool {
        (1..=MAX_SHEET_SIDE).contains(&self.columns)
            && (1..=MAX_SHEET_SIDE).contains(&self.rows)
            && self.frames() <= MAX_SHEET_FRAMES
            && self.frames() > 1
            && self.fps.is_finite()
            && (0.0..=MAX_SHEET_FPS).contains(&self.fps)
            && self.frame < self.frames()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(columns: u32, rows: u32, fps: f32, frame: u32) -> Sheet {
        Sheet {
            columns,
            rows,
            fps,
            once: false,
            restart: false,
            frame,
        }
    }

    #[test]
    fn only_playable_sheets_are_valid() {
        assert!(sheet(4, 1, 8.0, 0).is_valid());
        assert!(sheet(2, 2, 0.0, 3).is_valid());
        assert!(
            !sheet(1, 1, 8.0, 0).is_valid(),
            "one frame is just a picture"
        );
        assert!(!sheet(2, 2, 0.0, 4).is_valid(), "no fifth frame");
        assert!(!sheet(4, 1, 61.0, 0).is_valid());
        assert!(!sheet(0, 4, 8.0, 0).is_valid());
        assert_eq!(sheet(4, 2, 8.0, 0).frame_size(400.0, 100.0), (100.0, 50.0));
    }
}
