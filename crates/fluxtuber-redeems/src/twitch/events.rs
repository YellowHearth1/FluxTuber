//! The Twitch EventSub events FluxTuber listens to, the permission each needs, and reading their
//! messages from the socket.
//!
//! Facts from dev.twitch.tv's EventSub reference (fetched 2026-12-24, docs/RESEARCH.md §5):
//! `channel.follow` is version 2, needs `moderator:read:followers` and both
//! `broadcaster_user_id` and `moderator_user_id`; `channel.subscribe` (with `is_gift`) and
//! `channel.subscription.gift` (with `total`, and no user when anonymous) need
//! `channel:read:subscriptions`; `channel.cheer` (`bits`, `message`, no user when anonymous)
//! needs `bits:read`; `channel.raid` (`from_broadcaster_user_name`, `viewers`) needs no
//! permission and takes `to_broadcaster_user_id` alone. `channel.chat.message` (version 1;
//! `message_id`, `chatter_user_name`, `message.text`) needs `user:read:chat` and both
//! `broadcaster_user_id` and `user_id`, the user that reads the chat, which must be the token's
//! own user (fetched 2026-12-26).

use serde_json::{Value, json};

use crate::dispatch::Redemption;
use crate::rules::{Happened, Rule, Source, Trigger};

/// Reading channel point redemptions: always asked for.
pub const POINTS_SCOPE: &str = "channel:read:redemptions";

/// One kind of event FluxTuber can subscribe to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The EventSub type.
    pub name: &'static str,
    /// Its version.
    pub version: &'static str,
    /// The permission it needs, if any.
    pub scope: Option<&'static str>,
}

/// New channel point redemptions.
pub const REDEMPTION_ADD: Kind = Kind {
    name: "channel.channel_points_custom_reward_redemption.add",
    version: "1",
    scope: Some(POINTS_SCOPE),
};
/// New followers.
pub const FOLLOW: Kind = Kind {
    name: "channel.follow",
    version: "2",
    scope: Some("moderator:read:followers"),
};
/// New subscriptions, gifted ones included (`is_gift`).
pub const SUBSCRIBE: Kind = Kind {
    name: "channel.subscribe",
    version: "1",
    scope: Some("channel:read:subscriptions"),
};
/// Someone gives subscriptions.
pub const GIFT: Kind = Kind {
    name: "channel.subscription.gift",
    version: "1",
    scope: Some("channel:read:subscriptions"),
};
/// Bits.
pub const CHEER: Kind = Kind {
    name: "channel.cheer",
    version: "1",
    scope: Some("bits:read"),
};
/// Messages in the channel's chat, read for commands.
pub const CHAT: Kind = Kind {
    name: "channel.chat.message",
    version: "1",
    scope: Some("user:read:chat"),
};
/// Another channel raids this one.
pub const RAID: Kind = Kind {
    name: "channel.raid",
    version: "1",
    scope: None,
};

/// The longest text after a chat command that is kept, like a reward's text.
const MAX_INPUT: usize = 200;

/// Every kind besides redemptions, which FluxTuber subscribes to when it may.
pub const EXTRA: [Kind; 6] = [FOLLOW, SUBSCRIBE, GIFT, CHEER, RAID, CHAT];

impl Kind {
    /// The subscription's condition for the channel `user_id`.
    pub fn condition(self, user_id: &str) -> Value {
        match self.name {
            "channel.follow" => {
                json!({ "broadcaster_user_id": user_id, "moderator_user_id": user_id })
            }
            "channel.raid" => json!({ "to_broadcaster_user_id": user_id }),
            "channel.chat.message" => json!({ "broadcaster_user_id": user_id, "user_id": user_id }),
            _ => json!({ "broadcaster_user_id": user_id }),
        }
    }

    /// Whether a sign-in with these permissions may subscribe to it.
    pub fn allowed(self, granted: &[String]) -> bool {
        self.scope.is_none_or(|s| granted.iter().any(|g| g == s))
    }
}

/// The kinds a rule's trigger listens to.
fn kinds_of(trigger: Trigger) -> &'static [Kind] {
    match trigger {
        Trigger::Reward => &[REDEMPTION_ADD],
        Trigger::Follow => &[FOLLOW],
        Trigger::Subscribe => &[SUBSCRIBE],
        Trigger::Gift { .. } => &[GIFT],
        Trigger::Cheer { .. } => &[CHEER],
        Trigger::Raid { .. } => &[RAID],
        Trigger::Command => &[CHAT],
        Trigger::Timer { .. } => &[],
    }
}

/// The permissions to ask for at sign-in: redemptions always, and whatever the rules' other
/// triggers need, nothing more. Space-separated, as Twitch wants them.
pub fn scopes_for(rules: &[Rule]) -> String {
    let mut scopes = vec![POINTS_SCOPE];
    for rule in rules {
        for kind in kinds_of(rule.trigger) {
            if let Some(s) = kind.scope
                && !scopes.contains(&s)
            {
                scopes.push(s);
            }
        }
    }
    scopes.join(" ")
}

/// Whether the rules need a permission the sign-in did not give, so the streamer has to sign
/// in to Twitch again. A sign-in from before FluxTuber kept the permissions (`granted` empty)
/// counts as redemptions only.
pub fn needs_sign_in_again(rules: &[Rule], granted: &[String]) -> bool {
    let granted: Vec<String> = if granted.is_empty() {
        vec![POINTS_SCOPE.to_owned()]
    } else {
        granted.to_vec()
    };
    rules
        .iter()
        .filter(|r| r.enabled && r.source.allows(Source::Twitch))
        .flat_map(|r| kinds_of(r.trigger))
        .any(|k| !k.allowed(&granted))
}

/// A socket message, reduced to what matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Incoming {
    Redemption(Redemption),
    Reconnect(String),
    Revoked(String),
    Other,
}

pub(super) fn parse_message(text: &str) -> Incoming {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Incoming::Other;
    };
    let meta = &v["metadata"];
    match meta["message_type"].as_str() {
        Some("notification") => match event(meta, &v["payload"]["event"]) {
            Some(r) => Incoming::Redemption(r),
            None => Incoming::Other,
        },
        Some("session_reconnect") => match v["payload"]["session"]["reconnect_url"].as_str() {
            Some(url) if url.starts_with("wss://") || url.starts_with("ws://") => {
                Incoming::Reconnect(url.to_owned())
            }
            _ => Incoming::Other,
        },
        Some("revocation") => Incoming::Revoked(
            v["payload"]["subscription"]["status"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned(),
        ),
        _ => Incoming::Other,
    }
}

/// One notification as a redemption. A redemption keeps its own id; every other event goes by
/// the message's id, which Twitch keeps when it sends a message again.
fn event(meta: &Value, e: &Value) -> Option<Redemption> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let count = |value: &Value| u32::try_from(value.as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
    let kind = meta["subscription_type"].as_str()?;
    let message_id = text(&meta["message_id"]);
    let (id, happened, viewer, input) = match kind {
        k if k == REDEMPTION_ADD.name => (
            e["id"].as_str()?.to_owned(),
            Happened::Reward,
            text(&e["user_name"]),
            text(&e["user_input"]),
        ),
        k if k == FOLLOW.name => (
            message_id,
            Happened::Follow,
            text(&e["user_name"]),
            String::new(),
        ),
        // A gifted subscription is counted once, by the gift.
        k if k == SUBSCRIBE.name && e["is_gift"] != true => (
            message_id,
            Happened::Subscribe,
            text(&e["user_name"]),
            String::new(),
        ),
        k if k == GIFT.name => (
            message_id,
            Happened::Gift {
                count: count(&e["total"]),
            },
            text(&e["user_name"]),
            String::new(),
        ),
        k if k == CHEER.name => (
            message_id,
            Happened::Cheer {
                bits: count(&e["bits"]),
            },
            text(&e["user_name"]),
            text(&e["message"]),
        ),
        // Only a message that starts with a command; everything else in chat is not ours.
        k if k == CHAT.name => {
            let said = e["message"]["text"]
                .as_str()
                .unwrap_or_default()
                .trim_start();
            let rest = said.strip_prefix('!')?;
            let (word, input) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let word = crate::rules::command_word(word)?;
            let id = Some(text(&e["message_id"]))
                .filter(|id| !id.is_empty())
                .unwrap_or(message_id);
            if id.is_empty() {
                return None;
            }
            return Some(Redemption {
                source: Source::Twitch,
                id,
                reward_id: String::new(),
                reward_title: word,
                viewer: text(&e["chatter_user_name"]),
                input: input.trim().chars().take(MAX_INPUT).collect(),
                happened: Happened::Command,
            });
        }
        k if k == RAID.name => (
            message_id,
            Happened::Raid {
                viewers: count(&e["viewers"]),
            },
            text(&e["from_broadcaster_user_name"]),
            String::new(),
        ),
        _ => return None,
    };
    if id.is_empty() {
        return None;
    }
    Some(Redemption {
        source: Source::Twitch,
        id,
        reward_id: text(&e["reward"]["id"]),
        reward_title: text(&e["reward"]["title"]),
        viewer,
        input,
        happened,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(kind: &str, event: &str) -> String {
        format!(
            r#"{{"metadata":{{"message_id":"M-{kind}","message_type":"notification","message_timestamp":"t","subscription_type":"{kind}","subscription_version":"1"}},"payload":{{"subscription":{{}},"event":{event}}}}}"#
        )
    }

    fn read(kind: &str, event: &str) -> Option<Redemption> {
        match parse_message(&note(kind, event)) {
            Incoming::Redemption(r) => Some(r),
            _ => None,
        }
    }

    #[test]
    fn messages_are_read_as_documented() {
        let r = read(
            REDEMPTION_ADD.name,
            r#"{"id":"E1","broadcaster_user_id":"1","user_id":"9","user_login":"ann","user_name":"Ann","user_input":"Olya","status":"unfulfilled","reward":{"id":"R1","title":"Bonk","cost":100,"prompt":""},"redeemed_at":"t"}"#,
        )
        .expect("a redemption");
        assert_eq!(
            (r.id.as_str(), r.reward_title.as_str(), r.input.as_str()),
            ("E1", "Bonk", "Olya")
        );
        assert_eq!(r.happened, Happened::Reward);
        let reconnect = r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"wss://x/ws?id=1"}}}"#;
        assert_eq!(
            parse_message(reconnect),
            Incoming::Reconnect("wss://x/ws?id=1".into())
        );
        let bad = r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"file:///etc"}}}"#;
        assert_eq!(parse_message(bad), Incoming::Other);
        let revoked = r#"{"metadata":{"message_type":"revocation"},"payload":{"subscription":{"status":"authorization_revoked"}}}"#;
        assert_eq!(
            parse_message(revoked),
            Incoming::Revoked("authorization_revoked".into())
        );
    }

    #[test]
    fn follows_subscriptions_gifts_cheers_and_raids_are_read() {
        let follow = read(FOLLOW.name, r#"{"user_id":"9","user_login":"ann","user_name":"Ann","broadcaster_user_id":"1","broadcaster_user_login":"me","broadcaster_user_name":"Me","followed_at":"t"}"#).expect("a follow");
        assert_eq!(
            (follow.happened, follow.viewer.as_str(), follow.id.as_str()),
            (Happened::Follow, "Ann", "M-channel.follow")
        );
        let sub = read(
            SUBSCRIBE.name,
            r#"{"user_name":"Bo","tier":"1000","is_gift":false}"#,
        )
        .expect("a sub");
        assert_eq!(sub.happened, Happened::Subscribe);
        assert!(
            read(
                SUBSCRIBE.name,
                r#"{"user_name":"Bo","tier":"1000","is_gift":true}"#
            )
            .is_none(),
            "gifts count once, by the gift"
        );
        let gift = read(GIFT.name, r#"{"user_id":null,"user_login":null,"user_name":null,"total":5,"tier":"1000","cumulative_total":null,"is_anonymous":true}"#).expect("a gift");
        assert_eq!(
            (gift.happened, gift.viewer.as_str()),
            (Happened::Gift { count: 5 }, "")
        );
        let cheer = read(
            CHEER.name,
            r#"{"is_anonymous":false,"user_name":"Cy","message":"bonk Olya","bits":250}"#,
        )
        .expect("a cheer");
        assert_eq!(
            (cheer.happened, cheer.input.as_str()),
            (Happened::Cheer { bits: 250 }, "bonk Olya")
        );
        let raid = read(RAID.name, r#"{"from_broadcaster_user_name":"Friend","to_broadcaster_user_name":"Me","viewers":42}"#).expect("a raid");
        assert_eq!(
            (raid.happened, raid.viewer.as_str()),
            (Happened::Raid { viewers: 42 }, "Friend")
        );
        assert!(read("channel.ban", r#"{}"#).is_none());
        let chat = |text: &str| {
            read(
                CHAT.name,
                &format!(
                    r#"{{"broadcaster_user_id":"1","chatter_user_id":"9","chatter_user_login":"ann","chatter_user_name":"Ann","message_id":"C1","message":{{"text":"{text}","fragments":[]}},"message_type":"text"}}"#
                ),
            )
        };
        let hat = chat("!hat on Olya ").expect("a command");
        assert_eq!(
            (
                hat.happened,
                hat.reward_title.as_str(),
                hat.input.as_str(),
                hat.viewer.as_str(),
                hat.id.as_str()
            ),
            (Happened::Command, "hat", "on Olya", "Ann", "C1")
        );
        assert_eq!(chat("!шапка").expect("one word").reward_title, "шапка");
        assert!(
            chat("hello !hat").is_none(),
            "only a message that starts with it"
        );
        assert!(chat("!").is_none());
        assert!(chat("! hat").is_none());
    }

    #[test]
    fn sign_in_asks_only_for_what_the_rules_need() {
        let rule = |trigger: Trigger| Rule {
            trigger,
            ..serde_json::from_str(r#"{"reward":"x","effect":"spin","target":{"kind":"everyone"}}"#)
                .expect("a rule")
        };
        assert_eq!(scopes_for(&[rule(Trigger::Reward)]), POINTS_SCOPE);
        assert_eq!(
            scopes_for(&[
                rule(Trigger::Cheer { at_least: 1 }),
                rule(Trigger::Raid { at_least: 1 }),
                rule(Trigger::Follow)
            ]),
            "channel:read:redemptions bits:read moderator:read:followers"
        );
        let cheers = [rule(Trigger::Cheer { at_least: 100 })];
        assert!(
            needs_sign_in_again(&cheers, &[]),
            "an old sign-in has redemptions only"
        );
        assert!(!needs_sign_in_again(
            &cheers,
            &[POINTS_SCOPE.into(), "bits:read".into()]
        ));
        assert!(
            !needs_sign_in_again(&[rule(Trigger::Raid { at_least: 5 })], &[]),
            "raids need nothing"
        );
        assert_eq!(
            scopes_for(&[rule(Trigger::Command)]),
            "channel:read:redemptions user:read:chat"
        );
        assert_eq!(
            CHAT.condition("7"),
            json!({ "broadcaster_user_id": "7", "user_id": "7" })
        );
        assert_eq!(FOLLOW.condition("7")["moderator_user_id"], "7");
        assert_eq!(
            RAID.condition("7"),
            json!({ "to_broadcaster_user_id": "7" })
        );
    }
}
