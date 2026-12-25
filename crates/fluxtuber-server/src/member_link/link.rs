//! The address of a friend's room, from what the streamer pasted.

use reqwest::Url;

/// A friend's public door, and the invite when the link carried one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Scheme, host and port, with no slash at the end.
    pub base: String,
    pub invite: Option<String>,
}

/// Plain HTTP only to this computer, for trying things out; a real room is always HTTPS.
fn loopback(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

impl Link {
    /// Takes an invite link (`https://host/join/TOKEN`), the guest page or the bare address.
    pub fn parse(text: &str) -> Option<Self> {
        Self::parse_at(text, "/join/")
    }

    /// Like [`Link::parse`], with the token after `prefix` in the path, like `/fed/invite/`.
    pub fn parse_at(text: &str, prefix: &str) -> Option<Self> {
        let text = text.trim();
        let with_scheme = if text.contains("://") {
            text.to_owned()
        } else {
            format!("https://{text}")
        };
        let url = Url::parse(&with_scheme).ok()?;
        let secure = url.scheme() == "https" || (url.scheme() == "http" && loopback(&url));
        if !secure || url.host_str().is_none() || !url.username().is_empty() {
            return None;
        }
        let invite = match url.path().strip_prefix(prefix) {
            Some(token) if valid_invite(token) => Some(token.to_owned()),
            Some(_) => return None,
            None => None,
        };
        let base = url.origin().ascii_serialization();
        Some(Self { base, invite })
    }

    /// The door's microphone socket.
    pub fn socket(base: &str) -> String {
        Self::socket_at(base, "/guest/ws")
    }

    /// The WebSocket address of `path` on the door at `base`.
    pub fn socket_at(base: &str, path: &str) -> String {
        let rest = base
            .strip_prefix("https://")
            .map(|r| format!("wss://{r}"))
            .or_else(|| base.strip_prefix("http://").map(|r| format!("ws://{r}")));
        format!("{}{path}", rest.unwrap_or_default())
    }
}

fn valid_invite(token: &str) -> bool {
    (8..=100).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_read_as_people_paste_them() {
        let invite = Link::parse(" https://tuber.example/join/abcDEF123_- ").expect("invite");
        assert_eq!(invite.base, "https://tuber.example");
        assert_eq!(invite.invite.as_deref(), Some("abcDEF123_-"));
        let bare = Link::parse("tuber.example:8443").expect("bare");
        assert_eq!(bare.base, "https://tuber.example:8443");
        assert_eq!(bare.invite, None);
        assert_eq!(
            Link::parse("https://tuber.example/guest?pair=x").map(|l| l.base),
            Some("https://tuber.example".into())
        );
        assert!(
            Link::parse("http://tuber.example").is_none(),
            "only HTTPS out there"
        );
        assert!(Link::parse("http://127.0.0.1:7996").is_some());
        assert!(Link::parse("https://tuber.example/join/bad%2Ftoken").is_none());
        assert!(Link::parse("https://me:pw@tuber.example").is_none());
        assert!(Link::parse("").is_none());
        assert_eq!(
            Link::socket("https://t.example"),
            "wss://t.example/guest/ws"
        );
        assert_eq!(
            Link::socket("http://127.0.0.1:1"),
            "ws://127.0.0.1:1/guest/ws"
        );
    }
}
