//! How the chosen part moves on its own: swaying like hair, turning, rocking, breathing, and hopping when
//! speech starts; and whether it stays put while the whole avatar jumps.

use fluxtuber_format::Part;
use fluxtuber_format::manifest::{
    BREATH_MS, DRAG_MS, MAX_DRAG_SPRING, MAX_HIT_TURN, MAX_ROCK_DEG, MAX_SQUASH, ROCK_MS, TWIST_MS,
};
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

/// Whether the chosen part keeps turning, and how fast.
pub(super) fn spin<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.spin.is_some())
        .label(t!("arrange-spin"))
        .on_toggle(|on| msg(ArrangeMsg::Spin(on)));
    let Some(s) = part.spin else {
        return toggle.into();
    };
    // Two turns a second either way is plenty for a fan or a halo; the file takes more.
    let most = 720.0;
    column![
        toggle,
        widgets::muted(
            t!("arrange-spin-speed", deg = format!("{:.0}", s.deg_per_s)),
            c
        ),
        slider(-most..=most, s.deg_per_s.clamp(-most, most), |v| msg(
            ArrangeMsg::SpinSpeed(v)
        ))
        .step(5.0_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part rocks about its pivot, how far and how slowly.
pub(super) fn rock<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.rock.is_some())
        .label(t!("arrange-rock"))
        .on_toggle(|on| msg(ArrangeMsg::Rock(on)));
    let Some(r) = part.rock else {
        return toggle.into();
    };
    let seconds = r.period_ms as f32 / 1000.0;
    let (shortest, longest) = (
        *ROCK_MS.start() as f32 / 1000.0,
        (*ROCK_MS.end() as f32 / 1000.0).min(10.0),
    );
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(t!("arrange-rock-hint"), c),
        widgets::muted(t!("arrange-rock-deg", deg = format!("{:.0}", r.deg)), c),
        slider(-MAX_ROCK_DEG..=MAX_ROCK_DEG, r.deg, |v| msg(
            ArrangeMsg::RockDeg(v)
        ))
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-rock-period", s = format!("{seconds:.1}")), c),
        slider(shortest..=longest, seconds.clamp(shortest, longest), |v| {
            msg(ArrangeMsg::RockPeriod(v))
        })
        .step(0.1_f32)
        .on_release(release),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part's picture leans from side to side, how far and how slowly.
pub(super) fn twist<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.twist.is_some())
        .label(t!("arrange-twist"))
        .on_toggle(|on| msg(ArrangeMsg::Twist(on)));
    let Some(tw) = part.twist else {
        return toggle.into();
    };
    // Past 45 degrees the picture folds over itself; the file takes up to 90.
    let most = 45.0;
    let seconds = tw.period_ms as f32 / 1000.0;
    let (shortest, longest) = (
        *TWIST_MS.start() as f32 / 1000.0,
        (*TWIST_MS.end() as f32 / 1000.0).min(10.0),
    );
    let release = msg(ArrangeMsg::SlideEnd);
    let mut out = column![
        toggle,
        widgets::muted(t!("arrange-twist-hint"), c),
        widgets::muted(t!("arrange-twist-deg", deg = format!("{:.0}", tw.deg)), c),
        slider(-most..=most, tw.deg.clamp(-most, most), |v| msg(
            ArrangeMsg::TwistDeg(v)
        ))
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-twist-period", s = format!("{seconds:.1}")), c),
        slider(shortest..=longest, seconds.clamp(shortest, longest), |v| {
            msg(ArrangeMsg::TwistPeriod(v))
        })
        .step(0.1_f32)
        .on_release(release),
    ]
    .spacing(size::XS);
    if part.bend.is_some() {
        out = out.push(widgets::muted(t!("arrange-twist-bends"), c));
    }
    out.into()
}

/// Whether the chosen part breathes, by how much and how slowly.
pub(super) fn breathe<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.breathe.is_some())
        .label(t!("arrange-breathe"))
        .on_toggle(|on| msg(ArrangeMsg::Breathe(on)));
    let Some(b) = part.breathe else {
        return toggle.into();
    };
    let seconds = b.period_ms as f32 / 1000.0;
    let (shortest, longest) = (
        *BREATH_MS.start() as f32 / 1000.0,
        (*BREATH_MS.end() as f32 / 1000.0).min(10.0),
    );
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(
            t!(
                "arrange-breathe-amount",
                pct = format!("{:.0}", b.amount * 100.0)
            ),
            c
        ),
        slider(0.0..=0.15, b.amount.min(0.15), |v| msg(
            ArrangeMsg::BreatheAmount(v)
        ))
        .step(0.005_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-breathe-period", s = format!("{seconds:.1}")), c),
        slider(shortest..=longest, seconds.clamp(shortest, longest), |v| {
            msg(ArrangeMsg::BreathePeriod(v))
        })
        .step(0.1_f32)
        .on_release(release),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part trails behind the avatar's movement like hair or a tail, how slowly
/// it catches up and how much it stretches meanwhile.
pub(super) fn trail<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.drag.is_some())
        .label(t!("arrange-drag"))
        .on_toggle(|on| msg(ArrangeMsg::Trail(on)));
    let Some(d) = part.drag else {
        return column![toggle, widgets::muted(t!("arrange-drag-hint"), c)]
            .spacing(size::XS)
            .into();
    };
    let seconds = d.follow_ms as f32 / 1000.0;
    // A second is already a slow, heavy tail; the file takes more.
    let (shortest, longest) = (*DRAG_MS.start() as f32 / 1000.0, 1.0);
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(t!("arrange-drag-follow", s = format!("{seconds:.2}")), c),
        slider(shortest..=longest, seconds.clamp(shortest, longest), |v| {
            msg(ArrangeMsg::TrailFollow(v))
        })
        .step(0.01_f32)
        .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-drag-stretch",
                pct = format!("{:.0}", d.stretch * 100.0)
            ),
            c
        ),
        slider(0.0..=2.0, d.stretch.min(2.0), |v| msg(
            ArrangeMsg::TrailStretch(v)
        ))
        .step(0.05_f32)
        .on_release(release.clone()),
        widgets::muted(t!("arrange-drag-turn", deg = format!("{:.0}", d.turn)), c),
        slider(-90.0..=90.0, d.turn.clamp(-90.0, 90.0), |v| msg(
            ArrangeMsg::TrailTurn(v)
        ))
        .step(1.0_f32)
        .on_release(release.clone()),
        widgets::muted(
            t!(
                "arrange-drag-spring",
                pct = format!("{:.0}", d.spring * 100.0)
            ),
            c
        ),
        slider(0.0..=MAX_DRAG_SPRING, d.spring, |v| msg(
            ArrangeMsg::TrailSpring(v)
        ))
        .step(0.05_f32)
        .on_release(release),
        checkbox(d.stay)
            .label(t!("arrange-drag-stay"))
            .on_toggle(|on| msg(ArrangeMsg::TrailStay(on))),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part is knocked back when a thrown thing hits the avatar, how far and how
/// much it turns.
pub(super) fn hit<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
    let toggle = checkbox(part.hit.is_some())
        .label(t!("arrange-hit"))
        .on_toggle(|on| msg(ArrangeMsg::Hit(on)));
    let Some(h) = part.hit else {
        return column![toggle, widgets::muted(t!("arrange-hit-hint"), c)]
            .spacing(size::XS)
            .into();
    };
    // Up to a tenth of the canvas, like a hop.
    let most = side as f32 / 10.0;
    let release = msg(ArrangeMsg::SlideEnd);
    column![
        toggle,
        widgets::muted(t!("arrange-hit-push", px = format!("{:.0}", h.push_px)), c),
        slider(0.0..=most, h.push_px.min(most), |v| msg(
            ArrangeMsg::HitPush(v)
        ))
        .step(0.5_f32)
        .on_release(release.clone()),
        widgets::muted(
            t!("arrange-hit-turn", deg = format!("{:.0}", h.turn_deg)),
            c
        ),
        slider(-MAX_HIT_TURN..=MAX_HIT_TURN, h.turn_deg, |v| msg(
            ArrangeMsg::HitTurn(v)
        ))
        .step(1.0_f32)
        .on_release(release),
    ]
    .spacing(size::XS)
    .into()
}

/// Whether the chosen part stays put while the whole avatar jumps, like a desk in front of it.
pub(super) fn stays<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    column![
        checkbox(part.ignore_bounce)
            .label(t!("arrange-stays"))
            .on_toggle(|on| msg(ArrangeMsg::Stays(on))),
        widgets::muted(t!("arrange-stays-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}
