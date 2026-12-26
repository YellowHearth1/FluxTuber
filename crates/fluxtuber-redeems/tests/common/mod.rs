//! What the rule tests share: people on stream, rules and redemptions to try.

#![allow(dead_code)]

use fluxtuber_redeems::{
    OnStream, Outcome, Redemption, Rule, Skipped, Source, SourceFilter, Target,
};

pub fn people() -> Vec<OnStream> {
    [
        ("101", "Olya"),
        ("202", "Oleh"),
        ("303", "Mykyta"),
        ("404", "Ната"),
    ]
    .into_iter()
    .map(|(id, name)| OnStream {
        fluxer_user_id: id.into(),
        display_name: name.into(),
        speaking: id == "202" || id == "404",
    })
    .collect()
}

pub fn rule(id: &str, reward: &str, effect: &str, target: Target) -> Rule {
    Rule {
        params: Default::default(),
        id: id.into(),
        enabled: true,
        source: SourceFilter::Any,
        trigger: Default::default(),
        reward: reward.into(),
        effect: effect.into(),
        mood: None,
        target,
        cooldown_seconds: 0,
        viewer_cooldown_seconds: 0,
        mark_done: false,
    }
}

pub fn redemption(id: &str, source: Source, title: &str, input: &str) -> Redemption {
    Redemption {
        source,
        id: id.into(),
        reward_id: format!("reward-{title}"),
        reward_title: title.into(),
        viewer: "viewer".into(),
        input: input.into(),
        happened: Default::default(),
    }
}

pub fn targets(outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Fired(f) => f.targets.clone(),
        Outcome::Skipped { reason } => panic!("skipped: {reason:?}"),
    }
}

pub fn reason(outcome: &Outcome) -> Skipped {
    match outcome {
        Outcome::Skipped { reason } => *reason,
        Outcome::Fired(f) => panic!("fired: {f:?}"),
    }
}
