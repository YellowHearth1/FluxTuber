//! The canvas of «Розставити частини»: it draws the chosen part's outline and pivot over the
//! pictures and turns mouse and keyboard input into editor messages.

use fluxtuber_format::Point;
use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Rectangle, Renderer, Theme};

use super::msg;
use crate::app::{Arrange, ArrangeMsg, Message, Tool, ZOOM_STEP};
use crate::arrange;
use crate::pages::points::Fit;
use crate::theme::Colors;

/// Radius of the pivot mark.
const PIVOT: f32 = 6.0;
/// How far one arrow key press moves the chosen part, in canvas pixels.
const NUDGE: f32 = 1.0;

/// How the canvas fits the widget, with the editor's zoom.
fn fit(a: &Arrange, bounds: Rectangle) -> Fit {
    let centre = (a.view.centre.x, a.view.centre.y);
    Fit::zoomed(bounds.size(), a.canvas(), a.view.zoom, centre)
}

/// The mouse on the canvas.
#[derive(Debug, Default)]
pub(super) struct Mouse {
    /// The left button went down on the canvas.
    pressed: bool,
    /// The middle or right button drags the view from this screen point.
    panning: Option<iced::Point>,
    /// Ctrl or Cmd is held: the wheel zooms instead of scrolling the page.
    zoom_key: bool,
}

/// The marks over the pictures: the chosen part's outline and pivot. It also takes the mouse.
pub(super) struct Board<'a> {
    pub(super) arrange: &'a Arrange,
    pub(super) colors: Colors,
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
