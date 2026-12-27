//! A collab link that needs no domain (docs/instance-voice/CONNECTIVITY.md §4): `ftj1.` and a
//! small JSON object in base64url, with the room's key, the invite token and where to find the
//! room by its direct-connection key. Plain data and checks, no I/O.
//!
//! The link is not signed, on purpose (§4.2): someone who swaps the link swaps a signature with
//! it. What protects the host who pastes it is the fingerprint shown before linking, and on the
//! connection itself the room's signature over its direct-connection key
//! ([`crate::fed::check_bind`]).

use serde::{Deserialize, Serialize};

use crate::b64;
use crate::collab::clean_name;

/// What every such link starts with.
pub const PREFIX: &str = "ftj1.";
/// Longest link taken, so a pasted text can not be large.
pub const MAX_LEN: usize = 2048;
/// Most direct addresses one link carries.
pub const MAX_ADDRS: usize = 8;
/// Longest address, `name:port` included.
const MAX_ADDR: usize = 100;
const MAX_URL: usize = 200;

/// Where a room is found by its direct-connection key: the key, a relay that passes the
/// connection on when no direct way works, and addresses to try directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pAddr {
    /// The direct-connection key, 64 hex digits.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    /// `IP:port` or `name:port`; a name is looked up before dialling, so a changing home
    /// address with a dynamic DNS name keeps working.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addrs: Vec<String>,
}

impl P2pAddr {
    /// The key's 32 bytes; `None` when it is not 64 hex digits.
    pub fn id_bytes(&self) -> Option<[u8; 32]> {
        hex32(&self.id)
    }

    /// Whether every part can be used as it is.
    pub fn is_valid(&self) -> bool {
        self.id_bytes().is_some()
            && self.relay.as_deref().is_none_or(relay_ok)
            && self.addrs.len() <= MAX_ADDRS
            && self.addrs.iter().all(|a| addr_ok(a))
    }
}

/// A collab link by key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabKey {
    pub v: u32,
    pub kind: String,
    /// What the host calls the room; shown in quotes, never trusted.
    #[serde(default)]
    pub name: String,
    /// The room's instance key, `ed25519:…`.
    pub inst: String,
    /// The invite token.
    pub tok: String,
    /// Until when the invite works, Unix seconds; a hint, the host decides.
    pub exp: u64,
    /// The room's public door, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p2p: Option<P2pAddr>,
}

/// Why a pasted text is not a link by key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadKey {
    /// Not `ftj1.` and base64url JSON, or too long.
    NotAKey,
    /// From a newer FluxTuber.
    Newer,
    /// Not a collab link (a guest's, say).
    OtherKind,
    /// A part that can not be used: the room's key, the token or an address.
    BadPart,
}

impl CollabKey {
    pub const KIND: &'static str = "collab";

    pub fn new(name: &str, inst: String, tok: String, exp: u64, p2p: P2pAddr) -> Self {
        Self {
            v: 1,
            kind: Self::KIND.into(),
            name: clean_name(name),
            inst,
            tok,
            exp,
            web: None,
            p2p: Some(p2p),
        }
    }

    /// The link as it is pasted.
    pub fn to_text(&self) -> String {
        // A struct of strings and numbers always turns into JSON.
        format!(
            "{PREFIX}{}",
            b64::url(&serde_json::to_vec(self).unwrap_or_default())
        )
    }

    /// Reads a pasted link; spaces around it are dropped.
    pub fn parse(text: &str) -> Result<Self, BadKey> {
        let text = text.trim();
        if text.len() > MAX_LEN {
            return Err(BadKey::NotAKey);
        }
        let body = text.strip_prefix(PREFIX).ok_or(BadKey::NotAKey)?;
        let json = b64::decode_url(body).ok_or(BadKey::NotAKey)?;
        let key: Self = serde_json::from_slice(&json).map_err(|_| BadKey::NotAKey)?;
        if key.v != 1 {
            return Err(BadKey::Newer);
        }
        if key.kind != Self::KIND {
            return Err(BadKey::OtherKind);
        }
        let token_ok = b64::decode_url(&key.tok).is_some_and(|t| t.len() >= 16);
        let p2p_ok = key.p2p.as_ref().is_some_and(P2pAddr::is_valid);
        if crate::fed::parse_key(&key.inst).is_none() || !token_ok || !p2p_ok {
            return Err(BadKey::BadPart);
        }
        Ok(Self {
            name: clean_name(&key.name),
            // Only the connection by key is read from such a link for now.
            web: None,
            ..key
        })
    }

    /// Whether `text` looks like a link by key rather than a web address.
    pub fn looks_like(text: &str) -> bool {
        text.trim().starts_with(PREFIX)
    }
}

/// 64 hex digits as 32 bytes.
pub fn hex32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// 32 bytes as 64 lower-case hex digits.
pub fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An https relay whose host is a name or a public IP address: a link from someone else must
/// not make this computer call a machine on its own network.
fn relay_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host.rsplit_once(':').map_or(host, |(h, _)| h),
    };
    let host_ok = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => public_ip(ip),
        Err(_) => !host.is_empty() && !host.eq_ignore_ascii_case("localhost"),
    };
    url.len() <= MAX_URL
        && host_ok
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:/[]_".contains(&b))
}

fn public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified())
        }
        std::net::IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

/// `IP:port`, `[IPv6]:port` or `name:port` with a port that is not 0.
fn addr_ok(addr: &str) -> bool {
    if addr.len() > MAX_ADDR {
        return false;
    }
    if addr.parse::<std::net::SocketAddr>().is_ok() {
        return true;
    }
    let Some((host, port)) = addr.rsplit_once(':') else {
        return false;
    };
    port.parse::<u16>().is_ok_and(|p| p != 0)
        && !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CollabKey {
        CollabKey::new(
            "Кімната\u{7} Олени",
            crate::fed::Identity::from_secret([5; 32]).public_text(),
            "Hq3Zp8wL1tYc0bN4sX9eRA".into(),
            1_766_145_600,
            P2pAddr {
                id: hex(&[0xab; 32]),
                relay: Some("https://relay.example.org/".into()),
                addrs: vec!["203.0.113.7:7880".into(), "tuber.example.net:7880".into()],
            },
        )
    }

    #[test]
    fn a_key_link_goes_to_text_and_back() {
        let key = sample();
        assert_eq!(key.name, "Кімната Олени", "control characters go");
        let text = key.to_text();
        assert!(text.starts_with("ftj1.") && text.len() < 600, "{text}");
        assert_eq!(CollabKey::parse(&format!("  {text}\n")), Ok(key));
        assert!(CollabKey::looks_like(&text));
        assert!(!CollabKey::looks_like("https://b.example/fed/invite/x"));
    }

    #[test]
    fn a_key_link_with_a_bad_part_is_refused() {
        let with = |change: fn(&mut CollabKey)| {
            let mut key = sample();
            change(&mut key);
            CollabKey::parse(&key.to_text())
        };
        assert_eq!(with(|k| k.v = 2), Err(BadKey::Newer));
        assert_eq!(with(|k| k.kind = "guest".into()), Err(BadKey::OtherKind));
        assert_eq!(with(|k| k.inst = "ed25519:xx".into()), Err(BadKey::BadPart));
        assert_eq!(with(|k| k.tok = "short".into()), Err(BadKey::BadPart));
        assert_eq!(with(|k| k.p2p = None), Err(BadKey::BadPart));
        let bad_addr = |addr: &str| {
            let mut key = sample();
            if let Some(p) = key.p2p.as_mut() {
                p.addrs = vec![addr.into()];
            }
            CollabKey::parse(&key.to_text())
        };
        assert!(bad_addr("[2001:db8::7]:7880").is_ok());
        assert_eq!(bad_addr("example.org"), Err(BadKey::BadPart));
        assert_eq!(bad_addr("example.org:0"), Err(BadKey::BadPart));
        assert_eq!(bad_addr("a b:80"), Err(BadKey::BadPart));
        let plain_relay = |k: &mut CollabKey| {
            if let Some(p) = k.p2p.as_mut() {
                p.relay = Some("http://relay.example.org".into());
            }
        };
        assert_eq!(with(plain_relay), Err(BadKey::BadPart));
        let relay_at = |relay: &str| {
            let mut key = sample();
            if let Some(p) = key.p2p.as_mut() {
                p.relay = Some(relay.into());
            }
            CollabKey::parse(&key.to_text()).is_ok()
        };
        assert!(relay_at("https://relay.example.org:8443/"));
        assert!(relay_at("https://203.0.113.9/"));
        for inside in [
            "https://172.16.5.1/",
            "https://10.0.0.2:443/",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://[::1]/",
            "https://[fd00::1]:443/",
            "https://[fe80::1]/",
        ] {
            assert!(!relay_at(inside), "{inside}");
        }
        assert_eq!(CollabKey::parse("ftj1.!!"), Err(BadKey::NotAKey));
        assert_eq!(
            CollabKey::parse(&format!("ftj1.{}", "A".repeat(3000))),
            Err(BadKey::NotAKey)
        );
    }

    #[test]
    fn hex_goes_both_ways() {
        let bytes: [u8; 32] = std::array::from_fn(|i| i as u8 * 7);
        assert_eq!(hex32(&hex(&bytes)), Some(bytes));
        assert_eq!(hex32("zz"), None);
        assert_eq!(hex32(&"g".repeat(64)), None);
    }
}
