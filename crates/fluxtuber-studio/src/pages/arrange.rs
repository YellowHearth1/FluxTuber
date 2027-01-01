//! «Розставити частини»: the avatar's parts on a canvas. A part is picked by clicking it or in
//! the layer list, then moved, turned or sized with the mouse or the sliders; «Точка
//! обертання» moves the point it turns about. The state buttons show the avatar talking,
//! blinking or muted, so every picture can be reached.

use std::collections::HashMap;

use fluxtuber_format::builder::LayerRole;
use fluxtuber_format::{Part, Vowel};
use iced::mouse;
use iced::widget::canvas::Canvas;
use iced::widget::{
    checkbox, column, container, mouse_area, pick_list, row, scrollable, slider, stack, text,
};
use iced::{Element, Length};

use super::points::Pictures;
use crate::app::{App, Arrange, ArrangeMsg, LookFlag, Message, Tool};
use crate::arrange;
use crate::arrange::checks::{self, Problem};
use crate::i18n::t;
use crate::picker::Picker;
use crate::theme::{Colors, size};
use crate::widgets::{self, Kind};

mod bend;
mod board;
mod jump;
mod look;
mod mix;
mod moods;
mod moves;
mod sheet;

use board::Board;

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

/// Every part, the top one first, with groups shown by indent.
fn layers<'a>(a: &'a Arrange, c: Colors) -> Element<'a, Message> {
    let shown: Vec<String> = a.pose().into_iter().map(|p| p.id).collect();
    let mut list = column![widgets::muted(t!("arrange-hint-layers"), c)].spacing(size::XS);
    for part in arrange::top_down(&a.parts) {
        let indent = "    ".repeat(arrange::depth(&a.parts, part));
        let mut label = format!("{indent}{}", part_name(part));
        if part.image.is_none() {
            label = format!("{label} · {}", t!("arrange-group"));
        } else if !shown.contains(&part.id) {
            label = format!("{label} · {}", t!("arrange-hidden-now"));
        }
        let selected = a.chosen.as_deref() == Some(part.id.as_str());
        // A layer held and dragged over another one marks where it will go.
        let target = a.dragging.is_some()
            && a.dragging.as_deref() != Some(part.id.as_str())
            && a.over.as_deref() == Some(part.id.as_str());
        list = list.push(layer_row(label, &part.id, selected, target, c));
    }
    scrollable(list)
        .height(Length::Fixed(LIST_HEIGHT))
        .width(Length::Fill)
        .into()
}

/// One row of the layer list. A press chooses the part and picks it up; letting go over
/// another row puts it there.
fn layer_row<'a>(
    label: String,
    id: &str,
    selected: bool,
    target: bool,
    c: Colors,
) -> Element<'a, Message> {
    let row = container(text(label).size(size::TEXT).wrapping(text::Wrapping::None))
        .padding([size::S, size::M])
        .width(Length::Fill)
        .style(move |_theme| {
            let (bg, fg) = if selected {
                (c.accent, c.on_accent)
            } else {
                (c.surface, c.text)
            };
            container::Style {
                background: Some(iced::Background::Color(bg)),
                text_color: Some(fg),
                border: iced::Border {
                    color: if target { c.accent } else { bg },
                    width: if target { 2.0 } else { 1.0 },
                    radius: size::RADIUS.into(),
                },
                ..container::Style::default()
            }
        });
    mouse_area(row)
        .on_press(msg(ArrangeMsg::GrabLayer(id.to_owned())))
        .on_enter(msg(ArrangeMsg::OverLayer(id.to_owned())))
        .on_release(msg(ArrangeMsg::DropLayer(id.to_owned())))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

/// When the chosen part shows. A part whose settings match no single role shows an empty
/// choice until one is picked.
fn role<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let options = widgets::picks(&LayerRole::ALL, super::avatar_editor::role_name);
    let now = LayerRole::of(part);
    let chosen = options.iter().find(|p| Some(p.value) == now).cloned();
    column![
        text(t!("ed-layer-role")).size(size::TEXT_S),
        pick_list(options, chosen, |p: widgets::Pick<LayerRole>| {
            msg(ArrangeMsg::Role(p.value))
        })
        .padding(size::S)
        .width(Length::Fill),
    ]
    .push(now.map(|r| widgets::muted(role_hint(r), c)))
    .push((now == Some(LayerRole::MouthOpen)).then(|| vowel(part, c)))
    .spacing(size::XS)
    .into()
}

/// Which vowel a talking mouth is drawn for, or none for the plain talking mouth.
fn vowel<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let mut options = vec![widgets::Pick {
        value: None,
        label: t!("arrange-vowel-none"),
    }];
    options.extend(Vowel::ALL.map(|v| widgets::Pick {
        value: Some(v),
        label: t!("arrange-vowel-one", vowel = vowel_letter(v)),
    }));
    let chosen = options.iter().find(|p| p.value == part.vowel).cloned();
    column![
        text(t!("arrange-vowel")).size(size::TEXT_S),
        pick_list(options, chosen, |p: widgets::Pick<Option<Vowel>>| {
            msg(ArrangeMsg::Vowel(p.value))
        })
        .padding(size::S)
        .width(Length::Fill),
        widgets::muted(t!("arrange-vowel-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}

/// A vowel as the window's language writes it.
pub(crate) fn vowel_letter(v: Vowel) -> String {
    match v {
        Vowel::A => t!("vowel-a"),
        Vowel::I => t!("vowel-i"),
        Vowel::U => t!("vowel-u"),
        Vowel::E => t!("vowel-e"),
        Vowel::O => t!("vowel-o"),
    }
}

/// What a role does and which movements suit parts with it.
fn role_hint(role: LayerRole) -> String {
    match role {
        LayerRole::Always => t!("arrange-role-hint-always"),
        LayerRole::MouthOpen => t!("arrange-role-hint-mouth-open"),
        LayerRole::MouthClosed => t!("arrange-role-hint-mouth-closed"),
        LayerRole::EyesOpen => t!("arrange-role-hint-eyes-open"),
        LayerRole::EyesClosed => t!("arrange-role-hint-eyes-closed"),
        LayerRole::MicOff => t!("arrange-role-hint-mic-off"),
        LayerRole::SoundOff => t!("arrange-role-hint-sound-off"),
        LayerRole::Scream => t!("arrange-role-hint-scream"),
    }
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
            .push(role(part, c))
            .push(moves::sway(part, side, c))
            .push(moves::hop(part, side, c))
            .push(more(part.spin.is_some()).then(|| moves::spin(part, c)))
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

fn problem_text(problem: &Problem) -> String {
    match problem {
        Problem::NoMouth => t!("arrange-check-no-mouth"),
        Problem::NoBlink => t!("arrange-check-no-blink"),
        Problem::Unreadable(name) => t!("arrange-check-unreadable", name = name.clone()),
        Problem::OffCanvas(name) => t!("arrange-check-off-canvas", name = name.clone()),
        Problem::PivotOutside(name) => t!("arrange-check-pivot", name = name.clone()),
        Problem::Huge(name, w, h) => {
            let (w, h): (u32, u32) = (*w, *h);
            t!("arrange-check-huge", name = name.clone(), w = w, h = h)
        }
    }
}

/// What the artist may still want to fix, or that all is well.
fn problems<'a>(a: &Arrange, c: Colors) -> Element<'a, Message> {
    let sizes: HashMap<String, (f32, f32)> = a
        .pictures
        .iter()
        .map(|(path, p)| (path.clone(), (p.width, p.height)))
        .collect();
    let found = checks::problems(&a.parts, &sizes, a.canvas());
    if found.is_empty() {
        return widgets::status(t!("arrange-check-ok"), widgets::Tone::Good, c);
    }
    let mut list = column![].spacing(size::XS);
    for line in problem_lines(&found) {
        list = list.push(widgets::status(line, widgets::Tone::Wait, c));
    }
    list.into()
}

/// Most parts with their pivot outside the picture that get a line each; more share one line,
/// because an imported avatar can have dozens and the list would push the canvas away.
const PIVOT_LINES: usize = 2;
/// Part names that line lists before it says how many more there are.
const PIVOT_NAMES: usize = 4;

/// The lines for what the checks found, with many parts whose pivot is outside put together.
fn problem_lines(found: &[Problem]) -> Vec<String> {
    let pivots: Vec<&str> = found
        .iter()
        .filter_map(|p| match p {
            Problem::PivotOutside(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let together = pivots.len() > PIVOT_LINES;
    let mut lines: Vec<String> = found
        .iter()
        .filter(|p| !(together && matches!(p, Problem::PivotOutside(_))))
        .map(problem_text)
        .collect();
    if together {
        let mut names = pivots[..PIVOT_NAMES.min(pivots.len())].join(", ");
        if pivots.len() > PIVOT_NAMES {
            names.push_str(&format!(" (+{})", pivots.len() - PIVOT_NAMES));
        }
        lines.push(t!(
            "arrange-check-pivot-many",
            count = pivots.len(),
            names = names
        ));
    }
    lines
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
            problems(a, c),
            row![
                container(side).width(Length::FillPortion(1)),
                container(layers(a, c)).width(Length::FillPortion(1)),
            ]
            .spacing(size::M),
            jump::jump(a.fx.bounce_on_talk, a.canvas_side(), c),
            jump::on_mood(a.fx.bounce_on_mood, c),
            jump::squish(a.fx.squish_on_blink, c),
            jump::scream(a.fx.scream, &a.parts, c),
            jump::pixel_art(a.fx.pixel_art, c),
            jump::outline(a.fx.outline.as_ref(), c),
            jump::shadow(a.fx.shadow.as_ref(), a.canvas_side(), c),
            jump::aura(a.fx.aura.as_ref(), a.canvas_side(), c),
            jump::screen(a.fx.screen.as_ref(), c),
            jump::hatch(a.fx.hatch.as_ref(), a.canvas_side(), c),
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

#[cfg(test)]
mod problem_tests {
    use super::*;

    #[test]
    fn many_pivots_outside_share_one_line() {
        let pivots = |n: usize| -> Vec<Problem> {
            (0..n)
                .map(|i| Problem::PivotOutside(format!("p{i}")))
                .collect()
        };
        assert_eq!(problem_lines(&pivots(2)).len(), 2);
        let mut found = pivots(30);
        found.insert(0, Problem::NoBlink);
        let lines = problem_lines(&found);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].contains("p3") && !lines[1].contains("p4,") && lines[1].contains("+26"));
    }
}
