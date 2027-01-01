//! Changes to how the whole avatar looks in the open «Розставити частини»: its outline, the
//! shadow under it, the aura round it, the old screen it sits on and the hatching across it.
//! A look switched on starts at numbers that suit the canvas's size.

use fluxtuber_format::manifest::{
    AURA_PX, Aura, HATCH_PX, Hatch, OUTLINE_PX, Outline, SCREEN_DARK, SCREEN_SPLIT_PX,
    SHADOW_BLUR_PX, SHADOW_SHIFT_PX, Screen, Shadow,
};

use super::{Arrange, ArrangeMsg};

/// One change to the avatar's looks; other messages are left alone.
pub(super) fn edit(a: &mut Arrange, message: ArrangeMsg) {
    match message {
        ArrangeMsg::Outline(on) => {
            a.remember();
            a.fx.outline = on.then(|| Outline {
                color: "#ffffff".to_owned(),
                width_px: (a.canvas_side() as f32 / 200.0).clamp(1.0, 20.0).round(),
            });
        }
        ArrangeMsg::OutlineColor(color) => {
            a.remember();
            if let Some(o) = a.fx.outline.as_mut() {
                color.clone_into(&mut o.color);
            }
        }
        ArrangeMsg::OutlineWidth(px) => a.slide_fx(|fx| {
            if let Some(o) = fx.outline.as_mut() {
                let range = OUTLINE_PX;
                o.width_px = px.clamp(*range.start(), *range.end());
            }
        }),
        ArrangeMsg::Shadow(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            a.fx.shadow = on.then(|| Shadow {
                color: "#000000".to_owned(),
                x_px: 0.0,
                y_px: (side / 64.0).clamp(2.0, 60.0).round(),
                blur_px: (side / 48.0).clamp(2.0, 80.0).round(),
                opacity: 0.5,
            });
        }
        ArrangeMsg::ShadowDown(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.shadow.as_mut() {
                let most = SHADOW_SHIFT_PX;
                s.y_px = px.clamp(-most, most);
            }
        }),
        ArrangeMsg::ShadowBlur(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.shadow.as_mut() {
                s.blur_px = px.clamp(0.0, SHADOW_BLUR_PX);
            }
        }),
        ArrangeMsg::ShadowOpacity(v) => a.slide_fx(|fx| {
            if let Some(s) = fx.shadow.as_mut() {
                s.opacity = v.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::Aura(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            let range = AURA_PX;
            a.fx.aura = on.then(|| Aura {
                color: "#ffd84a".to_owned(),
                size_px: (side / 32.0).round().clamp(*range.start(), 60.0),
                flicker: 0.5,
            });
        }
        ArrangeMsg::AuraColor(color) => {
            a.remember();
            if let Some(g) = a.fx.aura.as_mut() {
                color.clone_into(&mut g.color);
            }
        }
        ArrangeMsg::AuraSize(px) => a.slide_fx(|fx| {
            if let Some(g) = fx.aura.as_mut() {
                let range = AURA_PX;
                g.size_px = px.clamp(*range.start(), *range.end());
            }
        }),
        ArrangeMsg::AuraFlicker(v) => a.slide_fx(|fx| {
            if let Some(g) = fx.aura.as_mut() {
                g.flicker = v.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::Screen(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            a.fx.screen = on.then(|| Screen {
                background: Some(SCREEN_DARK.to_owned()),
                lines: 0.4,
                split_px: (side / 400.0).round().clamp(1.0, 10.0),
                roll: 0.3,
            });
        }
        ArrangeMsg::ScreenLines(v) => a.slide_fx(|fx| {
            if let Some(s) = fx.screen.as_mut() {
                s.lines = v.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::ScreenSplit(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.screen.as_mut() {
                s.split_px = px.clamp(0.0, SCREEN_SPLIT_PX);
            }
        }),
        ArrangeMsg::Hatch(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            let range = HATCH_PX;
            a.fx.hatch = on.then(|| Hatch {
                color: "#000000".to_owned(),
                spacing_px: (side / 40.0).round().clamp(*range.start(), 60.0),
                opacity: 0.5,
                rising: false,
            });
        }
        ArrangeMsg::HatchColor(color) => {
            a.remember();
            if let Some(h) = a.fx.hatch.as_mut() {
                color.clone_into(&mut h.color);
            }
        }
        ArrangeMsg::HatchSpacing(px) => a.slide_fx(|fx| {
            if let Some(h) = fx.hatch.as_mut() {
                let range = HATCH_PX;
                h.spacing_px = px.clamp(*range.start(), *range.end());
            }
        }),
        ArrangeMsg::HatchOpacity(v) => a.slide_fx(|fx| {
            if let Some(h) = fx.hatch.as_mut() {
                h.opacity = v.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::HatchRising(on) => {
            a.remember();
            if let Some(h) = a.fx.hatch.as_mut() {
                h.rising = on;
            }
        }
        ArrangeMsg::ScreenBox(on) => {
            a.remember();
            if let Some(s) = a.fx.screen.as_mut() {
                s.background = on.then(|| SCREEN_DARK.to_owned());
            }
        }
        ArrangeMsg::ScreenRoll(v) => a.slide_fx(|fx| {
            if let Some(s) = fx.screen.as_mut() {
                s.roll = v.clamp(0.0, 1.0);
            }
        }),
        _ => {}
    }
}
