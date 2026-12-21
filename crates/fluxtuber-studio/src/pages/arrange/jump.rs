//! How the whole avatar jumps while talking (docs/FORMAT.md, `bounce_on_talk`): not at all,
//! once at the start, again and again, or with the loudness of the voice.

use fluxtuber_format::{Bounce, BounceKind};
use iced::Element;
use iced::widget::{column, slider};

use super::msg;
use crate::app::{ArrangeMsg, JUMP_MS, MAX_JUMP_PX, Message};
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
