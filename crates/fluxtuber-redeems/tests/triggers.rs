//! What sets a rule off besides a reward: follows, subscriptions, gifts, bits, raids, chat
//! commands and timers.

use std::time::Instant;

use fluxtuber_redeems::dispatch::find_rule;
use fluxtuber_redeems::{Dispatcher, Redemption, Rule, Source, Target};

mod common;
use common::{people, redemption, rule, targets};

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
