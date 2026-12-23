//! Sprite sheets in the open «Розставити частини»: the board draws one frame of a sheet, so a
//! picture is decoded again whenever a part's sheet changes, by an edit or by undo.

use std::collections::HashMap;

use fluxtuber_format::manifest::{MAX_SHEET_FPS, MAX_SHEET_SIDE};
use fluxtuber_format::{Part, Sheet};

use super::Arrange;
use crate::app::picture::decode_frame;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_from_the_window_can_always_be_played() {
        let one = Sheet {
            columns: 1,
            rows: 1,
            fps: 99.0,
            once: false,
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
