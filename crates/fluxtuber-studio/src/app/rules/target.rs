//! Who a rule plays on, as the rule editor offers it.

use fluxtuber_redeems::Target;

/// Who a rule plays on, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// One chosen person.
    Person,
    /// The person the viewer names.
    FromText,
    /// Everyone on stream.
    Everyone,
    /// Whoever is speaking.
    Speaking,
    /// Everyone who is quiet.
    Quiet,
    /// One person picked at random.
    Random,
}

impl TargetKind {
    /// All kinds, in the order the editor lists them.
    pub const ALL: [TargetKind; 6] = [
        TargetKind::FromText,
        TargetKind::Person,
        TargetKind::Everyone,
        TargetKind::Speaking,
        TargetKind::Quiet,
        TargetKind::Random,
    ];

    /// The kind of a rule's target.
    pub fn of(target: &Target) -> Self {
        match target {
            Target::Person { .. } => TargetKind::Person,
            Target::FromText { .. } => TargetKind::FromText,
            Target::Everyone => TargetKind::Everyone,
            Target::Speaking => TargetKind::Speaking,
            Target::Quiet => TargetKind::Quiet,
            Target::Random => TargetKind::Random,
        }
    }
}

/// The same rule aimed at another kind of target; the chosen person stays chosen.
pub fn retarget(target: &Target, kind: TargetKind) -> Target {
    let keep = match target {
        Target::Person { fluxer_user_id } if !fluxer_user_id.is_empty() => {
            Some(fluxer_user_id.clone())
        }
        Target::Person { .. }
        | Target::Everyone
        | Target::Speaking
        | Target::Quiet
        | Target::Random => None,
        Target::FromText { fallback } => fallback.clone(),
    };
    match kind {
        TargetKind::Person => Target::Person {
            fluxer_user_id: keep.unwrap_or_default(),
        },
        TargetKind::FromText => Target::FromText { fallback: keep },
        TargetKind::Everyone => Target::Everyone,
        TargetKind::Speaking => Target::Speaking,
        TargetKind::Quiet => Target::Quiet,
        TargetKind::Random => Target::Random,
    }
}
