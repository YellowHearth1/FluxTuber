//! How the chosen part moves on its own: swaying like hair, and hopping when speech starts.

use fluxtuber_format::Part;
use fluxtuber_format::manifest::MAX_SQUASH;
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// How far and how fast the chosen part sways, when it does.
pub(super) fn sway<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.wobble.is_some())
        .label(t!("arrange-sway"))
        .on_toggle(|on| msg(ArrangeMsg::Sway(on)));
    let Some(w) = part.wobble else {
        return toggle.into();
    };
    // Up to a twentieth of the canvas; more looks like the part is falling off.
    let most = side as f32 / 20.0;
    let usual = fluxtuber_format::builder::sway(1080);
    let speed = if usual.x_freq > 0.0 {
        w.x_freq / usual.x_freq
    } else {
        1.0
    };
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(t!("arrange-sway-x", px = format!("{:.0}", w.x_amp)), c),
        slider(0.0..=most, w.x_amp.min(most), |v| msg(ArrangeMsg::SwayX(v)))
            .step(0.5_f32)
            .on_release(release.clone()),
        widgets::muted(t!("arrange-sway-y", px = format!("{:.0}", w.y_amp)), c),
        slider(0.0..=most, w.y_amp.min(most), |v| msg(ArrangeMsg::SwayY(v)))
            .step(0.5_f32)
            .on_release(release.clone()),
        widgets::muted(
            t!("arrange-sway-speed", pct = format!("{:.0}", speed * 100.0)),
            c
        ),
        slider(0.25..=3.0, speed.clamp(0.25, 3.0), |v| msg(
            ArrangeMsg::SwaySpeed(v)
        ))
        .step(0.05_f32)
        .on_release(release),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part hops when speech starts, how high and how much it squashes.
pub(super) fn hop<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.hop.is_some())
        .label(t!("arrange-hop"))
        .on_toggle(|on| msg(ArrangeMsg::Hop(on)));
    let Some(h) = part.hop else {
        return toggle.into();
    };
    // Up to a tenth of the canvas: higher and the part leaves the avatar.
    let most = side as f32 / 10.0;
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(
            t!("arrange-hop-height", px = format!("{:.0}", h.height_px)),
            c
        ),
        slider(0.0..=most, h.height_px.min(most), |v| msg(
            ArrangeMsg::HopHeight(v)
        ))
        .step(0.5_f32)
        .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-hop-squash",
                pct = format!("{:.0}", h.squash * 100.0)
            ),
            c
        ),
        slider(
            0.0..=MAX_SQUASH / 2.0,
            h.squash.min(MAX_SQUASH / 2.0),
            |v| { msg(ArrangeMsg::HopSquash(v)) }
        )
        .step(0.01_f32)
        .on_release(release),
    ]
    .spacing(size::XS)
    .into()
}
