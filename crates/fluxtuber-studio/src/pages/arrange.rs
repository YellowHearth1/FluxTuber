//! «Розставити частини»: the avatar's parts on a canvas. A part is picked by clicking it or in
//! the layer list, then moved, turned or sized with the mouse or the sliders; «Точка
//! обертання» moves the point it turns about. The state buttons show the avatar talking,
//! blinking or muted, so every picture can be reached.

use std::collections::HashMap;

use fluxtuber_format::builder::LayerRole;
use fluxtuber_format::{Part, Point};
use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{
    checkbox, column, container, mouse_area, pick_list, row, scrollable, slider, stack, text,
};
use iced::{Element, Length, Rectangle, Renderer, Theme};

use super::points::{Fit, Pictures};
use crate::app::{App, Arrange, ArrangeMsg, LookFlag, Message, Tool, ZOOM_STEP};
use crate::arrange;
use crate::arrange::checks::{self, Problem};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Kind};

/// Height of the canvas on the page.
const CANVAS_HEIGHT: f32 = 460.0;
/// Height of the layer list before it scrolls.
const LIST_HEIGHT: f32 = 240.0;
/// Room for a tool hint: two lines of small text.
const HINT_HEIGHT: f32 = 36.0;
/// Radius of the pivot mark.
const PIVOT: f32 = 6.0;
/// How far one arrow key press moves the chosen part, in canvas pixels.
const NUDGE: f32 = 1.0;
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

/// How the canvas fits the widget, with the editor's zoom.
fn fit(a: &Arrange, bounds: Rectangle) -> Fit {
    let centre = (a.view.centre.x, a.view.centre.y);
    Fit::zoomed(bounds.size(), a.canvas(), a.view.zoom, centre)
}

/// The mouse on the canvas.
#[derive(Debug, Default)]
struct Mouse {
    /// The left button went down on the canvas.
    pressed: bool,
    /// The middle or right button drags the view from this screen point.
    panning: Option<iced::Point>,
    /// Ctrl or Cmd is held: the wheel zooms instead of scrolling the page.
    zoom_key: bool,
}

/// The marks over the pictures: the chosen part's outline and pivot. It also takes the mouse.
struct Board<'a> {
    arrange: &'a Arrange,
    colors: Colors,
}

impl canvas::Program<Message> for Board<'_> {
    type State = Mouse;

    fn update(
        &self,
        state: &mut Mouse,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<canvas::Action<Message>> {
        let fit = fit(self.arrange, bounds);
        let at = cursor.position_in(bounds);
        let send = |m: ArrangeMsg| Some(canvas::Action::publish(msg(m)).and_capture());
        match event {
            iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                state.zoom_key = m.command();
                None
            }
            // Arrow keys nudge the chosen part while the mouse is over the canvas, so they do
            // not fight a text field or the page; with Shift ten times as far.
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(named),
                modifiers,
                ..
            }) if cursor.is_over(bounds) && self.arrange.chosen.is_some() => {
                use iced::keyboard::key::Named;
                let step = if modifiers.shift() {
                    NUDGE * 10.0
                } else {
                    NUDGE
                };
                let (dx, dy) = match named {
                    Named::ArrowLeft => (-step, 0.0),
                    Named::ArrowRight => (step, 0.0),
                    Named::ArrowUp => (0.0, -step),
                    Named::ArrowDown => (0.0, step),
                    _ => return None,
                };
                send(ArrangeMsg::Nudge(dx, dy))
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) if state.zoom_key => {
                let about = fit.to_canvas(at?);
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => {
                        *y
                    }
                };
                let factor = if y > 0.0 { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
                send(ArrangeMsg::View(self.arrange.view.zoomed(factor, about)))
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Middle | mouse::Button::Right,
            )) => {
                state.panning = Some(at?);
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let here = fit.to_canvas(at?);
                state.pressed = true;
                send(ArrangeMsg::Press(here))
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.panning.is_some() => {
                let (from, now) = (state.panning?, at?);
                state.panning = Some(now);
                let mut view = self.arrange.view;
                view.centre.x -= (now.x - from.x) / fit.scale;
                view.centre.y -= (now.y - from.y) / fit.scale;
                send(ArrangeMsg::View(view))
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.pressed => {
                send(ArrangeMsg::Drag(fit.to_canvas(at?)))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Middle | mouse::Button::Right,
            )) if state.panning.is_some() => {
                state.panning = None;
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.pressed =>
            {
                state.pressed = false;
                send(ArrangeMsg::Release)
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Mouse,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let fit = fit(self.arrange, bounds);
        let Some(part) = self.arrange.chosen_part() else {
            return vec![frame.into_geometry()];
        };
        let Some((world, _)) = arrange::frames(&self.arrange.parts, &part.id) else {
            return vec![frame.into_geometry()];
        };
        let screen = |(x, y): (f32, f32)| fit.to_screen(Point { x, y });
        let picture = part
            .image
            .as_ref()
            .and_then(|path| self.arrange.pictures.get(path));
        if let Some(picture) = picture {
            let (px, py) = (part.pivot_x, part.pivot_y);
            let corners = [
                (-px, -py),
                (picture.width - px, -py),
                (picture.width - px, picture.height - py),
                (-px, picture.height - py),
            ];
            let outline = Path::new(|b| {
                b.move_to(screen(world.apply(corners[0].0, corners[0].1)));
                for (x, y) in &corners[1..] {
                    b.line_to(screen(world.apply(*x, *y)));
                }
                b.close();
            });
            // A dark edge under the line keeps it visible on a picture of the same colour.
            for (color, width) in [(self.colors.background, 4.0), (self.colors.accent, 2.0)] {
                frame.stroke(
                    &outline,
                    Stroke::default().with_color(color).with_width(width),
                );
            }
        }
        let pivot = fit.to_screen(Point {
            x: world.x,
            y: world.y,
        });
        frame.fill(&Path::circle(pivot, PIVOT), self.colors.accent);
        frame.stroke(
            &Path::circle(pivot, PIVOT),
            Stroke::default()
                .with_color(self.colors.background)
                .with_width(2.0),
        );
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Mouse,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        if state.panning.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match (self.arrange.tool, state.pressed) {
            (Tool::Move, true) => mouse::Interaction::Grabbing,
            (Tool::Move, false) => mouse::Interaction::Grab,
            _ => mouse::Interaction::Crosshair,
        }
    }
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
fn role<'a>(part: &Part) -> Element<'a, Message> {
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
    .spacing(size::XS)
    .into()
}

/// How far and how fast the chosen part sways, when it does.
fn sway<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
    let Some(w) = part.wobble else {
        return column![].into();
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

/// The chosen part's numbers and layer buttons.
fn chosen<'a>(part: &Part, side: u32, c: Colors) -> Element<'a, Message> {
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
        settings = settings
            .push(role(part))
            .push(
                checkbox(part.wobble.is_some())
                    .label(t!("arrange-sway"))
                    .on_toggle(|on| msg(ArrangeMsg::Sway(on))),
            )
            .push(sway(part, side, c))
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
    for problem in &found {
        list = list.push(widgets::status(
            problem_text(problem),
            widgets::Tone::Wait,
            c,
        ));
    }
    list.into()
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
    // The live preview's jump lifts every picture together, as the overlay does.
    let lift = a.lift_now();
    let pose = a
        .pose()
        .into_iter()
        .map(|mut p| {
            p.y -= lift;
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
        Some(part) => chosen(part, a.canvas_side(), c),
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
            view_buttons(a, c),
            stack![pictures, marks],
            widgets::muted(t!("arrange-hint-view"), c),
            problems(a, c),
            row![
                container(side).width(Length::FillPortion(1)),
                container(layers(a, c)).width(Length::FillPortion(1)),
            ]
            .spacing(size::M),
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
