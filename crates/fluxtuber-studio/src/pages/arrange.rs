//! «Розставити частини»: the avatar's parts on a canvas. A part is picked by clicking it or in
//! the layer list, then moved, turned or sized with the mouse or the sliders; «Точка
//! обертання» moves the point it turns about. The state buttons show the avatar talking,
//! blinking or muted, so every picture can be reached.

use fluxtuber_format::{Part, Point};
use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{column, container, row, scrollable, slider, stack};
use iced::{Element, Length, Rectangle, Renderer, Theme};

use super::points::{Fit, Pictures};
use crate::app::{App, Arrange, ArrangeMsg, LookFlag, Message, Tool};
use crate::arrange;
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

/// The marks over the pictures: the chosen part's outline and pivot. It also takes the mouse.
struct Board<'a> {
    arrange: &'a Arrange,
    colors: Colors,
}

impl canvas::Program<Message> for Board<'_> {
    /// Whether the left button went down on the canvas.
    type State = bool;

    fn update(
        &self,
        pressed: &mut bool,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<canvas::Action<Message>> {
        let fit = Fit::new(bounds.size(), self.arrange.canvas());
        let at = cursor.position_in(bounds);
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let here = fit.to_canvas(at?);
                *pressed = true;
                Some(canvas::Action::publish(msg(ArrangeMsg::Press(here))).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if *pressed => {
                let here = fit.to_canvas(at?);
                Some(canvas::Action::publish(msg(ArrangeMsg::Drag(here))).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *pressed => {
                *pressed = false;
                Some(canvas::Action::publish(msg(ArrangeMsg::Release)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _pressed: &bool,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let fit = Fit::new(bounds.size(), self.arrange.canvas());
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
        pressed: &bool,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match (self.arrange.tool, *pressed) {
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
    let mut list = column![].spacing(size::XS);
    for part in arrange::top_down(&a.parts) {
        let indent = "    ".repeat(arrange::depth(&a.parts, part));
        let mut label = format!("{indent}{}", part_name(part));
        if part.image.is_none() {
            label = format!("{label} · {}", t!("arrange-group"));
        } else if !shown.contains(&part.id) {
            label = format!("{label} · {}", t!("arrange-hidden-now"));
        }
        let selected = a.chosen.as_deref() == Some(part.id.as_str());
        list = list.push(widgets::button_with(
            label,
            Some(msg(ArrangeMsg::Choose(part.id.clone()))),
            Kind::Menu { selected },
            c,
        ));
    }
    scrollable(list)
        .height(Length::Fixed(LIST_HEIGHT))
        .width(Length::Fill)
        .into()
}

/// The chosen part's numbers and layer buttons.
fn chosen<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let angle = part.rotation_deg;
    let scale = part.scale;
    column![
        widgets::body(t!("arrange-chosen", name = part_name(part))),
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
    let pictures = Canvas::new(Pictures {
        pose: a.pose(),
        pictures: &a.pictures,
        canvas: a.canvas(),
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
        Some(part) => chosen(part, c),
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
            stack![pictures, marks],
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
