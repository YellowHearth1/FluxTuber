//! Rules and the dispatcher: which reward plays what, on whom, and how often.

use std::time::{Duration, Instant};

use fluxtuber_redeems::dispatch::{
    EFFECT_WINDOW, MAX_EFFECTS_PER_WINDOW, find_rule, person_named, resolve_targets, roll,
};
use fluxtuber_redeems::{
    Dispatcher, OnStream, Outcome, Redemption, Rule, Skipped, Source, SourceFilter, Target,
};

fn people() -> Vec<OnStream> {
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

fn rule(id: &str, reward: &str, effect: &str, target: Target) -> Rule {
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

fn redemption(id: &str, source: Source, title: &str, input: &str) -> Redemption {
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

fn targets(outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Fired(f) => f.targets.clone(),
        Outcome::Skipped { reason } => panic!("skipped: {reason:?}"),
    }
}

fn reason(outcome: &Outcome) -> Skipped {
    match outcome {
        Outcome::Skipped { reason } => *reason,
        Outcome::Fired(f) => panic!("fired: {f:?}"),
    }
}

#[test]
fn text_finds_people_by_id_name_and_unique_start() {
    let p = people();
    assert_eq!(person_named("303", &p).as_deref(), Some("303"));
    assert_eq!(person_named("  @olya ", &p).as_deref(), Some("101"));
    assert_eq!(
        person_named("Olya you are great", &p).as_deref(),
        Some("101")
    );
    assert_eq!(person_named("myk!", &p).as_deref(), Some("303"));
    assert_eq!(
        person_named("нат", &p).as_deref(),
        Some("404"),
        "Cyrillic names"
    );
    // "ol" starts both Olya and Oleh, "o" is too short, and nobody is called Petro.
    for nobody in ["ol", "o", "Petro", "", "   @ "] {
        assert_eq!(person_named(nobody, &p), None, "{nobody:?}");
    }
}

#[test]
fn rules_match_title_in_any_case_or_id_and_respect_platform() {
    let mut twitch_only = rule("a", "BONK", "bonk", Target::Everyone);
    twitch_only.source = SourceFilter::Twitch;
    let by_id = rule("b", "reward-Tomato", "tomato", Target::Everyone);
    let rules = [twitch_only, by_id];
    let mut d = Dispatcher::new();
    let now = Instant::now();
    let p = people();

    let out = d.handle(
        &rules,
        &redemption("1", Source::Twitch, "bonk", ""),
        &p,
        now,
    );
    assert_eq!(targets(&out).len(), 4);
    let out = d.handle(
        &rules,
        &redemption("2", Source::Syrnykcast, "Bonk", ""),
        &p,
        now,
    );
    assert_eq!(reason(&out), Skipped::NoRule, "rule is for Twitch only");
    let out = d.handle(
        &rules,
        &redemption("3", Source::Syrnykcast, "Tomato", ""),
        &p,
        now,
    );
    assert!(matches!(out, Outcome::Fired(ref f) if f.effect.as_str() == "tomato"));
}

#[test]
fn targets_fixed_person_text_and_fallback() {
    let rules = [
        rule(
            "fixed",
            "pet",
            "pet",
            Target::Person {
                fluxer_user_id: "202".into(),
            },
        ),
        rule(
            "gone",
            "hug",
            "hearts",
            Target::Person {
                fluxer_user_id: "999".into(),
            },
        ),
        rule(
            "text",
            "bonk",
            "bonk",
            Target::FromText {
                fallback: Some("303".into()),
            },
        ),
        rule(
            "strict",
            "tomato",
            "tomato",
            Target::FromText { fallback: None },
        ),
    ];
    let mut d = Dispatcher::new();
    let now = Instant::now();
    let p = people();
    let mut n = 0;
    let mut run = |title: &str, input: &str| {
        n += 1;
        d.handle(
            &rules,
            &redemption(&n.to_string(), Source::Twitch, title, input),
            &p,
            now,
        )
    };
    assert_eq!(targets(&run("pet", "anything")), ["202"]);
    assert_eq!(
        reason(&run("hug", "")),
        Skipped::NoTarget,
        "person not on stream"
    );
    assert_eq!(targets(&run("bonk", "Olya")), ["101"]);
    assert_eq!(targets(&run("bonk", "nobody here")), ["303"], "fallback");
    assert_eq!(reason(&run("tomato", "nobody here")), Skipped::NoTarget);
}

#[test]
fn repeats_cooldown_and_pace_are_enforced() {
    let mut slow = rule("slow", "spin", "spin", Target::Everyone);
    slow.cooldown_seconds = 30;
    let fast = rule("fast", "shake", "shake", Target::Everyone);
    let rules = [slow, fast];
    let mut d = Dispatcher::new();
    let start = Instant::now();
    let p = people();

    let r1 = redemption("1", Source::Twitch, "spin", "");
    assert!(matches!(
        d.handle(&rules, &r1, &p, start),
        Outcome::Fired(_)
    ));
    assert_eq!(
        reason(&d.handle(&rules, &r1, &p, start)),
        Skipped::Duplicate
    );
    // Same id from the other platform is a different redemption.
    let other = redemption("1", Source::Syrnykcast, "spin", "");
    assert_eq!(
        reason(&d.handle(&rules, &other, &p, start)),
        Skipped::Cooldown
    );
    let later = start + Duration::from_secs(30);
    let r2 = redemption("2", Source::Twitch, "spin", "");
    assert!(matches!(
        d.handle(&rules, &r2, &p, later),
        Outcome::Fired(_)
    ));

    // The global pace: only MAX_EFFECTS_PER_WINDOW start inside one window.
    let mut d = Dispatcher::new();
    let mut fired = 0;
    for i in 0..MAX_EFFECTS_PER_WINDOW + 5 {
        let r = redemption(&format!("s{i}"), Source::Twitch, "shake", "");
        if matches!(d.handle(&rules, &r, &p, start), Outcome::Fired(_)) {
            fired += 1;
        }
    }
    assert_eq!(fired, MAX_EFFECTS_PER_WINDOW);
    let r = redemption("after", Source::Twitch, "shake", "");
    assert!(matches!(
        d.handle(&rules, &r, &p, start + EFFECT_WINDOW),
        Outcome::Fired(_)
    ));
}

#[test]
fn disabled_rules_and_bad_rules() {
    let mut off = rule("off", "spin", "spin", Target::Everyone);
    off.enabled = false;
    let mut d = Dispatcher::new();
    let out = d.handle(
        &[off],
        &redemption("1", Source::Twitch, "spin", ""),
        &people(),
        Instant::now(),
    );
    assert_eq!(reason(&out), Skipped::NoRule);

    let numeric = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    assert!(
        rule("x", "  ", "spin", Target::Everyone)
            .validate(numeric)
            .is_err()
    );
    assert!(
        rule(
            "x",
            "a",
            "spin",
            Target::Person {
                fluxer_user_id: "abc".into()
            }
        )
        .validate(numeric)
        .is_err()
    );
    let mut long = rule("x", "a", "spin", Target::Everyone);
    long.cooldown_seconds = 3601;
    assert!(long.validate(numeric).is_err());
    assert!(
        rule("x", "Bonk!", "bonk", Target::FromText { fallback: None })
            .validate(numeric)
            .is_ok()
    );
}

#[test]
fn rule_json_is_stable() {
    let json = r#"{"id":"r1","reward":"Bonk","effect":"bonk","target":{"kind":"from_text","fallback":"101"}}"#;
    let parsed: Rule = serde_json::from_str(json).expect("parses");
    assert!(parsed.enabled, "rules are on by default");
    assert_eq!(parsed.source, SourceFilter::Any);
    let back = serde_json::to_value(&parsed).expect("serializes");
    assert_eq!(back["target"]["kind"], "from_text");
    assert_eq!(back["effect"], "bonk");
}

#[test]
fn rules_saved_before_effect_files_still_load() {
    // A redeems.json rule as the eight-effect version wrote it.
    let old = r#"{"id":"r1","enabled":true,"source":"any","reward":"Помідор",
        "effect":"tomato","target":{"kind":"everyone"},"cooldown_seconds":0,"mark_done":false}"#;
    let rule: Rule = serde_json::from_str(old).expect("old rule loads");
    assert_eq!(rule.effect.as_str(), "tomato");
    let again = serde_json::to_value(&rule).expect("json");
    assert_eq!(again["effect"], "tomato", "written back the same way");
    let numeric = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    let mut odd = rule.clone();
    odd.effect = "Tomato!".into();
    assert!(odd.validate(numeric).is_err());
}

#[test]
fn rules_may_change_an_expression_or_toggle_instead_of_an_effect() {
    use fluxtuber_redeems::MoodAction;
    let valid = |_: &str| true;
    let mut r = rule("m", "Сонний", "", Target::Everyone);
    assert!(
        r.validate(valid).is_err(),
        "no effect and no mood does nothing"
    );
    r.mood = Some(MoodAction {
        expression: Some("sleepy".into()),
        seconds: 60,
        ..MoodAction::default()
    });
    assert_eq!(r.validate(valid), Ok(()));
    let json = serde_json::to_value(&r).expect("json");
    assert_eq!(
        json["mood"],
        serde_json::json!({ "expression": "sleepy", "on": true, "seconds": 60 })
    );
    for bad in [
        MoodAction {
            expression: Some("Sleepy".into()),
            ..MoodAction::default()
        },
        MoodAction {
            expression: Some("a".into()),
            toggle: Some("b".into()),
            ..MoodAction::default()
        },
        MoodAction::default(),
        MoodAction {
            toggle: Some("hat".into()),
            seconds: 4000,
            ..MoodAction::default()
        },
    ] {
        r.mood = Some(bad.clone());
        assert!(r.validate(valid).is_err(), "{bad:?}");
    }
    // The toggle switches on unless the rule says off; old rules without a mood still load.
    let read: Rule = serde_json::from_value(serde_json::json!({
        "reward": "Корона", "effect": "", "target": { "kind": "everyone" },
        "mood": { "toggle": "crown", "seconds": 30 }
    }))
    .expect("rule");
    assert!(read.mood.as_ref().is_some_and(|m| m.on));

    let mut d = Dispatcher::default();
    let rules = vec![read];
    let out = d.handle(
        &rules,
        &redemption("1", Source::Twitch, "Корона", ""),
        &people(),
        Instant::now(),
    );
    let Outcome::Fired(fired) = out else {
        panic!("{out:?}")
    };
    assert!(fired.effect.is_none());
    assert_eq!(fired.mood.and_then(|m| m.toggle).as_deref(), Some("crown"));
}

#[test]
fn one_viewer_waits_while_others_can_still_play() {
    let mut rule = rule("hat", "Hat", "shake", Target::Everyone);
    rule.viewer_cooldown_seconds = 60;
    let rules = [rule];
    let p = people();
    let mut d = Dispatcher::new();
    let start = Instant::now();
    let by = |id: &str, viewer: &str| Redemption {
        viewer: viewer.into(),
        ..redemption(id, Source::Twitch, "Hat", "")
    };
    assert!(matches!(
        d.handle(&rules, &by("1", "Olya"), &p, start),
        Outcome::Fired(_)
    ));
    // The same viewer, typed in another case, waits.
    assert_eq!(
        reason(&d.handle(
            &rules,
            &by("2", "olya "),
            &p,
            start + Duration::from_secs(10)
        )),
        Skipped::ViewerCooldown
    );
    // Somebody else does not.
    assert!(matches!(
        d.handle(
            &rules,
            &by("3", "Taras"),
            &p,
            start + Duration::from_secs(10)
        ),
        Outcome::Fired(_)
    ));
    // A minute later the first viewer can again; "stop all" forgets the waits too.
    assert!(matches!(
        d.handle(
            &rules,
            &by("4", "Olya"),
            &p,
            start + Duration::from_secs(61)
        ),
        Outcome::Fired(_)
    ));
    d.reset_pace();
    assert!(matches!(
        d.handle(
            &rules,
            &by("5", "Olya"),
            &p,
            start + Duration::from_secs(62)
        ),
        Outcome::Fired(_)
    ));
}

#[test]
fn speaking_and_random_targets() {
    let p = people();
    assert_eq!(
        resolve_targets(&Target::Speaking, "", &p, 0),
        ["202", "404"]
    );
    let quiet: Vec<OnStream> = p
        .iter()
        .cloned()
        .map(|mut o| {
            o.speaking = false;
            o
        })
        .collect();
    assert!(resolve_targets(&Target::Speaking, "", &quiet, 0).is_empty());
    assert!(resolve_targets(&Target::Random, "", &[], 7).is_empty());
    // Every roll picks exactly one person, and over a few rolls everybody gets picked.
    let mut dice = 1;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        let picked = resolve_targets(&Target::Random, "", &p, roll(&mut dice));
        assert_eq!(picked.len(), 1);
        seen.insert(picked[0].clone());
    }
    assert_eq!(seen.len(), p.len());
}

#[test]
fn new_targets_keep_their_json_names() {
    for (target, json) in [
        (Target::Speaking, r#"{"kind":"speaking"}"#),
        (Target::Random, r#"{"kind":"random"}"#),
    ] {
        assert_eq!(serde_json::to_string(&target).expect("target writes"), json);
        assert_eq!(
            serde_json::from_str::<Target>(json).expect("target reads"),
            target
        );
    }
}

#[test]
fn follows_cheers_and_raids_find_their_rules() {
    use fluxtuber_redeems::{Happened, Trigger};
    let with = |id: &str, effect: &str, trigger: Trigger| Rule {
        trigger,
        ..rule(id, "", effect, Target::Everyone)
    };
    let rules = [
        rule("pet", "Pet", "pet", Target::Everyone),
        with("follow", "hearts", Trigger::Follow),
        with("small", "spin", Trigger::Cheer { at_least: 1 }),
        with("big", "tomato", Trigger::Cheer { at_least: 500 }),
        with("raid", "shake", Trigger::Raid { at_least: 10 }),
    ];
    let happened = |what: Happened| Redemption {
        happened: what,
        ..redemption("x", Source::Twitch, "", "")
    };
    let found = |what: Happened| find_rule(&rules, &happened(what)).map(|r| r.id.as_str());
    assert_eq!(found(Happened::Follow), Some("follow"));
    assert_eq!(found(Happened::Cheer { bits: 100 }), Some("small"));
    assert_eq!(
        found(Happened::Cheer { bits: 999 }),
        Some("big"),
        "the biggest fitting wins"
    );
    assert_eq!(
        found(Happened::Raid { viewers: 3 }),
        None,
        "too small a raid"
    );
    assert_eq!(found(Happened::Subscribe), None);
    // A reward named like nothing finds no follow rule, and a reward still finds its rule.
    assert_eq!(
        find_rule(&rules, &redemption("y", Source::Twitch, "Pet", "")).map(|r| r.id.as_str()),
        Some("pet")
    );
    assert_eq!(
        find_rule(&rules, &redemption("z", Source::Twitch, "", "")),
        None
    );
    // A chat command finds the rule with that command, in any letter case, with or without
    // the rule writing its "!".
    let commands = [
        Rule {
            reward: "!Hat".into(),
            ..with("hat", "spin", Trigger::Command)
        },
        Rule {
            reward: "шапка".into(),
            ..with("ua", "spin", Trigger::Command)
        },
    ];
    let said = |word: &str| Redemption {
        happened: Happened::Command,
        ..redemption("c", Source::Twitch, word, "")
    };
    let command = |word: &str| find_rule(&commands, &said(word)).map(|r| r.id.as_str());
    assert_eq!(command("hat"), Some("hat"));
    assert_eq!(command("ШАПКА"), Some("ua"));
    assert_eq!(command("cap"), None);
    assert_eq!(
        find_rule(&commands, &redemption("r", Source::Twitch, "hat", "")),
        None,
        "a reward named like a command is still a reward"
    );
    assert!(commands[0].validate(|_| true).is_ok());
    for bad in ["", "!", "two words", "!a-b"] {
        let rule = Rule {
            reward: bad.into(),
            ..with("bad", "spin", Trigger::Command)
        };
        assert!(rule.validate(|_| true).is_err(), "{bad:?}");
    }

    // Only rewards need a name, and "at least" is 1 or more.
    assert!(
        with("f", "spin", Trigger::Follow)
            .validate(|_| true)
            .is_ok()
    );
    assert!(
        rule("r", "", "spin", Target::Everyone)
            .validate(|_| true)
            .is_err()
    );
    assert!(
        with("g", "spin", Trigger::Gift { at_least: 0 })
            .validate(|_| true)
            .is_err()
    );
    let json =
        serde_json::to_value(with("c", "spin", Trigger::Cheer { at_least: 100 })).expect("json");
    assert_eq!(
        json["trigger"],
        serde_json::json!({ "kind": "cheer", "at_least": 100 })
    );
    let plain = serde_json::to_value(rule("p", "Pet", "pet", Target::Everyone)).expect("json");
    assert!(
        plain.get("trigger").is_none(),
        "older files stay as they were"
    );
}

#[test]
fn a_timer_plays_only_its_own_rule() {
    use fluxtuber_redeems::{Happened, Trigger};
    let timer = |id: &str, every: u32, spread: u32| Rule {
        trigger: Trigger::Timer {
            every_seconds: every,
            spread_seconds: spread,
        },
        ..rule(id, "", "sparkle", Target::Speaking)
    };
    let rules = [
        rule("pet", "Pet", "pet", Target::Everyone),
        timer("a", 30, 10),
        timer("b", 60, 0),
    ];
    let tick = |rule_id: &str| Redemption {
        happened: Happened::Timer,
        reward_id: rule_id.into(),
        ..redemption("t", Source::Timer, "", "")
    };
    assert_eq!(
        find_rule(&rules, &tick("b")).map(|r| r.id.as_str()),
        Some("b")
    );
    assert_eq!(
        find_rule(&rules, &tick("pet")),
        None,
        "a reward is no timer"
    );
    assert_eq!(
        find_rule(&rules, &redemption("r", Source::Timer, "Pet", "")),
        None,
        "a timer never plays a reward"
    );
    let mut d = Dispatcher::new();
    assert_eq!(
        targets(&d.handle(&rules, &tick("a"), &people(), Instant::now())),
        ["202", "404"],
        "on whoever talks"
    );
    assert!(timer("t", 30, 10).validate(|_| true).is_ok());
    assert!(timer("t", 5, 0).validate(|_| true).is_err(), "too often");
    assert!(
        timer("t", 30, 30).validate(|_| true).is_err(),
        "spread too wide"
    );
    assert_eq!(
        serde_json::to_value(timer("t", 45, 0)).expect("json")["trigger"],
        serde_json::json!({ "kind": "timer", "every_seconds": 45 })
    );
}

#[test]
fn quiet_people_are_those_not_talking() {
    assert_eq!(
        resolve_targets(&Target::Quiet, "", &people(), 0),
        ["101", "303"]
    );
    assert_eq!(
        serde_json::to_value(Target::Quiet).expect("json"),
        serde_json::json!({ "kind": "quiet" })
    );
}
