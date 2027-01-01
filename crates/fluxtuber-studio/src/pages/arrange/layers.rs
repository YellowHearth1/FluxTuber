//! The layer list: every part, the top one first, with groups shown by indent. A row is pressed
//! to choose its part and dragged onto another row to move it there.

use iced::mouse;
use iced::widget::{column, container, mouse_area, scrollable, text};
use iced::{Element, Length};

use super::{LIST_HEIGHT, msg, part_name};
use crate::app::{Arrange, ArrangeMsg, Message};
use crate::arrange;
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// Every part, the top one first, with groups shown by indent.
pub(super) fn list<'a>(a: &'a Arrange, c: Colors) -> Element<'a, Message> {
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
