//! Changes to the open «Розставити частини» that stay inside the editor: tools, the view,
//! the live preview, roles and the undo history.

use fluxtuber_format::builder;
use fluxtuber_format::manifest::{
    BEND_STIFFNESS, Bend, Drag, Hit, Look, MAX_BEND_DEG, MAX_HIT_TURN, MAX_LOOK_TURN, WAG_MS, Wag,
};
use fluxtuber_format::manifest::{
    BREATH_MS, DRAG_MS, MAX_BREATHE, MAX_DRAG_SPRING, MAX_DRAG_STRETCH, MAX_DRAG_TURN, MAX_SPIN,
    MAX_SQUASH, MAX_SQUISH, RAINBOW_MS,
};
use fluxtuber_format::manifest::{MAX_TWIST_DEG, TWIST_MS, Twist};
use fluxtuber_format::{Bounce, Breathe, Spin};

use std::time::Instant;

use super::{
    Arrange, ArrangeMsg, JUMP_MS, MAX_JUMP_PX, MAX_PART_NAME, MAX_SHAKE_PX, View, ZOOM_STEP,
};
use crate::arrange;

/// Sets one of a bend's numbers, kept in range; a wag of 0 degrees is no wag.
fn set_bend(b: &mut Bend, knob: super::BendKnob, value: f32) {
    use super::BendKnob;
    let wag = b.wag.unwrap_or(Wag {
        deg: 0.0,
        period_ms: 1_000,
    });
    match knob {
        BendKnob::Stiffness => {
            b.stiffness = value.clamp(*BEND_STIFFNESS.start(), *BEND_STIFFNESS.end())
        }
        BendKnob::Damping => b.damping = value.clamp(0.0, 1.0),
        BendKnob::Gravity => b.gravity = value.clamp(-1.0, 1.0),
        BendKnob::WagDeg => {
            let deg = value.clamp(0.0, MAX_BEND_DEG);
            b.wag = (deg > 0.0).then_some(Wag { deg, ..wag });
        }
        BendKnob::WagMs => {
            if b.wag.is_some() {
                let ms = (value.round() as u32).clamp(*WAG_MS.start(), *WAG_MS.end());
                b.wag = Some(Wag {
                    period_ms: ms,
                    ..wag
                });
            }
        }
    }
}

/// A new knock back: a ninetieth of the canvas (12 pixels on 1080) and a slight turn.
fn new_hit(side: u32) -> Hit {
    Hit {
        push_px: (side as f32 / 90.0).round(),
        turn_deg: 8.0,
        ..Hit::default()
    }
}

/// A new squash on blinking: a tenth of the height.
const SQUISH_START: f32 = 0.1;

/// A new rainbow goes round once in four seconds.
const RAINBOW_START_MS: u32 = 4000;

/// Changes that stay inside the open editor.
pub(super) fn edit(a: &mut Arrange, message: ArrangeMsg) {
    match message {
        ArrangeMsg::Tool(tool) => a.tool = tool,
        ArrangeMsg::Look(flag) => flag.flip(&mut a.look),
        ArrangeMsg::Mood(name) => a.mood = name,
        ArrangeMsg::MoodMoveClear => a.clear_mood_move(),
        ArrangeMsg::MoodToggle(name) => {
            let next = {
                let (_, toggles) = a.moods();
                fluxtuber_format::expression::flip(toggles, &a.toggles_on(), &name)
            };
            a.toggles = Some(next);
        }
        ArrangeMsg::GrabLayer(id) => {
            a.chosen = Some(id.clone());
            a.sliding = false;
            a.over = Some(id.clone());
            a.dragging = Some(id);
        }
        ArrangeMsg::OverLayer(id) => a.over = Some(id),
        ArrangeMsg::DropLayer(place) => {
            if let Some(id) = a.dragging.take()
                && id != place
            {
                a.remember();
                arrange::move_to_place(&mut a.parts, &id, &place);
            }
            a.over = None;
        }
        ArrangeMsg::Rename(name) => {
            let name: String = name.chars().take(MAX_PART_NAME).collect();
            a.slide(|part| part.name = name);
        }
        ArrangeMsg::Nudge(dx, dy) => {
            if let Some(id) = a.chosen.clone()
                && let Some((world, _)) = arrange::frames(&a.parts, &id)
            {
                a.remember();
                arrange::move_to(&mut a.parts, &id, world.x + dx, world.y + dy);
            }
        }
        ArrangeMsg::View(view) => a.view = view,
        ArrangeMsg::ZoomStep(closer) => {
            let factor = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
            a.view = a.view.zoomed(factor, a.view.centre);
        }
        ArrangeMsg::WholeView => a.view = View::whole(a.canvas()),
        ArrangeMsg::Vision(vision) => a.vision = vision,
        ArrangeMsg::Ear(on) => a.ear.set(on),
        ArrangeMsg::Preview => {
            a.preview = !a.preview;
            a.clock_ms = 0;
            a.started = Instant::now();
            a.follow_trails();
        }
        ArrangeMsg::Tick(now) => {
            let ms = now.saturating_duration_since(a.started).as_millis();
            a.clock_ms = u32::try_from(ms).unwrap_or(u32::MAX);
            a.follow_trails();
        }
        ArrangeMsg::Vowel(vowel) => a.toggle(|part| part.vowel = vowel),
        ArrangeMsg::Role(role) => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                if let Some(part) = a.parts.iter_mut().find(|p| p.id == id) {
                    role.apply(part);
                }
            }
        }
        ArrangeMsg::SwayX(px) => a.slide(|p| {
            if let Some(w) = p.wobble.as_mut() {
                w.x_amp = px.max(0.0);
            }
        }),
        ArrangeMsg::SwayY(px) => a.slide(|p| {
            if let Some(w) = p.wobble.as_mut() {
                w.y_amp = px.max(0.0);
            }
        }),
        ArrangeMsg::SwaySpeed(speed) => {
            let usual = builder::sway(1080);
            a.slide(|p| {
                if let Some(w) = p.wobble.as_mut() {
                    w.x_freq = usual.x_freq * speed;
                    w.y_freq = usual.y_freq * speed;
                }
            });
        }
        ArrangeMsg::Flip(across, on) => a.toggle(|part| {
            if across {
                part.flip_x = on;
            } else {
                part.flip_y = on;
            }
        }),
        ArrangeMsg::Opacity(v) => a.slide(|p| p.opacity = v.clamp(0.0, 1.0)),
        ArrangeMsg::Blend(blend) => a.toggle(|p| p.blend = blend),
        ArrangeMsg::Tint(tint) => a.toggle(|p| p.tint = tint),
        ArrangeMsg::Rainbow(on) => a.toggle(|p| p.rainbow_ms = on.then_some(RAINBOW_START_MS)),
        ArrangeMsg::RainbowSeconds(s) => a.slide(|p| {
            if p.rainbow_ms.is_some() {
                let ms = (s * 1000.0).round() as u32;
                p.rainbow_ms = Some(ms.clamp(*RAINBOW_MS.start(), *RAINBOW_MS.end()));
            }
        }),
        ArrangeMsg::Sheet(sheet) => a.toggle(|p| super::sheet::set(p, sheet)),
        ArrangeMsg::SheetSlide(sheet) => a.slide(|p| super::sheet::set(p, Some(sheet))),
        ArrangeMsg::Spin(on) => a.toggle(|p| p.spin = on.then_some(Spin { deg_per_s: 45.0 })),
        ArrangeMsg::SpinSpeed(deg) => a.slide(|p| {
            if let Some(s) = p.spin.as_mut() {
                s.deg_per_s = deg.clamp(-MAX_SPIN, MAX_SPIN);
            }
        }),
        ArrangeMsg::Twist(on) => a.toggle(|p| {
            // A plant or an antenna: the bottom row stays, the top swings.
            p.twist = on.then_some(Twist {
                y: 1.0,
                ..Twist::default()
            });
        }),
        ArrangeMsg::TwistDeg(deg) => a.slide(|p| {
            if let Some(t) = p.twist.as_mut() {
                t.deg = deg.clamp(-MAX_TWIST_DEG, MAX_TWIST_DEG);
            }
        }),
        ArrangeMsg::TwistPeriod(seconds) => a.slide(|p| {
            if let Some(t) = p.twist.as_mut() {
                let ms = (seconds * 1000.0).round() as u32;
                t.period_ms = ms.clamp(*TWIST_MS.start(), *TWIST_MS.end());
            }
        }),
        ArrangeMsg::Breathe(on) => a.toggle(|p| {
            p.breathe = on.then_some(Breathe {
                amount: 0.03,
                period_ms: 3_000,
            });
        }),
        ArrangeMsg::BreatheAmount(amount) => a.slide(|p| {
            if let Some(b) = p.breathe.as_mut() {
                b.amount = amount.clamp(0.0, MAX_BREATHE);
            }
        }),
        ArrangeMsg::BreathePeriod(seconds) => a.slide(|p| {
            if let Some(b) = p.breathe.as_mut() {
                let ms = (seconds * 1000.0).round() as u32;
                b.period_ms = ms.clamp(*BREATH_MS.start(), *BREATH_MS.end());
            }
        }),
        ArrangeMsg::Trail(on) => a.toggle(|p| {
            p.drag = on.then_some(Drag {
                follow_ms: 150,
                stretch: 0.0,
                turn: 0.0,
                spring: 0.0,
                stay: false,
                turn_min: None,
                turn_max: None,
                ignore_jump: false,
            });
        }),
        ArrangeMsg::TrailFollow(seconds) => a.slide(|p| {
            if let Some(d) = p.drag.as_mut() {
                let ms = (seconds * 1000.0).round() as u32;
                d.follow_ms = ms.clamp(*DRAG_MS.start(), *DRAG_MS.end());
            }
        }),
        ArrangeMsg::TrailStretch(stretch) => a.slide(|p| {
            if let Some(d) = p.drag.as_mut() {
                d.stretch = stretch.clamp(0.0, MAX_DRAG_STRETCH);
            }
        }),
        ArrangeMsg::TrailSpring(spring) => a.slide(|p| {
            if let Some(d) = p.drag.as_mut() {
                d.spring = spring.clamp(0.0, MAX_DRAG_SPRING);
            }
        }),
        ArrangeMsg::TrailStay(stay) => a.toggle(|p| {
            if let Some(d) = p.drag.as_mut() {
                d.stay = stay;
            }
        }),
        ArrangeMsg::TrailTurn(deg) => a.slide(|p| {
            if let Some(d) = p.drag.as_mut() {
                d.turn = deg.clamp(-MAX_DRAG_TURN, MAX_DRAG_TURN);
            }
        }),
        ArrangeMsg::Hop(on) => {
            let side = a.canvas_side();
            a.toggle(|part| part.hop = on.then(|| builder::hop(side)));
        }
        ArrangeMsg::Bend(on) => a.toggle(|part| part.bend = on.then(Bend::default)),
        ArrangeMsg::BendSet(knob, value) => a.slide(|p| {
            if let Some(b) = p.bend.as_mut() {
                set_bend(b, knob, value);
            }
        }),
        ArrangeMsg::Hit(on) => {
            let side = a.canvas_side();
            a.toggle(|part| part.hit = on.then(|| new_hit(side)));
        }
        ArrangeMsg::HitPush(px) => a.slide(|p| {
            if let Some(h) = p.hit.as_mut() {
                h.push_px = px.max(0.0);
            }
        }),
        ArrangeMsg::HitTurn(deg) => a.slide(|p| {
            if let Some(h) = p.hit.as_mut() {
                h.turn_deg = deg.clamp(-MAX_HIT_TURN, MAX_HIT_TURN);
            }
        }),
        ArrangeMsg::Gaze(on) => {
            let side = a.canvas_side() as f32;
            a.toggle(|part| {
                part.look = on.then(|| Look {
                    x_px: (side / 40.0).round(),
                    y_px: (side / 80.0).round(),
                    turn_deg: 0.0,
                    follow_ms: None,
                    round: false,
                    tilt_deg: 0.0,
                    grow_x: 0.0,
                    grow_y: 0.0,
                    grow_even: false,
                });
            });
        }
        ArrangeMsg::GazeSet(knob, value) => {
            let most = a.canvas_side() as f32;
            a.slide(|p| {
                if let Some(l) = p.look.as_mut() {
                    match knob {
                        super::LookKnob::X => l.x_px = value.clamp(-most, most),
                        super::LookKnob::Y => l.y_px = value.clamp(-most, most),
                        super::LookKnob::Turn => {
                            l.turn_deg = value.clamp(-MAX_LOOK_TURN, MAX_LOOK_TURN);
                        }
                        super::LookKnob::Tilt => {
                            l.tilt_deg = value.clamp(-MAX_LOOK_TURN, MAX_LOOK_TURN);
                        }
                    }
                }
            });
        }
        ArrangeMsg::GazeRound(on) => a.toggle(|part| {
            if let Some(l) = part.look.as_mut() {
                l.round = on;
            }
        }),
        ArrangeMsg::Stays(on) => a.toggle(|part| part.ignore_bounce = on),
        ArrangeMsg::Clip(on) => a.toggle(|part| part.clip = on),
        ArrangeMsg::HopHeight(px) => a.slide(|p| {
            if let Some(h) = p.hop.as_mut() {
                h.height_px = px.max(0.0);
            }
        }),
        ArrangeMsg::HopSquash(s) => a.slide(|p| {
            if let Some(h) = p.hop.as_mut() {
                h.squash = s.clamp(0.0, MAX_SQUASH);
            }
        }),
        ArrangeMsg::Sway(on) => {
            let side = a.canvas_side();
            a.toggle(|part| part.wobble = on.then(|| builder::sway(side)));
        }
        ArrangeMsg::Press(p) => a.press(p),
        ArrangeMsg::Drag(p) => a.drag(p),
        ArrangeMsg::Release => a.gesture = None,
        ArrangeMsg::Angle(deg) => a.slide(|part| part.rotation_deg = arrange::normal_angle(deg)),
        ArrangeMsg::Scale(scale) => a.slide(|part| {
            part.scale = scale.clamp(arrange::MIN_SCALE, arrange::MAX_SCALE);
        }),
        ArrangeMsg::SlideEnd => a.sliding = false,
        ArrangeMsg::Restack(up) => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                arrange::restack(&mut a.parts, &id, up);
            }
        }
        ArrangeMsg::Straighten => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                if let Some(part) = a.parts.iter_mut().find(|p| p.id == id) {
                    part.rotation_deg = 0.0;
                    part.scale = 1.0;
                }
            }
        }
        ArrangeMsg::Undo => {
            if let Some(before) = a.undo.pop() {
                let left = a.restore(before);
                a.redo.push(left);
            }
        }
        ArrangeMsg::Redo => {
            if let Some(after) = a.redo.pop() {
                let left = a.restore(after);
                a.undo.push(left);
            }
        }
        ArrangeMsg::Jump(kind) => {
            let side = a.canvas_side();
            a.remember();
            a.fx.bounce_on_talk = kind.map(|kind| Bounce {
                kind,
                ..a.fx.bounce_on_talk.unwrap_or_else(|| builder::bounce(side))
            });
        }
        ArrangeMsg::JumpHeight(px) => a.slide_fx(|fx| {
            if let Some(b) = fx.bounce_on_talk.as_mut() {
                b.height_px = px.clamp(0.0, MAX_JUMP_PX);
            }
        }),
        ArrangeMsg::JumpMs(ms) => a.slide_fx(|fx| {
            if let Some(b) = fx.bounce_on_talk.as_mut() {
                b.duration_ms = (ms.round() as u32).clamp(*JUMP_MS.start(), *JUMP_MS.end());
            }
        }),
        ArrangeMsg::Scream(on) => {
            let side = a.canvas_side();
            a.remember();
            a.fx.scream = on.then(|| builder::scream(side));
        }
        ArrangeMsg::ScreamLevel(level) => a.slide_fx(|fx| {
            if let Some(s) = fx.scream.as_mut() {
                s.level = level.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::ScreamShake(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.scream.as_mut() {
                s.shake_px = px.clamp(0.0, MAX_SHAKE_PX);
            }
        }),
        ArrangeMsg::JumpOnMood(on) => {
            a.remember();
            a.fx.bounce_on_mood = on;
        }
        ArrangeMsg::PixelArt(on) => {
            a.remember();
            a.fx.pixel_art = on;
        }
        ArrangeMsg::SquishOnBlink(on) => {
            a.remember();
            a.fx.squish_on_blink = on.then_some(SQUISH_START);
        }
        ArrangeMsg::SquishAmount(v) => a.slide_fx(|fx| {
            if fx.squish_on_blink.is_some() {
                fx.squish_on_blink = Some(v.clamp(0.01, MAX_SQUISH));
            }
        }),
        ArrangeMsg::Outline(on) => {
            a.remember();
            a.fx.outline = on.then(|| fluxtuber_format::manifest::Outline {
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
                let range = fluxtuber_format::manifest::OUTLINE_PX;
                o.width_px = px.clamp(*range.start(), *range.end());
            }
        }),
        ArrangeMsg::Shadow(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            a.fx.shadow = on.then(|| fluxtuber_format::manifest::Shadow {
                color: "#000000".to_owned(),
                x_px: 0.0,
                y_px: (side / 64.0).clamp(2.0, 60.0).round(),
                blur_px: (side / 48.0).clamp(2.0, 80.0).round(),
                opacity: 0.5,
            });
        }
        ArrangeMsg::ShadowDown(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.shadow.as_mut() {
                let most = fluxtuber_format::manifest::SHADOW_SHIFT_PX;
                s.y_px = px.clamp(-most, most);
            }
        }),
        ArrangeMsg::ShadowBlur(px) => a.slide_fx(|fx| {
            if let Some(s) = fx.shadow.as_mut() {
                s.blur_px = px.clamp(0.0, fluxtuber_format::manifest::SHADOW_BLUR_PX);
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
            let range = fluxtuber_format::manifest::AURA_PX;
            a.fx.aura = on.then(|| fluxtuber_format::manifest::Aura {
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
                let range = fluxtuber_format::manifest::AURA_PX;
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
            a.fx.screen = on.then(|| fluxtuber_format::manifest::Screen {
                background: Some(fluxtuber_format::manifest::SCREEN_DARK.to_owned()),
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
                s.split_px = px.clamp(0.0, fluxtuber_format::manifest::SCREEN_SPLIT_PX);
            }
        }),
        ArrangeMsg::Hatch(on) => {
            a.remember();
            let side = a.canvas_side() as f32;
            let range = fluxtuber_format::manifest::HATCH_PX;
            a.fx.hatch = on.then(|| fluxtuber_format::manifest::Hatch {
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
                let range = fluxtuber_format::manifest::HATCH_PX;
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
                s.background = on.then(|| fluxtuber_format::manifest::SCREEN_DARK.to_owned());
            }
        }
        ArrangeMsg::ScreenRoll(v) => a.slide_fx(|fx| {
            if let Some(s) = fx.screen.as_mut() {
                s.roll = v.clamp(0.0, 1.0);
            }
        }),
        ArrangeMsg::Toggle(_)
        | ArrangeMsg::Loaded(_)
        | ArrangeMsg::Save
        | ArrangeMsg::HearTick
        | ArrangeMsg::Heard(_)
        | ArrangeMsg::ChoosePicture
        | ArrangeMsg::PictureChosen(_)
        | ArrangeMsg::PictureRead(_) => {}
    }
}
