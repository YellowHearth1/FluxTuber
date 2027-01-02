//! What the whole avatar does while talking (docs/FORMAT.md, `effects`): how it jumps (not at
//! all, once at the start, again and again, or with the loudness of the voice) and whether it
//! screams when the voice is very loud. Also whether it is pixel art, which is drawn sharp.

use fluxtuber_format::manifest::MAX_SQUISH;
use fluxtuber_format::{Bounce, BounceKind, Part, Scream, Visibility};
use iced::Element;
use iced::widget::{checkbox, column, slider};

use super::msg;
use crate::app::{ArrangeMsg, JUMP_MS, MAX_JUMP_PX, MAX_SHAKE_PX, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

const KINDS: [Option<BounceKind>; 4] = [
    None,
    Some(BounceKind::Start),
    Some(BounceKind::Rhythm),
    Some(BounceKind::Loudness),
];

fn kind_name(kind: Option<BounceKind>) -> String {
    match kind {
        None => t!("arrange-jump-off"),
        Some(BounceKind::Start) => t!("arrange-jump-start"),
        Some(BounceKind::Rhythm) => t!("arrange-jump-rhythm"),
        Some(BounceKind::Loudness) => t!("arrange-jump-loudness"),
    }
}

pub(super) fn jump<'a>(bounce: Option<Bounce>, side: u32, c: Colors) -> Element<'a, Message> {
    let mut out = column![
        widgets::heading(t!("arrange-jump-title")),
        widgets::choose(
            t!("arrange-jump"),
            widgets::picks(&KINDS, kind_name),
            bounce.map(|b| b.kind),
            |k| msg(ArrangeMsg::Jump(k)),
        ),
    ]
    .spacing(size::XS);
    let Some(b) = bounce else {
        return out.into();
    };
    // A jump of more than half the canvas leaves the avatar out of its own picture.
    let highest = MAX_JUMP_PX.min(side as f32 / 2.0);
    let px: f32 = b.height_px.round();
    out = out.push(widgets::muted(
        t!("arrange-jump-height", px = format!("{px:.0}")),
        c,
    ));
    out = out.push(
        slider(0.0..=highest, b.height_px.min(highest), |v| {
            msg(ArrangeMsg::JumpHeight(v))
        })
        .step(1.0_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
    );
    if b.kind == BounceKind::Loudness {
        return out
            .push(widgets::muted(t!("arrange-jump-loudness-hint"), c))
            .into();
    }
    let ms: f32 = b.duration_ms as f32;
    out.push(widgets::muted(
        t!("arrange-jump-ms", ms = format!("{ms:.0}")),
        c,
    ))
    .push(
        slider(*JUMP_MS.start() as f32..=*JUMP_MS.end() as f32, ms, |v| {
            msg(ArrangeMsg::JumpMs(v))
        })
        .step(10.0_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
    )
    .into()
}

/// Whether the avatar screams, from what loudness and how much it shakes then.
pub(super) fn scream<'a>(
    scream: Option<Scream>,
    parts: &[Part],
    c: Colors,
) -> Element<'a, Message> {
    let mut out = column![
        checkbox(scream.is_some())
            .label(t!("arrange-scream"))
            .on_toggle(|on| msg(ArrangeMsg::Scream(on))),
    ]
    .spacing(size::XS);
    let Some(s) = scream else {
        return out.into();
    };
    if !parts.iter().any(|p| p.scream == Visibility::Open) {
        out = out.push(widgets::muted(t!("arrange-scream-no-part"), c));
    }
    let pct: f32 = (s.level * 100.0).round();
    let px: f32 = s.shake_px.round();
    out.push(widgets::muted(
        t!("arrange-scream-level", pct = format!("{pct:.0}")),
        c,
    ))
    .push(
        slider(0.0..=100.0, pct, |v| {
            msg(ArrangeMsg::ScreamLevel(v / 100.0))
        })
        .step(1.0_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
    )
    .push(widgets::muted(
        t!("arrange-scream-shake", px = format!("{px:.0}")),
        c,
    ))
    .push(
        slider(0.0..=MAX_SHAKE_PX, s.shake_px.min(MAX_SHAKE_PX), |v| {
            msg(ArrangeMsg::ScreamShake(v))
        })
        .step(1.0_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
    )
    .push(widgets::muted(t!("arrange-scream-hint"), c))
    .into()
}

/// Whether the avatar jumps once when its expression or a toggle changes.
pub(super) fn on_mood<'a>(on: bool, c: Colors) -> Element<'a, Message> {
    column![
        checkbox(on)
            .label(t!("arrange-jump-mood"))
            .on_toggle(|on| msg(ArrangeMsg::JumpOnMood(on))),
        widgets::muted(t!("arrange-jump-mood-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the whole avatar squashes and springs back when it blinks, and how much.
pub(super) fn squish<'a>(amount: Option<f32>, c: Colors) -> Element<'a, Message> {
    let mut out = column![
        checkbox(amount.is_some())
            .label(t!("arrange-squish"))
            .on_toggle(|on| msg(ArrangeMsg::SquishOnBlink(on))),
    ]
    .spacing(size::XS);
    if let Some(a) = amount {
        let pct = (a * 100.0).round();
        out = out
            .push(widgets::muted(
                t!("arrange-squish-amount", pct = format!("{pct:.0}")),
                c,
            ))
            .push(
                slider(1.0..=MAX_SQUISH * 100.0, pct, |v| {
                    msg(ArrangeMsg::SquishAmount(v / 100.0))
                })
                .step(1.0_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            );
    }
    out.into()
}

/// Whether the avatar is pixel art: scaled pictures keep sharp square pixels.
pub(super) fn pixel_art<'a>(on: bool, c: Colors) -> Element<'a, Message> {
    column![
        checkbox(on)
            .label(t!("arrange-pixel-art"))
            .on_toggle(|on| msg(ArrangeMsg::PixelArt(on))),
        widgets::muted(t!("arrange-pixel-art-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}
