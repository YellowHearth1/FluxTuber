//! The avatar editor screen: name and canvas, the pictures (whole frames or layers), the
//! movements, and saving. What the file will look like is checked on every redraw, so «Зберегти»
//! only lights up once the avatar can be made.

use fluxtuber_format::builder::{
    self, BLINK_INTERVALS, CANVAS_PRESETS, Draft, FrameSlot, Layer, LayerRole, Picture, Warning,
};
use iced::Element;
use iced::widget::{checkbox, column};

use super::avatar_preview;
use crate::app::{App, EditorForm, EditorMsg, EditorNote, Message, Skipped, Slot, editor_problem};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::size;
use crate::widgets::{self, Tone, picks};

fn msg(m: EditorMsg) -> Message {
    Message::Editor(m)
}

/// A canvas size with a word on when to take it; the guide's template list uses it too.
pub(crate) fn canvas_name(size: u32) -> String {
    match size {
        720 => t!("ed-canvas-720"),
        1440 => t!("ed-canvas-1440"),
        2160 => t!("ed-canvas-2160"),
        4320 => t!("ed-canvas-4320"),
        _ => t!("ed-canvas-1080"),
    }
}

fn kind_name(layered: bool) -> String {
    if layered {
        t!("ed-kind-layers")
    } else {
        t!("ed-kind-frames")
    }
}

fn blink_name(ms: u32) -> String {
    match ms {
        2500 => t!("ed-blink-often"),
        6000 => t!("ed-blink-rarely"),
        _ => t!("ed-blink-usual"),
    }
}

fn frame_name(slot: FrameSlot) -> String {
    match slot {
        FrameSlot::Idle => t!("ed-frame-idle"),
        FrameSlot::Talk => t!("ed-frame-talk"),
        FrameSlot::Blink => t!("ed-frame-blink"),
        FrameSlot::TalkBlink => t!("ed-frame-talk-blink"),
        FrameSlot::Muted => t!("ed-frame-muted"),
        FrameSlot::Deafened => t!("ed-frame-deafened"),
        FrameSlot::Scream => t!("ed-frame-scream"),
    }
}

pub(crate) fn role_name(role: LayerRole) -> String {
    match role {
        LayerRole::Always => t!("ed-role-always"),
        LayerRole::MouthOpen => t!("ed-role-mouth-open"),
        LayerRole::MouthClosed => t!("ed-role-mouth-closed"),
        LayerRole::EyesOpen => t!("ed-role-eyes-open"),
        LayerRole::EyesClosed => t!("ed-role-eyes-closed"),
        LayerRole::MicOff => t!("ed-role-mic-off"),
        LayerRole::SoundOff => t!("ed-role-sound-off"),
        LayerRole::Scream => t!("ed-role-scream"),
    }
}

/// "file.png · 1080 × 1080", cut to fit.
fn file_line(p: &Picture) -> String {
    let name = widgets::short(&p.file_name, widgets::NAME_CHARS);
    match builder::picture_size(&p.bytes) {
        Some((w, h)) => format!("{name} · {w} × {h}"),
        None => name,
    }
}

fn basics(d: &Draft) -> Element<'_, Message> {
    column![
        widgets::field(
            t!("ed-name"),
            &d.name,
            |v| msg(EditorMsg::Name(v)),
            None,
            false
        ),
        widgets::field(
            t!("ed-author"),
            &d.author,
            |v| msg(EditorMsg::Author(v)),
            None,
            false
        ),
        widgets::choose(
            t!("ed-canvas"),
            picks(&CANVAS_PRESETS, canvas_name),
            d.canvas,
            |v| msg(EditorMsg::Canvas(v))
        ),
        widgets::choose(
            t!("ed-kind"),
            picks(&[false, true], kind_name),
            d.layered,
            |v| msg(EditorMsg::Layered(v))
        ),
    ]
    .spacing(size::M)
    .into()
}

fn frames<'a>(app: &'a App, form: &'a EditorForm, can_pick: bool) -> Element<'a, Message> {
    let c = app.colors();
    let d = &form.draft;
    let mut list = column![
        widgets::heading(t!("ed-pictures")),
        widgets::muted(t!("ed-frames-hint"), c),
    ]
    .spacing(size::M);
    for slot in FrameSlot::ALL {
        let picture = d.frames[slot.index()].as_ref();
        let need = if slot.required() {
            t!("ed-required")
        } else {
            t!("ed-optional")
        };
        let line = match (picture, slot) {
            (Some(p), _) => file_line(p),
            (None, FrameSlot::Muted) => t!("ed-frame-hint-muted"),
            (None, FrameSlot::Deafened) => t!("ed-frame-hint-deafened"),
            (None, FrameSlot::Scream) => t!("ed-frame-hint-scream"),
            (None, _) => t!("ed-no-picture"),
        };
        let mut buttons = Vec::new();
        if can_pick {
            let label = if picture.is_some() {
                t!("ed-replace")
            } else {
                t!("ed-choose")
            };
            buttons.push(widgets::secondary(
                label,
                Some(msg(EditorMsg::Choose(Slot::Frame(slot)))),
                c,
            ));
        }
        if picture.is_some() {
            buttons.push(widgets::secondary(
                t!("ed-remove"),
                Some(msg(EditorMsg::ClearFrame(slot))),
                c,
            ));
        }
        let words = column![
            widgets::body(format!("{} · {need}", frame_name(slot))),
            widgets::muted(line, c),
            widgets::actions(buttons),
        ]
        .spacing(size::XS);
        list = list.push(avatar_preview::with_thumb(form, picture, words.into(), c));
    }
    widgets::card(list, c)
}

fn layer<'a>(
    app: &'a App,
    form: &'a EditorForm,
    i: usize,
    l: &'a Layer,
    count: usize,
) -> Element<'a, Message> {
    let c = app.colors();
    let mut buttons = Vec::new();
    if i + 1 < count {
        buttons.push(widgets::secondary(
            t!("ed-up"),
            Some(msg(EditorMsg::LayerUp(i))),
            c,
        ));
    }
    if i > 0 {
        buttons.push(widgets::secondary(
            t!("ed-down"),
            Some(msg(EditorMsg::LayerDown(i))),
            c,
        ));
    }
    buttons.push(widgets::danger(
        t!("ed-remove"),
        Some(msg(EditorMsg::LayerRemove(i))),
        c,
    ));
    widgets::card(
        column![
            avatar_preview::with_thumb(
                form,
                Some(&l.picture),
                column![
                    widgets::field(
                        t!("ed-layer-name"),
                        &l.name,
                        move |v| msg(EditorMsg::LayerName(i, v)),
                        None,
                        false
                    ),
                    widgets::muted(file_line(&l.picture), c),
                ]
                .spacing(size::XS)
                .into(),
                c
            ),
            widgets::choose(
                t!("ed-layer-role"),
                picks(&LayerRole::ALL, role_name),
                l.role,
                move |v| msg(EditorMsg::LayerRole(i, v))
            ),
            checkbox(l.wobble)
                .label(t!("ed-sway"))
                .on_toggle(move |on| msg(EditorMsg::LayerSway(i, on))),
            checkbox(l.stays)
                .label(t!("ed-stays"))
                .on_toggle(move |on| msg(EditorMsg::LayerStays(i, on))),
            widgets::actions(buttons),
        ]
        .spacing(size::S),
        c,
    )
}

fn layers<'a>(app: &'a App, form: &'a EditorForm, can_pick: bool) -> Element<'a, Message> {
    let c = app.colors();
    let d = &form.draft;
    let mut list = column![
        widgets::heading(t!("ed-layers")),
        widgets::muted(t!("ed-layers-hint"), c),
    ]
    .spacing(size::M);
    if can_pick {
        list = list.push(widgets::secondary(
            t!("ed-add-layers"),
            Some(msg(EditorMsg::Choose(Slot::Layers))),
            c,
        ));
    }
    if d.layers.is_empty() {
        list = list.push(widgets::muted(t!("ed-no-layers"), c));
    }
    // Top layer first, the way drawing programs list them.
    for (i, l) in d.layers.iter().enumerate().rev() {
        list = list.push(layer(app, form, i, l, d.layers.len()));
    }
    widgets::card(list, c)
}

fn moves(app: &App, d: &Draft) -> Element<'static, Message> {
    let c = app.colors();
    widgets::card(
        column![
            widgets::heading(t!("ed-moves")),
            checkbox(d.bounce)
                .label(t!("ed-bounce"))
                .on_toggle(|on| msg(EditorMsg::Bounce(on))),
            checkbox(d.dim)
                .label(t!("ed-dim"))
                .on_toggle(|on| msg(EditorMsg::Dim(on))),
            widgets::choose(
                t!("ed-blink"),
                picks(&BLINK_INTERVALS, blink_name),
                d.blink_interval_ms,
                |v| msg(EditorMsg::Blink(v))
            ),
        ]
        .spacing(size::M),
        c,
    )
}

fn warning_text(w: &Warning, canvas: u32) -> String {
    match w {
        Warning::Size(name, width, height) => t!(
            "ed-warn-size",
            name = widgets::short(name, widgets::NAME_CHARS),
            size = format!("{width} × {height}"),
            canvas = canvas
        ),
        Warning::TalkBlinkAlone => t!("ed-warn-talk-blink"),
        Warning::NoMouth => t!("ed-warn-no-mouth"),
    }
}

fn skipped_text(s: &Skipped) -> String {
    let short = |n: &String| widgets::short(n, widgets::NAME_CHARS);
    match s {
        Skipped::NotPicture(n) => t!("ed-skip-not-picture", name = short(n)),
        Skipped::TooBig(n) => t!("ed-skip-too-big", name = short(n)),
        Skipped::Unreadable(n) => t!("ed-skip-unreadable", name = short(n)),
        Skipped::Full(n) => t!("ed-skip-full", name = short(n)),
    }
}

fn note(app: &App, note: &EditorNote) -> Element<'static, Message> {
    let c = app.colors();
    let lines: Vec<(String, Tone)> = match note {
        EditorNote::Skipped(list) => list.iter().map(|s| (skipped_text(s), Tone::Wait)).collect(),
        EditorNote::Written(path) => vec![(
            t!("ed-written", path = widgets::short(path, 60)),
            Tone::Good,
        )],
        EditorNote::Failed(why) => vec![(why.clone(), Tone::Bad)],
        EditorNote::ConfirmClose => vec![(t!("ed-confirm-close"), Tone::Wait)],
    };
    column(
        lines
            .into_iter()
            .map(|(line, tone)| widgets::status(line, tone, c)),
    )
    .spacing(size::XS)
    .into()
}

/// The editor, in place of the avatars page while it is open.
pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let Some(form) = &app.editor else {
        return column![].into();
    };
    let d = &form.draft;
    let can_pick = form.picker.is_some();
    let mut page = column![
        widgets::title(t!("ed-title")),
        widgets::muted(t!("ed-intro"), c),
        widgets::card(basics(d), c),
        widgets::muted(t!("ed-canvas-hint"), c),
    ]
    .spacing(size::M);
    page = page.push(if d.layered {
        layers(app, form, can_pick)
    } else {
        frames(app, form, can_pick)
    });
    let drop_hint = match (crate::picker::drop_works(), d.layered, can_pick) {
        (true, false, true) => t!("ed-drop-hint"),
        (true, false, false) => t!("ed-drop-only"),
        (true, true, true) => t!("ed-drop-hint-layers"),
        (true, true, false) => t!("ed-drop-only-layers"),
        (false, _, true) => t!("ed-choose-hint"),
        (false, _, false) => t!("ed-path-only"),
    };
    page = page.push(widgets::muted(drop_hint, c));
    if app.prefs.mode == Mode::Manual || !can_pick {
        let ready = !form.path.trim().is_empty() && !form.busy;
        page = page.push(widgets::field(
            t!("ed-path"),
            &form.path,
            |v| msg(EditorMsg::Path(v)),
            ready.then_some(msg(EditorMsg::AddPath)),
            false,
        ));
        page = page.push(widgets::secondary(
            t!("ed-add-path"),
            ready.then_some(msg(EditorMsg::AddPath)),
            c,
        ));
    }
    page = page.push(avatar_preview::card(app, form));
    page = page.push(moves(app, d));
    let checked = builder::check(d);
    match &checked {
        Err(problem) => page = page.push(widgets::status(editor_problem(problem), Tone::Wait, c)),
        Ok(warnings) if warnings.is_empty() => {
            page = page.push(widgets::status(t!("ed-ready"), Tone::Good, c));
        }
        Ok(warnings) => {
            for w in warnings {
                page = page.push(widgets::status(warning_text(w, d.canvas), Tone::Wait, c));
            }
        }
    }
    if form.busy {
        page = page.push(widgets::status(t!("ed-busy"), Tone::Quiet, c));
    }
    if let Some(n) = &form.note {
        page = page.push(note(app, n));
    }
    let ready = checked.is_ok() && !form.busy;
    let mut buttons = vec![widgets::primary(
        t!("ed-save"),
        ready.then_some(msg(EditorMsg::Save)),
        c,
    )];
    if can_pick {
        buttons.push(widgets::secondary(
            t!("ed-save-file"),
            ready.then_some(msg(EditorMsg::SaveFile)),
            c,
        ));
    }
    buttons.push(widgets::secondary(
        t!("ed-cancel"),
        Some(msg(EditorMsg::Close)),
        c,
    ));
    page.push(widgets::actions(buttons))
        .push(widgets::muted(t!("ed-escape"), c))
        .into()
}
