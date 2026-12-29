//! Who may come into the host's room (docs/instance-voice/DESIGN.md §5): invites, people waiting
//! to be let in, members, bans and sign-in sessions. Plain data with the rules on it; the server
//! keeps it in `room.json`, makes the random tokens and passes the time in.
//!
//! Invite and session tokens are kept only as their SHA-256, and compared in constant time.

use serde::{Deserialize, Serialize};

use crate::sha256::sha256_hex;

/// Most people waiting at once; more sign-ins are refused until the host answers.
pub const MAX_WAITING: usize = 20;
/// How long someone waits before their request goes away, in seconds.
pub const WAIT_SECS: u64 = 24 * 3600;
/// How long a sign-in lasts without being used, in seconds; each use starts it again.
pub const SESSION_SECS: u64 = 30 * 24 * 3600;
/// A session's end moves at most this often, in seconds.
pub const TOUCH_SECS: u64 = 3600;
/// Most sessions one person keeps (browsers and phones); the oldest goes first.
pub const MAX_SESSIONS: usize = 5;
/// Most invites kept, used up and expired ones included until they are cleaned away.
pub const MAX_INVITES: usize = 50;
/// Longest invite label, in characters.
pub const MAX_LABEL: usize = 60;

/// A person as Fluxer names them: `id@host`, the account on one Fluxer instance.
pub type PersonId = String;

/// What a Fluxer sign-in tells about the person; nothing else is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// `id@host`.
    pub person: PersonId,
    /// The account name.
    pub username: String,
    /// The display name, if the person set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_name: Option<String>,
    /// The Fluxer profile picture's hash, for the picture shown before an avatar is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

impl Profile {
    /// The name to show: the display name, else the account name.
    pub fn name(&self) -> &str {
        self.global_name.as_deref().unwrap_or(&self.username)
    }
}

/// An invite link the host made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    /// Short id for the host's list; not the secret.
    pub id: String,
    /// What the host wrote, like «Для Петра».
    pub label: String,
    /// SHA-256 of the token, as hex.
    pub token_hash: String,
    /// Sign-ins left; `None` for no limit.
    pub uses_left: Option<u32>,
    /// When it stops working, in Unix seconds; `None` for never.
    pub expires_at: Option<u64>,
    /// People who sign in through it come in without waiting for the host.
    #[serde(default)]
    pub auto_approve: bool,
    /// When it was made.
    pub created_at: u64,
    /// How many sign-ins it took so far.
    #[serde(default)]
    pub used: u32,
    /// Taken back by the host.
    #[serde(default)]
    pub revoked: bool,
}

impl Invite {
    /// Whether a new sign-in may still use it.
    pub fn open(&self, now: u64) -> bool {
        !self.revoked && self.uses_left != Some(0) && self.expires_at.is_none_or(|end| now < end)
    }
}

/// Someone who signed in and waits for the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    #[serde(flatten)]
    pub profile: Profile,
    /// The invite they came through.
    pub invite: String,
    /// When they asked.
    pub at: u64,
}

/// Someone the host let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    #[serde(flatten)]
    pub profile: Profile,
    /// The invite they came through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
    /// When they came in.
    pub joined_at: u64,
    /// The avatar they sent, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<crate::avatar::GuestAvatar>,
    /// They may be shown in rooms linked with this one (DESIGN.md §7.4); on unless they said
    /// no on their page.
    #[serde(default = "yes")]
    pub share_linked: bool,
}

/// Someone the host keeps out, whatever invite they bring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ban {
    pub person: PersonId,
    /// Their name when they were banned, for the host's list.
    pub name: String,
    pub at: u64,
}

/// A browser that signed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// SHA-256 of the session token, as hex.
    pub hash: String,
    pub person: PersonId,
    /// When it ends unless it is used again.
    pub expires_at: u64,
}

/// The host's choices for the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// A guest's new or changed avatar waits for the host before it shows.
    #[serde(default = "yes")]
    pub review_avatars: bool,
    /// Most members at once.
    #[serde(default = "max_members")]
    pub max_members: usize,
    /// Members may talk through their own microphone on the guest page.
    #[serde(default = "yes")]
    pub guest_mics: bool,
    /// What other hosts see this room called in a collab; the public address when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The public door's page for everyone, `/join`.
    #[serde(default, skip_serializing_if = "DoorMode::is_off")]
    pub door: DoorMode,
}

/// Whether the room has a page anyone may sign in on, and what happens to who does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorMode {
    /// No such page: only people with an invite link come in.
    #[default]
    Off,
    /// People who sign in there wait for the host.
    Moderated,
    /// People who sign in there come straight in.
    Open,
}

impl DoorMode {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

fn yes() -> bool {
    true
}

fn max_members() -> usize {
    25
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            review_avatars: true,
            max_members: max_members(),
            guest_mics: true,
            name: String::new(),
            door: DoorMode::Off,
        }
    }
}

/// Everything the room remembers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub invites: Vec<Invite>,
    #[serde(default)]
    pub requests: Vec<Request>,
    #[serde(default)]
    pub members: Vec<Member>,
    #[serde(default)]
    pub bans: Vec<Ban>,
    #[serde(default)]
    pub sessions: Vec<Session>,
    /// Guests' own FluxTuber programs that talk for them (`devices.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<crate::devices::Device>,
    /// Collab invites this host made for other hosts (`collab.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collab_invites: Vec<crate::collab::CollabInvite>,
    /// Other FluxTubers linked with this one, or asking to be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<crate::collab::Linked>,
    /// The host's own people on the stream list shown in linked rooms, by Fluxer ID as the
    /// list writes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<String>,
}

/// Why an invite does not let anyone in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// No such invite, or it was taken back.
    Unknown,
    /// Past its time.
    Expired,
    /// All its sign-ins were used.
    UsedUp,
    /// The host keeps this person out.
    Banned,
    /// Too many people wait already.
    TooManyWaiting,
    /// The room is full.
    Full,
}

/// Where a person stands in the room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Member,
    Waiting,
    Banned,
    /// Not in the room: never came, sent away or left.
    Outside,
}

/// Constant-time comparison of two hashes.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The hash a token is kept as.
pub fn token_hash(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

/// What the host chooses for a new invite.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewInvite {
    /// Short id for the host's list.
    pub id: String,
    /// What the host wrote; trimmed to [`MAX_LABEL`] characters.
    pub label: String,
    /// Sign-ins it allows; `None` for no limit.
    pub uses: Option<u32>,
    /// How long it works, in seconds; `None` for ever.
    pub lasts: Option<u64>,
    /// People come in without waiting for the host.
    pub auto_approve: bool,
}

impl Room {
    /// Makes an invite for `token` (made by the caller from random bytes) and keeps only its hash.
    /// Old invites that can no longer be used are cleaned away first.
    pub fn add_invite(&mut self, token: &str, new: NewInvite, now: u64) -> Result<&Invite, String> {
        let NewInvite {
            id,
            label,
            uses,
            lasts,
            auto_approve,
        } = new;
        self.expire(now);
        if self.invites.len() >= MAX_INVITES {
            self.invites.retain(|i| i.open(now));
        }
        if self.invites.len() >= MAX_INVITES {
            return Err(format!("at most {MAX_INVITES} invites"));
        }
        let label: String = label.trim().chars().take(MAX_LABEL).collect();
        self.invites.push(Invite {
            id,
            label,
            token_hash: token_hash(token),
            uses_left: uses,
            expires_at: lasts.map(|s| now.saturating_add(s)),
            auto_approve,
            created_at: now,
            used: 0,
            revoked: false,
        });
        Ok(self.invites.last().expect("just pushed"))
    }

    /// Takes an invite back. Returns false when there is none with this id.
    pub fn revoke_invite(&mut self, id: &str) -> bool {
        match self.invites.iter_mut().find(|i| i.id == id) {
            Some(i) => {
                i.revoked = true;
                true
            }
            None => false,
        }
    }

    /// The invite this token belongs to, if any, also one that can no longer be used.
    fn invite_for(&self, token: &str) -> Option<usize> {
        let hash = token_hash(token);
        // Every invite is compared, so how long this takes does not tell which one matched.
        let mut found = None;
        for (i, invite) in self.invites.iter().enumerate() {
            if same(&invite.token_hash, &hash) {
                found = Some(i);
            }
        }
        found
    }

    /// Whether a token opens an invite now, before the sign-in: the join page says so.
    pub fn check_invite(&self, token: &str, now: u64) -> Result<&Invite, Refused> {
        let invite = &self.invites[self.invite_for(token).ok_or(Refused::Unknown)?];
        if invite.revoked {
            Err(Refused::Unknown)
        } else if invite.expires_at.is_some_and(|end| now >= end) {
            Err(Refused::Expired)
        } else if invite.uses_left == Some(0) {
            Err(Refused::UsedUp)
        } else {
            Ok(invite)
        }
    }

    /// Where this person stands.
    pub fn standing(&self, person: &str) -> Standing {
        if self.bans.iter().any(|b| b.person == person) {
            Standing::Banned
        } else if self.members.iter().any(|m| m.profile.person == person) {
            Standing::Member
        } else if self.requests.iter().any(|r| r.profile.person == person) {
            Standing::Waiting
        } else {
            Standing::Outside
        }
    }

    /// Someone signed in with Fluxer through an invite. A member stays a member; anyone else
    /// uses one sign-in of the invite and either comes in (an invite that lets people in by
    /// itself) or waits for the host. Banned people are refused before the invite is used.
    pub fn sign_in(
        &mut self,
        token: &str,
        profile: Profile,
        now: u64,
    ) -> Result<Standing, Refused> {
        self.expire(now);
        match self.standing(&profile.person) {
            Standing::Banned => return Err(Refused::Banned),
            Standing::Member => return Ok(Standing::Member),
            Standing::Waiting => return Ok(Standing::Waiting),
            Standing::Outside => {}
        }
        let at = self.invite_for(token).ok_or(Refused::Unknown)?;
        self.check_invite(token, now)?;
        let auto = self.invites[at].auto_approve;
        if auto && self.members.len() >= self.settings.max_members {
            return Err(Refused::Full);
        }
        if !auto && self.requests.len() >= MAX_WAITING {
            return Err(Refused::TooManyWaiting);
        }
        let invite = &mut self.invites[at];
        invite.used += 1;
        if let Some(left) = invite.uses_left.as_mut() {
            *left -= 1;
        }
        let invite = invite.id.clone();
        if auto {
            self.members.push(Member {
                profile,
                invite: Some(invite),
                joined_at: now,
                avatar: None,
                share_linked: true,
            });
            Ok(Standing::Member)
        } else {
            self.requests.push(Request {
                profile,
                invite,
                at: now,
            });
            Ok(Standing::Waiting)
        }
    }

    /// The host lets a waiting person in.
    pub fn approve(&mut self, person: &str, now: u64) -> Result<(), Refused> {
        let at = self
            .requests
            .iter()
            .position(|r| r.profile.person == person)
            .ok_or(Refused::Unknown)?;
        if self.members.len() >= self.settings.max_members {
            return Err(Refused::Full);
        }
        let request = self.requests.remove(at);
        self.members.push(Member {
            profile: request.profile,
            invite: Some(request.invite),
            joined_at: now,
            avatar: None,
            share_linked: true,
        });
        Ok(())
    }

    /// The host sends a waiting person away; they may try again with an invite. Their
    /// sessions end.
    pub fn deny(&mut self, person: &str) -> bool {
        let before = self.requests.len();
        self.requests.retain(|r| r.profile.person != person);
        self.end_sessions_of(person);
        self.requests.len() != before
    }

    /// Takes a member out of the room and ends their sessions.
    pub fn kick(&mut self, person: &str) -> bool {
        let before = self.members.len();
        self.members.retain(|m| m.profile.person != person);
        self.end_sessions_of(person);
        self.members.len() != before
    }

    /// Keeps a person out for good, whether they wait, are in, or have not come yet.
    pub fn ban(&mut self, person: &str, name: &str, now: u64) {
        self.requests.retain(|r| r.profile.person != person);
        self.members.retain(|m| m.profile.person != person);
        self.end_sessions_of(person);
        if self.standing(person) != Standing::Banned {
            self.bans.push(Ban {
                person: person.to_owned(),
                name: name.chars().take(100).collect(),
                at: now,
            });
        }
    }

    /// Lets a banned person try again.
    pub fn unban(&mut self, person: &str) -> bool {
        let before = self.bans.len();
        self.bans.retain(|b| b.person != person);
        self.bans.len() != before
    }

    /// A person leaves on their own: out of the room, sessions ended.
    pub fn leave(&mut self, person: &str) {
        self.requests.retain(|r| r.profile.person != person);
        self.members.retain(|m| m.profile.person != person);
        self.end_sessions_of(person);
    }

    /// Keeps a new session for `token` (made by the caller from random bytes); the person's
    /// oldest goes when they have too many.
    pub fn add_session(&mut self, token: &str, person: &str, now: u64) {
        let mine = self.sessions.iter().filter(|s| s.person == person).count();
        if mine >= MAX_SESSIONS
            && let Some(oldest) = self
                .sessions
                .iter()
                .enumerate()
                .filter(|(_, s)| s.person == person)
                .min_by_key(|(_, s)| s.expires_at)
                .map(|(i, _)| i)
        {
            self.sessions.remove(oldest);
        }
        self.sessions.push(Session {
            hash: token_hash(token),
            person: person.to_owned(),
            expires_at: now.saturating_add(SESSION_SECS),
        });
    }

    /// The person a session token belongs to, if it is still good; using it makes it last
    /// another [`SESSION_SECS`]. A banned person's sessions never count.
    pub fn session(&mut self, token: &str, now: u64) -> Option<PersonId> {
        self.use_session(token, now).0
    }

    /// Like [`Room::session`], and says whether the session's end moved, which happens at most
    /// once every [`TOUCH_SECS`], so that a page asking often does not rewrite the room file
    /// each time.
    pub fn use_session(&mut self, token: &str, now: u64) -> (Option<PersonId>, bool) {
        let hash = token_hash(token);
        let mut found = None;
        for (i, s) in self.sessions.iter().enumerate() {
            if same(&s.hash, &hash) && now < s.expires_at {
                found = Some(i);
            }
        }
        let Some(at) = found else {
            return (None, false);
        };
        let session = &mut self.sessions[at];
        let end = now.saturating_add(SESSION_SECS);
        let touched = end.saturating_sub(session.expires_at) >= TOUCH_SECS;
        if touched {
            session.expires_at = end;
        }
        let person = session.person.clone();
        let person = (self.standing(&person) != Standing::Banned).then_some(person);
        (person, touched)
    }

    /// Ends one session, for signing out.
    pub fn end_session(&mut self, token: &str) {
        let hash = token_hash(token);
        self.sessions.retain(|s| !same(&s.hash, &hash));
    }

    fn end_sessions_of(&mut self, person: &str) {
        self.sessions.retain(|s| s.person != person);
        self.devices.retain(|d| d.person != person);
    }

    /// Drops what has run out: old requests and sessions, and invites that can no longer be
    /// used, a week after they were made or ran out (the host's list shows them until then).
    pub fn expire(&mut self, now: u64) {
        const WEEK: u64 = 7 * 24 * 3600;
        self.requests
            .retain(|r| now < r.at.saturating_add(WAIT_SECS));
        self.sessions.retain(|s| now < s.expires_at);
        self.invites.retain(|i| {
            let since = i.created_at.max(i.expires_at.unwrap_or(0));
            i.open(now) || now < since.saturating_add(WEEK)
        });
    }

    /// A member's profile, if they are in.
    pub fn member(&self, person: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.profile.person == person)
    }

    /// The profile a person signed in with, while they wait or are in.
    pub fn profile(&self, person: &str) -> Option<&Profile> {
        self.member(person).map(|m| &m.profile).or_else(|| {
            self.requests
                .iter()
                .find(|r| r.profile.person == person)
                .map(|r| &r.profile)
        })
    }
}

#[cfg(test)]
mod tests;
