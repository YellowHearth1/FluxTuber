//! The whole window: the menu, the "Просто / Вручну" switch and the scrolling page.

use iced::widget::{column, container, responsive, row, scrollable};
use iced::{Element, Length};

use super::{App, Message, PAGE_SCROLL};
use crate::i18n::t;
use crate::pages::{self, Page};
use crate::prefs::Mode;
use crate::theme::size;
use crate::widgets::{self, Kind};

impl App {
    /// The whole window: the menu, the "Просто / Вручну" switch and the page.
    pub fn view(&self) -> Element<'_, Message> {
        let c = self.colors();
        responsive(move |space| {
            let narrow = space.width < size::NARROW;
            let page = container(
                scrollable(
                    container(pages::view(self))
                        .padding(if narrow { size::L } else { size::XL })
                        .max_width(size::READING)
                        .width(Length::Fill),
                )
                // The scrollbar gets its own lane instead of lying over the cards.
                .id(PAGE_SCROLL)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().spacing(size::XS),
                ))
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(c.background.into()),
                text_color: Some(c.text),
                ..container::Style::default()
            });
            if narrow {
                column![self.menu(true), page].into()
            } else {
                row![self.menu(false), page].into()
            }
        })
        .into()
    }

    fn menu(&self, narrow: bool) -> Element<'_, Message> {
        let c = self.colors();
        // People, avatars and other rooms waiting for the host show on the room's menu entry.
        let waiting = self.data.as_ref().map_or(0, |d| {
            d.room.waiting() + d.collab.links.iter().filter(|l| !l.approved).count()
        });
        let items = Page::MENU.iter().map(move |&page| {
            let label = if page == Page::Room && waiting > 0 {
                t!("page-room-waiting", n = waiting)
            } else {
                pages::menu_label(page)
            };
            widgets::button_with(
                label,
                Some(Message::Go(page)),
                Kind::Menu {
                    selected: page == self.page,
                },
                c,
            )
        });
        let mode = row![
            widgets::button_with(
                t!("mode-simple"),
                Some(Message::SetMode(Mode::Simple)),
                Kind::Menu {
                    selected: self.prefs.mode == Mode::Simple
                },
                c,
            ),
            widgets::button_with(
                t!("mode-manual"),
                Some(Message::SetMode(Mode::Manual)),
                Kind::Menu {
                    selected: self.prefs.mode == Mode::Manual
                },
                c,
            ),
        ]
        .spacing(size::XS);
        let surface = move |_: &iced::Theme| container::Style {
            background: Some(c.surface.into()),
            text_color: Some(c.text),
            ..container::Style::default()
        };
        if narrow {
            let list = scrollable(row(items).spacing(size::XS)).direction(
                scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new()
                        .width(4)
                        .scroller_width(4)
                        .spacing(size::XS),
                ),
            );
            container(column![list, mode].spacing(size::S))
                .padding(size::S)
                .width(Length::Fill)
                .style(surface)
                .into()
        } else {
            container(
                column![
                    widgets::heading(t!("app-name")),
                    column(items).spacing(size::XS),
                    iced::widget::space::vertical(),
                    widgets::muted(t!("mode-hint"), c),
                    mode,
                ]
                .spacing(size::M),
            )
            .padding(size::L)
            .width(size::MENU)
            .height(Length::Fill)
            .style(surface)
            .into()
        }
    }
}
