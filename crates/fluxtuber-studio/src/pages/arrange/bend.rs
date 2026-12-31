//! Whether the chosen part bends along its length, like a tail, hair or a rope, and how it
//! swings, sags and wags. The window draws its curl, sag and wag (app/bend.rs); its swing as the avatar moves is the overlay's.

use fluxtuber_format::Part;
use fluxtuber_format::manifest::MAX_BEND_DEG;
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, BendKnob, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

pub(super) fn bend<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.bend.is_some())
        .label(t!("arrange-bend"))
        .on_toggle(|on| msg(ArrangeMsg::Bend(on)));
    let Some(b) = part.bend.clone() else {
        return toggle.into();
    };
    let release = msg(ArrangeMsg::SlideEnd);
    let knob = |k: BendKnob| move |v: f32| msg(ArrangeMsg::BendSet(k, v));
    let mut out = column![
        toggle,
        widgets::muted(t!("arrange-bend-hint"), c),
        widgets::muted(
            t!("arrange-bend-stiffness", n = format!("{:.0}", b.stiffness)),
            c
        ),
        slider(
            1.0..=60.0,
            b.stiffness.clamp(1.0, 60.0),
            knob(BendKnob::Stiffness)
        )
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-bend-damping",
                pct = format!("{:.0}", b.damping * 100.0)
            ),
            c
        ),
        slider(0.0..=1.0, b.damping, knob(BendKnob::Damping))
            .step(0.05_f32)
            .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-bend-gravity",
                pct = format!("{:.0}", b.gravity * 100.0)
            ),
            c
        ),
        slider(-1.0..=1.0, b.gravity, knob(BendKnob::Gravity))
            .step(0.05_f32)
            .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-bend-wag",
                deg = format!("{:.0}", b.wag.map_or(0.0, |w| w.deg))
            ),
            c
        ),
        slider(
            0.0..=MAX_BEND_DEG / 2.0,
            b.wag.map_or(0.0, |w| w.deg),
            knob(BendKnob::WagDeg)
        )
        .step(1.0_f32)
        .on_release(release.clone()),
    ]
    .spacing(size::XS);
    if let Some(w) = b.wag {
        out = out
            .push(widgets::muted(
                t!(
                    "arrange-bend-wag-ms",
                    s = format!("{:.1}", w.period_ms as f32 / 1000.0)
                ),
                c,
            ))
            .push(
                slider(200.0..=4_000.0, w.period_ms as f32, knob(BendKnob::WagMs))
                    .step(100.0_f32)
                    .on_release(release),
            );
    }
    out.into()
}
