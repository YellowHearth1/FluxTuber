//! How the chosen part's picture mixes with the parts under it: how see-through it is, its
//! blend mode as in a drawing program, and a colour it is multiplied by (docs/FORMAT.md,
//! `opacity`, `blend` and `tint`).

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

/// Tints to choose from: none, then light colours that keep a drawing readable. White would
/// change nothing, so "none" stands for it.
const TINTS: [Option<&str>; 9] = [
    None,
    Some("#ff9999"),
    Some("#ffcc88"),
    Some("#ffee88"),
    Some("#aaee99"),
    Some("#99ddff"),
    Some("#aaaaff"),
    Some("#ddaaff"),
    Some("#bbbbbb"),
];

fn tint_name(tint: Option<&str>) -> String {
    let key = match tint {
        None => "arrange-tint-none",
        Some("#ff9999") => "arrange-tint-red",
        Some("#ffcc88") => "arrange-tint-orange",
        Some("#ffee88") => "arrange-tint-yellow",
        Some("#aaee99") => "arrange-tint-green",
        Some("#99ddff") => "arrange-tint-sky",
        Some("#aaaaff") => "arrange-tint-blue",
        Some("#ddaaff") => "arrange-tint-violet",
        Some("#bbbbbb") => "arrange-tint-grey",
        Some(own) => return own.to_owned(),
    };
    crate::i18n::LOADER.get(key)
}

/// The tint choices, with the part's own tint added when it is not one of them (for example
/// one written by hand), so choosing again never loses it.
fn tint_picks(current: Option<&str>) -> Vec<widgets::Pick<Option<String>>> {
    let mut all: Vec<Option<&str>> = TINTS.to_vec();
    if !all.contains(&current) {
        all.push(current);
    }
    all.into_iter()
        .map(|t| widgets::Pick {
            value: t.map(str::to_owned),
            label: tint_name(t),
        })
        .collect()
}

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
        widgets::choose(
            t!("arrange-tint"),
            tint_picks(part.tint.as_deref()),
            part.tint.clone(),
            |tint| msg(ArrangeMsg::Tint(tint)),
        ),
    ]
    .spacing(size::XS);
    if part.blend != Blend::Normal {
        out = out.push(widgets::muted(t!("arrange-blend-hint"), c));
    }
    out.into()
}
