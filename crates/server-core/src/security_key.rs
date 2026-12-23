//! Security keys as a second step (spec section 4.9): checks what a FIDO2
//! key answers, as W3C Web Authentication describes, for ES256 keys.
//!
//! No attestation is asked for or kept, so the server never learns which
//! make of key an account uses.

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The relying party the keys are bound to. It never changes, whatever
/// address the website has: a key answers only for the name it was added
/// under.
pub const RP_ID: &str = "blackboxus.pages.dev";
/// The origin the apps write in the client data.
pub const ORIGIN: &str = "https://blackboxus.pages.dev";
/// Most keys an account can have.
pub const MAX_KEYS: u32 = 5;
/// How long a challenge waits for its answer.
pub const CHALLENGE_MS: u64 = 5 * 60_000;
/// Longest credential ID taken (the most Web Authentication allows).
pub const MAX_ID_LEN: usize = 1023;

/// Someone was there: the key was touched.
const USER_PRESENT: u8 = 0x01;
/// The answer carries a new credential.
const HAS_CREDENTIAL: u8 = 0x40;
/// SHA-256 of the relying party, flags and the use count.
const HEADER_LEN: usize = 37;

/// A key being added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewKey {
    /// The credential ID.
    pub id: Vec<u8>,
    /// The public key: an uncompressed P-256 point.
    pub public_key: [u8; 65],
    /// The key's use count (0 when it keeps none).
    pub uses: u32,
}

/// The parts of the client data that matter.
#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(default, rename = "crossOrigin")]
    cross_origin: bool,
}

/// The challenge the client data answers, if it is for `kind`
/// (`webauthn.create` or `webauthn.get`) and this service. Whether that
/// challenge was handed out is for the caller to check.
#[must_use]
pub fn challenge_of(client_data: &[u8], kind: &str) -> Option<String> {
    let data: ClientData = serde_json::from_slice(client_data).ok()?;
    // Written by the app, on Windows by a library that ends it with a slash.
    let origin = data.origin.strip_suffix('/').unwrap_or(&data.origin);
    (data.kind == kind && origin == ORIGIN && !data.cross_origin).then_some(data.challenge)
}

/// The flags and use count, once the relying party and a touch check out.
fn header(auth_data: &[u8]) -> Option<(u8, u32)> {
    let head = auth_data.get(..HEADER_LEN)?;
    let (rp, rest) = head.split_at_checked(32)?;
    let [flags, a, b, c, d] = *<&[u8; 5]>::try_from(rest).ok()?;
    let ours = Sha256::digest(RP_ID.as_bytes());
    let right = bool::from(rp.ct_eq(ours.as_slice())) && flags & USER_PRESENT != 0;
    right.then_some((flags, u32::from_be_bytes([a, b, c, d])))
}

/// Reads a new key from its authenticator data.
#[must_use]
pub fn new_key(auth_data: &[u8]) -> Option<NewKey> {
    /// What comes before `x` in an ES256 key in CTAP2's one allowed
    /// encoding: {1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}.
    const BEFORE_X: &[u8] = &[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20];
    const BEFORE_Y: &[u8] = &[0x22, 0x58, 0x20];

    let (flags, uses) = header(auth_data)?;
    if flags & HAS_CREDENTIAL == 0 {
        return None;
    }
    // The key's model (AAGUID) is skipped, and never stored.
    let rest = auth_data.get(HEADER_LEN..)?.get(16..)?;
    let (len, rest) = rest.split_at_checked(2)?;
    let len = usize::from(u16::from_be_bytes(len.try_into().ok()?));
    if len == 0 || len > MAX_ID_LEN {
        return None;
    }
    let (id, rest) = rest.split_at_checked(len)?;
    let (x, rest) = rest.strip_prefix(BEFORE_X)?.split_at_checked(32)?;
    let y = rest.strip_prefix(BEFORE_Y)?.get(..32)?;
    let mut public_key = [0x04; 65];
    public_key.get_mut(1..33)?.copy_from_slice(x);
    public_key.get_mut(33..)?.copy_from_slice(y);
    // Must be a point on the curve.
    VerifyingKey::from_sec1_bytes(&public_key).ok()?;
    Some(NewKey {
        id: id.to_vec(),
        public_key,
        uses,
    })
}

/// Checks a sign-in's answer, once its challenge has been checked. Returns
/// the use count to store, or `None` to refuse: a wrong signature, no
/// touch, or a use count that went backwards (a copied key).
#[must_use]
pub fn check(
    public_key: &[u8; 65],
    last_uses: u32,
    client_data: &[u8],
    auth_data: &[u8],
    signature: &[u8],
) -> Option<u32> {
    let (_, uses) = header(auth_data)?;
    if (uses != 0 || last_uses != 0) && uses <= last_uses {
        return None;
    }
    let mut signed = auth_data.to_vec();
    signed.extend_from_slice(Sha256::digest(client_data).as_slice());
    let signature = Signature::from_der(signature).ok()?;
    VerifyingKey::from_sec1_bytes(public_key)
        .ok()?
        .verify(&signed, &signature)
        .ok()?;
    Some(uses)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;

    fn signing_key() -> SigningKey {
        SigningKey::from_slice(&[7; 32]).unwrap()
    }

    fn auth_data(rp: &str, flags: u8, uses: u32) -> Vec<u8> {
        let mut d = Sha256::digest(rp.as_bytes()).to_vec();
        d.push(flags);
        d.extend(uses.to_be_bytes());
        d
    }

    fn created(flags: u8) -> Vec<u8> {
        let point = signing_key().verifying_key().to_sec1_point(false);
        let bytes = point.as_bytes().to_vec();
        let mut d = auth_data(RP_ID, flags, 3);
        d.extend([0; 16]);
        d.extend([0, 4, 9, 9, 9, 9]);
        d.extend([0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 0x20]);
        d.extend(&bytes[1..33]);
        d.extend([0x22, 0x58, 0x20]);
        d.extend(&bytes[33..]);
        d
    }

    fn signed(auth: &[u8], client: &[u8]) -> Vec<u8> {
        let mut m = auth.to_vec();
        m.extend(Sha256::digest(client).as_slice());
        let s: Signature = signing_key().sign(&m);
        s.to_der().as_bytes().to_vec()
    }

    #[test]
    fn adds_a_key_and_checks_its_answers() {
        let key = new_key(&created(0x41)).unwrap();
        assert_eq!((key.id.as_slice(), key.uses), (&[9; 4][..], 3));
        let client = br#"{"type":"webauthn.get"}"#;
        let auth = auth_data(RP_ID, 1, 4);
        let sig = signed(&auth, client);
        assert_eq!(check(&key.public_key, 3, client, &auth, &sig), Some(4));
        // The same answer again: the count hasn't moved.
        assert_eq!(check(&key.public_key, 4, client, &auth, &sig), None);
        // Other client data, so another challenge.
        assert_eq!(check(&key.public_key, 3, b"{}", &auth, &sig), None);
        // A key without a count always says 0.
        let auth = auth_data(RP_ID, 1, 0);
        let sig = signed(&auth, client);
        assert_eq!(check(&key.public_key, 0, client, &auth, &sig), Some(0));
        assert_eq!(check(&key.public_key, 3, client, &auth, &sig), None);
    }

    #[test]
    fn refuses_other_sites_no_touch_and_broken_data() {
        let key = new_key(&created(0x41)).unwrap();
        let client = b"{}";
        for auth in [auth_data("example.com", 1, 4), auth_data(RP_ID, 0, 4)] {
            let sig = signed(&auth, client);
            assert_eq!(check(&key.public_key, 0, client, &auth, &sig), None);
        }
        // Not touched, or no credential in it.
        assert_eq!(new_key(&created(0x40)), None);
        assert_eq!(new_key(&created(0x01)), None);
        // Cut short anywhere, it is refused and never panics.
        let whole = created(0x41);
        for n in 0..whole.len() {
            assert_eq!(new_key(&whole[..n]), None);
        }
        // A point off the curve.
        let mut off = whole;
        let last = off.len() - 1;
        off[last] ^= 1;
        assert_eq!(new_key(&off), None);
    }

    #[test]
    fn reads_the_challenge_only_for_this_service() {
        let data = |kind: &str, origin: &str, cross: &str| {
            format!(r#"{{"type":"{kind}","challenge":"abc","origin":"{origin}"{cross}}}"#)
        };
        let get = "webauthn.get";
        let ok = data(get, ORIGIN, r#","crossOrigin":false,"extra":1"#);
        assert_eq!(challenge_of(ok.as_bytes(), get).as_deref(), Some("abc"));
        let slash = format!("{ORIGIN}/");
        let windows = data(get, &slash, r#","tokenBinding":null"#);
        assert_eq!(
            challenge_of(windows.as_bytes(), get).as_deref(),
            Some("abc")
        );
        for bad in [
            data("webauthn.create", ORIGIN, ""),
            data(get, "https://blackboxus.pages.dev.evil.example", ""),
            data(get, ORIGIN, r#","crossOrigin":true"#),
            "not json".into(),
        ] {
            assert_eq!(challenge_of(bad.as_bytes(), get), None);
        }
    }
}
