//! Who a person is across Fluxer instances.
//!
//! Fluxer's snowflake IDs are unique only on the instance that issued them (Fluxer docs,
//! "Snowflakes", 2026-12-17), and anyone can run an instance on their own domain. So a person
//! is written as `<snowflake>@<instance host>`, for example `123456789@chat.example.org`.
//!
//! A bare `<snowflake>` means "on the home instance": the one the bot in `fluxer.json` uses.
//! Every ID FluxTuber stored before this file existed is bare and keeps its meaning, so old
//! data needs no migration. IDs from any other instance always carry their host.

use std::fmt;

/// Longest snowflake in decimal digits (`u64::MAX` has 20).
const MAX_SNOWFLAKE_DIGITS: usize = 20;
/// Longest host name, by the DNS rules.
const MAX_HOST_LEN: usize = 253;
/// Longest single label of a host name.
const MAX_LABEL_LEN: usize = 63;

/// A Fluxer user on a known or the home instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PersonId {
    user: String,
    instance: Option<String>,
}

impl PersonId {
    /// Reads `123` or `123@Chat.Example.org:8443`. Hosts are lowercased; nothing else changes.
    pub fn parse(text: &str) -> Option<Self> {
        let (user, instance) = match text.split_once('@') {
            Some((user, host)) => (user, Some(clean_host(host)?)),
            None => (text, None),
        };
        valid_snowflake(user).then(|| Self {
            user: user.to_owned(),
            instance,
        })
    }

    /// The snowflake as the instance writes it.
    pub fn user(&self) -> &str {
        &self.user
    }

    /// The instance host, or `None` for the home instance.
    pub fn instance(&self) -> Option<&str> {
        self.instance.as_deref()
    }

    /// True when this person is on the home instance, whose host is `home_host`.
    pub fn is_on(&self, home_host: &str) -> bool {
        self.instance.as_deref().is_none_or(|h| h == home_host)
    }

    /// The short form for a person on the home instance, the full form otherwise. This is how
    /// IDs are stored, so the same person always has the same key.
    pub fn stored(&self, home_host: &str) -> String {
        if self.is_on(home_host) {
            self.user.clone()
        } else {
            self.to_string()
        }
    }
}

impl fmt::Display for PersonId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.instance {
            Some(host) => write!(f, "{}@{host}", self.user),
            None => f.write_str(&self.user),
        }
    }
}

/// Rewrites a stored ID after the home instance moved from `old_host` to `new_host`: a bare ID
/// meant the old home, so it gets the old host; an ID on the new home loses its host. IDs that
/// are not valid come back unchanged.
pub fn rehome(id: &str, old_host: &str, new_host: &str) -> String {
    match PersonId::parse(id) {
        Some(mut p) => {
            p.instance.get_or_insert_with(|| old_host.to_owned());
            p.stored(new_host)
        }
        None => id.to_owned(),
    }
}

/// True for an ID already in the stored form: a valid ID whose host is lowercase.
pub fn is_stored_form(text: &str) -> bool {
    PersonId::parse(text).is_some_and(|p| p.to_string() == text)
}

/// The host part of an instance base URL (`https://Chat.Example.org:8443/x` gives
/// `chat.example.org:8443`), or `None` when it is not a usable host.
pub fn host_of(base_url: &str) -> Option<String> {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next()?;
    clean_host(authority)
}

fn valid_snowflake(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_SNOWFLAKE_DIGITS
        && text.bytes().all(|b| b.is_ascii_digit())
        && text.parse::<u64>().is_ok()
}

/// Lowercases `host[:port]` and checks it is a DNS name with an optional port.
fn clean_host(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let (name, port) = match lower.rsplit_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (lower.as_str(), None),
    };
    if let Some(port) = port
        && !matches!(port.parse::<u16>(), Ok(p) if p > 0 && !port.starts_with('0'))
    {
        return None;
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= MAX_LABEL_LEN
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    (name.len() <= MAX_HOST_LEN && name.split('.').all(label_ok)).then_some(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_ids_stay_as_they_were() {
        let p = PersonId::parse("1234567890123456789").expect("valid");
        assert_eq!(p.instance(), None);
        assert_eq!(p.to_string(), "1234567890123456789");
        assert!(p.is_on("fluxer.app"));
        assert!(is_stored_form("1"));
    }

    #[test]
    fn qualified_ids_name_their_instance() {
        let p = PersonId::parse("42@Chat.Example.org:8443").expect("valid");
        assert_eq!(p.user(), "42");
        assert_eq!(p.instance(), Some("chat.example.org:8443"));
        assert_eq!(p.to_string(), "42@chat.example.org:8443");
        assert!(!p.is_on("fluxer.app"));
        assert_eq!(p.stored("fluxer.app"), "42@chat.example.org:8443");
        assert_eq!(p.stored("chat.example.org:8443"), "42");
        assert!(!is_stored_form("42@Chat.Example.org"));
        assert!(is_stored_form("42@localhost"));
    }

    #[test]
    fn rejects_what_is_not_an_id() {
        for bad in [
            "",
            "12a",
            "99999999999999999999",
            "@x.org",
            "1@",
            "1@-x.org",
            "1@x..org",
            "1@x.org:0",
            "1@x.org:99999",
            "1@x.org:080",
            "1@x_y.org",
            "1@x.org/path",
            "1@a@b",
        ] {
            assert!(PersonId::parse(bad).is_none(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn moving_home_keeps_everyone_pointing_at_the_same_person() {
        assert_eq!(
            rehome("1", "fluxer.app", "chat.example.org"),
            "1@fluxer.app"
        );
        assert_eq!(
            rehome("2@chat.example.org", "fluxer.app", "chat.example.org"),
            "2"
        );
        assert_eq!(
            rehome("3@third.org", "fluxer.app", "chat.example.org"),
            "3@third.org"
        );
        assert_eq!(rehome("not an id", "a.org", "b.org"), "not an id");
    }

    #[test]
    fn hosts_come_from_base_urls() {
        assert_eq!(host_of("https://fluxer.app").as_deref(), Some("fluxer.app"));
        assert_eq!(
            host_of("https://Chat.Example.org:8443/fluxer/").as_deref(),
            Some("chat.example.org:8443")
        );
        assert_eq!(host_of("https://user@x.org").as_deref(), None);
    }
}
