//! "Прибрати тло": the background colour and three sliders of one avatar, under its line in
//! the avatar list. There is no picture preview here yet; OBS shows the result after saving.

use iced::widget::{Space, button, column, container, row, slider, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::app::{App, ChromaDraft, ChromaMsg, Message, SWATCHES};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// Side of a colour square.
const SWATCH: f32 = 28.0;

fn msg(m: ChromaMsg) -> Message {
    Message::Chroma(m)
}

/// `#rrggbb` as a colour, or `None` while it is incomplete.
pub fn parse(hex: &str) -> Option<Color> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(Color::from_rgb8(r, g, b))
}

/// A square filled with `color`, outlined so white and black show on any theme.
fn square<'a>(color: Color, chosen: bool, c: Colors) -> Element<'a, Message> {
    container(Space::new())
        .width(SWATCH)
        .height(SWATCH)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                color: if chosen { c.accent } else { c.border },
                width: if chosen { 3.0 } else { 1.0 },
                radius: size::RADIUS.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn swatches<'a>(draft: &ChromaDraft, c: Colors) -> Element<'a, Message> {
    let mut line = row![].spacing(size::S).align_y(Alignment::Center);
    for hex in SWATCHES {
        let Some(color) = parse(hex) else { continue };
        let chosen = draft.color.eq_ignore_ascii_case(hex);
        line = line.push(
            button(square(color, chosen, c))
                .padding(0)
                .style(|_theme, _status| button::Style::default())
                .on_press(msg(ChromaMsg::Color(hex.to_owned()))),
        );
    }
    // The typed colour sits next to its field, apart from the ready-made ones.
    let typed = parse(&draft.color).map_or_else(
        || widgets::muted(t!("chroma-color-incomplete"), c),
        |color| square(color, false, c),
    );
    column![
        row![
            container(widgets::field(
                t!("chroma-color"),
                &draft.color,
                |v| msg(ChromaMsg::Color(v)),
                None,
                false,
            ))
            .width(Length::Fill),
            container(typed).padding([size::XS, 0.0]),
        ]
        .spacing(size::M)
        .align_y(Alignment::End),
        line.wrap(),
    ]
    .spacing(size::S)
    .into()
}

fn slider_line<'a>(
    label: String,
    value: f32,
    max: f32,
    on_change: fn(f32) -> ChromaMsg,
) -> Element<'a, Message> {
    column![
        text(format!("{label}: {value:.2}")).size(size::TEXT_S),
        slider(0.0..=max, value, move |v| msg(on_change(v))).step(0.01_f32),
    ]
    .spacing(size::XS)
    .into()
}

pub fn view<'a>(draft: &ChromaDraft, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let save = draft.key().map(|_| msg(ChromaMsg::Save));
    let mut buttons = vec![widgets::primary(t!("chroma-save"), save, c)];
    if draft.saved_on {
        buttons.push(widgets::danger(
            t!("chroma-off"),
            Some(msg(ChromaMsg::Off)),
            c,
        ));
    }
    let web = app.client.base().trim_end_matches('/').to_owned();
    container(
        column![
            widgets::muted(t!("chroma-hint"), c),
            swatches(draft, c),
            slider_line(
                t!("chroma-similarity"),
                draft.similarity,
                1.0,
                ChromaMsg::Similarity
            ),
            slider_line(
                t!("chroma-smoothness"),
                draft.smoothness,
                0.5,
                ChromaMsg::Smoothness
            ),
            slider_line(t!("chroma-spill"), draft.spill, 0.5, ChromaMsg::Spill),
            widgets::actions(buttons),
            // The address on a line of its own: it can not wrap inside a sentence.
            widgets::muted(t!("chroma-no-preview"), c),
            widgets::body(format!("{web}/")),
        ]
        .spacing(size::M),
    )
    .padding([size::S, 0.0])
    .width(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn colours_are_read_from_hex() {
        assert_eq!(parse("#ff0000"), Some(iced::Color::from_rgb8(255, 0, 0)));
        assert_eq!(parse("#00FF00"), Some(iced::Color::from_rgb8(0, 255, 0)));
        assert_eq!(parse("#00f"), None);
        assert_eq!(parse("00ff00"), None);
        assert_eq!(parse("#gg0000"), None);
    }
}
