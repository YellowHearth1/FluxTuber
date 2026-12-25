//! Whether the chosen part's picture is a sprite sheet: frames side by side that OBS plays one
//! after another (docs/FORMAT.md, `sheet`). The board shows one frame.

use fluxtuber_format::{Part, Sheet};
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, MAX_SHEET_SIDE_HERE, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

/// Fastest speed the slider offers; faster sheets are rare and can be written in the file.
const MAX_FPS_HERE: f32 = 30.0;

/// A new sheet: two frames side by side, eight a second.
const NEW: Sheet = Sheet {
    columns: 2,
    rows: 1,
    fps: 8.0,
    once: false,
    restart: false,
    frame: 0,
};

/// `whole` is the size of the picture file, to tell when the frames can not be equal.
pub(super) fn sheet<'a>(part: &Part, whole: Option<(u32, u32)>, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.sheet.is_some())
        .label(t!("arrange-sheet"))
        .on_toggle(|on| msg(ArrangeMsg::Sheet(on.then_some(NEW))));
    let Some(s) = part.sheet else {
        return toggle.into();
    };
    let release = msg(ArrangeMsg::SlideEnd);
    let side = MAX_SHEET_SIDE_HERE as f32;
    let mut out = column![
        toggle,
        widgets::muted(t!("arrange-sheet-hint"), c),
        widgets::muted(t!("arrange-sheet-columns", n = s.columns.to_string()), c),
        slider(
            1.0..=side,
            s.columns.min(MAX_SHEET_SIDE_HERE) as f32,
            move |v| {
                msg(ArrangeMsg::SheetSlide(Sheet {
                    columns: v as u32,
                    ..s
                }))
            }
        )
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-sheet-rows", n = s.rows.to_string()), c),
        slider(
            1.0..=side,
            s.rows.min(MAX_SHEET_SIDE_HERE) as f32,
            move |v| {
                msg(ArrangeMsg::SheetSlide(Sheet {
                    rows: v as u32,
                    ..s
                }))
            }
        )
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-sheet-fps", n = format!("{:.0}", s.fps)), c),
        slider(0.0..=MAX_FPS_HERE, s.fps.min(MAX_FPS_HERE), move |v| {
            msg(ArrangeMsg::SheetSlide(Sheet { fps: v, ..s }))
        })
        .step(1.0_f32)
        .on_release(release.clone()),
    ]
    .spacing(size::XS);
    if let Some((w, h)) = whole.filter(|&(w, h)| uneven(s, w, h)) {
        let text = t!(
            "arrange-sheet-uneven",
            width = w.to_string(),
            height = h.to_string()
        );
        out = out.push(widgets::status(text, Tone::Wait, c));
    }
    if s.fps > 0.0 {
        out = out
            .push(
                checkbox(s.once)
                    .label(t!("arrange-sheet-once"))
                    .on_toggle(move |once| msg(ArrangeMsg::Sheet(Some(Sheet { once, ..s })))),
            )
            .push(
                checkbox(s.restart)
                    .label(t!("arrange-sheet-restart"))
                    .on_toggle(move |restart| msg(ArrangeMsg::Sheet(Some(Sheet { restart, ..s })))),
            );
    } else {
        let last = (s.frames().max(2) - 1) as f32;
        out = out
            .push(widgets::muted(
                t!("arrange-sheet-frame", n = (s.frame + 1).to_string()),
                c,
            ))
            .push(
                slider(0.0..=last, s.frame as f32, move |v| {
                    msg(ArrangeMsg::SheetSlide(Sheet {
                        frame: v as u32,
                        ..s
                    }))
                })
                .step(1.0_f32)
                .on_release(release),
            );
    }
    out.into()
}

/// True when the picture does not split into equal whole frames: most often because its empty
/// edges were cut off when it was added, before it was marked as a sheet.
fn uneven(s: Sheet, width: u32, height: u32) -> bool {
    !width.is_multiple_of(s.columns.max(1)) || !height.is_multiple_of(s.rows.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_must_split_the_picture_evenly() {
        let four = Sheet { columns: 4, ..NEW };
        assert!(!uneven(four, 400, 100));
        assert!(uneven(four, 398, 100), "two pixels were cut off");
        assert!(uneven(Sheet { rows: 3, ..four }, 400, 100));
    }
}
