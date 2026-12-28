//! Tests of the server client: addresses and replies.

use super::*;
use crate::prefs::ObsOptions;
use fluxtuber_redeems::Source;

#[test]
fn addresses_are_built_from_the_base() {
    let c = Client::new("http://127.0.0.1:7878/");
    assert_eq!(c.events_url(), "ws://127.0.0.1:7878/ws");
    let plain = ObsOptions::default();
    assert_eq!(c.obs_url("", plain), "http://127.0.0.1:7878/overlay");
    assert_eq!(
        c.obs_url("ab12", plain),
        "http://127.0.0.1:7878/overlay?voice=ab12"
    );
    let both = ObsOptions {
        everyone: true,
        marks: true,
        ..plain
    };
    assert_eq!(
        c.obs_url("", both),
        "http://127.0.0.1:7878/overlay?all=1&marks=1"
    );
    assert_eq!(
        c.obs_url("ab12", both),
        "http://127.0.0.1:7878/overlay?voice=ab12&all=1&marks=1"
    );
    let no_pictures = ObsOptions {
        no_pictures: true,
        ..plain
    };
    assert_eq!(
        c.obs_url("", no_pictures),
        "http://127.0.0.1:7878/overlay?pictures=0"
    );
    let quiet = ObsOptions {
        volume_pct: Some(40),
        ..plain
    };
    assert_eq!(
        c.obs_url("", quiet),
        "http://127.0.0.1:7878/overlay?volume=0.40"
    );
    let muted = ObsOptions {
        no_sound: true,
        ..quiet
    };
    assert_eq!(
        c.obs_url("", muted),
        "http://127.0.0.1:7878/overlay?sound=0",
        "no sound needs no volume"
    );
    assert_eq!(
        c.obs_url(
            "",
            ObsOptions {
                labels: true,
                align: crate::prefs::Align::Right,
                fade: crate::prefs::Fade::Soft,
                gif: crate::prefs::Gif::Once,
                ..plain
            }
        ),
        "http://127.0.0.1:7878/overlay?labels=1&fade=150&gif=once&align=right"
    );
    for (align, query) in [
        (crate::prefs::Align::Left, "?align=left"),
        (crate::prefs::Align::Centre, ""),
        (crate::prefs::Align::Right, "?align=right"),
    ] {
        assert_eq!(
            c.obs_url("", ObsOptions { align, ..plain }),
            format!("http://127.0.0.1:7878/overlay{query}")
        );
    }
    assert_eq!(
        Client::new("https://x.example").events_url(),
        "wss://x.example/ws"
    );
}

#[test]
fn reads_the_fluxer_view_the_server_sends() {
    let view: Fluxer = serde_json::from_value(json!({
        "has_token": true, "instance": null, "gateway_url": null, "follow": "100",
        "voice_key": "k", "invite_url": "https://w/oauth2/authorize?client_id=1",
        "listening": false,
        "bot": {"link": {"state": "connected", "name": "bot"}, "bot_user_id": "9",
                "follow": "100", "target": null, "target_channel_name": null, "joined": false,
                "people": [{"fluxer_user_id": "100", "name": "Оля", "place": {"guild_id": "1", "channel_id": "2"},
                            "channel_name": "Голос", "guild_name": "Кухня"}],
                "refused": null, "webapp": "https://w"}
    }))
    .expect("parse");
    assert_eq!(
        view.bot.link,
        Link::Connected {
            name: Some("bot".into())
        }
    );
    assert_eq!(view.bot.people[0].name.as_deref(), Some("Оля"));
}

#[test]
fn reads_recent_rewards() {
    let rewards: Rewards = serde_json::from_value(json!({
        "rules": [], "effects": [{"id": "tomato", "name": {"uk": "Помідор", "en": "Tomato"}, "builtin": true}],
        "log": [
            {"at": 5, "source": "twitch", "reward": "Tomato", "viewer": "Ann",
             "outcome": {"result": "fired", "rule_id": "r", "effect": "tomato",
                         "targets": ["100"], "viewer": "Ann", "mark_done": false}},
            {"at": 4, "source": "syrnykcast", "reward": "Bonk", "viewer": "Bo",
             "outcome": {"result": "skipped", "reason": "no_rule"}}
        ]
    }))
    .expect("parse");
    assert_eq!(
        rewards.log[0].outcome,
        RewardOutcome::Fired {
            effect: "tomato".into(),
            targets: vec!["100".into()]
        }
    );
    assert_eq!(rewards.log[1].source, Source::Syrnykcast);
    assert_eq!(
        rewards.log[1].outcome,
        RewardOutcome::Skipped {
            reason: "no_rule".into()
        }
    );
}

#[test]
fn the_obs_link_carries_a_layout_with_a_name_that_fits_an_address() {
    let c = Client::new("http://127.0.0.1:7878");
    let plain = ObsOptions::default();
    assert_eq!(
        c.obs_url_with("", plain, Some("duo")),
        "http://127.0.0.1:7878/overlay?layout=duo"
    );
    assert_eq!(
        c.obs_url_with("ab12", plain, Some("../x")),
        "http://127.0.0.1:7878/overlay?voice=ab12"
    );
    assert_eq!(c.obs_url_with("", plain, None), c.obs_url("", plain));
}
