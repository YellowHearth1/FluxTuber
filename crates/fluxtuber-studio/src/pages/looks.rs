//! The expression and toggle parts of the «Костюми й вирази» form: what to add, what each rig
//! part does in a new expression, and which parts a new toggle switches.

use iced::Element;
use iced::widget::{checkbox, column};

use crate::app::{App, Costumes, CostumesMsg, LookKind, Message};
use crate::i18n::t;
use crate::look_edit::PartRole;
use crate::theme::size;
use crate::widgets::{self, Pick, picks};

fn msg(m: CostumesMsg) -> Message {
    Message::Costumes(m)
}

fn kind_name(kind: LookKind) -> String {
    match kind {
        LookKind::Costume => t!("looks-kind-costume"),
        LookKind::Expression => t!("looks-kind-expression"),
        LookKind::Toggle => t!("looks-kind-toggle"),
    }
}

fn role_name(role: PartRole) -> String {
    match role {
        PartRole::Keep => t!("looks-role-keep"),
        PartRole::Hide => t!("looks-role-hide"),
        PartRole::OnlyHere => t!("looks-role-only"),
    }
}

/// What the form adds. Toggles need parts, so frame avatars do not get them.
pub fn kind_choice<'a>(c: &Costumes) -> Element<'a, Message> {
    let kinds: &[LookKind] = if c.is_rig() {
        &[LookKind::Costume, LookKind::Expression, LookKind::Toggle]
    } else {
        &[LookKind::Costume, LookKind::Expression]
    };
    widgets::choose(t!("looks-kind"), picks(kinds, kind_name), c.kind, |k| {
        msg(CostumesMsg::Kind(k))
    })
}

/// For a rig: what each part does in the new expression. For frame avatars, what it needs.
pub fn roles<'a>(c: &'a Costumes, app: &'a App) -> Element<'a, Message> {
    let colors = app.colors();
    let parts = c.all_parts();
    if parts.is_empty() {
        return widgets::muted(t!("looks-expression-frames-hint"), colors);
    }
    let mut list = column![widgets::body(t!("looks-roles"))].spacing(size::S);
    for (id, shown) in parts {
        let role = c.roles.get(&id).copied().unwrap_or_default();
        let options: Vec<Pick<PartRole>> = picks(
            &[PartRole::Keep, PartRole::Hide, PartRole::OnlyHere],
            role_name,
        );
        let part = id.clone();
        list = list.push(widgets::choose(
            widgets::short(&shown, widgets::NAME_CHARS),
            options,
            role,
            move |r| msg(CostumesMsg::Role(part.clone(), r)),
        ));
    }
    list.into()
}

/// The parts a new toggle switches, whether it starts on, and its group.
pub fn toggle_form<'a>(c: &'a Costumes, app: &'a App) -> Element<'a, Message> {
    let colors = app.colors();
    let mut form = column![widgets::body(t!("looks-toggle-parts"))].spacing(size::S);
    for (id, shown) in c.all_parts() {
        let part = id.clone();
        form = form.push(
            checkbox(c.toggle_parts.contains(&id))
                .label(widgets::short(&shown, widgets::NAME_CHARS))
                .on_toggle(move |on| msg(CostumesMsg::TogglePart(part.clone(), on))),
        );
    }
    form.push(
        checkbox(c.toggle_on)
            .label(t!("looks-toggle-on"))
            .on_toggle(|on| msg(CostumesMsg::ToggleOn(on))),
    )
    .push(widgets::field(
        t!("looks-group"),
        &c.group,
        |v| msg(CostumesMsg::Group(v)),
        None,
        false,
    ))
    .push(widgets::muted(t!("looks-group-hint"), colors))
    .into()
}
