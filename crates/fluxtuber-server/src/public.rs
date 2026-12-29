//! What the public door needs to remember while the server runs (docs/instance-voice/DESIGN.md
//! §4, §5.2): sign-ins under way, how often each address knocked, and where the Fluxer API is.
//! Nothing here is written to disk.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;

use axum::http::HeaderMap;

/// How long a sign-in may take between the join page and Fluxer's answer, in seconds.
pub const SIGN_IN_SECS: u64 = 600;
/// Most sign-ins under way at once.
const MAX_PENDING: usize = 200;
/// Most addresses remembered for the rate limits.
const MAX_KNOCKS: usize = 10_000;

/// Knocks per door and address: the minute they were counted in, and how many.
type Knocks = HashMap<(&'static str, IpAddr), (u64, u32)>;

/// A sign-in that went to Fluxer and has not come back yet.
#[derive(Debug, Clone)]
pub struct Pending {
    /// The PKCE verifier; Fluxer saw only its hash.
    pub verifier: String,
    /// The invite token the guest brought.
    pub invite: String,
    /// When it stops being accepted.
    pub until: u64,
}

/// The public door's state.
#[derive(Debug, Default)]
pub struct Public {
    /// Where the public listener listens, when it is on.
    pub listening: Option<SocketAddr>,
    /// The reverse proxy in front of the public listener (Caddy): only its forwarded headers
    /// are believed.
    pub trusted_proxy: Option<IpAddr>,
    /// The Fluxer API address to use instead of asking the instance; for tests.
    pub fluxer_api: Option<String>,
    pending: Mutex<HashMap<String, Pending>>,
    knocks: Mutex<Knocks>,
    api: Mutex<Option<(String, String)>>,
    /// Open microphone sockets per guest.
    devices: Mutex<HashMap<String, usize>>,
    /// The instance whose API could not be found, and when: it is not asked again for a while,
    /// so strangers opening pages can not make FluxTuber knock on the instance over and over.
    api_failed: Mutex<Option<(String, u64)>>,
    /// Guests' programs being paired (`pairing.rs`).
    pub(crate) pairs: crate::pairing::Pairs,
    /// The token behind `/join` in an open or moderated room (`open_door.rs`).
    door: Mutex<Option<String>>,
}

/// How long a failed look for the Fluxer API is remembered, in seconds.
pub const API_RETRY_SECS: u64 = 60;

/// Who a visitor counts as for limits: one IPv4 address, or one IPv6 /64, which a single
/// home or server gets whole and can pick any address in.
pub fn network(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
    }
}

impl Public {
    /// A public door on `listening`, behind the proxy at `trusted_proxy`.
    pub fn new(listening: Option<SocketAddr>, trusted_proxy: Option<IpAddr>) -> Self {
        Self {
            listening,
            trusted_proxy,
            ..Self::default()
        }
    }

    /// Remembers a sign-in under `state` until [`SIGN_IN_SECS`] from `now`. Old ones are
    /// dropped first; when too many are under way the oldest goes.
    pub fn start_sign_in(&self, state: String, pending: Pending, now: u64) {
        let mut all = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        all.retain(|_, p| now < p.until);
        if all.len() >= MAX_PENDING
            && let Some(oldest) = all
                .iter()
                .min_by_key(|(_, p)| p.until)
                .map(|(k, _)| k.clone())
        {
            all.remove(&oldest);
        }
        all.insert(state, pending);
    }

    /// Takes the sign-in started under `state`, once: a second callback with the same state
    /// finds nothing.
    pub fn finish_sign_in(&self, state: &str, now: u64) -> Option<Pending> {
        let mut all = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        all.remove(state).filter(|p| now < p.until)
    }

    /// Whether `ip` may knock on `door` again this minute; at most `per_minute` times.
    pub fn allow(&self, door: &'static str, ip: IpAddr, per_minute: u32, now: u64) -> bool {
        let ip = network(ip);
        let minute = now / 60;
        let mut knocks = self.knocks.lock().unwrap_or_else(|p| p.into_inner());
        if knocks.len() >= MAX_KNOCKS {
            knocks.retain(|_, (m, _)| *m == minute);
        }
        let entry = knocks.entry((door, ip)).or_insert((minute, 0));
        if entry.0 != minute {
            *entry = (minute, 0);
        }
        entry.1 += 1;
        entry.1 <= per_minute
    }

    /// Counts a guest's new microphone socket; false when they already have `max` open.
    pub fn open_device(&self, person: &str, max: usize) -> bool {
        let mut devices = self.devices.lock().unwrap_or_else(|p| p.into_inner());
        let open = devices.entry(person.to_owned()).or_insert(0);
        if *open >= max {
            return false;
        }
        *open += 1;
        true
    }

    /// A guest's microphone socket closed.
    pub fn close_device(&self, person: &str) {
        let mut devices = self.devices.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(open) = devices.get_mut(person) {
            *open = open.saturating_sub(1);
            if *open == 0 {
                devices.remove(person);
            }
        }
    }

    /// The Fluxer API address of `instance`, from the cache.
    pub fn cached_api(&self, instance: &str) -> Option<String> {
        if let Some(api) = &self.fluxer_api {
            return Some(api.clone());
        }
        let cache = self.api.lock().unwrap_or_else(|p| p.into_inner());
        cache
            .as_ref()
            .filter(|(i, _)| i == instance)
            .map(|(_, a)| a.clone())
    }

    /// Whether looking for `instance`'s API failed less than [`API_RETRY_SECS`] ago.
    pub fn api_failed_lately(&self, instance: &str, now: u64) -> bool {
        let failed = self.api_failed.lock().unwrap_or_else(|p| p.into_inner());
        failed
            .as_ref()
            .is_some_and(|(i, at)| i == instance && now < at + API_RETRY_SECS)
    }

    /// Remembers that looking for `instance`'s API failed.
    pub fn api_failed(&self, instance: &str, now: u64) {
        *self.api_failed.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((instance.to_owned(), now));
    }

    /// Keeps the Fluxer API address of `instance`.
    /// Sets the token behind `/join` for this run; `None` closes the page.
    pub fn set_door(&self, token: Option<String>) {
        *self.door.lock().unwrap_or_else(|p| p.into_inner()) = token;
    }

    /// The token behind `/join`, in an open or moderated room.
    pub fn door(&self) -> Option<String> {
        self.door.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn keep_api(&self, instance: &str, api: &str) {
        *self.api.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((instance.to_owned(), api.to_owned()));
    }

    /// The visitor's address: the connecting one, or what the trusted proxy forwards.
    pub fn visitor(&self, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
        if Some(peer.ip()) == self.trusted_proxy
            && let Some(forwarded) = headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                // The proxy adds the address it saw at the end.
                .and_then(|v| v.rsplit(',').next())
                .and_then(|v| v.trim().parse().ok())
        {
            return forwarded;
        }
        peer.ip()
    }

    /// Whether the visitor came over HTTPS: the trusted proxy says so. FluxTuber does not
    /// speak HTTPS itself; a Caddy in front of it does.
    pub fn over_https(&self, peer: SocketAddr, headers: &HeaderMap) -> bool {
        if Some(peer.ip()) != self.trusted_proxy {
            return false;
        }
        let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
        header("x-forwarded-proto").is_some_and(|p| p.eq_ignore_ascii_case("https"))
            || header("forwarded").is_some_and(|f| {
                f.split([';', ',']).any(|part| {
                    part.trim().split_once('=').is_some_and(|(k, v)| {
                        k.eq_ignore_ascii_case("proto")
                            && v.trim_matches('"').eq_ignore_ascii_case("https")
                    })
                })
            })
    }
}

/// The value of one cookie in the `Cookie` header.
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_on_ipv6_counts_once() {
        let ip = |s: &str| s.parse::<IpAddr>().expect("ip");
        assert_eq!(
            network(ip("2001:db8:1:2:aaaa::1")),
            network(ip("2001:db8:1:2:bbbb::9"))
        );
        assert_ne!(
            network(ip("2001:db8:1:2::1")),
            network(ip("2001:db8:1:3::1"))
        );
        assert_eq!(network(ip("192.0.2.7")), ip("192.0.2.7"));
        assert_eq!(network(ip("::ffff:192.0.2.7")), ip("192.0.2.7"));
    }
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(*k, HeaderValue::from_str(v).expect("header"));
        }
        h
    }

    #[test]
    fn only_the_trusted_proxy_is_believed() {
        let proxy: SocketAddr = "127.0.0.1:5000".parse().expect("addr");
        let stranger: SocketAddr = "203.0.113.9:5000".parse().expect("addr");
        let p = Public {
            trusted_proxy: Some(proxy.ip()),
            ..Public::default()
        };
        let h = headers(&[
            ("x-forwarded-for", "1.1.1.1, 198.51.100.7"),
            ("x-forwarded-proto", "https"),
        ]);
        assert_eq!(
            p.visitor(proxy, &h),
            "198.51.100.7".parse::<IpAddr>().expect("ip")
        );
        assert_eq!(
            p.visitor(stranger, &h),
            stranger.ip(),
            "a stranger's header is ignored"
        );
        assert!(p.over_https(proxy, &h));
        assert!(!p.over_https(stranger, &h));
        assert!(p.over_https(proxy, &headers(&[("forwarded", "for=1.2.3.4;proto=https")])));
        assert!(!p.over_https(proxy, &headers(&[("x-forwarded-proto", "http")])));
    }

    #[test]
    fn a_sign_in_finishes_once_and_in_time() {
        let p = Public::default();
        let pending = |until| Pending {
            verifier: "v".into(),
            invite: "i".into(),
            until,
        };
        p.start_sign_in("s1".into(), pending(100), 0);
        assert!(p.finish_sign_in("s1", 50).is_some());
        assert!(p.finish_sign_in("s1", 50).is_none(), "only once");
        p.start_sign_in("s2".into(), pending(100), 0);
        assert!(p.finish_sign_in("s2", 100).is_none(), "too late");
    }

    #[test]
    fn knocks_are_counted_per_minute_and_address() {
        let p = Public::default();
        let ip: IpAddr = "198.51.100.7".parse().expect("ip");
        assert!(p.allow("join", ip, 2, 0));
        assert!(p.allow("join", ip, 2, 1));
        assert!(!p.allow("join", ip, 2, 2));
        assert!(p.allow("start", ip, 2, 2), "another door counts on its own");
        assert!(p.allow("join", ip, 2, 61), "a new minute");
    }

    #[test]
    fn a_failed_look_for_the_api_waits_a_minute() {
        let p = Public::default();
        assert!(!p.api_failed_lately("https://a", 100));
        p.api_failed("https://a", 100);
        assert!(p.api_failed_lately("https://a", 159));
        assert!(
            !p.api_failed_lately("https://b", 120),
            "another instance is asked"
        );
        assert!(
            !p.api_failed_lately("https://a", 160),
            "asked again after a minute"
        );
    }

    #[test]
    fn cookies_are_found_by_name() {
        let h = headers(&[("cookie", "a=1; __Host-ft_session=abc"), ("cookie", "b=2")]);
        assert_eq!(cookie(&h, "__Host-ft_session").as_deref(), Some("abc"));
        assert_eq!(cookie(&h, "b").as_deref(), Some("2"));
        assert_eq!(cookie(&h, "c"), None);
    }
}
