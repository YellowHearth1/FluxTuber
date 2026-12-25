//! Sprite sheets in the open «Розставити частини»: the board draws one frame of a sheet, so a
//! picture is decoded again whenever a part's sheet changes, by an edit or by undo.

use std::collections::HashMap;

use fluxtuber_format::manifest::{MAX_SHEET_FPS, MAX_SHEET_SIDE};
use fluxtuber_format::{Part, Sheet, Visibility};

use super::Arrange;
use crate::app::picture::{decode_frame, decode_frames};
use crate::avatar_pose::Placed;

/// Columns or rows the window offers; bigger sheets can still be written in the file.
pub const MAX_SIDE_HERE: u32 = 16;

/// A sheet the overlay can play: at least two frames, and the still frame inside the sheet.
pub fn playable(mut sheet: Sheet) -> Sheet {
    sheet.columns = sheet.columns.clamp(1, MAX_SHEET_SIDE);
    sheet.rows = sheet.rows.clamp(1, MAX_SHEET_SIDE);
    if sheet.frames() < 2 {
        sheet.columns = 2;
    }
    sheet.fps = sheet.fps.clamp(0.0, MAX_SHEET_FPS);
    sheet.frame = sheet.frame.min(sheet.frames() - 1);
    sheet
}

/// Makes the part's picture a sheet (or a single picture again with `None`). The pivot keeps its
/// place relative to the frame: the middle of the whole picture becomes the middle of a frame.
pub fn set(part: &mut Part, sheet: Option<Sheet>) {
    let grid = |s: Option<Sheet>| s.map_or((1.0, 1.0), |s| (s.columns as f32, s.rows as f32));
    let (old_columns, old_rows) = grid(part.sheet);
    let sheet = sheet.map(playable);
    let (columns, rows) = grid(sheet);
    part.pivot_x *= old_columns / columns;
    part.pivot_y *= old_rows / rows;
    part.sheet = sheet;
}

impl Arrange {
    /// Decodes again every picture whose part now shows it as another sheet or as a whole. A
    /// picture shared by several parts is decoded as the first sheet among them.
    pub(super) fn sync_sheets(&mut self) {
        let Some(archive) = &self.archive else {
            return;
        };
        let mut wanted: HashMap<&str, Option<Sheet>> = HashMap::new();
        for part in &self.parts {
            if let Some(path) = &part.image {
                let want = part.sheet.filter(Sheet::is_valid);
                let slot = wanted.entry(path.as_str()).or_insert(want);
                if slot.is_none() {
                    *slot = want;
                }
            }
        }
        for (path, want) in wanted {
            if self.pictures.get(path).is_none_or(|p| p.sheet == want) {
                continue;
            }
            if let Some(bytes) = archive.images.get(path)
                && let Some(picture) = decode_frame(bytes, want)
            {
                self.pictures.insert(path.to_owned(), picture);
            }
        }
    }
}

/// The frame a playing sheet shows `ms` after it appeared, as the overlay counts (sheets.js).
pub fn index(sheet: Sheet, ms: u32) -> u32 {
    let count = sheet.frames().max(1);
    if sheet.fps <= 0.0 {
        return sheet.frame.min(count - 1);
    }
    let i = (f64::from(ms) * f64::from(sheet.fps) / 1000.0) as u32;
    if sheet.once {
        i.min(count - 1)
    } else {
        i % count
    }
}

/// The name a frame of a playing sheet is kept under among the pictures. Picture paths never
/// hold `#`, so these never meet a real picture.
fn frame_key(path: &str, sheet: Sheet, index: u32) -> String {
    format!("{path}#{}x{}#{index}", sheet.columns, sheet.rows)
}

/// A sheet that changes frames on its own.
fn plays(sheet: Option<Sheet>) -> Option<Sheet> {
    sheet.filter(|s| s.is_valid() && s.fps > 0.0)
}

impl Arrange {
    /// While the live preview runs, every frame of the sheets that play is decoded; when it
    /// stops, the frames are let go.
    pub(super) fn sync_frames(&mut self) {
        if !self.preview {
            self.pictures.retain(|key, _| !key.contains('#'));
            return;
        }
        let Some(archive) = &self.archive else {
            return;
        };
        for part in &self.parts {
            let (Some(path), Some(sheet)) = (&part.image, plays(part.sheet)) else {
                continue;
            };
            if self.pictures.contains_key(&frame_key(path, sheet, 0)) {
                continue;
            }
            let Some(bytes) = archive.images.get(path) else {
                continue;
            };
            for (i, frame) in (0..).zip(decode_frames(bytes, sheet)) {
                self.pictures.insert(frame_key(path, sheet, i), frame);
            }
        }
    }

    /// In the live preview, points each playing sheet's part at the frame due now.
    pub(super) fn play_sheets(&self, placed: &mut [Placed], ms: u32) {
        for p in placed {
            let Some(part) = self.parts.iter().find(|part| part.id == p.id) else {
                continue;
            };
            if let Some(sheet) = plays(part.sheet) {
                // A talking mouth that starts again counts from when the speech began.
                let since = match crate::arrange::talk_started(ms) {
                    Some(start) if sheet.restart && part.mouth == Visibility::Open => ms - start,
                    _ => ms,
                };
                let key = frame_key(&p.image, sheet, index(sheet, since));
                if self.pictures.contains_key(&key) {
                    p.image = key;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_follow_the_clock_like_the_overlay() {
        let s = Sheet {
            columns: 2,
            rows: 2,
            fps: 4.0,
            once: false,
            restart: false,
            frame: 1,
        };
        let at = |s: Sheet, ms: u32| index(s, ms);
        assert_eq!(
            [at(s, 0), at(s, 260), at(s, 760), at(s, 1000)],
            [0, 1, 3, 0]
        );
        assert_eq!(
            at(Sheet { once: true, ..s }, 5000),
            3,
            "once stops on the last"
        );
        assert_eq!(at(Sheet { fps: 0.0, ..s }, 5000), 1, "still on its frame");
    }

    #[test]
    fn a_sheet_from_the_window_can_always_be_played() {
        let one = Sheet {
            columns: 1,
            rows: 1,
            fps: 99.0,
            once: false,
            restart: false,
            frame: 7,
        };
        let fixed = playable(one);
        assert!(fixed.is_valid(), "{fixed:?}");
        assert_eq!(
            (fixed.columns, fixed.fps, fixed.frame),
            (2, MAX_SHEET_FPS, 1)
        );
    }

    #[test]
    fn the_pivot_keeps_its_place_in_the_frame() {
        let mut part: Part = serde_json::from_value(serde_json::json!({
            "id": "p", "image": "images/a.png", "pivot_x": 200, "pivot_y": 50
        }))
        .expect("a part");
        let sheet = |columns, rows| Sheet {
            columns,
            rows,
            fps: 8.0,
            once: false,
            restart: false,
            frame: 0,
        };
        set(&mut part, Some(sheet(4, 1)));
        assert_eq!((part.pivot_x, part.pivot_y), (50.0, 50.0));
        set(&mut part, Some(sheet(2, 2)));
        assert_eq!((part.pivot_x, part.pivot_y), (100.0, 25.0));
        set(&mut part, None);
        assert_eq!((part.pivot_x, part.pivot_y), (200.0, 50.0));
    }
}
