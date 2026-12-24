//! Per person on the Avatars page: the avatars they switch between in turn, by a reward («вдягнути
//! наступний аватар» in a rule) or a button. The avatar worn now is always one of them.

use iced::Element;
use iced::widget::{checkbox, column};

use crate::api::{Avatar, Participant};
use crate::app::{Message, RosterMsg};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

pub fn view<'a>(p: &Participant, avatars: &[Avatar], c: Colors) -> Option<Element<'a, Message>> {
    if avatars.len() < 2 {
        return None;
    }
    let mut part = column![widgets::muted(t!("wardrobe-title"), c)].spacing(size::XS);
    for a in avatars {
        let worn = a.id == p.avatar;
        let (id, avatar) = (p.fluxer_user_id.clone(), a.id.clone());
        let mut tick = checkbox(worn || p.wardrobe.contains(&a.id))
            .label(widgets::short(&a.name, widgets::NAME_CHARS));
        if !worn {
            tick =
                tick.on_toggle(move |on| msg(RosterMsg::Wardrobe(id.clone(), avatar.clone(), on)));
        }
        part = part.push(tick);
    }
    if !p.wardrobe.is_empty() {
        let id = p.fluxer_user_id.clone();
        part = part.push(widgets::secondary(
            t!("wardrobe-next"),
            Some(msg(RosterMsg::NextAvatar(id))),
            c,
        ));
    }
    Some(part.into())
}

fn msg(m: RosterMsg) -> Message {
    Message::Roster(m)
}
