//! Whether the chosen part's picture is a sprite sheet: frames side by side that OBS plays one
//! after another (docs/FORMAT.md, `sheet`). The board shows one frame.

use fluxtuber_format::{Part, Sheet};
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, MAX_SHEET_SIDE_HERE, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// Fastest speed the slider offers; faster sheets are rare and can be written in the file.
const MAX_FPS_HERE: f32 = 30.0;

/// A new sheet: two frames side by side, eight a second.
const NEW: Sheet = Sheet {
    columns: 2,
    rows: 1,
    fps: 8.0,
    once: false,
    frame: 0,
};

pub(super) fn sheet<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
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
    if s.fps > 0.0 {
        out = out.push(
            checkbox(s.once)
                .label(t!("arrange-sheet-once"))
                .on_toggle(move |once| msg(ArrangeMsg::Sheet(Some(Sheet { once, ..s })))),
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
