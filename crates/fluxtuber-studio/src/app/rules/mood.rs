//! What a rule does to the expression or toggles, as the rule editor offers it.

use fluxtuber_redeems::MoodAction;

/// What a rule does to the expression or toggles, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoodKind {
    Nothing,
    Expression,
    ToggleOn,
    ToggleOff,
    /// The person's next avatar to switch to.
    NextAvatar,
    /// Take off the costume the person wears now.
    TakeOff,
}

impl MoodKind {
    pub const ALL: [MoodKind; 6] = [
        MoodKind::Nothing,
        MoodKind::Expression,
        MoodKind::ToggleOn,
        MoodKind::ToggleOff,
        MoodKind::NextAvatar,
        MoodKind::TakeOff,
    ];

    pub fn of(mood: Option<&MoodAction>) -> Self {
        match mood {
            None => MoodKind::Nothing,
            Some(m) if m.next_avatar => MoodKind::NextAvatar,
            Some(m) if m.take_off => MoodKind::TakeOff,
            Some(m) if m.toggle.is_none() => MoodKind::Expression,
            Some(m) if m.on => MoodKind::ToggleOn,
            Some(_) => MoodKind::ToggleOff,
        }
    }
}

/// The name a rule's mood change uses, empty until one is picked.
pub fn mood_name(mood: Option<&MoodAction>) -> &str {
    mood.and_then(|m| m.expression.as_deref().or(m.toggle.as_deref()))
        .unwrap_or("")
}

/// The rule's mood after another kind is picked: the seconds stay, and the name stays while
/// it is still the same kind of thing.
pub fn remood(mood: Option<&MoodAction>, kind: MoodKind) -> Option<MoodAction> {
    let seconds = mood.map_or(0, |m| m.seconds);
    let was = MoodKind::of(mood);
    let same_thing = matches!(
        (was, kind),
        (
            MoodKind::ToggleOn | MoodKind::ToggleOff,
            MoodKind::ToggleOn | MoodKind::ToggleOff
        )
    ) || was == kind;
    let name = if same_thing {
        mood_name(mood).to_owned()
    } else {
        String::new()
    };
    match kind {
        MoodKind::Nothing => None,
        MoodKind::NextAvatar => Some(MoodAction {
            next_avatar: true,
            seconds,
            ..MoodAction::default()
        }),
        MoodKind::TakeOff => Some(MoodAction {
            take_off: true,
            ..MoodAction::default()
        }),
        MoodKind::Expression => Some(MoodAction {
            expression: Some(name),
            seconds,
            ..MoodAction::default()
        }),
        MoodKind::ToggleOn | MoodKind::ToggleOff => Some(MoodAction {
            toggle: Some(name),
            on: kind == MoodKind::ToggleOn,
            seconds,
            ..MoodAction::default()
        }),
    }
}
