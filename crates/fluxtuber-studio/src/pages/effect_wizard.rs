//! "Новий ефект": one question per step, big choices, «Далі» and «Назад».

use iced::widget::{checkbox, column, slider, text};
use iced::{Element, Length};

use crate::app::{App, Message, Wizard, WizardMsg, WizardStep};
use crate::effect_template::{
    COSTUME_SECONDS, Drift, Kind, MOTIONS, Origin, Picture, Reaction, SHAPES, Spot, TRANSITIONS,
    costume_name,
};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Pick, picks};

fn msg(m: WizardMsg) -> Message {
    Message::Wizard(m)
}

fn kind_card<'a>(kind: Kind, title: String, hint: String, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    widgets::card(
        column![
            widgets::heading(title),
            widgets::muted(hint, c),
            widgets::primary(t!("wiz-pick"), Some(msg(WizardMsg::Kind(kind))), c),
        ]
        .spacing(size::S),
        c,
    )
}

fn kind_step(app: &App) -> Element<'_, Message> {
    column![
        widgets::heading(t!("wiz-kind-question")),
        kind_card(
            Kind::Throw,
            t!("wiz-kind-throw"),
            t!("wiz-kind-throw-hint"),
            app
        ),
        kind_card(
            Kind::Appear,
            t!("wiz-kind-appear"),
            t!("wiz-kind-appear-hint"),
            app
        ),
        kind_card(
            Kind::Motion,
            t!("wiz-kind-motion"),
            t!("wiz-kind-motion-hint"),
            app
        ),
        kind_card(
            Kind::SoundText,
            t!("wiz-kind-sound"),
            t!("wiz-kind-sound-hint"),
            app
        ),
        kind_card(
            Kind::Costume,
            t!("wiz-kind-costume"),
            t!("wiz-kind-costume-hint"),
            app
        ),
    ]
    .spacing(size::M)
    .into()
}

pub(super) fn shape_name(shape: &'static str) -> String {
    match shape {
        "tomato" => t!("shape-tomato"),
        "heart" => t!("shape-heart"),
        "star" => t!("shape-star"),
        "sparkle" => t!("shape-sparkle"),
        "hammer" => t!("shape-hammer"),
        "hand" => t!("shape-hand"),
        "puff" => t!("shape-puff"),
        "splat" => t!("shape-splat"),
        other => other.to_owned(),
    }
}

fn picture_step<'a>(w: &'a Wizard, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if w.choices.kind == Kind::Costume {
        return costume_picture_step(w, app);
    }
    let chosen = match &w.choices.picture {
        Picture::Builtin(shape) => t!("wiz-picture-builtin", name = shape_name(shape)),
        Picture::File { name, bytes } => t!(
            "wiz-picture-file",
            name = widgets::short(name, widgets::NAME_CHARS),
            kb = bytes.len().div_ceil(1024)
        ),
    };
    let shape = match w.choices.picture {
        Picture::Builtin(shape) => shape,
        Picture::File { .. } => "",
    };
    let mut part = column![
        widgets::heading(t!("wiz-picture-question")),
        widgets::muted(t!("wiz-picture-hint"), c),
        widgets::choose(
            t!("wiz-picture-shape"),
            picks(&SHAPES, shape_name),
            shape,
            |s| msg(WizardMsg::Shape(s)),
        ),
    ]
    .spacing(size::M);
    let picker = crate::picker::Picker::installed();
    if picker.is_some() {
        part = part.push(widgets::actions(vec![widgets::secondary(
            t!("wiz-picture-own"),
            Some(msg(WizardMsg::ChoosePicture)),
            c,
        )]));
    } else {
        let ready = !w.path.trim().is_empty();
        part = part.push(widgets::field(
            t!("wiz-picture-path"),
            &w.path,
            |v| msg(WizardMsg::Path(v)),
            ready.then_some(msg(WizardMsg::UsePath)),
            false,
        ));
        part = part.push(widgets::actions(vec![widgets::secondary(
            t!("wiz-picture-use"),
            ready.then_some(msg(WizardMsg::UsePath)),
            c,
        )]));
    }
    part.push(widgets::status(chosen, widgets::Tone::Good, c))
        .into()
}

/// The picture for avatars that have no such costume: optional, own pictures only.
fn costume_picture_step<'a>(w: &'a Wizard, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let chosen = match &w.choices.picture {
        Picture::Builtin(_) => None,
        Picture::File { name, bytes } => Some(t!(
            "wiz-picture-file",
            name = widgets::short(name, widgets::NAME_CHARS),
            kb = bytes.len().div_ceil(1024)
        )),
    };
    let mut part = column![
        widgets::heading(t!("wiz-costume-picture-question")),
        widgets::muted(t!("wiz-costume-picture-hint"), c),
    ]
    .spacing(size::M);
    let mut buttons = Vec::new();
    if crate::picker::Picker::installed().is_some() {
        buttons.push(widgets::secondary(
            t!("wiz-picture-own"),
            Some(msg(WizardMsg::ChoosePicture)),
            c,
        ));
    } else {
        let ready = !w.path.trim().is_empty();
        part = part.push(widgets::field(
            t!("wiz-picture-path"),
            &w.path,
            |v| msg(WizardMsg::Path(v)),
            ready.then_some(msg(WizardMsg::UsePath)),
            false,
        ));
        buttons.push(widgets::secondary(
            t!("wiz-picture-use"),
            ready.then_some(msg(WizardMsg::UsePath)),
            c,
        ));
    }
    if chosen.is_some() {
        buttons.push(widgets::secondary(
            t!("wiz-costume-no-picture"),
            Some(msg(WizardMsg::NoPicture)),
            c,
        ));
    }
    part = part.push(widgets::actions(buttons));
    let status = match chosen {
        Some(words) => widgets::status(words, widgets::Tone::Good, c),
        None => widgets::muted(t!("wiz-costume-skip"), c),
    };
    part.push(status).into()
}

fn seconds_name(seconds: u32) -> String {
    match seconds {
        0 => t!("wiz-costume-until-stopped"),
        s if s < 60 => t!("wiz-costume-seconds", count = s),
        s => {
            let minutes = s / 60;
            t!("wiz-costume-minutes", count = minutes)
        }
    }
}

fn transition_name(t: &'static str) -> String {
    match t {
        "puff" => t!("wiz-transition-puff"),
        "fade" => t!("wiz-transition-fade"),
        _ => t!("wiz-transition-cut"),
    }
}

/// Which costume, for how long, and how it comes and goes.
fn costume_how<'a>(w: &'a Wizard) -> Element<'a, Message> {
    let c = &w.choices;
    let name = costume_name(&c.costume);
    let found = if name.is_empty() {
        t!("wiz-costume-name-hint")
    } else {
        t!("wiz-costume-name-is", name = name)
    };
    column![
        widgets::field(
            t!("wiz-costume-name"),
            &c.costume,
            |v| msg(WizardMsg::Costume(v)),
            None,
            false
        ),
        text(found).size(size::TEXT_S),
        widgets::choose(
            t!("wiz-costume-how-long"),
            picks(&COSTUME_SECONDS, seconds_name),
            c.costume_seconds,
            |v| msg(WizardMsg::CostumeSeconds(v)),
        ),
        widgets::choose(
            t!("wiz-transition"),
            picks(&TRANSITIONS, transition_name),
            c.transition,
            |v| msg(WizardMsg::Transition(v)),
        ),
    ]
    .spacing(size::M)
    .into()
}

fn origin_name(o: Origin) -> String {
    match o {
        Origin::Anywhere => t!("wiz-from-anywhere"),
        Origin::Left => t!("wiz-from-left"),
        Origin::Right => t!("wiz-from-right"),
        Origin::Top => t!("wiz-from-top"),
        Origin::Beside => t!("wiz-from-beside"),
    }
}

fn spot_name(s: Spot) -> String {
    match s {
        Spot::Head => t!("wiz-spot-head"),
        Spot::Face => t!("wiz-spot-face"),
        Spot::Body => t!("wiz-spot-body"),
        Spot::Anywhere => t!("wiz-spot-anywhere"),
    }
}

fn reaction_name(r: Reaction) -> String {
    match r {
        Reaction::Wobble => t!("wiz-react-wobble"),
        Reaction::FlyBack => t!("wiz-react-flyback"),
        Reaction::Squash => t!("wiz-react-squash"),
        Reaction::Spin => t!("wiz-react-spin"),
        Reaction::Nothing => t!("wiz-react-nothing"),
    }
}

fn drift_name(d: Drift) -> String {
    match d {
        Drift::Stay => t!("wiz-drift-stay"),
        Drift::Rise => t!("wiz-drift-rise"),
        Drift::Fall => t!("wiz-drift-fall"),
    }
}

fn motion_name(m: &'static str) -> String {
    fluxtuber_format::effect::builtin(m).map_or_else(
        || m.to_owned(),
        |e| e.name.get(crate::i18n::current()).to_owned(),
    )
}

/// How often a throw hits, in words.
fn chance_name(chance: u8) -> String {
    match chance {
        100 => t!("wiz-chance-always"),
        75 => t!("wiz-chance-often"),
        50 => t!("wiz-chance-half"),
        _ => t!("wiz-chance-rarely"),
    }
}

fn count_slider<'a>(count: u8) -> Element<'a, Message> {
    column![
        text(t!("wiz-count", count = count)).size(size::TEXT_S),
        slider(1..=10, count, |v| msg(WizardMsg::Count(v))),
    ]
    .spacing(size::XS)
    .into()
}

fn how_step(w: &Wizard) -> Element<'_, Message> {
    let c = &w.choices;
    let mut part = column![widgets::heading(t!("wiz-how-question"))].spacing(size::M);
    match c.kind {
        Kind::Throw => {
            part = part
                .push(widgets::choose(
                    t!("wiz-from"),
                    picks(
                        &[
                            Origin::Anywhere,
                            Origin::Left,
                            Origin::Right,
                            Origin::Top,
                            Origin::Beside,
                        ],
                        origin_name,
                    ),
                    c.from,
                    |v| msg(WizardMsg::Origin(v)),
                ))
                .push(widgets::choose(
                    t!("wiz-aim"),
                    picks(
                        &[Spot::Head, Spot::Face, Spot::Body, Spot::Anywhere],
                        spot_name,
                    ),
                    c.aim,
                    |v| msg(WizardMsg::Aim(v)),
                ))
                .push(widgets::choose(
                    t!("wiz-chance"),
                    picks(&[100, 75, 50, 25], chance_name),
                    c.hit_chance,
                    |v| msg(WizardMsg::HitChance(v)),
                ))
                .push(count_slider(c.count))
                .push(widgets::choose(
                    t!("wiz-react"),
                    picks(
                        &[
                            Reaction::Wobble,
                            Reaction::FlyBack,
                            Reaction::Squash,
                            Reaction::Spin,
                            Reaction::Nothing,
                        ],
                        reaction_name,
                    ),
                    c.reaction,
                    |v| msg(WizardMsg::Reaction(v)),
                ))
                .push(
                    checkbox(c.splat)
                        .label(t!("wiz-splat"))
                        .on_toggle(|v| msg(WizardMsg::Splat(v))),
                );
        }
        Kind::Appear => {
            part = part
                .push(widgets::choose(
                    t!("wiz-where"),
                    picks(
                        &[Spot::Head, Spot::Face, Spot::Body, Spot::Anywhere],
                        spot_name,
                    ),
                    c.aim,
                    |v| msg(WizardMsg::Aim(v)),
                ))
                .push(count_slider(c.count))
                .push(widgets::choose(
                    t!("wiz-drift"),
                    picks(&[Drift::Stay, Drift::Rise, Drift::Fall], drift_name),
                    c.drift,
                    |v| msg(WizardMsg::Drift(v)),
                ));
        }
        Kind::Motion => {
            let options: Vec<Pick<&'static str>> = MOTIONS
                .iter()
                .map(|&m| Pick {
                    value: m,
                    label: motion_name(m),
                })
                .collect();
            let percent = (c.strength * 100.0).round() as i64;
            part = part
                .push(widgets::choose(t!("wiz-motion"), options, c.motion, |v| {
                    msg(WizardMsg::Motion(v))
                }))
                .push(
                    column![
                        text(t!("wiz-strength", percent = percent)).size(size::TEXT_S),
                        slider(0.5..=2.0, c.strength, |v| msg(WizardMsg::Strength(v))).step(0.1),
                    ]
                    .spacing(size::XS),
                );
        }
        // Sound and text only has nothing to ask here; the wizard skips this step.
        Kind::SoundText => {}
        Kind::Costume => part = part.push(costume_how(w)),
    }
    part.into()
}

/// A built-in sound as the window's language names it.
fn builtin_sound_name(name: &str) -> String {
    match name {
        "splat" => t!("sound-splat"),
        "bonk" => t!("sound-bonk"),
        "boing" => t!("sound-boing"),
        "pop" => t!("sound-pop"),
        "twinkle" => t!("sound-twinkle"),
        "whoosh" => t!("sound-whoosh"),
        other => other.to_owned(),
    }
}

/// The sound and the text, both optional.
fn extras_step<'a>(w: &'a Wizard, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let ch = &w.choices;
    let mut part = column![
        widgets::heading(t!("wiz-extras-question")),
        widgets::muted(t!("wiz-extras-hint"), c),
    ]
    .spacing(size::M);
    // FluxTuber's own sounds, one press each.
    let own: Vec<Element<'a, Message>> = fluxtuber_format::effect::check::BUILTIN_SOUNDS
        .iter()
        .map(|&name| {
            let label = builtin_sound_name(name);
            if ch.builtin_sound == Some(name) {
                widgets::primary(label, None, c)
            } else {
                widgets::secondary(label, Some(msg(WizardMsg::BuiltinSound(name))), c)
            }
        })
        .collect();
    part = part
        .push(widgets::muted(t!("wiz-sound-builtin"), c))
        .push(widgets::actions(own));
    if ch.builtin_sound.is_some() {
        let percent = (ch.volume * 100.0).round() as i64;
        part = part
            .push(
                column![
                    text(t!("wiz-volume", percent = percent)).size(size::TEXT_S),
                    slider(0.0..=1.0, ch.volume, |v| msg(WizardMsg::Volume(v))).step(0.05),
                ]
                .spacing(size::XS),
            )
            .push(widgets::actions(vec![widgets::secondary(
                t!("wiz-sound-clear"),
                Some(msg(WizardMsg::ClearSound)),
                c,
            )]));
    }
    match &ch.sound {
        _ if ch.builtin_sound.is_some() => {}
        Some((name, bytes)) => {
            part = part.push(widgets::status(
                t!(
                    "wiz-sound-chosen",
                    name = widgets::short(name, widgets::NAME_CHARS),
                    kb = bytes.len().div_ceil(1024)
                ),
                widgets::Tone::Good,
                c,
            ));
            let percent = (ch.volume * 100.0).round() as i64;
            part = part
                .push(
                    column![
                        text(t!("wiz-volume", percent = percent)).size(size::TEXT_S),
                        slider(0.0..=1.0, ch.volume, |v| msg(WizardMsg::Volume(v))).step(0.05),
                    ]
                    .spacing(size::XS),
                )
                .push(widgets::actions(vec![widgets::secondary(
                    t!("wiz-sound-clear"),
                    Some(msg(WizardMsg::ClearSound)),
                    c,
                )]));
        }
        None if crate::picker::Picker::installed().is_some() => {
            part = part.push(widgets::actions(vec![widgets::secondary(
                t!("wiz-sound-choose"),
                Some(msg(WizardMsg::ChooseSound)),
                c,
            )]));
        }
        None => {
            let ready = !w.sound_path.trim().is_empty();
            part = part
                .push(widgets::field(
                    t!("wiz-sound-path"),
                    &w.sound_path,
                    |v| msg(WizardMsg::SoundPath(v)),
                    ready.then_some(msg(WizardMsg::UseSoundPath)),
                    false,
                ))
                .push(widgets::actions(vec![widgets::secondary(
                    t!("wiz-sound-use"),
                    ready.then_some(msg(WizardMsg::UseSoundPath)),
                    c,
                )]));
        }
    }
    part.push(widgets::field(
        t!("wiz-text"),
        &ch.text,
        |v| msg(WizardMsg::Text(v)),
        None,
        false,
    ))
    .push(widgets::actions(vec![
        widgets::secondary(
            t!("wiz-word-viewer"),
            Some(msg(WizardMsg::Word("{viewer}"))),
            c,
        ),
        widgets::secondary(
            t!("wiz-word-target"),
            Some(msg(WizardMsg::Word("{target}"))),
            c,
        ),
        widgets::secondary(
            t!("wiz-word-input"),
            Some(msg(WizardMsg::Word("{input}"))),
            c,
        ),
    ]))
    .into()
}

fn name_step<'a>(w: &'a Wizard, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let ready = !w.choices.name.trim().is_empty() && !w.saving;
    column![
        widgets::heading(t!("wiz-name-question")),
        widgets::field(
            t!("wiz-name"),
            &w.choices.name,
            |v| msg(WizardMsg::Name(v)),
            ready.then_some(msg(WizardMsg::Save)),
            false,
        ),
        widgets::muted(t!("wiz-name-hint"), c),
    ]
    .spacing(size::M)
    .into()
}

pub fn view<'a>(w: &'a Wizard, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let body = match w.step {
        WizardStep::Kind => kind_step(app),
        WizardStep::Picture => picture_step(w, app),
        WizardStep::How => how_step(w),
        WizardStep::Extras => extras_step(w, app),
        WizardStep::Name => name_step(w, app),
    };
    let mut buttons = Vec::new();
    if w.step != WizardStep::Kind {
        buttons.push(widgets::secondary(
            t!("wiz-back"),
            Some(msg(WizardMsg::Back)),
            c,
        ));
    }
    match w.step {
        WizardStep::Kind => {}
        WizardStep::Name => {
            let ready = !w.choices.name.trim().is_empty() && !w.saving;
            buttons.push(widgets::primary(
                t!("wiz-save"),
                ready.then_some(msg(WizardMsg::Save)),
                c,
            ));
        }
        _ => buttons.push(widgets::primary(
            t!("wiz-next"),
            Some(msg(WizardMsg::Next)),
            c,
        )),
    }
    buttons.push(widgets::secondary(
        t!("wiz-cancel"),
        Some(msg(WizardMsg::Close)),
        c,
    ));
    column![
        widgets::title(t!("wiz-title")),
        body,
        widgets::actions(buttons),
    ]
    .spacing(size::L)
    .width(Length::Fill)
    .into()
}
