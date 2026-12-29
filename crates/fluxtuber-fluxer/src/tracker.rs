//! Who is in which voice channel, and where the bot should be.
//!
//! Plain data and logic with no network, so every decision is tested on its own. The gateway
//! client feeds events in and sends the [`Action`]s that come out.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::protocol::{GuildCreate, VoiceState};

/// A join or leave that got no answer in this time is sent again.
pub const PENDING_TIMEOUT: Duration = Duration::from_secs(20);
/// After Fluxer refuses a join (no permission, full channel) the bot waits this long before
/// trying the same channel again, so it does not hammer the gateway.
pub const REFUSAL_PAUSE: Duration = Duration::from_secs(60);
/// At most this many people are listed on the control page.
pub const PEOPLE_LIMIT: usize = 200;

/// A guild voice channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    /// Guild (community) snowflake.
    pub guild_id: String,
    /// Voice channel snowflake.
    pub channel_id: String,
}

/// Something the bot should send to the gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Join a channel, or move the given connection there.
    Join {
        /// Where to go.
        place: Place,
        /// The bot's connection in the same guild, to move instead of opening a new one.
        connection_id: Option<String>,
    },
    /// Leave one connection.
    Leave {
        /// Guild of the connection.
        guild_id: String,
        /// The connection.
        connection_id: String,
    },
}

/// A community the bot is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Community {
    /// Snowflake.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// Someone in a voice channel the bot can see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Person {
    /// Fluxer user ID.
    pub fluxer_user_id: String,
    /// Name, when the gateway sent one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Where they are.
    pub place: Place,
    /// Channel name, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    /// Community name, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
    /// Muted on every connection in this channel, so nobody hears them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// Sound off on every connection in this channel.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deafened: bool,
    /// Profile picture path on the instance's media server, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

#[derive(Debug, Clone)]
struct Pending {
    since: Instant,
}

#[derive(Debug, Clone)]
struct Refusal {
    place: Place,
    code: String,
    at: Instant,
}

/// Voice states of every channel the bot can see, plus what the bot is doing about them.
#[derive(Debug, Default)]
pub struct Tracker {
    me: Option<String>,
    session_id: Option<String>,
    follow: Option<String>,
    guild_names: HashMap<String, String>,
    channel_names: HashMap<String, String>,
    /// Keyed by connection id, so one person with two connections counts twice.
    states: HashMap<String, VoiceState>,
    pending: Option<Pending>,
    refusal: Option<Refusal>,
}

fn place_of(state: &VoiceState) -> Option<Place> {
    Some(Place {
        guild_id: state.guild_id.clone()?,
        channel_id: state.channel_id.clone()?,
    })
}

fn state_key(state: &VoiceState) -> Option<String> {
    match (&state.connection_id, &state.user_id) {
        (Some(c), _) => Some(c.clone()),
        (None, Some(u)) => Some(format!("{}/{u}", state.guild_id.as_deref().unwrap_or("-"))),
        (None, None) => None,
    }
}

impl Tracker {
    /// An empty tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// A new session started (Ready): forget every voice state, they come again in Guild
    /// Create. The person to follow stays.
    pub fn new_session(&mut self, bot_user_id: &str, session_id: &str) {
        self.me = Some(bot_user_id.to_owned());
        self.session_id = Some(session_id.to_owned());
        self.guild_names.clear();
        self.channel_names.clear();
        self.states.clear();
        self.pending = None;
        self.refusal = None;
    }

    /// The streamer the bot follows into voice; `None` keeps the bot out of voice.
    pub fn set_follow(&mut self, fluxer_user_id: Option<String>) {
        if self.follow != fluxer_user_id {
            self.follow = fluxer_user_id;
            self.pending = None;
            self.refusal = None;
        }
    }

    /// The person the bot follows.
    pub fn follow(&self) -> Option<&str> {
        self.follow.as_deref()
    }

    /// The bot's own user ID, once Ready arrived.
    pub fn bot_user_id(&self) -> Option<&str> {
        self.me.as_deref()
    }

    /// A guild became available, or its full state came again: replace its voice states.
    pub fn guild(&mut self, guild: GuildCreate) {
        if guild.unavailable {
            return;
        }
        self.drop_guild_states(&guild.id);
        if let Some(name) = guild.properties.and_then(|p| p.name) {
            self.guild_names.insert(guild.id.clone(), name);
        }
        for channel in guild.channels {
            if let Some(name) = channel.name {
                self.channel_names.insert(channel.id, name);
            }
        }
        for mut state in guild.voice_states {
            state.guild_id.get_or_insert_with(|| guild.id.clone());
            self.voice_state(state);
        }
    }

    /// The bot lost a guild (left, kicked or outage).
    pub fn guild_gone(&mut self, guild_id: &str) {
        self.drop_guild_states(guild_id);
        self.guild_names.remove(guild_id);
    }

    fn drop_guild_states(&mut self, guild_id: &str) {
        self.states
            .retain(|_, s| s.guild_id.as_deref() != Some(guild_id));
    }

    /// One voice state changed.
    pub fn voice_state(&mut self, state: VoiceState) {
        let Some(key) = state_key(&state) else {
            return;
        };
        let is_me = state.user_id.is_some() && state.user_id == self.me;
        if let Some(old) = self.states.get(&key)
            && old.version > state.version
        {
            return;
        }
        if is_me {
            // Fluxer answered our join or leave.
            self.pending = None;
        }
        if state.channel_id.is_none() {
            self.states.remove(&key);
        } else {
            self.states.insert(key, state);
        }
    }

    /// Fluxer refused the last join with this code.
    pub fn refused(&mut self, code: &str, now: Instant) {
        self.pending = None;
        if let Some(place) = self.target() {
            self.refusal = Some(Refusal {
                place,
                code: code.to_owned(),
                at: now,
            });
        }
    }

    /// The last refusal code, while it still holds the bot back.
    pub fn refusal_code(&self, now: Instant) -> Option<&str> {
        self.refusal
            .as_ref()
            .filter(|r| now.duration_since(r.at) < REFUSAL_PAUSE)
            .map(|r| r.code.as_str())
    }

    /// Where the followed person is, in a guild voice channel. With several connections the
    /// newest state wins.
    pub fn target(&self) -> Option<Place> {
        let follow = self.follow.as_deref()?;
        self.states
            .values()
            .filter(|s| s.user_id.as_deref() == Some(follow))
            .filter_map(|s| place_of(s).map(|p| (s.version, p)))
            .max_by_key(|(version, _)| *version)
            .map(|(_, place)| place)
    }

    /// The bot's own connections in this session, as (place, connection id).
    fn bot_connections(&self) -> Vec<(Place, String)> {
        let Some(me) = self.me.as_deref() else {
            return Vec::new();
        };
        let mut found: Vec<(Place, String)> = self
            .states
            .values()
            .filter(|s| s.user_id.as_deref() == Some(me))
            .filter(|s| s.session_id.is_none() || s.session_id == self.session_id)
            .filter_map(|s| Some((place_of(s)?, s.connection_id.clone()?)))
            .collect();
        found.sort_by(|a, b| a.1.cmp(&b.1));
        found
    }

    /// The channel the bot is in, with the connection id.
    pub fn bot_place(&self) -> Option<(Place, String)> {
        self.bot_connections().into_iter().next()
    }

    /// The next thing to send, if any. Call after every event and on a timer.
    pub fn next_action(&mut self, now: Instant) -> Option<Action> {
        if let Some(pending) = &self.pending {
            if now.duration_since(pending.since) < PENDING_TIMEOUT {
                return None;
            }
            self.pending = None;
        }
        let target = self.target();
        let mine = self.bot_connections();
        let action = self.decide(target, &mine, now)?;
        self.pending = Some(Pending { since: now });
        Some(action)
    }

    fn decide(
        &self,
        target: Option<Place>,
        mine: &[(Place, String)],
        now: Instant,
    ) -> Option<Action> {
        // Extra connections (left over after a crash) go first.
        let keep = target
            .as_ref()
            .and_then(|t| mine.iter().position(|(p, _)| p == t))
            .unwrap_or(0);
        if let Some((place, connection_id)) = mine
            .iter()
            .enumerate()
            .find(|(i, _)| *i != keep)
            .map(|(_, m)| m)
        {
            return Some(Action::Leave {
                guild_id: place.guild_id.clone(),
                connection_id: connection_id.clone(),
            });
        }
        let current = mine.first();
        match (target, current) {
            (Some(t), Some((p, _))) if t == *p => None,
            (Some(t), current) => {
                if self
                    .refusal
                    .as_ref()
                    .is_some_and(|r| r.place == t && now.duration_since(r.at) < REFUSAL_PAUSE)
                {
                    return None;
                }
                match current {
                    Some((p, connection_id)) if p.guild_id == t.guild_id => Some(Action::Join {
                        place: t,
                        connection_id: Some(connection_id.clone()),
                    }),
                    Some((p, connection_id)) => Some(Action::Leave {
                        guild_id: p.guild_id.clone(),
                        connection_id: connection_id.clone(),
                    }),
                    None => Some(Action::Join {
                        place: t,
                        connection_id: None,
                    }),
                }
            }
            (None, Some((p, connection_id))) => Some(Action::Leave {
                guild_id: p.guild_id.clone(),
                connection_id: connection_id.clone(),
            }),
            (None, None) => None,
        }
    }

    /// The communities the bot is in whose name came, sorted by name.
    pub fn communities(&self) -> Vec<Community> {
        let mut all: Vec<Community> = self
            .guild_names
            .iter()
            .map(|(id, name)| Community {
                id: id.clone(),
                name: name.clone(),
            })
            .collect();
        all.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        all
    }

    /// Everyone in voice the bot can see, without the bot, one line per person and channel,
    /// sorted by community, channel and name.
    pub fn people(&self) -> Vec<Person> {
        let mut unique: BTreeMap<(String, String, String), Person> = BTreeMap::new();
        for state in self.states.values() {
            let (Some(place), Some(user)) = (place_of(state), state.user_id.clone()) else {
                continue;
            };
            if Some(&user) == self.me.as_ref() {
                continue;
            }
            let name = state.member.as_ref().and_then(|m| m.display_name());
            let key = (
                place.guild_id.clone(),
                place.channel_id.clone(),
                user.clone(),
            );
            let entry = unique.entry(key).or_insert_with(|| Person {
                fluxer_user_id: user,
                name: None,
                channel_name: self.channel_names.get(&place.channel_id).cloned(),
                guild_name: self.guild_names.get(&place.guild_id).cloned(),
                place,
                muted: true,
                deafened: true,
                picture: None,
            });
            if entry.name.is_none() {
                entry.name = name;
            }
            if entry.picture.is_none() {
                entry.picture = state.picture_path();
            }
            // With two connections in one channel, one that can talk is enough to be heard.
            entry.muted &= state.is_muted();
            entry.deafened &= state.is_deafened();
        }
        let mut people: Vec<Person> = unique.into_values().collect();
        people.sort_by(|a, b| {
            (&a.guild_name, &a.channel_name, &a.name, &a.fluxer_user_id).cmp(&(
                &b.guild_name,
                &b.channel_name,
                &b.name,
                &b.fluxer_user_id,
            ))
        });
        people.truncate(PEOPLE_LIMIT);
        people
    }

    /// Name of a channel, when known.
    pub fn channel_name(&self, channel_id: &str) -> Option<&str> {
        self.channel_names.get(channel_id).map(String::as_str)
    }
}

#[cfg(test)]
mod tests;
