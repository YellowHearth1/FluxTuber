//! «Дивиться туди, куди ви»: the chosen part moves and turns towards where the streamer looks,
//! the head by the camera or the mouse pointer (the «Камера» page chooses).

use fluxtuber_format::Part;
use fluxtuber_format::manifest::MAX_LOOK_TURN;
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, LookKnob, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

pub(super) fn look<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.look.is_some())
        .label(t!("arrange-gaze"))
        .on_toggle(|on| msg(ArrangeMsg::Gaze(on)));
    let Some(l) = part.look else {
        return column![toggle, widgets::muted(t!("arrange-gaze-hint"), c)]
            .spacing(size::XS)
            .into();
    };
    // Up to a tenth of the canvas each way, like a hop; a file can say more.
    let most = side as f32 / 10.0;
    let release = msg(ArrangeMsg::SlideEnd);
    let knob = |label: String, value: f32, range: std::ops::RangeInclusive<f32>, which| {
        column![
            widgets::muted(label, c),
            slider(
                range.clone(),
                value.clamp(*range.start(), *range.end()),
                move |v| { msg(ArrangeMsg::GazeSet(which, v)) }
            )
            .step(0.5_f32)
            .on_release(release.clone()),
        ]
        .spacing(size::XS)
    };
    column![
        toggle,
        widgets::muted(t!("arrange-gaze-hint-on"), c),
        knob(
            t!("arrange-gaze-x", px = format!("{:.0}", l.x_px)),
            l.x_px,
            -most..=most,
            LookKnob::X
        ),
        knob(
            t!("arrange-gaze-y", px = format!("{:.0}", l.y_px)),
            l.y_px,
            -most..=most,
            LookKnob::Y
        ),
        knob(
            t!("arrange-gaze-turn", deg = format!("{:.0}", l.turn_deg)),
            l.turn_deg,
            -MAX_LOOK_TURN..=MAX_LOOK_TURN,
            LookKnob::Turn
        ),
        knob(
            t!("arrange-gaze-tilt", deg = format!("{:.0}", l.tilt_deg)),
            l.tilt_deg,
            -MAX_LOOK_TURN..=MAX_LOOK_TURN,
            LookKnob::Tilt
        ),
        checkbox(l.round)
            .label(t!("arrange-gaze-round"))
            .on_toggle(|on| msg(ArrangeMsg::GazeRound(on))),
    ]
    .spacing(size::XS)
    .into()
}
