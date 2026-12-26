//! Small building blocks shared by the pages, all coloured from the theme tokens.

use iced::widget::text::Wrapping;
use std::fmt;

use iced::widget::{button, column, container, pick_list, row, text, text_input};
use iced::{Background, Border, Element, Length, Shadow};

use crate::theme::{Colors, size};

/// Kinds of buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one action that moves the page on.
    Primary,
    /// Everything else.
    Secondary,
    /// Removes something.
    Danger,
    /// A side menu item.
    Menu {
        /// It is the page shown now.
        selected: bool,
    },
}

/// A button with a text label. `None` as the message shows it disabled.
pub fn button_with<'a, M: Clone + 'a>(
    label: String,
    message: Option<M>,
    kind: Kind,
    c: Colors,
) -> Element<'a, M> {
    let enabled = message.is_some();
    let padding = match kind {
        Kind::Menu { .. } => [size::S, size::M],
        _ => [size::S, size::L],
    };
    let width = match kind {
        Kind::Menu { .. } => Length::Fill,
        _ => Length::Shrink,
    };
    // One line: a label that wraps letter by letter is how buttons turn into tiny squares.
    button(text(label).size(size::TEXT).wrapping(Wrapping::None))
        .padding(padding)
        .width(width)
        .on_press_maybe(message)
        .style(style(kind, enabled, c))
        .into()
}

/// A button as wide as its place, its label wrapping by words and centred: the pult's tiles.
pub fn wide<'a, M: Clone + 'a>(
    label: String,
    message: Option<M>,
    kind: Kind,
    c: Colors,
) -> Element<'a, M> {
    let enabled = message.is_some();
    button(
        text(label)
            .size(size::TEXT)
            .wrapping(Wrapping::Word)
            .center()
            .width(Length::Fill),
    )
    .padding([size::S, size::M])
    .width(Length::Fill)
    .on_press_maybe(message)
    .style(style(kind, enabled, c))
    .into()
}

/// How a button looks in each state.
fn style(
    kind: Kind,
    enabled: bool,
    c: Colors,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (bg, fg, edge) = match kind {
            Kind::Primary => (c.accent, c.on_accent, c.accent),
            Kind::Secondary => (
                if hovered { c.border } else { c.surface_alt },
                c.text,
                c.border,
            ),
            Kind::Danger => (c.surface_alt, c.danger, c.danger),
            Kind::Menu { selected: true } => (c.accent, c.on_accent, c.accent),
            Kind::Menu { selected: false } => (
                if hovered { c.surface_alt } else { c.surface },
                c.text,
                if hovered { c.border } else { c.surface },
            ),
        };
        let (bg, fg) = if enabled {
            (bg, fg)
        } else {
            (c.surface_alt, c.muted)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: edge,
                width: 1.0,
                radius: size::RADIUS.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// The main action of a card.
pub fn primary<'a, M: Clone + 'a>(label: String, message: Option<M>, c: Colors) -> Element<'a, M> {
    button_with(label, message, Kind::Primary, c)
}

/// A plain action.
pub fn secondary<'a, M: Clone + 'a>(
    label: String,
    message: Option<M>,
    c: Colors,
) -> Element<'a, M> {
    button_with(label, message, Kind::Secondary, c)
}

/// An action that removes something.
pub fn danger<'a, M: Clone + 'a>(label: String, message: Option<M>, c: Colors) -> Element<'a, M> {
    button_with(label, message, Kind::Danger, c)
}

/// Longest name shown in full; longer ones end with "…" (people, avatars, channels).
pub const NAME_CHARS: usize = 40;

/// Cuts `name` to `max` characters, ending it with "…" when something was cut.
pub fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_owned();
    }
    let mut cut: String = name.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// A card: a surface with a thin border around its content.
pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>, c: Colors) -> Element<'a, M> {
    container(content)
        .padding(size::L)
        .width(Length::Fill)
        .style(move |_theme| container::Style {
            text_color: Some(c.text),
            background: Some(Background::Color(c.surface)),
            border: Border {
                color: c.border,
                width: 1.0,
                radius: size::RADIUS.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

/// A page title.
pub fn title<'a, M: 'a>(label: String) -> Element<'a, M> {
    text(label)
        .size(size::TITLE)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// A card title.
pub fn heading<'a, M: 'a>(label: String) -> Element<'a, M> {
    text(label)
        .size(size::TEXT_L)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// Body text.
pub fn body<'a, M: 'a>(label: String) -> Element<'a, M> {
    text(label)
        .size(size::TEXT)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// Secondary text.
pub fn muted<'a, M: 'a>(label: String, c: Colors) -> Element<'a, M> {
    text(label)
        .size(size::TEXT_S)
        .color(c.muted)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// A line in a colour that says how things stand.
pub fn status<'a, M: 'a>(label: String, tone: Tone, c: Colors) -> Element<'a, M> {
    let color = match tone {
        Tone::Good => c.success,
        Tone::Wait => c.warning,
        Tone::Bad => c.danger,
        Tone::Quiet => c.muted,
    };
    text(label)
        .size(size::TEXT)
        .color(color)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// How a status line feels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Works.
    Good,
    /// Working on it, or waiting for the streamer.
    Wait,
    /// Broken.
    Bad,
    /// Nothing to say.
    Quiet,
}

/// A numbered step of a guided path: the number, a title and its content.
pub fn step<'a, M: 'a>(
    number: usize,
    done: bool,
    label: String,
    content: Element<'a, M>,
    c: Colors,
) -> Element<'a, M> {
    let mark = if done {
        text("✓").color(c.success)
    } else {
        text(number.to_string()).color(c.muted)
    };
    card(
        row![
            container(mark.size(size::TEXT_L)).width(28),
            column![heading(label), content]
                .spacing(size::S)
                .width(Length::Fill),
        ]
        .spacing(size::M),
        c,
    )
}

/// A labelled one-line field. `secure` hides what is typed (tokens).
pub fn field<'a, M: Clone + 'a>(
    label: String,
    value: &str,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
    secure: bool,
) -> Element<'a, M> {
    column![
        text(label).size(size::TEXT_S),
        text_input("", value)
            .on_input(on_input)
            .on_submit_maybe(on_submit)
            .secure(secure)
            .padding(size::S)
            .size(size::TEXT),
    ]
    .spacing(size::XS)
    .into()
}

/// Buttons side by side, wrapping on narrow windows.
pub fn actions<'a, M: 'a>(buttons: Vec<Element<'a, M>>) -> Element<'a, M> {
    row(buttons).spacing(size::S).wrap().into()
}

/// A list entry: a value and the words shown for it.
#[derive(Debug, Clone)]
pub struct Pick<T> {
    /// What choosing it means.
    pub value: T,
    /// What the list shows.
    pub label: String,
}

impl<T: PartialEq> PartialEq for Pick<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> fmt::Display for Pick<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// List entries for every value, named by `name`.
pub fn picks<T: Copy>(all: &[T], name: fn(T) -> String) -> Vec<Pick<T>> {
    all.iter()
        .map(|&value| Pick {
            value,
            label: name(value),
        })
        .collect()
}

/// A labelled drop-down list over the whole width.
pub fn choose<'a, T, M>(
    label: String,
    options: Vec<Pick<T>>,
    selected: T,
    on_pick: impl Fn(T) -> M + 'a,
) -> Element<'a, M>
where
    T: Clone + PartialEq + 'a,
    M: Clone + 'a,
{
    let chosen = options.iter().find(|p| p.value == selected).cloned();
    column![
        text(label).size(size::TEXT_S),
        pick_list(options, chosen, move |p: Pick<T>| on_pick(p.value))
            .padding(size::S)
            .width(Length::Fill),
    ]
    .spacing(size::XS)
    .into()
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn long_names_end_with_an_ellipsis() {
        assert_eq!(short("Оля", 40), "Оля");
        assert_eq!(short("абвгд", 5), "абвгд");
        assert_eq!(short("абвгдє", 5), "абвг…");
        assert_eq!(short("абвгдє", 5).chars().count(), 5);
    }
}
