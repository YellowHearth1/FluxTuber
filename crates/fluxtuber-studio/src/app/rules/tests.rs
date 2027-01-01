//! Tests of the reward rule editor: checks, saving and switching what a rule does.

use super::*;

fn open(reward: &str, cooldown: &str, target: Target) -> Open {
    Open {
        index: None,
        rule: Rule {
            reward: reward.into(),
            target,
            ..blank_rule()
        },
        cooldown: cooldown.into(),
        viewer_cooldown: String::new(),
        test_text: String::new(),
        note: None,
    }
}

#[test]
fn a_rule_needs_a_reward_a_short_pause_and_a_person() {
    let everyone = || Target::Everyone;
    assert_eq!(problem(&open("Помідор", "", everyone())), None);
    assert_eq!(problem(&open("Помідор", "3600", everyone())), None);
    assert_eq!(
        problem(&open("  ", "", everyone())),
        Some(Problem::NoReward)
    );
    assert_eq!(
        problem(&open("Помідор", "3601", everyone())),
        Some(Problem::Cooldown)
    );
    let nobody = Target::Person {
        fluxer_user_id: String::new(),
    };
    assert_eq!(
        problem(&open("Помідор", "", nobody)),
        Some(Problem::NoPerson)
    );
}

#[test]
fn the_typed_pause_and_trimmed_reward_are_saved() {
    let rule = finished(&open(" Помідор ", "30", Target::Everyone));
    assert_eq!(rule.reward, "Помідор");
    assert_eq!(rule.cooldown_seconds, 30);
    assert_eq!(
        finished(&open("x", "", Target::Everyone)).cooldown_seconds,
        0
    );
}

#[test]
fn switching_who_keeps_the_chosen_person() {
    let person = Target::Person {
        fluxer_user_id: "42".into(),
    };
    let from_text = retarget(&person, TargetKind::FromText);
    assert_eq!(
        from_text,
        Target::FromText {
            fallback: Some("42".into())
        }
    );
    assert_eq!(retarget(&from_text, TargetKind::Person), person);
    assert_eq!(retarget(&person, TargetKind::Everyone), Target::Everyone);
    assert_eq!(
        retarget(&Target::Everyone, TargetKind::FromText),
        Target::FromText { fallback: None }
    );
    assert_eq!(TargetKind::of(&person), TargetKind::Person);
}

#[test]
fn mood_changes_keep_what_still_fits_and_need_a_name() {
    let toggle_on = remood(None, MoodKind::ToggleOn).expect("toggle");
    assert_eq!(
        (toggle_on.toggle.as_deref(), toggle_on.on),
        (Some(""), true)
    );
    let named = MoodAction {
        toggle: Some("crown".into()),
        seconds: 60,
        ..MoodAction::default()
    };
    let off = remood(Some(&named), MoodKind::ToggleOff).expect("off");
    assert_eq!(
        (off.toggle.as_deref(), off.on, off.seconds),
        (Some("crown"), false, 60)
    );
    let expression = remood(Some(&named), MoodKind::Expression).expect("expression");
    assert_eq!(
        (expression.expression.as_deref(), expression.seconds),
        (Some(""), 60)
    );
    assert_eq!(remood(Some(&named), MoodKind::Nothing), None);
    assert_eq!(MoodKind::of(Some(&off)), MoodKind::ToggleOff);
    let next = remood(Some(&off), MoodKind::NextAvatar).expect("next avatar");
    assert!(next.next_avatar && next.toggle.is_none(), "{next:?}");
    assert_eq!(next.seconds, off.seconds, "the time stays");
    assert_eq!(MoodKind::of(Some(&next)), MoodKind::NextAvatar);

    let mut o = open("Корона", "", Target::Everyone);
    o.rule.effect = EffectId::default();
    assert_eq!(problem(&o), Some(Problem::NoAction));
    o.rule.mood = Some(expression);
    assert_eq!(problem(&o), Some(Problem::NoMoodName));
    o.rule.mood = Some(named);
    assert_eq!(problem(&o), None);
}

#[test]
fn the_pause_for_one_viewer_is_checked_and_saved() {
    let mut o = open("Капелюх", "", Target::Everyone);
    o.viewer_cooldown = "120".into();
    assert_eq!(problem(&o), None);
    assert_eq!(finished(&o).viewer_cooldown_seconds, 120);
    o.viewer_cooldown = "9999".into();
    assert_eq!(problem(&o), Some(Problem::Cooldown));
    o.viewer_cooldown = String::new();
    assert_eq!(finished(&o).viewer_cooldown_seconds, 0);
}

#[test]
fn the_rules_to_start_from_are_valid_and_play_built_in_effects() {
    let rules = example_rules();
    assert_eq!(rules.len(), 3);
    for rule in &rules {
        let builtin = |id: &str| fluxtuber_format::effect::builtin(id).is_some();
        assert_eq!(rule.validate(builtin), Ok(()), "{rule:?}");
        assert!(builtin(rule.effect.as_str()), "{rule:?}");
        assert!(!rule.reward.trim().is_empty());
    }
    let mut names: Vec<_> = rules.iter().map(|r| r.reward.clone()).collect();
    names.dedup();
    assert_eq!(names.len(), 3, "three different rewards");
}
