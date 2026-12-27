#[test]
fn an_own_microphone_counts_while_any_of_its_pages_is_open() {
    let hub = Hub::new();
    assert!(!hub.has_own_mic("42"));
    hub.own_mic("42", true);
    hub.own_mic("42", true);
    hub.own_mic("42", false);
    assert!(hub.has_own_mic("42"), "one page is still open");
    hub.own_mic("42", false);
    assert!(!hub.has_own_mic("42"));
    hub.own_mic("42", false);
    assert!(!hub.has_own_mic("42"), "never below none");
}

use super::*;

#[test]
fn repeats_are_not_broadcast() {
    let hub = Hub::new();
    let mut rx = hub.subscribe();
    hub.set_speaking("42", true);
    hub.set_speaking("42", true);
    hub.set_speaking("42", false);
    assert_eq!(
        rx.try_recv().ok(),
        Some(Event::Speaking {
            fluxer_user_id: "42".into(),
            speaking: true
        })
    );
    assert_eq!(
        rx.try_recv().ok(),
        Some(Event::Speaking {
            fluxer_user_id: "42".into(),
            speaking: false
        })
    );
    assert!(rx.try_recv().is_err());
    assert!(hub.speaking_now().is_empty());
}

#[test]
fn vowels_come_only_while_talking_and_go_when_talking_stops() {
    let hub = Hub::new();
    hub.set_vowel("42", Some(Vowel::A));
    let mut rx = hub.subscribe();
    assert!(rx.try_recv().is_err(), "a quiet person makes no vowel");
    hub.set_speaking("42", true);
    hub.set_vowel("42", Some(Vowel::O));
    hub.set_vowel("42", Some(Vowel::O));
    hub.set_speaking("42", false);
    let vowels: Vec<Event> = std::iter::from_fn(|| rx.try_recv().ok())
        .filter(|e| matches!(e, Event::Vowel { .. }))
        .collect();
    let vowel = |v| Event::Vowel {
        fluxer_user_id: "42".into(),
        vowel: v,
    };
    assert_eq!(vowels, [vowel(Some(Vowel::O)), vowel(None)]);
    let json = serde_json::to_string(&vowel(Some(Vowel::E))).expect("json");
    assert_eq!(json, r#"{"t":"vowel","fluxer_user_id":"42","vowel":"e"}"#);
}

#[test]
fn a_switched_off_microphone_page_counts_as_muted() {
    let hub = Hub::new();
    let mut rx = hub.subscribe();
    hub.set_mic_muted("42", true);
    hub.set_mic_muted("42", true);
    let Ok(Event::Presence(p)) = rx.try_recv() else {
        panic!("a presence event");
    };
    assert!(p.muted.contains("42") && !p.active);
    assert!(rx.try_recv().is_err(), "the same state is sent once");
    // Fluxer's own view does not wipe it out.
    hub.set_presence(Presence {
        active: true,
        ..Presence::default()
    });
    assert!(hub.presence().muted.contains("42"));
    hub.set_mic_muted("42", false);
    assert!(!hub.presence().muted.contains("42"));
}

#[test]
fn levels_are_sent_in_steps_and_silence_once() {
    let hub = Hub::new();
    let mut rx = hub.subscribe();
    hub.set_level("42", 0.5);
    hub.set_level("42", 0.505);
    hub.set_level("42", 0.0);
    hub.set_level("42", -1.0);
    assert_eq!(
        rx.try_recv().ok(),
        Some(Event::Level {
            fluxer_user_id: "42".into(),
            level: 0.5
        })
    );
    assert_eq!(
        rx.try_recv().ok(),
        Some(Event::Level {
            fluxer_user_id: "42".into(),
            level: 0.0
        })
    );
    assert!(rx.try_recv().is_err(), "the same step is not sent twice");
    let json = serde_json::to_value(Event::Level {
        fluxer_user_id: "42".into(),
        level: 0.5,
    })
    .expect("json");
    assert_eq!(json["t"], "level");
}

fn play(costume_ms: Option<u64>) -> Play {
    Play {
        effect: EffectId::new("frog"),
        viewer: String::new(),
        seed: 1,
        hits: BTreeMap::new(),
        params: BTreeMap::new(),
        input: String::new(),
        costume: None,
        costume_ms,
    }
}

#[test]
fn costumes_are_remembered_until_they_end_or_stop() {
    let hub = Hub::new();
    hub.play_effect("1", play(Some(60_000)));
    hub.play_effect("2", play(None));
    hub.play_effect("3", play(Some(0)));
    let worn = hub.costumes_now();
    assert_eq!(worn.len(), 1, "no costume and a finished one are not kept");
    assert_eq!(worn[0].fluxer_user_id, "1");
    assert!(worn[0].remaining_ms > 59_000 && worn[0].remaining_ms <= 60_000);
    let json = serde_json::to_value(&worn[0]).expect("json");
    assert_eq!(json["effect"], "frog");
    assert!(json.get("costume_ms").is_none());
    hub.stop_effects();
    assert!(hub.costumes_now().is_empty());
}

#[test]
fn one_costume_comes_off_and_the_overlays_hear_it() {
    let hub = Hub::new();
    let mut events = hub.subscribe();
    hub.play_effect("1", play(Some(60_000)));
    hub.play_effect("2", play(Some(60_000)));
    assert!(hub.take_off_costume("1"));
    assert!(!hub.take_off_costume("1"), "nothing left to take off");
    let worn: Vec<String> = hub
        .costumes_now()
        .into_iter()
        .map(|w| w.fluxer_user_id)
        .collect();
    assert_eq!(worn, ["2"]);
    let offs = std::iter::from_fn(|| events.try_recv().ok())
        .filter(|e| matches!(e, Event::CostumeOff { fluxer_user_id } if fluxer_user_id == "1"))
        .count();
    assert_eq!(offs, 2, "sent also when the server kept none");
    let json = serde_json::to_value(Event::CostumeOff {
        fluxer_user_id: "1".into(),
    })
    .expect("json");
    assert_eq!(
        json,
        serde_json::json!({"t": "costume_off", "fluxer_user_id": "1"})
    );
}

#[test]
fn same_presence_is_sent_once() {
    let hub = Hub::new();
    let mut rx = hub.subscribe();
    hub.set_presence(Presence::default());
    assert!(rx.try_recv().is_err(), "nothing changed");
    let presence = Presence {
        active: true,
        ..Presence::default()
    };
    hub.set_presence(presence.clone());
    hub.set_presence(presence.clone());
    assert_eq!(rx.try_recv().ok(), Some(Event::Presence(presence)));
    assert!(rx.try_recv().is_err());
    let json = serde_json::to_value(Event::Presence(hub.presence())).expect("json");
    assert_eq!(json["t"], "presence");
    assert_eq!(json["active"], true);
}
