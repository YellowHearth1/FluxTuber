use super::*;

const BOT: &str = "900";
const STREAMER: &str = "100";

fn state(user: &str, conn: &str, guild: &str, channel: Option<&str>, version: u64) -> VoiceState {
    VoiceState {
        guild_id: Some(guild.into()),
        channel_id: channel.map(Into::into),
        user_id: Some(user.into()),
        connection_id: Some(conn.into()),
        session_id: Some(if user == BOT { "s1" } else { "x" }.into()),
        version,
        ..VoiceState::default()
    }
}

fn ready() -> Tracker {
    let mut t = Tracker::new();
    t.new_session(BOT, "s1");
    t.set_follow(Some(STREAMER.into()));
    t
}

fn place(g: &str, c: &str) -> Place {
    Place {
        guild_id: g.into(),
        channel_id: c.into(),
    }
}

#[test]
fn follows_the_streamer_in_and_out() {
    let now = Instant::now();
    let mut t = ready();
    assert_eq!(t.next_action(now), None);
    t.voice_state(state(STREAMER, "a", "1", Some("10"), 1));
    assert_eq!(
        t.next_action(now),
        Some(Action::Join {
            place: place("1", "10"),
            connection_id: None
        })
    );
    // Waiting for the answer: nothing is sent twice.
    assert_eq!(t.next_action(now), None);
    t.voice_state(state(BOT, "b", "1", Some("10"), 1));
    assert_eq!(t.next_action(now), None);
    assert_eq!(t.bot_place(), Some((place("1", "10"), "b".into())));
    // The streamer moves: the bot moves its own connection.
    t.voice_state(state(STREAMER, "a", "1", Some("11"), 2));
    assert_eq!(
        t.next_action(now),
        Some(Action::Join {
            place: place("1", "11"),
            connection_id: Some("b".into())
        })
    );
    t.voice_state(state(BOT, "b", "1", Some("11"), 2));
    // The streamer leaves: so does the bot.
    t.voice_state(state(STREAMER, "a", "1", None, 3));
    assert_eq!(
        t.next_action(now),
        Some(Action::Leave {
            guild_id: "1".into(),
            connection_id: "b".into()
        })
    );
}

#[test]
fn other_guild_is_left_before_joining() {
    let now = Instant::now();
    let mut t = ready();
    t.voice_state(state(BOT, "b", "1", Some("10"), 1));
    t.voice_state(state(STREAMER, "a", "2", Some("20"), 1));
    assert_eq!(
        t.next_action(now),
        Some(Action::Leave {
            guild_id: "1".into(),
            connection_id: "b".into()
        })
    );
    t.voice_state(state(BOT, "b", "1", None, 2));
    assert_eq!(
        t.next_action(now),
        Some(Action::Join {
            place: place("2", "20"),
            connection_id: None
        })
    );
}

#[test]
fn unanswered_join_is_sent_again_and_refusal_pauses() {
    let now = Instant::now();
    let mut t = ready();
    t.voice_state(state(STREAMER, "a", "1", Some("10"), 1));
    assert!(t.next_action(now).is_some());
    assert!(t.next_action(now + PENDING_TIMEOUT).is_some());
    t.refused("VOICE_PERMISSION_DENIED", now);
    assert_eq!(t.refusal_code(now), Some("VOICE_PERMISSION_DENIED"));
    assert_eq!(t.next_action(now + Duration::from_secs(1)), None);
    assert!(t.next_action(now + REFUSAL_PAUSE).is_some());
}

#[test]
fn old_states_and_other_sessions_are_ignored() {
    let now = Instant::now();
    let mut t = ready();
    t.voice_state(state(STREAMER, "a", "1", Some("11"), 5));
    t.voice_state(state(STREAMER, "a", "1", Some("10"), 4));
    assert_eq!(t.target(), Some(place("1", "11")));
    // A connection the bot had in an earlier session is not ours to move.
    let mut stale = state(BOT, "old", "1", Some("11"), 1);
    stale.session_id = Some("s0".into());
    t.voice_state(stale);
    assert_eq!(t.bot_place(), None);
    assert!(matches!(t.next_action(now), Some(Action::Join { .. })));
}

#[test]
fn muted_and_deafened_people_are_marked() {
    let mut t = ready();
    let mut muted = state("200", "m", "1", Some("10"), 1);
    muted.self_mute = true;
    let mut deaf = state("300", "d", "1", Some("10"), 1);
    deaf.deaf = true;
    t.voice_state(muted);
    t.voice_state(deaf);
    let people = t.people();
    let by_id = |id: &str| {
        people
            .iter()
            .find(|p| p.fluxer_user_id == id)
            .expect("person")
    };
    assert!(by_id("200").muted && !by_id("200").deafened);
    assert!(by_id("300").muted && by_id("300").deafened);
}

#[test]
fn people_lists_names_without_the_bot() {
    let mut t = ready();
    let guild: GuildCreate = serde_json::from_value(serde_json::json!({
        "id": "1",
        "properties": {"name": "Кухня"},
        "channels": [{"id": "10", "name": "Голос"}],
        "voice_states": [
            {"channel_id": "10", "user_id": "100", "connection_id": "a", "version": 1,
             "member": {"nick": "Сирник", "user": {"id": "100"}}},
            {"channel_id": "10", "user_id": "100", "connection_id": "a2", "version": 1,
             "self_mute": true},
            {"channel_id": "10", "user_id": "900", "connection_id": "b", "session_id": "s1",
             "version": 1}
        ]
    }))
    .expect("guild");
    t.guild(guild);
    let people = t.people();
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].name.as_deref(), Some("Сирник"));
    assert_eq!(people[0].channel_name.as_deref(), Some("Голос"));
    assert_eq!(people[0].guild_name.as_deref(), Some("Кухня"));
    assert_eq!(t.bot_place(), Some((place("1", "10"), "b".into())));
    assert!(!people[0].muted, "one of the two connections can talk");
    // A fresh Guild Create replaces the guild's voice states.
    t.guild(GuildCreate {
        id: "1".into(),
        ..GuildCreate::default()
    });
    assert!(t.people().is_empty());
}
