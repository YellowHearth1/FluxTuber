//! OBS page, «Розставити на сцені»: a picture of the scene where each person on the list is a
//! box the size of their avatar. Drag a box to move the person, turn the wheel over it to make
//! them bigger or smaller. An overlay link with the layout shows them there.

use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text};
use iced::widget::{checkbox, column, container, row, text_input};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::api::{Layout, Snapshot};
use crate::app::{App, Message, ScenesMsg};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Pick, Tone};

/// The overlay's own avatar height (`?size`, 240 by default) on a 1080-line scene.
const AVATAR_SHARE: f32 = 240.0 / 1080.0;
/// Width over height of the scene picture.
const SCENE_ASPECT: f32 = 16.0 / 9.0;
/// Height of the scene picture.
const SCENE_HEIGHT: f32 = 360.0;

fn msg(m: ScenesMsg) -> Message {
    Message::Scenes(m)
}

/// One person's box on the scene picture.
#[derive(Debug, Clone)]
struct Figure {
    id: String,
    name: String,
    /// Width over height of their avatar.
    aspect: f32,
}

/// The people who show on stream, with their avatars' shape: the list's own, then the people
/// linked rooms show here, named with their room.
fn figures(data: &Snapshot) -> Vec<Figure> {
    let aspect = |avatar: &str| {
        data.avatars
            .iter()
            .find(|a| a.id == avatar)
            .and_then(|a| a.canvas.as_ref())
            .map_or(1.0, |c| c.width as f32 / (c.height as f32).max(1.0))
    };
    let own = data
        .participants
        .iter()
        .filter(|p| p.visible)
        .map(|p| Figure {
            id: p.fluxer_user_id.clone(),
            name: widgets::short(&p.display_name, widgets::NAME_CHARS),
            aspect: aspect(&p.avatar),
        });
    let linked = data
        .linked_people
        .iter()
        .filter(|p| p.visible)
        .map(|p| Figure {
            id: p.id.clone(),
            name: widgets::short(
                &format!("{} ({})", p.display_name, p.via),
                widgets::NAME_CHARS,
            ),
            aspect: aspect(&p.avatar),
        });
    own.chain(linked).collect()
}

/// Where a box is on the picture, in picture pixels.
fn bounds_of(f: &Figure, place: &crate::api::Place, scene: Size) -> Rectangle {
    let h = scene.height * AVATAR_SHARE * place.size;
    let w = h * f.aspect;
    Rectangle::new(
        Point::new(place.x * scene.width - w / 2.0, place.y * scene.height - h),
        Size::new(w, h),
    )
}

/// The scene picture: it draws the boxes and turns the mouse into layout messages.
struct Board<'a> {
    figures: Vec<Figure>,
    layout: &'a Layout,
    chosen: Option<&'a str>,
    colors: Colors,
}

/// The left button is down on a box.
#[derive(Debug, Default)]
struct Held(bool);

impl Board<'_> {
    /// The topmost box under a point of the picture.
    fn under(&self, at: Point, scene: Size) -> Option<(&Figure, &crate::api::Place)> {
        self.figures
            .iter()
            .rev()
            .filter_map(|f| Some((f, self.layout.get(&f.id)?)))
            .find(|(f, p)| bounds_of(f, p, scene).contains(at))
    }
}

impl canvas::Program<Message> for Board<'_> {
    type State = Held;

    fn update(
        &self,
        state: &mut Held,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<canvas::Action<Message>> {
        let scene = bounds.size();
        let send = |m: ScenesMsg| Some(canvas::Action::publish(msg(m)).and_capture());
        let share = |p: Point| (p.x / scene.width, p.y / scene.height);
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                let (f, place) = self.under(at, scene)?;
                state.0 = true;
                let (x, y) = share(at);
                send(ScenesMsg::Grab(f.id.clone(), (x - place.x, y - place.y)))
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.0 => {
                // Outside the picture the box stops at its edge.
                let at = cursor.position()?;
                let p = Point::new(at.x - bounds.x, at.y - bounds.y);
                send(ScenesMsg::Move(share(p)))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.0 => {
                state.0 = false;
                send(ScenesMsg::Drop)
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let (f, _) = self.under(at, scene)?;
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => {
                        *y
                    }
                };
                (y != 0.0).then(|| send(ScenesMsg::Grow(f.id.clone(), y)))?
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Held,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let c = self.colors;
        let scene = bounds.size();
        let mut frame = Frame::new(renderer, scene);
        frame.fill_rectangle(Point::ORIGIN, scene, c.surface_alt);
        // Thirds, to line people up by.
        let thin = Stroke::default().with_color(c.border).with_width(1.0);
        for i in 1..3 {
            let (x, y) = (scene.width * i as f32 / 3.0, scene.height * i as f32 / 3.0);
            frame.stroke(
                &Path::line(Point::new(x, 0.0), Point::new(x, scene.height)),
                thin,
            );
            frame.stroke(
                &Path::line(Point::new(0.0, y), Point::new(scene.width, y)),
                thin,
            );
        }
        for f in &self.figures {
            let Some(place) = self.layout.get(&f.id) else {
                continue;
            };
            let r = bounds_of(f, place, scene);
            let chosen = self.chosen == Some(f.id.as_str());
            frame.fill_rectangle(
                r.position(),
                r.size(),
                iced::Color {
                    a: 0.35,
                    ..c.accent
                },
            );
            frame.stroke(
                &Path::rectangle(r.position(), r.size()),
                Stroke::default()
                    .with_color(c.accent)
                    .with_width(if chosen { 3.0 } else { 1.0 }),
            );
            frame.fill_text(Text {
                content: f.name.clone(),
                position: Point::new(r.center_x(), r.y + r.height - 6.0),
                color: c.text,
                size: size::TEXT_S.into(),
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Bottom,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Held,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        if state.0 {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds) {
            Some(at) if self.under(at, bounds.size()).is_some() => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}

/// The «Розставити на сцені» card.
pub fn part<'a>(app: &'a App, data: &'a Snapshot) -> Element<'a, Message> {
    let c = app.colors();
    let form = &app.scenes;
    let mut part = column![
        widgets::heading(t!("scenes-title")),
        widgets::muted(t!("scenes-hint"), c),
    ]
    .spacing(size::S);
    if !data.layouts.is_empty() {
        let names: Vec<Pick<String>> = data
            .layouts
            .keys()
            .map(|n| Pick {
                value: n.clone(),
                label: n.clone(),
            })
            .collect();
        part = part.push(widgets::choose(
            t!("scenes-pick"),
            names,
            form.name.clone().unwrap_or_default(),
            |n| msg(ScenesMsg::Pick(n)),
        ));
    }
    let can_make = !crate::api::layout_name_from(&form.typed).is_empty();
    part = part.push(
        row![
            text_input(&t!("scenes-new-name"), &form.typed)
                .on_input(|v| msg(ScenesMsg::Typed(v)))
                .on_submit_maybe(can_make.then(|| msg(ScenesMsg::Create)))
                .padding(size::S),
            widgets::secondary(
                t!("scenes-new"),
                can_make.then(|| msg(ScenesMsg::Create)),
                c
            ),
        ]
        .spacing(size::S),
    );
    let Some(name) = &form.name else {
        return widgets::card(part, c);
    };
    let figures = figures(data);
    let board = Canvas::new(Board {
        figures: figures.clone(),
        layout: &form.draft,
        chosen: form.chosen.as_deref(),
        colors: c,
    })
    .width(Length::Fixed(SCENE_HEIGHT * SCENE_ASPECT))
    .height(Length::Fixed(SCENE_HEIGHT));
    part = part.push(widgets::muted(t!("scenes-board-hint"), c));
    part = part.push(container(board).width(Length::Fill));
    for f in &figures {
        let line = if form.draft.contains_key(&f.id) {
            row![
                container(widgets::body(f.name.clone())).width(Length::Fill),
                widgets::secondary(
                    t!("scenes-take"),
                    Some(msg(ScenesMsg::Take(f.id.clone()))),
                    c
                ),
            ]
        } else {
            row![
                container(widgets::muted(
                    t!("scenes-in-row", name = f.name.clone()),
                    c
                ))
                .width(Length::Fill),
                widgets::secondary(t!("scenes-put"), Some(msg(ScenesMsg::Put(f.id.clone()))), c),
            ]
        };
        part = part.push(line.spacing(size::M).align_y(iced::Alignment::Center));
    }
    if figures.is_empty() {
        part = part.push(widgets::muted(t!("scenes-nobody"), c));
    }
    let in_link = app.prefs.obs_layout.as_deref() == Some(name.as_str());
    part = part.push(
        checkbox(in_link)
            .label(t!("scenes-in-link", name = name.clone()))
            .on_toggle(|on| msg(ScenesMsg::InLink(on))),
    );
    let save = form.changed.then(|| msg(ScenesMsg::Save));
    part = part.push(
        row![
            widgets::primary(t!("save"), save, c),
            widgets::danger(t!("scenes-delete"), Some(msg(ScenesMsg::Delete)), c),
        ]
        .spacing(size::S),
    );
    if form.changed {
        part = part.push(widgets::status(t!("scenes-unsaved"), Tone::Wait, c));
    }
    widgets::card(part, c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{LinkedPerson, Participant};

    fn person(id: &str, name: &str, visible: bool) -> Participant {
        serde_json::from_value(serde_json::json!({
            "fluxer_user_id": id, "display_name": name, "avatar": "a", "visible": visible,
        }))
        .expect("participant")
    }

    #[test]
    fn people_from_a_collab_get_places_too() {
        let linked = |id: &str, visible| LinkedPerson {
            id: id.into(),
            display_name: "Ola".into(),
            avatar: "linked-ab".into(),
            via: "Cozy room".into(),
            link: "k".into(),
            person: format!("{id}@chat.example.org"),
            visible,
            own_avatar: None,
        };
        let data = Snapshot {
            participants: vec![person("1", "Mira", true), person("2", "Off", false)],
            linked_people: vec![linked("77@chat.example.org", true), linked("78", false)],
            ..Snapshot::default()
        };
        let ids: Vec<String> = figures(&data).into_iter().map(|f| f.id).collect();
        assert_eq!(ids, ["1", "77@chat.example.org"]);
        assert_eq!(figures(&data)[1].name, "Ola (Cozy room)");
    }
}
