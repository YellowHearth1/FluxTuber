//! «Куди влучати»: the avatar at rest on a canvas with the points effects aim at. Clicking
//! places the chosen point, dragging moves any point, and with «Межа малюнка» chosen a drag
//! draws the hit box.

use std::collections::HashMap;

use fluxtuber_format::Point;
use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text};
use iced::widget::image::{FilterMethod, Handle};
use iced::widget::{column, container, row, stack};
use iced::{Color, Element, Length, Rectangle, Renderer, Size, Theme, Vector};

use crate::app::{App, Message, Picture, Points, PointsMsg, Spot};
use crate::avatar_pose::Placed;
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Kind};

/// Height of the canvas on the page.
const CANVAS_HEIGHT: f32 = 420.0;
/// How close to a point, in screen pixels, a press grabs it.
const GRAB: f32 = 14.0;
/// Radius of a drawn point.
const DOT: f32 = 7.0;
/// Side of a checkerboard square behind the avatar.
const CHECK: f32 = 12.0;

fn msg(m: PointsMsg) -> Message {
    Message::Points(m)
}

pub fn spot_name(spot: Spot) -> String {
    match spot {
        Spot::Head => t!("points-head"),
        Spot::Face => t!("points-face"),
        Spot::Body => t!("points-body"),
        Spot::Feet => t!("points-feet"),
        Spot::HitBox => t!("points-box"),
    }
}

/// Where the canvas puts the avatar: its scale and offset inside the widget.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fit {
    pub(super) scale: f32,
    pub(super) left: f32,
    pub(super) top: f32,
}

impl Fit {
    pub(super) fn new(bounds: Size, canvas: (f32, f32)) -> Self {
        Self::zoomed(bounds, canvas, 1.0, (canvas.0 / 2.0, canvas.1 / 2.0))
    }

    /// `zoom` times closer than the whole picture, with the canvas point `centre` in the
    /// middle of the widget.
    pub(super) fn zoomed(bounds: Size, canvas: (f32, f32), zoom: f32, centre: (f32, f32)) -> Self {
        let scale = (bounds.width / canvas.0).min(bounds.height / canvas.1) * 0.95 * zoom;
        Self {
            scale,
            left: bounds.width / 2.0 - centre.0 * scale,
            top: bounds.height / 2.0 - centre.1 * scale,
        }
    }

    pub(super) fn to_screen(self, p: Point) -> iced::Point {
        iced::Point::new(self.left + p.x * self.scale, self.top + p.y * self.scale)
    }

    pub(super) fn to_canvas(self, p: iced::Point) -> Point {
        Point {
            x: (p.x - self.left) / self.scale,
            y: (p.y - self.top) / self.scale,
        }
    }
}

/// What the mouse is doing on the canvas.
#[derive(Debug, Default)]
pub struct Drag {
    /// A point being moved.
    point: Option<Spot>,
    /// The first corner of a hit box being drawn, in canvas pixels.
    corner: Option<Point>,
}

struct Board<'a> {
    points: &'a Points,
    colors: Colors,
}

impl canvas::Program<Message> for Board<'_> {
    type State = Drag;

    fn update(
        &self,
        drag: &mut Drag,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<canvas::Action<Message>> {
        let fit = Fit::new(bounds.size(), self.points.canvas());
        let at = cursor.position_in(bounds);
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = at?;
                let here = fit.to_canvas(at);
                // A press near a placed or guessed point grabs it; otherwise the chosen spot
                // goes where the press is (or a hit box starts there).
                let near = Spot::ALL.into_iter().find(|s| {
                    self.points
                        .point(*s)
                        .is_some_and(|(p, _)| fit.to_screen(p).distance(at) <= GRAB)
                });
                let message = match (near, self.points.spot) {
                    (Some(spot), _) => {
                        drag.point = Some(spot);
                        PointsMsg::Grab
                    }
                    (None, Spot::HitBox) => {
                        drag.corner = Some(here);
                        PointsMsg::Grab
                    }
                    (None, spot) => {
                        drag.point = Some(spot);
                        PointsMsg::Press(spot, here)
                    }
                };
                Some(canvas::Action::publish(msg(message)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let here = fit.to_canvas(at?);
                if let Some(spot) = drag.point {
                    return Some(
                        canvas::Action::publish(msg(PointsMsg::Place(spot, here))).and_capture(),
                    );
                }
                let corner = drag.corner?;
                Some(canvas::Action::publish(msg(PointsMsg::Box(corner, here))).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let was = drag.point.take().is_some() || drag.corner.take().is_some();
                was.then(|| canvas::Action::request_redraw().and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _drag: &Drag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let fit = Fit::new(bounds.size(), self.points.canvas());
        let box_rect = self.points.hit_box();
        let top_left = fit.to_screen(Point {
            x: box_rect.x,
            y: box_rect.y,
        });
        let edge = if self.points.anchors.hit_box.is_some() {
            self.colors.accent
        } else {
            Color {
                a: 0.5,
                ..self.colors.muted
            }
        };
        frame.stroke(
            &Path::rectangle(
                top_left,
                Size::new(box_rect.w * fit.scale, box_rect.h * fit.scale),
            ),
            Stroke::default().with_color(edge).with_width(2.0),
        );
        for spot in Spot::ALL {
            let Some((p, guessed)) = self.points.point(spot) else {
                continue;
            };
            let at = fit.to_screen(p);
            let chosen = spot == self.points.spot;
            let fill = if guessed {
                Color {
                    a: 0.45,
                    ..self.colors.muted
                }
            } else if chosen {
                self.colors.accent
            } else {
                self.colors.text
            };
            frame.fill(&Path::circle(at, DOT), fill);
            frame.stroke(
                &Path::circle(at, DOT),
                Stroke::default()
                    .with_color(self.colors.background)
                    .with_width(2.0),
            );
            // A shadow under the label keeps it readable on light and dark pictures.
            let label = iced::Point::new(at.x + DOT + 4.0, at.y - 8.0);
            for (offset, color) in [(1.0, self.colors.background), (0.0, fill)] {
                frame.fill_text(Text {
                    content: spot_name(spot),
                    position: label + Vector::new(offset, offset),
                    color,
                    size: size::TEXT_S.into(),
                    ..Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _drag: &Drag,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The avatar's pictures on a checkerboard. Pictures are drawn above shapes within one canvas,
/// so marks live on a second canvas stacked on top of this one.
pub(super) struct Pictures<'a> {
    pub(super) pose: Vec<Placed>,
    pub(super) pictures: &'a HashMap<String, Picture>,
    pub(super) canvas: (f32, f32),
    /// How close, and which canvas point is in the middle.
    pub(super) zoom: f32,
    pub(super) centre: (f32, f32),
    pub(super) colors: Colors,
    /// Pixel art: scaled pictures keep sharp square pixels, as the overlay draws them.
    pub(super) pixel_art: bool,
    /// How the colours are shown (`crate::app::Vision`).
    pub(super) vision: crate::app::Vision,
    /// The avatar's outline: how thick in canvas pixels, and its colour.
    pub(super) outline: Option<(f32, [u8; 3])>,
    /// Soft shapes under the avatar, lowest first: its shadow and its aura, as the overlay
    /// draws them (without the aura's flicker).
    pub(super) glows: Vec<Glow>,
    /// The light shining on the avatar now, if any.
    pub(super) light: Option<fluxtuber_format::manifest::Light>,
}

/// A soft copy of the avatar's shape under it, in canvas pixels: how far moved, grown and
/// blurred, its colour and how strong.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    pub shift: (f32, f32),
    pub grow_px: f32,
    pub blur_px: f32,
    pub rgb: [u8; 3],
    pub strength: f32,
}

impl canvas::Program<Message> for Pictures<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let fit = Fit::zoomed(bounds.size(), self.canvas, self.zoom, self.centre);
        let (cw, ch) = self.canvas;
        let area = Rectangle::new(
            iced::Point::new(fit.left, fit.top),
            Size::new(cw * fit.scale, ch * fit.scale),
        );
        // Zoomed in, only the part of the canvas inside the widget is worth drawing.
        if let Some(seen) = area.intersection(&Rectangle::with_size(bounds.size())) {
            checkerboard(&mut frame, seen, self.colors);
        }
        frame.with_save(|f| {
            f.translate(Vector::new(fit.left, fit.top));
            f.scale(fit.scale);
            let by_id: HashMap<&str, &Placed> =
                self.pose.iter().map(|p| (p.id.as_str(), p)).collect();
            let drawn: Vec<Drawn> = self
                .pose
                .iter()
                .filter_map(|placed| {
                    let picture = self.pictures.get(&placed.image)?;
                    // A clipped part shows only where its parent's picture is, as in the overlay.
                    let clip_to = placed
                        .clip_parent
                        .as_deref()
                        .and_then(|id| by_id.get(id))
                        .and_then(|p| Some((*p, self.pictures.get(&p.image)?)));
                    // A part that bends is drawn bent, on a box with room to swing round its
                    // pivot.
                    // A part that leans is drawn leaning in the live preview, lit when the avatar
                    // has a light.
                    let lit = |light| {
                        picture.drawn_lit(
                            placed,
                            placed
                                .normal_map
                                .as_ref()
                                .and_then(|n| self.pictures.get(n)),
                            light,
                        )
                    };
                    let shaped = picture.drawn_bent(placed).or_else(|| {
                        let lit_copy = placed
                            .twist
                            .is_some()
                            .then(|| self.light.as_ref().map(lit))
                            .flatten();
                        picture.drawn_twisted(placed, lit_copy.as_ref())
                    });
                    let (drawn, area) = match (shaped, clip_to) {
                        (Some(bent), _) => (bent.handle, bent.area),
                        (None, Some((under_at, under))) => (
                            picture.drawn_clipped(placed, under, under_at),
                            (0.0, 0.0, picture.width, picture.height),
                        ),
                        (None, None) => (
                            match &self.light {
                                Some(light) => lit(light),
                                None => {
                                    picture.drawn_tinted(placed.flip_x, placed.flip_y, placed.tint)
                                }
                            },
                            (0.0, 0.0, picture.width, picture.height),
                        ),
                    };
                    // Picture units per pixel of the drawn copy, for the outline's thickness.
                    let per_px =
                        crate::app::pixel_size(&drawn).map_or(1.0, |(w, _)| area.2 / w as f32);
                    Some((placed, drawn, area, per_px))
                })
                .collect();
            // The shadow and the aura under everything: every picture's soft shape, moved.
            for glow in &self.glows {
                for (placed, drawn, (left, top, w, h), per_px) in &drawn {
                    let scale = placed.scale.abs().max(0.01) * per_px.max(0.0001);
                    let grow = (glow.grow_px / scale).round().max(0.0) as u32;
                    let blur = (glow.blur_px / scale).round().max(0.0) as u32;
                    let Some(shape) =
                        crate::app::soft_shape(drawn, grow, blur, glow.rgb, glow.strength)
                    else {
                        continue;
                    };
                    let pad = (grow + blur) as f32 * per_px;
                    f.with_save(|f| {
                        f.translate(Vector::new(
                            placed.x + glow.shift.0,
                            placed.y + glow.shift.1,
                        ));
                        f.rotate(placed.angle_deg.to_radians());
                        f.scale(placed.scale);
                        if placed.stretch != (1.0, 1.0) {
                            f.scale_nonuniform(Vector::new(placed.stretch.0, placed.stretch.1));
                        }
                        f.draw_image(
                            Rectangle::new(
                                iced::Point::new(
                                    left - pad - placed.pivot_x,
                                    top - pad - placed.pivot_y,
                                ),
                                Size::new(w + 2.0 * pad, h + 2.0 * pad),
                            ),
                            canvas::Image::new(self.vision.apply(&shape))
                                .opacity(placed.opacity)
                                .filter_method(FilterMethod::Linear),
                        );
                    });
                }
            }
            // The outline goes under the whole avatar: every picture's grown shape first.
            if let Some((width, rgb)) = self.outline {
                for (placed, drawn, (left, top, w, h), per_px) in &drawn {
                    let scale = placed.scale.abs().max(0.01) * per_px.max(0.0001);
                    let by = (width / scale).round().max(1.0) as u32;
                    let Some(shape) = crate::app::grown_outline(drawn, by, rgb) else {
                        continue;
                    };
                    let pad = by as f32 * per_px;
                    f.with_save(|f| {
                        f.translate(Vector::new(placed.x, placed.y));
                        f.rotate(placed.angle_deg.to_radians());
                        f.scale(placed.scale);
                        if placed.stretch != (1.0, 1.0) {
                            f.scale_nonuniform(Vector::new(placed.stretch.0, placed.stretch.1));
                        }
                        f.draw_image(
                            Rectangle::new(
                                iced::Point::new(
                                    left - pad - placed.pivot_x,
                                    top - pad - placed.pivot_y,
                                ),
                                Size::new(w + 2.0 * pad, h + 2.0 * pad),
                            ),
                            canvas::Image::new(self.vision.apply(&shape))
                                .opacity(placed.opacity)
                                .filter_method(FilterMethod::Linear),
                        );
                    });
                }
            }
            for (placed, drawn, (left, top, width, height), _) in drawn {
                f.with_save(|f| {
                    f.translate(Vector::new(placed.x, placed.y));
                    f.rotate(placed.angle_deg.to_radians());
                    f.scale(placed.scale);
                    // A hopping part squashes about its pivot; its children keep their shape.
                    if placed.stretch != (1.0, 1.0) {
                        f.scale_nonuniform(Vector::new(placed.stretch.0, placed.stretch.1));
                    }
                    f.draw_image(
                        Rectangle::new(
                            iced::Point::new(left - placed.pivot_x, top - placed.pivot_y),
                            Size::new(width, height),
                        ),
                        // A mirrored part flips around its own centre, as the overlay draws it.
                        canvas::Image::new(self.vision.apply(&drawn))
                            .opacity(placed.opacity)
                            .filter_method(if self.pixel_art {
                                FilterMethod::Nearest
                            } else {
                                FilterMethod::Linear
                            }),
                    );
                });
            }
        });
        vec![frame.into_geometry()]
    }
}

/// A part ready to draw: where, its picture, the box it fills (left, top, width, height in
/// picture units) and picture units per pixel of that picture.
type Drawn<'a> = (&'a Placed, Handle, (f32, f32, f32, f32), f32);

/// Light and dark squares behind the avatar, so see-through parts show as such.
pub(super) fn checkerboard(frame: &mut Frame, area: Rectangle, c: Colors) {
    frame.fill_rectangle(area.position(), area.size(), c.surface_alt);
    let dark = Color {
        a: 0.35,
        ..c.border
    };
    let mut y = 0.0;
    let mut row = 0;
    while y < area.height {
        let mut x = if row % 2 == 0 { 0.0 } else { CHECK };
        while x < area.width {
            let w = CHECK.min(area.width - x);
            let h = CHECK.min(area.height - y);
            frame.fill_rectangle(
                iced::Point::new(area.x + x, area.y + y),
                Size::new(w, h),
                dark,
            );
            x += CHECK * 2.0;
        }
        y += CHECK;
        row += 1;
    }
}

/// The spot buttons: which point a click places, with «Скинути» for the chosen one.
fn spots<'a>(points: &Points, app: &App) -> Element<'a, Message> {
    let c = app.colors();
    let mut buttons: Vec<Element<'a, Message>> = Spot::ALL
        .into_iter()
        .map(|spot| {
            widgets::button_with(
                spot_name(spot),
                Some(msg(PointsMsg::Spot(spot))),
                Kind::Menu {
                    selected: spot == points.spot,
                },
                c,
            )
        })
        .map(|b| container(b).width(Length::Shrink).into())
        .collect();
    let placed = match points.spot {
        Spot::HitBox => points.anchors.hit_box.is_some(),
        spot => spot.get(&points.anchors).is_some(),
    };
    buttons.push(widgets::secondary(
        t!("points-clear"),
        placed.then_some(msg(PointsMsg::Clear(points.spot))),
        c,
    ));
    widgets::actions(buttons)
}

pub fn view<'a>(points: &'a Points, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if points.manifest.is_none() {
        return widgets::card(widgets::status(t!("loading"), widgets::Tone::Wait, c), c);
    }
    let hint = match points.spot {
        Spot::HitBox => t!("points-hint-box"),
        _ => t!("points-hint"),
    };
    let pictures = Canvas::new(Pictures {
        pose: points.pose.clone(),
        pictures: &points.pictures,
        canvas: points.canvas(),
        zoom: 1.0,
        centre: (points.canvas().0 / 2.0, points.canvas().1 / 2.0),
        colors: c,
        pixel_art: points
            .manifest
            .as_ref()
            .is_some_and(|m| m.effects.pixel_art),
        vision: crate::app::Vision::Usual,
        outline: None,
        glows: Vec::new(),
        light: None,
    })
    .width(Length::Fill)
    .height(Length::Fixed(CANVAS_HEIGHT));
    let marks = Canvas::new(Board { points, colors: c })
        .width(Length::Fill)
        .height(Length::Fixed(CANVAS_HEIGHT));
    let board = stack![pictures, marks];
    let save = points.changed() && !points.saving;
    widgets::card(
        column![
            widgets::heading(t!("points-title")),
            widgets::muted(t!("points-intro"), c),
            spots(points, app),
            widgets::muted(hint, c),
            board,
            row![widgets::actions(vec![
                widgets::primary(t!("points-save"), save.then_some(msg(PointsMsg::Save)), c),
                widgets::secondary(
                    t!("fx-undo"),
                    points.can_undo().then_some(msg(PointsMsg::Undo)),
                    c
                ),
                widgets::secondary(
                    t!("fx-redo"),
                    points.can_redo().then_some(msg(PointsMsg::Redo)),
                    c
                ),
            ])],
        ]
        .spacing(size::M),
        c,
    )
}
