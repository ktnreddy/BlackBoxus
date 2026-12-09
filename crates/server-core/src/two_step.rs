//! Two-step login (spec section 4.9): an authenticator app's six-digit
//! code (RFC 6238, SHA-1, 30 seconds), or a one-time backup code, after
//! the master password and Secret Key, on devices that haven't passed it
//! in the last 30 days.
//!
//! The server keeps the authenticator secret to check codes; it protects
//! signing in, not the vaults, which stay encrypted with keys the server
//! never sees.

use hmac::{Hmac, KeyInit, Mac};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Seconds each code lasts.
pub const STEP_SECONDS: u64 = 30;
/// Length of the authenticator secret, in bytes (160 bits, as RFC 4226
/// recommends).
pub const SECRET_LEN: usize = 20;
/// Backup codes made at a time.
pub const BACKUP_CODES: usize = 10;
/// How long a device that passed two-step login is trusted for it.
pub const REMEMBER_MS: u64 = 30 * 86_400_000;
/// Wrong codes allowed for one sign-in before it's ended.
pub const MAX_TRIES: u32 = 5;

/// Letters for backup codes: no 0/O, 1/I/L.
const ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

fn code_at(secret: &[u8], step: u64) -> Option<u32> {
    let mut mac = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(secret).ok()?;
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest.last()? & 0x0f);
    let bytes: [u8; 4] = digest
        .get(offset..offset.checked_add(4)?)?
        .try_into()
        .ok()?;
    Some((u32::from_be_bytes(bytes) & 0x7fff_ffff) % 1_000_000)
}

/// Checks a six-digit `code` against `secret` at `now_secs`, allowing one
/// step either side for clock drift. A code is never accepted twice:
/// `last_step` is the step last accepted, and the step matched (to store)
/// is returned.
#[must_use]
pub fn check_code(secret: &[u8], code: &str, now_secs: u64, last_step: Option<u64>) -> Option<u64> {
    let digits: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let wanted: u32 = digits.parse().ok()?;
    let now = now_secs / STEP_SECONDS;
    let mut found = None;
    // Every candidate is computed, so the time taken doesn't say which matched.
    for step in [now.saturating_sub(1), now, now.saturating_add(1)] {
        let matches = code_at(secret, step)
            .is_some_and(|c| bool::from(c.to_be_bytes().ct_eq(&wanted.to_be_bytes())));
        if matches && last_step.is_none_or(|last| step > last) && found.is_none() {
            found = Some(step);
        }
    }
    found
}

/// A new authenticator secret.
#[must_use]
pub fn new_secret() -> [u8; SECRET_LEN] {
    let mut secret = [0_u8; SECRET_LEN];
    OsRng.fill_bytes(&mut secret);
    secret
}

/// New backup codes, as shown (`XXXXX-XXXXX`), and the hashes to store.
#[must_use]
pub fn new_backup_codes() -> Vec<(String, String)> {
    let mut out = Vec::with_capacity(BACKUP_CODES);
    for _ in 0..BACKUP_CODES {
        // Each letter from a byte below 248, the largest multiple of 31
        // under 256, so every letter is equally likely.
        let mut letters = String::with_capacity(10);
        while letters.len() < 10 {
            let mut byte = [0_u8; 1];
            OsRng.fill_bytes(&mut byte);
            let [b] = byte;
            if b < 248 {
                letters.push(char::from(
                    *ALPHABET.get(usize::from(b % 31)).unwrap_or(&b'A'),
                ));
            }
        }
        let shown = format!(
            "{}-{}",
            letters.get(..5).unwrap_or(""),
            letters.get(5..).unwrap_or("")
        );
        let hash = backup_hash(&shown);
        out.push((shown, hash));
    }
    out
}

/// What's stored for a backup code: SHA-256 of it without spaces, dashes or
/// case, as hex.
#[must_use]
pub fn backup_hash(code: &str) -> String {
    let clean: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    Sha256::digest(clean.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `code` looks like a backup code rather than a six-digit one.
#[must_use]
pub fn is_backup_code(code: &str) -> bool {
    code.chars().filter(char::is_ascii_alphanumeric).count() == 10
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 6238 appendix B, SHA-1, last six digits.
    const SECRET: &[u8] = b"12345678901234567890";

    #[test]
    fn codes_match_the_rfc() {
        assert_eq!(code_at(SECRET, 59 / 30), Some(287_082));
        assert_eq!(code_at(SECRET, 1_111_111_109 / 30), Some(81_804));
        assert_eq!(code_at(SECRET, 2_000_000_000 / 30), Some(279_037));
    }

    #[test]
    fn a_code_is_accepted_once_and_with_a_little_drift() {
        let now = 1_111_111_109;
        let step = check_code(SECRET, "081 804", now, None);
        assert_eq!(step, Some(now / 30));
        // Not twice.
        assert_eq!(check_code(SECRET, "081804", now, step), None);
        // Thirty seconds late is fine; two minutes isn't.
        assert!(check_code(SECRET, "081804", now + 30, None).is_some());
        assert_eq!(check_code(SECRET, "081804", now + 120, None), None);
        // Nonsense.
        for bad in ["", "12345", "1234567", "abcdef", "08180x"] {
            assert_eq!(check_code(SECRET, bad, now, None), None);
        }
    }

    #[test]
    fn backup_codes_are_random_and_forgiving_to_type() {
        let codes = new_backup_codes();
        assert_eq!(codes.len(), BACKUP_CODES);
        let Some((shown, hash)) = codes.first() else {
            return;
        };
        assert_eq!(shown.len(), 11);
        assert!(is_backup_code(shown));
        assert_eq!(&backup_hash(&shown.to_lowercase().replace('-', " ")), hash);
        assert_ne!(codes.first().map(|c| &c.0), codes.get(1).map(|c| &c.0));
        assert!(!is_backup_code("123456"));
    }
}
