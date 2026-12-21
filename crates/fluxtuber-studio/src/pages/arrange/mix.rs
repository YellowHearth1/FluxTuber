//! How the chosen part's picture mixes with the parts under it: how see-through it is and its
//! blend mode, as in a drawing program (docs/FORMAT.md, `opacity` and `blend`).

use fluxtuber_format::{Blend, Part};
use iced::Element;
use iced::widget::{column, slider};

use super::msg;
use crate::app::{ArrangeMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

const BLENDS: [Blend; 5] = [
    Blend::Normal,
    Blend::Multiply,
    Blend::Screen,
    Blend::Add,
    Blend::Overlay,
];

fn blend_name(blend: Blend) -> String {
    match blend {
        Blend::Normal => t!("arrange-blend-normal"),
        Blend::Multiply => t!("arrange-blend-multiply"),
        Blend::Screen => t!("arrange-blend-screen"),
        Blend::Add => t!("arrange-blend-add"),
        Blend::Overlay => t!("arrange-blend-overlay"),
    }
}

pub(super) fn mix<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let pct: f32 = (part.opacity * 100.0).round();
    let mut out = column![
        widgets::muted(t!("arrange-opacity", pct = format!("{pct:.0}")), c),
        slider(0.0..=100.0, pct, |v| msg(ArrangeMsg::Opacity(v / 100.0)))
            .step(1.0_f32)
            .on_release(msg(ArrangeMsg::SlideEnd)),
        widgets::choose(
            t!("arrange-blend"),
            widgets::picks(&BLENDS, blend_name),
            part.blend,
            |b| msg(ArrangeMsg::Blend(b)),
        ),
    ]
    .spacing(size::XS);
    if part.blend != Blend::Normal {
        out = out.push(widgets::muted(t!("arrange-blend-hint"), c));
    }
    out.into()
}
