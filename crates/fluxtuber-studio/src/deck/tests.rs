use iced::keyboard::Modifiers;
use iced::keyboard::key::{Code, NativeCode, Physical};

use super::*;

fn combo(key: &str, ctrl: bool) -> Combo {
    Combo {
        key: key.into(),
        ctrl,
        shift: false,
        alt: false,
        logo: false,
    }
}

#[test]
fn keys_are_kept_by_their_place_and_read_plainly() {
    let c = Combo::of(
        &Physical::Code(Code::Digit1),
        Modifiers::CTRL | Modifiers::SHIFT,
    )
    .expect("combo");
    assert_eq!(c.key, "Digit1");
    assert_eq!(c.label(), "Ctrl+Shift+1");
    assert_eq!(combo("KeyQ", false).label(), "Q");
    assert_eq!(combo("Numpad4", false).label(), "Num 4");
    assert_eq!(combo("F5", true).label(), "Ctrl+F5");
    let back: Combo =
        serde_json::from_str(&serde_json::to_string(&c).expect("json")).expect("back");
    assert_eq!(back, c);
}

#[test]
fn modifiers_alone_and_the_window_own_keys_are_not_taken() {
    let none = Modifiers::empty();
    assert!(Combo::of(&Physical::Code(Code::ShiftLeft), Modifiers::SHIFT).is_none());
    assert!(Combo::of(&Physical::Code(Code::ControlRight), Modifiers::CTRL).is_none());
    assert!(Combo::of(&Physical::Code(Code::Escape), none).is_none());
    assert!(Combo::of(&Physical::Code(Code::KeyZ), Modifiers::CTRL).is_none());
    assert!(
        Combo::of(&Physical::Code(Code::KeyZ), none).is_some(),
        "a bare Z is free"
    );
    assert!(Combo::of(&Physical::Unidentified(NativeCode::Unidentified), none).is_none());
}

#[test]
fn a_combination_does_one_thing() {
    let mut keys = Keys::default();
    let f1 = combo("F1", false);
    assert!(keys.set("42", Action::NextAvatar, f1.clone()).is_none());
    let taken = keys
        .set("42", Action::Expression("happy".into()), f1.clone())
        .expect("taken from the other tile");
    assert_eq!(taken.action, Action::NextAvatar);
    assert_eq!(keys.0.len(), 1);
    assert_eq!(
        keys.find(&f1).map(|b| &b.action),
        Some(&Action::Expression("happy".into()))
    );
    // A tile gets one combination: a new one replaces its old one.
    keys.set("42", Action::Expression("happy".into()), combo("F2", false));
    assert!(keys.find(&f1).is_none());
    assert_eq!(
        keys.of("42", &Action::Expression("happy".into())),
        Some(&combo("F2", false))
    );
    keys.forget("42", &Action::Expression("happy".into()));
    assert!(keys.0.is_empty());
}

#[test]
fn push_to_talk_lets_go_with_its_key() {
    let mut keys = Keys::default();
    keys.set("42", Action::MicHold, combo("KeyV", true));
    keys.set("42", Action::MicFlip, combo("KeyM", true));
    assert_eq!(keys.held_by("KeyV").count(), 1);
    assert_eq!(keys.held_by("KeyM").count(), 0, "only push-to-talk is held");
}

#[test]
fn bindings_read_back_from_the_settings_file() {
    let text = r#"[{"person":"42","action":{"do":"toggle","name":"crown"},"combo":{"key":"KeyC","alt":true}},
                   {"person":"42","action":{"do":"stop_effects"},"combo":{"key":"F12"}}]"#;
    let keys: Keys = serde_json::from_str(text).expect("keys");
    assert_eq!(keys.0[0].action, Action::Toggle("crown".into()));
    assert_eq!(keys.0[0].combo.label(), "Alt+C");
    assert_eq!(keys.0[1].action, Action::StopEffects);
}

#[test]
fn tiles_follow_the_avatar() {
    let avatar: Avatar = serde_json::from_value(serde_json::json!({
        "id": "fox", "name": "Fox", "kind": "rig", "builtin": false,
        "expressions": [{"name": "happy", "label": "Радісний"}, {"name": "sad"}],
        "toggles": [{"name": "cap", "group": "hats"}, {"name": "crown", "group": "hats"}]
    }))
    .expect("avatar");
    let actions: Vec<Action> = tiles(Some(&avatar), true, &[], "uk")
        .into_iter()
        .map(|t| t.action)
        .collect();
    assert_eq!(
        actions,
        [
            Action::AsDrawn,
            Action::Expression("happy".into()),
            Action::Expression("sad".into()),
            Action::NextExpression,
            Action::Toggle("cap".into()),
            Action::Toggle("crown".into()),
            Action::NextInGroup("hats".into()),
            Action::NextAvatar,
            Action::TakeOff,
            Action::MicFlip,
            Action::MicHold,
            Action::StopEffects,
        ]
    );
    let plain = tiles(None, false, &[], "uk");
    assert_eq!(plain.len(), 4, "costume, microphone twice and stop");
}

#[test]
fn a_tile_has_a_command_for_the_desktop_hotkeys() {
    let base = "http://127.0.0.1:7878";
    let hold = ("говорити", "мовчати");
    let cmd = |a: Action| command(base, "42", &a, hold);
    assert_eq!(
        cmd(Action::Expression("sad\"x".into())),
        "curl -s -X PUT -H 'Content-Type: application/json' -d '{\"expression\":\"sad\\\"x\"}' \
         http://127.0.0.1:7878/api/people/42/expression"
    );
    assert!(cmd(Action::Toggle("cap".into())).ends_with("/api/people/42/toggles/cap"));
    assert!(cmd(Action::StopEffects).ends_with("/api/effects/stop"));
    let effect = cmd(Action::Effect("hearts".into()));
    assert!(
        effect.contains(r#"-d '{"effect":"hearts","fluxer_user_id":"42"}'"#),
        "{effect}"
    );
    let push = cmd(Action::MicHold);
    let lines: Vec<&str> = push.lines().collect();
    assert_eq!(lines.len(), 4);
    assert_eq!((lines[0], lines[2]), ("# говорити", "# мовчати"));
    assert!(lines[1].contains(r#"{"hold":true}"#) && lines[3].contains(r#"{"hold":false}"#));
}

#[test]
fn number_keys_go_to_the_looks_in_order() {
    let mut keys = Keys::default();
    let looks: Vec<String> = (2..=12).map(|n| format!("costume-{n}")).collect();
    // 1 for the avatar as drawn, 2–9 and 0 for the first nine expressions; no eleventh.
    assert_eq!(keys.number_keys("7", &looks), 10);
    let digit = |d: &str| Combo {
        key: format!("Digit{d}"),
        ctrl: false,
        shift: false,
        alt: false,
        logo: false,
    };
    let does = |keys: &Keys, d: &str| keys.find(&digit(d)).map(|b| b.action.clone());
    assert_eq!(does(&keys, "1"), Some(Action::AsDrawn));
    assert_eq!(
        does(&keys, "2"),
        Some(Action::Expression("costume-2".into()))
    );
    assert_eq!(
        does(&keys, "0"),
        Some(Action::Expression("costume-10".into()))
    );
    // Asked again, nothing doubles: each key still does one thing.
    keys.number_keys("7", &looks);
    assert_eq!(keys.0.len(), 10);
}
