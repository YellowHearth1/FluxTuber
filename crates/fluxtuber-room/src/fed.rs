//! Collabs between two FluxTubers (docs/instance-voice/DESIGN.md §7): each instance has an
//! Ed25519 key, and the one that dials signs a hello the other answers with its own signature.
//! Plain data and checks, no I/O: the server keeps the key and the sockets.

use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::b64;

/// How the key is written: `ed25519:` and the 32 bytes in URL-safe base64.
const KEY_PREFIX: &str = "ed25519:";
/// Hellos older or newer than this, in seconds, are refused.
pub const CLOCK_SKEW: u64 = 300;
/// The protocol version this side speaks.
pub const VERSION: u32 = 1;

/// This instance's key. Its secret half never leaves this value except to be saved.
pub struct Identity {
    signing: SigningKey,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("key", &self.public_text())
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// A key from 32 random bytes the caller took from the system.
    pub fn from_secret(secret: [u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(&secret),
        }
    }

    /// The secret half, to save in a file only the owner reads.
    pub fn secret(&self) -> [u8; 32] {
        self.signing.to_bytes()
    }

    pub fn public(&self) -> VerifyingKey {
        self.signing.verifying_key()
    }

    /// The public key as other instances see it: `ed25519:<base64>`.
    pub fn public_text(&self) -> String {
        key_text(&self.public())
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(&self.public())
    }

    fn sign(&self, message: &[u8]) -> String {
        b64::url(&self.signing.sign(message).to_bytes())
    }
}

pub fn key_text(key: &VerifyingKey) -> String {
    format!("{KEY_PREFIX}{}", b64::url(key.as_bytes()))
}

/// Reads `ed25519:<base64>`; `None` for anything else, a weak key included.
pub fn parse_key(text: &str) -> Option<VerifyingKey> {
    let bytes: [u8; 32] = b64::decode_url(text.strip_prefix(KEY_PREFIX)?)?
        .try_into()
        .ok()?;
    let key = VerifyingKey::from_bytes(&bytes).ok()?;
    (!key.is_weak()).then_some(key)
}

/// Sixteen characters in four groups, like `A1B2-C3D4-E5F6-0789`, for two hosts to compare by
/// message: the first 8 bytes of the key's SHA-256.
pub fn fingerprint(key: &VerifyingKey) -> String {
    let hash = crate::sha256::sha256(key.as_bytes());
    let hex: String = hash[..8].iter().map(|b| format!("{b:02X}")).collect();
    hex.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// What the dialling side says first. Its JSON, with the fields in this order, is what is
/// signed, after [`HELLO_CONTEXT`], so a signature for anything else never passes as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub v: u32,
    pub from_key: String,
    pub to_key: String,
    /// The dialling room's name, as its host wrote it.
    #[serde(default)]
    pub name: String,
    /// Random, at least 16 bytes in base64; remembered by the other side for a while.
    pub nonce: String,
    /// Seconds since 1970.
    pub ts: u64,
    /// The collab invite, on the first connection only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
}

const HELLO_CONTEXT: &[u8] = b"fluxtuber-collab-hello-v1\n";
const WELCOME_CONTEXT: &[u8] = b"fluxtuber-collab-welcome-v1\n";
const BIND_CONTEXT: &[u8] = b"fluxtuber/iroh-bind/v1\n";

/// Whom a hello goes to, and what it carries besides the keys.
#[derive(Debug, Clone, Default)]
pub struct Dial {
    /// The other instance's key.
    pub key: String,
    /// This room's name.
    pub name: String,
    pub invite: Option<String>,
}

/// A hello with its signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedHello {
    pub hello: Hello,
    pub sig: String,
}

/// The answering side's signature over the dialler's nonce and both keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub key: String,
    pub sig: String,
}

/// Why a hello or a welcome was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Version,
    /// Not for this instance.
    NotForUs,
    BadKey,
    BadSignature,
    /// Too old or from the future.
    Clock,
    ShortNonce,
}

fn welcome_message(hello: &Hello) -> Vec<u8> {
    let mut m = WELCOME_CONTEXT.to_vec();
    m.extend_from_slice(hello.nonce.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(hello.from_key.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(hello.to_key.as_bytes());
    m
}

fn hello_message(hello: &Hello) -> Vec<u8> {
    let mut m = HELLO_CONTEXT.to_vec();
    // A struct of strings and numbers always turns into JSON.
    m.extend_from_slice(&serde_json::to_vec(hello).unwrap_or_default());
    m
}

fn verify(key: &VerifyingKey, message: &[u8], sig: &str) -> bool {
    let Some(bytes) = b64::decode_url(sig).and_then(|b| <[u8; 64]>::try_from(b).ok()) else {
        return false;
    };
    key.verify(message, &Signature::from_bytes(&bytes)).is_ok()
}

impl Identity {
    /// The dialler's hello to the instance with `to_key`.
    pub fn hello(&self, to: Dial, nonce: String, ts: u64) -> SignedHello {
        let hello = Hello {
            v: VERSION,
            from_key: self.public_text(),
            to_key: to.key,
            name: to.name,
            nonce,
            ts,
            invite: to.invite,
        };
        let sig = self.sign(&hello_message(&hello));
        SignedHello { hello, sig }
    }

    /// The answer to a hello this side has checked.
    pub fn welcome(&self, hello: &Hello) -> Welcome {
        Welcome {
            key: self.public_text(),
            sig: self.sign(&welcome_message(hello)),
        }
    }

    /// Checks a hello sent to this instance at `now`; the dialler's key when it holds. Whether
    /// the nonce was seen before is the caller's to remember ([`Nonces`]).
    pub fn check_hello(&self, signed: &SignedHello, now: u64) -> Result<VerifyingKey, Refused> {
        let hello = &signed.hello;
        if hello.v != VERSION {
            return Err(Refused::Version);
        }
        if hello.to_key != self.public_text() {
            return Err(Refused::NotForUs);
        }
        if b64::decode_url(&hello.nonce).is_none_or(|n| n.len() < 16) {
            return Err(Refused::ShortNonce);
        }
        if hello.ts.abs_diff(now) > CLOCK_SKEW {
            return Err(Refused::Clock);
        }
        let key = parse_key(&hello.from_key).ok_or(Refused::BadKey)?;
        if key == self.public() {
            return Err(Refused::BadKey);
        }
        if !verify(&key, &hello_message(hello), &signed.sig) {
            return Err(Refused::BadSignature);
        }
        Ok(key)
    }
}

impl Identity {
    /// Says that the direct-connection key `endpoint` (docs/instance-voice/CONNECTIVITY.md §4.2)
    /// answers for this instance. Sent after the welcome on a connection by key, so a stranger
    /// who passes on a real room's welcome from its own endpoint is found out.
    pub fn bind(&self, endpoint: &[u8; 32]) -> String {
        self.sign(&[BIND_CONTEXT, endpoint.as_slice()].concat())
    }
}

/// Checks that the instance `key` (`ed25519:…`) said `endpoint` answers for it.
pub fn check_bind(key: &str, endpoint: &[u8; 32], sig: &str) -> bool {
    parse_key(key).is_some_and(|k| verify(&k, &[BIND_CONTEXT, endpoint.as_slice()].concat(), sig))
}

/// Checks the answer to `hello` came from the instance it was sent to.
pub fn check_welcome(hello: &Hello, welcome: &Welcome) -> Result<(), Refused> {
    if welcome.key != hello.to_key {
        return Err(Refused::NotForUs);
    }
    let key = parse_key(&welcome.key).ok_or(Refused::BadKey)?;
    if verify(&key, &welcome_message(hello), &welcome.sig) {
        Ok(())
    } else {
        Err(Refused::BadSignature)
    }
}

/// Most nonces remembered; past this the oldest are dropped first.
const MAX_NONCES: usize = 1000;

/// Nonces seen in the last [`CLOCK_SKEW`] × 2 seconds, so a recorded hello can not be sent
/// again while its time still passes.
#[derive(Debug, Default)]
pub struct Nonces {
    seen: std::collections::VecDeque<(String, u64)>,
}

impl Nonces {
    /// Remembers `nonce`; false when it was seen already.
    pub fn fresh(&mut self, nonce: &str, now: u64) -> bool {
        while self
            .seen
            .front()
            .is_some_and(|(_, at)| now.saturating_sub(*at) > 2 * CLOCK_SKEW)
        {
            self.seen.pop_front();
        }
        if self.seen.iter().any(|(n, _)| n == nonce) {
            return false;
        }
        if self.seen.len() >= MAX_NONCES {
            self.seen.pop_front();
        }
        self.seen.push_back((nonce.to_owned(), now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Identity, Identity) {
        (
            Identity::from_secret([7; 32]),
            Identity::from_secret([9; 32]),
        )
    }

    fn dial(to: &Identity, invite: Option<&str>) -> Dial {
        Dial {
            key: to.public_text(),
            name: "Кімната Б".into(),
            invite: invite.map(str::to_owned),
        }
    }

    const NONCE: &str = "AAECAwQFBgcICQoLDA0ODw";

    #[test]
    fn a_bind_holds_only_for_its_endpoint_and_its_key() {
        let (a, b) = pair();
        let sig = a.bind(&[3; 32]);
        assert!(check_bind(&a.public_text(), &[3; 32], &sig));
        assert!(!check_bind(&a.public_text(), &[4; 32], &sig));
        assert!(!check_bind(&b.public_text(), &[3; 32], &sig));
        // A welcome's signature is no bind, even over the same bytes.
        assert!(!check_bind(&a.public_text(), &[3; 32], "AAAA"));
    }

    #[test]
    fn a_signed_hello_and_its_welcome_check_out() {
        let (a, b) = pair();
        let hello = b.hello(dial(&a, Some("inv")), NONCE.into(), 1000);
        assert_eq!(a.check_hello(&hello, 1100), Ok(b.public()));
        let welcome = a.welcome(&hello.hello);
        assert_eq!(check_welcome(&hello.hello, &welcome), Ok(()));
        let restored = Identity::from_secret(a.secret());
        assert_eq!(restored.public_text(), a.public_text());
        assert_eq!(parse_key(&a.public_text()), Some(a.public()));
        let print = a.fingerprint();
        assert_eq!(print.len(), 19);
        assert_eq!(print.matches('-').count(), 3);
        assert_ne!(print, b.fingerprint());
    }

    #[test]
    fn changed_or_misdirected_hellos_are_refused() {
        let (a, b) = pair();
        let good = b.hello(dial(&a, None), NONCE.into(), 1000);
        let mut changed = good.clone();
        changed.hello.invite = Some("other".into());
        assert_eq!(a.check_hello(&changed, 1000), Err(Refused::BadSignature));
        let mut renamed = good.clone();
        renamed.hello.name = "Чужа".into();
        assert_eq!(a.check_hello(&renamed, 1000), Err(Refused::BadSignature));
        assert_eq!(b.check_hello(&good, 1000), Err(Refused::NotForUs));
        assert_eq!(
            a.check_hello(&good, 1000 + CLOCK_SKEW + 1),
            Err(Refused::Clock)
        );
        let short = b.hello(dial(&a, None), "AAEC".into(), 1000);
        assert_eq!(a.check_hello(&short, 1000), Err(Refused::ShortNonce));
        let me = a.hello(dial(&a, None), NONCE.into(), 1000);
        assert_eq!(
            a.check_hello(&me, 1000),
            Err(Refused::BadKey),
            "not with itself"
        );
        // A welcome from someone else, or for another hello, fails.
        let stranger = Identity::from_secret([3; 32]);
        let mut forged = stranger.welcome(&good.hello);
        forged.key = a.public_text();
        assert_eq!(
            check_welcome(&good.hello, &forged),
            Err(Refused::BadSignature)
        );
        let other = b.hello(dial(&a, None), "AQECAwQFBgcICQoLDA0ODw".into(), 1000);
        assert_eq!(
            check_welcome(&other.hello, &a.welcome(&good.hello)),
            Err(Refused::BadSignature)
        );
        assert!(parse_key("ed25519:short").is_none());
        assert!(
            parse_key(&format!("ed25519:{}", crate::b64::url(&[0; 32]))).is_none(),
            "weak"
        );
    }

    #[test]
    fn a_nonce_is_taken_once_while_it_counts() {
        let mut nonces = Nonces::default();
        assert!(nonces.fresh("n1", 10));
        assert!(!nonces.fresh("n1", 20));
        assert!(nonces.fresh("n2", 20));
        assert!(nonces.fresh("n1", 10 + 2 * CLOCK_SKEW + 1), "long gone");
    }
}
