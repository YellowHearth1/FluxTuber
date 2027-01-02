//! «Розставити частини»: the avatar's parts on a canvas. A part is picked by clicking it or in
//! the layer list, then moved, turned or sized with the mouse or the sliders; «Точка
//! обертання» moves the point it turns about. The state buttons show the avatar talking,
//! blinking or muted, so every picture can be reached.

use fluxtuber_format::Part;
use iced::widget::canvas::Canvas;
use iced::widget::{checkbox, column, container, row, slider, stack};
use iced::{Element, Length};

use super::points::Pictures;
use crate::app::{App, Arrange, ArrangeMsg, LookFlag, Message, Tool};
use crate::arrange;
use crate::i18n::t;
use crate::picker::Picker;
use crate::theme::{Colors, size};
use crate::widgets::{self, Kind};

mod bend;
mod board;
mod jump;
mod layers;
mod look;
mod mix;
mod moods;
mod moves;
mod problems;
mod role;
mod sheet;
mod whole_look;

use board::Board;
pub(crate) use role::vowel_letter;

/// Height of the canvas on the page.
const CANVAS_HEIGHT: f32 = 460.0;
/// Height of the layer list before it scrolls.
const LIST_HEIGHT: f32 = 240.0;
/// Room for a tool hint: two lines of small text.
const HINT_HEIGHT: f32 = 36.0;
/// Largest size the slider offers; the mouse can go further.
const SLIDER_SCALE: f32 = 4.0;

fn msg(m: ArrangeMsg) -> Message {
    Message::Arrange(m)
}

fn tool_name(tool: Tool) -> String {
    match tool {
        Tool::Move => t!("arrange-move"),
        Tool::Turn => t!("arrange-turn"),
        Tool::Size => t!("arrange-size"),
        Tool::Pivot => t!("arrange-pivot"),
    }
}

fn tool_hint(tool: Tool) -> String {
    match tool {
        Tool::Move => t!("arrange-hint-move"),
        Tool::Turn => t!("arrange-hint-turn"),
        Tool::Size => t!("arrange-hint-size"),
        Tool::Pivot => t!("arrange-hint-pivot"),
    }
}

fn look_name(flag: LookFlag) -> String {
    match flag {
        LookFlag::Talking => t!("arrange-talking"),
        LookFlag::EyesClosed => t!("arrange-eyes-closed"),
        LookFlag::MicOff => t!("arrange-mic-off"),
        LookFlag::SoundOff => t!("arrange-sound-off"),
        LookFlag::Screaming => t!("arrange-screaming"),
    }
}

/// A part's name for the list: its own, or its id when it has none.
fn part_name(part: &Part) -> String {
    let name = if part.name.trim().is_empty() {
        &part.id
    } else {
        &part.name
    };
    widgets::short(name, widgets::NAME_CHARS)
}

/// Buttons in a row that wraps.
fn choices<'a>(items: Vec<(String, bool, ArrangeMsg)>, c: Colors) -> Element<'a, Message> {
    widgets::actions(
        items
            .into_iter()
            .map(|(label, selected, m)| {
                container(widgets::button_with(
                    label,
                    Some(msg(m)),
                    Kind::Menu { selected },
                    c,
                ))
                .width(Length::Shrink)
                .into()
            })
            .collect(),
    )
}

/// The chosen part's numbers and layer buttons.
/// `whole` is the size of the part's picture file, when it is loaded. In «Просто» (`simple`)
/// the rarer ways a part moves show only once the part has them.
fn chosen<'a>(
    part: &Part,
    side: u32,
    whole: Option<(u32, u32)>,
    simple: bool,
    c: Colors,
) -> Element<'a, Message> {
    let angle = part.rotation_deg;
    let scale = part.scale;
    let mut settings = column![widgets::field(
        t!("arrange-name"),
        &part.name,
        |v| msg(ArrangeMsg::Rename(v)),
        Some(msg(ArrangeMsg::SlideEnd)),
        false,
    )]
    .spacing(size::S);
    // Groups only hold other parts: they have no picture to show, sway or mirror.
    if part.image.is_some() {
        if Picker::installed().is_some() {
            let choose = Some(msg(ArrangeMsg::ChoosePicture));
            settings = settings.push(widgets::secondary(t!("arrange-replace"), choose, c));
        }
        let more = |on: bool| !simple || on;
        settings = settings
            .push(role::pick(part, c))
            .push(moves::sway(part, side, c))
            .push(moves::hop(part, side, c))
            .push(more(part.spin.is_some()).then(|| moves::spin(part, c)))
            .push(more(part.rock.is_some()).then(|| moves::rock(part, c)))
            .push(more(part.breathe.is_some()).then(|| moves::breathe(part, c)))
            .push(more(part.twist.is_some()).then(|| moves::twist(part, c)))
            .push(moves::trail(part, c))
            .push(more(part.bend.is_some()).then(|| bend::bend(part, c)))
            .push(more(part.hit.is_some()).then(|| moves::hit(part, side, c)))
            .push(more(part.look.is_some()).then(|| look::look(part, side, c)))
            .push(moves::stays(part, c))
            .push(mix::mix(part, c))
            .push(more(part.sheet.is_some()).then(|| sheet::sheet(part, whole, c)))
            .push(simple.then(|| widgets::muted(t!("arrange-simple-more"), c)))
            // One per line: side by side, the longer label wraps in a narrow column.
            .push(
                checkbox(part.flip_x)
                    .label(t!("arrange-flip-x"))
                    .on_toggle(|on| msg(ArrangeMsg::Flip(true, on))),
            )
            .push(
                checkbox(part.flip_y)
                    .label(t!("arrange-flip-y"))
                    .on_toggle(|on| msg(ArrangeMsg::Flip(false, on))),
            );
    }
    column![
        settings,
        widgets::muted(t!("arrange-angle", deg = format!("{angle:.0}")), c),
        slider(-180.0..=180.0, angle, |v| msg(ArrangeMsg::Angle(v)))
            .step(1.0_f32)
            .on_release(msg(ArrangeMsg::SlideEnd)),
        widgets::muted(
            t!("arrange-scale", pct = format!("{:.0}", scale * 100.0)),
            c
        ),
        slider(
            arrange::MIN_SCALE..=SLIDER_SCALE,
            scale.min(SLIDER_SCALE),
            |v| { msg(ArrangeMsg::Scale(v)) }
        )
        .step(0.01_f32)
        .on_release(msg(ArrangeMsg::SlideEnd)),
        widgets::actions(vec![
            widgets::secondary(t!("arrange-up"), Some(msg(ArrangeMsg::Restack(true))), c),
            widgets::secondary(t!("arrange-down"), Some(msg(ArrangeMsg::Restack(false))), c),
            widgets::secondary(
                t!("arrange-straighten"),
                Some(msg(ArrangeMsg::Straighten)),
                c
            ),
        ]),
    ]
    .spacing(size::S)
    .into()
}

/// Zoom buttons and the live preview switch.
/// While the live preview runs: talk with the streamer's own voice from the microphone in the
/// program, when it listens.
fn ear<'a>(a: &Arrange, app: &App, c: Colors) -> Element<'a, Message> {
    if !a.preview {
        return column![].into();
    }
    let listening = app
        .data
        .as_ref()
        .is_some_and(|d| d.local_mic.status.listening);
    if !listening && !a.ear.on {
        return widgets::muted(t!("arrange-ear-off"), c);
    }
    let mut out = column![
        checkbox(a.ear.on)
            .label(t!("arrange-ear"))
            .on_toggle(|on| msg(ArrangeMsg::Ear(on))),
    ]
    .spacing(size::XS);
    if !listening {
        out = out.push(widgets::muted(t!("arrange-ear-quiet"), c));
    }
    out.into()
}

fn vision_name(vision: crate::app::Vision) -> String {
    use crate::app::Vision;
    match vision {
        Vision::Usual => t!("arrange-vision-usual"),
        Vision::NoRed => t!("arrange-vision-no-red"),
        Vision::NoGreen => t!("arrange-vision-no-green"),
        Vision::NoBlue => t!("arrange-vision-no-blue"),
        Vision::NoColour => t!("arrange-vision-no-colour"),
    }
}

fn view_buttons<'a>(a: &Arrange, c: Colors) -> Element<'a, Message> {
    let zoom = format!("{:.0}%", a.view.zoom * 100.0);
    let preview = if a.preview {
        t!("arrange-preview-stop")
    } else {
        t!("arrange-preview")
    };
    widgets::actions(vec![
        widgets::secondary(
            t!("arrange-zoom-in"),
            Some(msg(ArrangeMsg::ZoomStep(true))),
            c,
        ),
        widgets::secondary(
            t!("arrange-zoom-out"),
            Some(msg(ArrangeMsg::ZoomStep(false))),
            c,
        ),
        widgets::secondary(
            t!("arrange-whole", zoom = zoom),
            Some(msg(ArrangeMsg::WholeView)),
            c,
        ),
        container(widgets::button_with(
            preview,
            Some(msg(ArrangeMsg::Preview)),
            Kind::Menu {
                selected: a.preview,
            },
            c,
        ))
        .width(Length::Shrink)
        .into(),
    ])
}

pub fn view<'a>(a: &'a Arrange, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if !a.loaded() {
        return widgets::card(widgets::status(t!("loading"), widgets::Tone::Wait, c), c);
    }
    let tools = choices(
        Tool::ALL
            .into_iter()
            .map(|tool| (tool_name(tool), tool == a.tool, ArrangeMsg::Tool(tool)))
            .collect(),
        c,
    );
    let looks = choices(
        LookFlag::ALL
            .into_iter()
            .map(|flag| (look_name(flag), flag.get(&a.look), ArrangeMsg::Look(flag)))
            .collect(),
        c,
    );
    let moods = moods::choices_for(a, c);
    // The live preview's jump and shake move every picture together, as the overlay does;
    // parts that ignore the jump only shake. A squash on blinking presses everything towards
    // the bottom edge of the canvas.
    let lift = a.lift_now();
    let (shake_x, shake_y) = a.shake_now();
    let squish = a.squish_now();
    let bottom = a.canvas().1;
    let pose = a
        .pose()
        .into_iter()
        .map(|mut p| {
            p.x += shake_x;
            p.y += shake_y - if p.ignores_bounce { 0.0 } else { lift };
            if squish != 1.0 {
                p.y = bottom - (bottom - p.y) * squish;
                p.stretch.1 *= squish;
            }
            p
        })
        .collect();
    let pictures = Canvas::new(Pictures {
        pose,
        pictures: &a.pictures,
        canvas: a.canvas(),
        zoom: a.view.zoom,
        centre: (a.view.centre.x, a.view.centre.y),
        colors: c,
        pixel_art: a.fx.pixel_art,
        vision: a.vision,
        light: a.light_now(),
        outline: a
            .fx
            .outline
            .as_ref()
            .and_then(|o| Some((o.width_px, rgb(&o.color)?))),
        glows: glows(&a.fx),
    })
    .width(Length::Fill)
    .height(Length::Fixed(CANVAS_HEIGHT));
    let marks = Canvas::new(Board {
        arrange: a,
        colors: c,
    })
    .width(Length::Fill)
    .height(Length::Fixed(CANVAS_HEIGHT));
    let side: Element<'a, Message> = match a.chosen_part() {
        Some(part) => {
            let whole = part.image.as_ref().and_then(|i| a.pictures.get(i));
            let simple = app.prefs.mode == crate::prefs::Mode::Simple;
            chosen(part, a.canvas_side(), whole.map(|p| p.whole), simple, c)
        }
        None => widgets::muted(t!("arrange-none-chosen"), c),
    };
    let save = a.changed() && !a.saving;
    widgets::card(
        column![
            widgets::heading(t!("arrange-title")),
            widgets::muted(t!("arrange-intro"), c),
            tools,
            // Two lines kept for every hint, so the canvas does not jump between tools.
            container(widgets::muted(tool_hint(a.tool), c)).height(Length::Fixed(HINT_HEIGHT)),
            widgets::muted(t!("arrange-look"), c),
            looks,
            moods,
            view_buttons(a, c),
            ear(a, app, c),
            stack![pictures, marks],
            widgets::muted(t!("arrange-vision"), c),
            choices(
                crate::app::Vision::ALL
                    .into_iter()
                    .map(|v| (vision_name(v), a.vision == v, ArrangeMsg::Vision(v)))
                    .collect(),
                c,
            ),
            widgets::muted(t!("arrange-hint-view"), c),
            problems::list(a, c),
            row![
                container(side).width(Length::FillPortion(1)),
                container(layers::list(a, c)).width(Length::FillPortion(1)),
            ]
            .spacing(size::M),
            jump::jump(a.fx.bounce_on_talk, a.canvas_side(), c),
            jump::on_mood(a.fx.bounce_on_mood, c),
            jump::squish(a.fx.squish_on_blink, c),
            jump::scream(a.fx.scream, &a.parts, c),
            jump::pixel_art(a.fx.pixel_art, c),
            whole_look::outline(a.fx.outline.as_ref(), c),
            whole_look::shadow(a.fx.shadow.as_ref(), a.canvas_side(), c),
            whole_look::aura(a.fx.aura.as_ref(), a.canvas_side(), c),
            whole_look::screen(a.fx.screen.as_ref(), c),
            whole_look::hatch(a.fx.hatch.as_ref(), a.canvas_side(), c),
            widgets::actions(vec![
                widgets::primary(t!("arrange-save"), save.then_some(msg(ArrangeMsg::Save)), c),
                widgets::secondary(
                    t!("fx-undo"),
                    a.can_undo().then_some(msg(ArrangeMsg::Undo)),
                    c
                ),
                widgets::secondary(
                    t!("fx-redo"),
                    a.can_redo().then_some(msg(ArrangeMsg::Redo)),
                    c
                ),
            ]),
        ]
        .spacing(size::M),
        c,
    )
}

/// `#rrggbb` as three bytes.
fn rgb(colour: &str) -> Option<[u8; 3]> {
    let hex = colour.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The shadow and the aura as the window draws them, lowest first. The overlay's shadow falls
/// from the outline too; here it falls from the pictures, which is close enough to judge it.
fn glows(fx: &fluxtuber_format::Effects) -> Vec<super::points::Glow> {
    let mut out = Vec::new();
    if let Some(s) = &fx.shadow
        && let Some(colour) = rgb(&s.color)
    {
        out.push(super::points::Glow {
            shift: (s.x_px, s.y_px),
            grow_px: 0.0,
            blur_px: s.blur_px,
            rgb: colour,
            strength: s.opacity,
        });
    }
    if let Some(g) = &fx.aura
        && let Some(colour) = rgb(&g.color)
    {
        // The overlay's glow at its brightest: a drop shadow reaching `size_px`, which fades
        // over about that far.
        out.push(super::points::Glow {
            shift: (0.0, 0.0),
            grow_px: g.size_px / 4.0,
            blur_px: g.size_px,
            rgb: colour,
            strength: 1.0,
        });
    }
    out
}
