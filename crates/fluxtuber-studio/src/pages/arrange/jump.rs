//! What the whole avatar does while talking (docs/FORMAT.md, `effects`): how it jumps (not at
//! all, once at the start, again and again, or with the loudness of the voice) and whether it
//! screams when the voice is very loud. Also whether it is pixel art, which is drawn sharp.

use fluxtuber_format::manifest::{
    AURA_PX, Aura, HATCH_PX, Hatch, MAX_SQUISH, OUTLINE_PX, Outline, SCREEN_SPLIT_PX,
    SHADOW_BLUR_PX, SHADOW_SHIFT_PX, Screen, Shadow,
};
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

/// The colours offered for the outline, as `#rrggbb`: white, black, a warm yellow and pink.
pub const OUTLINE_COLORS: [&str; 4] = ["#ffffff", "#000000", "#ffd84a", "#ff7ab8"];

/// A line round the whole avatar, like a sticker's edge: on or off, its colour and thickness.
pub(super) fn outline<'a>(outline: Option<&Outline>, c: Colors) -> Element<'a, Message> {
    let mut out = column![
        checkbox(outline.is_some())
            .label(t!("arrange-outline"))
            .on_toggle(|on| msg(ArrangeMsg::Outline(on))),
    ]
    .spacing(size::XS);
    if let Some(o) = outline {
        let names = [
            t!("arrange-outline-white"),
            t!("arrange-outline-black"),
            t!("arrange-outline-yellow"),
            t!("arrange-outline-pink"),
        ];
        let colours = OUTLINE_COLORS.iter().zip(names).map(|(colour, name)| {
            let chosen = o.color.eq_ignore_ascii_case(colour);
            let label = if chosen { format!("✓ {name}") } else { name };
            widgets::secondary(
                label,
                (!chosen).then_some(msg(ArrangeMsg::OutlineColor(colour))),
                c,
            )
        });
        let range = OUTLINE_PX;
        out = out
            .push(widgets::actions(colours.collect()))
            .push(widgets::muted(
                t!("arrange-outline-width", px = format!("{:.1}", o.width_px)),
                c,
            ))
            .push(
                slider(*range.start()..=20.0, o.width_px.min(20.0), |v| {
                    msg(ArrangeMsg::OutlineWidth(v))
                })
                .step(0.5_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            );
    }
    out.into()
}

/// A soft shadow under the whole avatar: how far down it falls, how soft and how dark. The
/// overlay draws it; the window does not.
pub(super) fn shadow<'a>(
    shadow: Option<&Shadow>,
    canvas_side: u32,
    c: Colors,
) -> Element<'a, Message> {
    let mut out = column![
        checkbox(shadow.is_some())
            .label(t!("arrange-shadow"))
            .on_toggle(|on| msg(ArrangeMsg::Shadow(on))),
    ]
    .spacing(size::XS);
    if let Some(s) = shadow {
        // Sliders reach a fifth of the canvas, which is already a long way.
        let far = (canvas_side as f32 / 5.0).clamp(20.0, SHADOW_SHIFT_PX);
        out = out
            .push(widgets::muted(t!("arrange-shadow-hint"), c))
            .push(widgets::muted(
                t!("arrange-shadow-down", px = format!("{:.0}", s.y_px)),
                c,
            ))
            .push(
                slider(-far..=far, s.y_px.clamp(-far, far), |v| {
                    msg(ArrangeMsg::ShadowDown(v))
                })
                .step(1.0_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(widgets::muted(
                t!("arrange-shadow-blur", px = format!("{:.0}", s.blur_px)),
                c,
            ))
            .push(
                slider(0.0..=far.min(SHADOW_BLUR_PX), s.blur_px.min(far), |v| {
                    msg(ArrangeMsg::ShadowBlur(v))
                })
                .step(1.0_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(widgets::muted(
                t!(
                    "arrange-shadow-opacity",
                    percent = format!("{:.0}", s.opacity * 100.0)
                ),
                c,
            ))
            .push(
                slider(0.0..=1.0, s.opacity, |v| msg(ArrangeMsg::ShadowOpacity(v)))
                    .step(0.05_f32)
                    .on_release(msg(ArrangeMsg::SlideEnd)),
            );
    }
    out.into()
}

/// A glow round the whole avatar that flickers softly: its colour, how far it reaches and how
/// much it flickers. The overlay draws it; the window does not.
pub(super) fn aura<'a>(aura: Option<&Aura>, canvas_side: u32, c: Colors) -> Element<'a, Message> {
    let mut out = column![
        checkbox(aura.is_some())
            .label(t!("arrange-aura"))
            .on_toggle(|on| msg(ArrangeMsg::Aura(on))),
    ]
    .spacing(size::XS);
    if let Some(g) = aura {
        let names = [
            t!("arrange-outline-white"),
            t!("arrange-outline-black"),
            t!("arrange-outline-yellow"),
            t!("arrange-outline-pink"),
        ];
        let colours = OUTLINE_COLORS.iter().zip(names).map(|(colour, name)| {
            let chosen = g.color.eq_ignore_ascii_case(colour);
            let label = if chosen { format!("✓ {name}") } else { name };
            widgets::secondary(
                label,
                (!chosen).then_some(msg(ArrangeMsg::AuraColor(colour))),
                c,
            )
        });
        // The slider reaches a tenth of the canvas, which already glows a long way.
        let far = (canvas_side as f32 / 10.0).clamp(20.0, *AURA_PX.end());
        out = out
            .push(widgets::muted(t!("arrange-aura-hint"), c))
            .push(widgets::actions(colours.collect()))
            .push(widgets::muted(
                t!("arrange-aura-size", px = format!("{:.0}", g.size_px)),
                c,
            ))
            .push(
                slider(*AURA_PX.start()..=far, g.size_px.min(far), |v| {
                    msg(ArrangeMsg::AuraSize(v))
                })
                .step(1.0_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(widgets::muted(
                t!(
                    "arrange-aura-flicker",
                    percent = format!("{:.0}", g.flicker * 100.0)
                ),
                c,
            ))
            .push(
                slider(0.0..=1.0, g.flicker, |v| msg(ArrangeMsg::AuraFlicker(v)))
                    .step(0.05_f32)
                    .on_release(msg(ArrangeMsg::SlideEnd)),
            );
    }
    out.into()
}

/// The avatar on an old screen: how dark the lines across it are, how far its colours stand
/// apart and how bright the band rolling down is. The overlay draws it; the window does not.
pub(super) fn screen<'a>(screen: Option<&Screen>, c: Colors) -> Element<'a, Message> {
    let mut out = column![
        checkbox(screen.is_some())
            .label(t!("arrange-screen"))
            .on_toggle(|on| msg(ArrangeMsg::Screen(on))),
    ]
    .spacing(size::XS);
    if let Some(s) = screen {
        let percent = |v: f32| format!("{:.0}", v * 100.0);
        out = out
            .push(widgets::muted(t!("arrange-screen-hint"), c))
            .push(
                checkbox(s.background.is_some())
                    .label(t!("arrange-screen-box"))
                    .on_toggle(|on| msg(ArrangeMsg::ScreenBox(on))),
            )
            .push(widgets::muted(
                t!("arrange-screen-lines", percent = percent(s.lines)),
                c,
            ))
            .push(
                slider(0.0..=1.0, s.lines, |v| msg(ArrangeMsg::ScreenLines(v)))
                    .step(0.05_f32)
                    .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(widgets::muted(
                t!("arrange-screen-split", px = format!("{:.1}", s.split_px)),
                c,
            ))
            .push(
                slider(0.0..=SCREEN_SPLIT_PX.min(12.0), s.split_px.min(12.0), |v| {
                    msg(ArrangeMsg::ScreenSplit(v))
                })
                .step(0.5_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            );
        // The band rolls over the box; on the shape alone there is none.
        if s.background.is_some() {
            out = out
                .push(widgets::muted(
                    t!("arrange-screen-roll", percent = percent(s.roll)),
                    c,
                ))
                .push(
                    slider(0.0..=1.0, s.roll, |v| msg(ArrangeMsg::ScreenRoll(v)))
                        .step(0.05_f32)
                        .on_release(msg(ArrangeMsg::SlideEnd)),
                );
        }
    }
    out.into()
}

/// Slanted lines across the avatar's own shape: colour, how far apart, how strong and which
/// way they lean. The overlay draws them; the window does not.
pub(super) fn hatch<'a>(
    hatch: Option<&Hatch>,
    canvas_side: u32,
    c: Colors,
) -> Element<'a, Message> {
    let mut out = column![
        checkbox(hatch.is_some())
            .label(t!("arrange-hatch"))
            .on_toggle(|on| msg(ArrangeMsg::Hatch(on))),
    ]
    .spacing(size::XS);
    if let Some(h) = hatch {
        let names = [
            t!("arrange-hatch-white"),
            t!("arrange-hatch-black"),
            t!("arrange-hatch-yellow"),
            t!("arrange-hatch-pink"),
        ];
        let colours = OUTLINE_COLORS.iter().zip(names).map(|(colour, name)| {
            let chosen = h.color.eq_ignore_ascii_case(colour);
            let label = if chosen { format!("✓ {name}") } else { name };
            widgets::secondary(
                label,
                (!chosen).then_some(msg(ArrangeMsg::HatchColor(colour))),
                c,
            )
        });
        let far = (canvas_side as f32 / 8.0).clamp(20.0, *HATCH_PX.end());
        out = out
            .push(widgets::muted(t!("arrange-hatch-hint"), c))
            .push(widgets::actions(colours.collect()))
            .push(widgets::muted(
                t!("arrange-hatch-spacing", px = format!("{:.0}", h.spacing_px)),
                c,
            ))
            .push(
                slider(*HATCH_PX.start()..=far, h.spacing_px.min(far), |v| {
                    msg(ArrangeMsg::HatchSpacing(v))
                })
                .step(1.0_f32)
                .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(widgets::muted(
                t!(
                    "arrange-hatch-opacity",
                    percent = format!("{:.0}", h.opacity * 100.0)
                ),
                c,
            ))
            .push(
                slider(0.0..=1.0, h.opacity, |v| msg(ArrangeMsg::HatchOpacity(v)))
                    .step(0.05_f32)
                    .on_release(msg(ArrangeMsg::SlideEnd)),
            )
            .push(
                checkbox(h.rising)
                    .label(t!("arrange-hatch-rising"))
                    .on_toggle(|on| msg(ArrangeMsg::HatchRising(on))),
            );
    }
    out.into()
}
