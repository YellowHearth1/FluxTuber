//! What the wizard's choices are called in the window's language.

use crate::effect_template::{Drift, Origin, Reaction, Spot};
use crate::i18n::t;

pub(super) fn seconds_name(seconds: u32) -> String {
    match seconds {
        0 => t!("wiz-costume-until-stopped"),
        s if s < 60 => t!("wiz-costume-seconds", count = s),
        s => {
            let minutes = s / 60;
            t!("wiz-costume-minutes", count = minutes)
        }
    }
}

pub(super) fn transition_name(t: &'static str) -> String {
    match t {
        "puff" => t!("wiz-transition-puff"),
        "fade" => t!("wiz-transition-fade"),
        _ => t!("wiz-transition-cut"),
    }
}

pub(super) fn origin_name(o: Origin) -> String {
    match o {
        Origin::Anywhere => t!("wiz-from-anywhere"),
        Origin::Left => t!("wiz-from-left"),
        Origin::Right => t!("wiz-from-right"),
        Origin::Top => t!("wiz-from-top"),
        Origin::Beside => t!("wiz-from-beside"),
    }
}

pub(super) fn spot_name(s: Spot) -> String {
    match s {
        Spot::Head => t!("wiz-spot-head"),
        Spot::Face => t!("wiz-spot-face"),
        Spot::Body => t!("wiz-spot-body"),
        Spot::Anywhere => t!("wiz-spot-anywhere"),
    }
}

pub(super) fn reaction_name(r: Reaction) -> String {
    match r {
        Reaction::Wobble => t!("wiz-react-wobble"),
        Reaction::FlyBack => t!("wiz-react-flyback"),
        Reaction::Squash => t!("wiz-react-squash"),
        Reaction::Spin => t!("wiz-react-spin"),
        Reaction::Nothing => t!("wiz-react-nothing"),
    }
}

pub(super) fn drift_name(d: Drift) -> String {
    match d {
        Drift::Stay => t!("wiz-drift-stay"),
        Drift::Rise => t!("wiz-drift-rise"),
        Drift::Fall => t!("wiz-drift-fall"),
    }
}

pub(super) fn motion_name(m: &'static str) -> String {
    fluxtuber_format::effect::builtin(m).map_or_else(
        || m.to_owned(),
        |e| e.name.get(crate::i18n::current()).to_owned(),
    )
}

/// How often a throw hits, in words.
pub(super) fn chance_name(chance: u8) -> String {
    match chance {
        100 => t!("wiz-chance-always"),
        75 => t!("wiz-chance-often"),
        50 => t!("wiz-chance-half"),
        _ => t!("wiz-chance-rarely"),
    }
}

/// A built-in sound as the window's language names it.
pub(super) fn builtin_sound_name(name: &str) -> String {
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
