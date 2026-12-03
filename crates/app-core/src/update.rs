//! Updates the app installs itself, from BlackBoxus's own feed.
//!
//! Each release carries `latest.json`, which names the version and each
//! file's SHA-256 and size, and `latest.json.sig`, an Ed25519 signature
//! made in the release workflow with a key only that workflow holds. The
//! app fetches both through the BlackBoxus server (never from GitHub
//! itself), checks the signature with the public key built into it
//! (`update-key.txt`), refuses anything not newer than itself, then
//! downloads the file, checks its hash and size, and only then hands it
//! to the system to install. A changed file, a replayed older release or a
//! feed signed by anyone else is refused.

use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::state::AppState;

/// The update key built into this build: `update-key.txt` next to
/// `Cargo.toml`, base64url. Empty until a key is set, which turns
/// installing updates off.
const BUILT_IN_KEY: &str = include_str!("../update-key.txt");

/// What the signature covers, before the feed itself: so a signature made
/// with this key for anything else can't pass as a feed.
const CONTEXT: &[u8] = b"BlackBoxus update feed v1\n";

/// The largest feed read.
const MAX_FEED: u64 = 64 * 1024;
/// The largest update file downloaded.
const MAX_FILE: u64 = 400 << 20;

/// The file this platform installs, as the release names it. On Linux,
/// only the AppImage updates itself (it runs with `APPIMAGE` set to its own
/// file); packages come from the system's package manager.
#[must_use]
pub fn platform_file() -> Option<&'static str> {
    if cfg!(target_os = "android") {
        Some("BlackBoxus-android-arm64.apk")
    } else if cfg!(target_os = "windows") {
        Some("BlackBoxus-windows-x64-setup.exe")
    } else if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        Some("BlackBoxus-linux-x86_64.AppImage")
    } else {
        None
    }
}

/// `latest.json`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Feed {
    /// `major.minor.patch`.
    pub version: String,
    /// The files of this release.
    pub files: Vec<FeedFile>,
}

/// One file in the feed.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct FeedFile {
    /// Its name in the release, such as `BlackBoxus-android-arm64.apk`.
    pub name: String,
    /// Its SHA-256, lowercase hex.
    pub sha256: String,
    /// Its size in bytes.
    pub size: u64,
}

/// An update this app can install.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Offer {
    /// The new version.
    pub version: String,
    /// The file to download.
    pub name: String,
    /// Its size in bytes, to show before downloading.
    pub size: u64,
    #[serde(skip)]
    sha256: [u8; 32],
}

fn built_in_key() -> Option<VerifyingKey> {
    let line = BUILT_IN_KEY
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    let bytes: [u8; 32] = wire::unb64_array(line)?;
    VerifyingKey::from_bytes(&bytes).ok()
}

/// Whether this build can install updates itself: it has an update key
/// and runs on a platform with an installer file.
#[must_use]
pub fn available() -> bool {
    built_in_key().is_some() && platform_file().is_some()
}

fn hex32(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0_u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = text.get(i.checked_mul(2)?..i.checked_mul(2)?.checked_add(2)?)?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

/// Checks `feed` against `signature` with `key` and reads it. Anything not
/// signed, or not newer than `current`, or without `file`, is no offer.
///
/// # Errors
///
/// [`AppError::Tampered`] if the signature doesn't match.
pub fn read_feed(
    key: &VerifyingKey,
    feed: &[u8],
    signature: &str,
    current: &str,
    file: &str,
) -> Result<Option<Offer>, AppError> {
    let signature: [u8; 64] = wire::unb64_array(signature.trim()).ok_or(AppError::Tampered)?;
    let mut signed = CONTEXT.to_vec();
    signed.extend_from_slice(feed);
    key.verify(&signed, &Signature::from_bytes(&signature))
        .map_err(|_| AppError::Tampered)?;
    let feed: Feed = serde_json::from_slice(feed).map_err(|_| AppError::Tampered)?;
    let (Some(new), Some(now)) = (
        wire::version_parts(&feed.version),
        wire::version_parts(current),
    ) else {
        return Ok(None);
    };
    if new <= now {
        return Ok(None);
    }
    let Some(entry) = feed.files.iter().find(|f| f.name == file) else {
        return Ok(None);
    };
    let sha256 = hex32(&entry.sha256).ok_or(AppError::Tampered)?;
    if entry.size == 0 || entry.size > MAX_FILE {
        return Err(AppError::Tampered);
    }
    Ok(Some(Offer {
        version: feed.version,
        name: entry.name.clone(),
        size: entry.size,
        sha256,
    }))
}

/// The signed update for this app, if a newer one is published and this
/// build can install it.
///
/// # Errors
///
/// [`AppError::Tampered`] if the feed's signature is wrong; otherwise
/// nothing is offered while offline.
pub fn check(state: &AppState) -> Result<Option<Offer>, AppError> {
    let (Some(key), Some(file)) = (built_in_key(), platform_file()) else {
        return Ok(None);
    };
    let mut feed = Vec::new();
    let mut signature = Vec::new();
    if state
        .transport
        .download("/v1/update/latest.json", MAX_FEED, &mut feed)
        .is_err()
        || state
            .transport
            .download("/v1/update/latest.json.sig", 1024, &mut signature)
            .is_err()
    {
        return Ok(None);
    }
    let signature = String::from_utf8(signature).map_err(|_| AppError::Tampered)?;
    read_feed(&key, &feed, &signature, env!("CARGO_PKG_VERSION"), file)
}

/// Downloads `offer`'s file into `out` and checks it is the signed one.
/// The caller must discard `out` on any error.
///
/// # Errors
///
/// [`AppError::Offline`] if it can't be fetched, [`AppError::Tampered`]
/// if it isn't the file the feed signed.
pub fn download(
    state: &AppState,
    offer: &Offer,
    out: &mut impl std::io::Write,
) -> Result<(), AppError> {
    let (hash, size) =
        state
            .transport
            .download(&format!("/v1/update/{}", offer.name), offer.size, out)?;
    if size != offer.size || hash != offer.sha256 {
        return Err(AppError::Tampered);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};

    fn sign(key: &SigningKey, feed: &[u8]) -> String {
        let mut signed = CONTEXT.to_vec();
        signed.extend_from_slice(feed);
        wire::b64(&key.sign(&signed).to_bytes())
    }

    fn feed(version: &str) -> Vec<u8> {
        format!(
            r#"{{"version":"{version}","files":[{{"name":"BlackBoxus-android-arm64.apk","sha256":"{}","size":42}}]}}"#,
            "ab".repeat(32)
        )
        .into_bytes()
    }

    #[test]
    fn only_a_signed_newer_feed_is_offered() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = key.verifying_key();
        let file = "BlackBoxus-android-arm64.apk";
        let new = feed("1.0.0");
        let offer = read_feed(&public, &new, &sign(&key, &new), "0.3.0", file)
            .unwrap()
            .unwrap();
        assert_eq!(
            (offer.version.as_str(), offer.size, offer.sha256),
            ("1.0.0", 42, [0xab; 32])
        );
        // The same version, or an older one replayed: nothing.
        let same = feed("0.3.0");
        assert_eq!(
            read_feed(&public, &same, &sign(&key, &same), "0.3.0", file).unwrap(),
            None
        );
        // A file this platform doesn't use: nothing.
        assert_eq!(
            read_feed(&public, &new, &sign(&key, &new), "0.3.0", "other.exe").unwrap(),
            None
        );
    }

    #[test]
    fn a_changed_or_foreign_feed_is_refused() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = key.verifying_key();
        let file = "BlackBoxus-android-arm64.apk";
        let new = feed("1.0.0");
        let signature = sign(&key, &new);
        let mut changed = new.clone();
        if let Some(b) = changed.iter_mut().find(|b| **b == b'4') {
            *b = b'9';
        }
        assert!(read_feed(&public, &changed, &signature, "0.3.0", file).is_err());
        let other = SigningKey::from_bytes(&[8; 32]);
        assert!(read_feed(&public, &new, &sign(&other, &new), "0.3.0", file).is_err());
        // Signed without the context: not a feed signature.
        let bare = wire::b64(&key.sign(&new).to_bytes());
        assert!(read_feed(&public, &new, &bare, "0.3.0", file).is_err());
        assert!(read_feed(&public, &new, "not base64!", "0.3.0", file).is_err());
    }

    #[test]
    fn hashes_are_read_strictly() {
        assert_eq!(hex32(&"0f".repeat(32)), Some([0x0f; 32]));
        assert_eq!(hex32("abc"), None);
        assert_eq!(hex32(&"zz".repeat(32)), None);
    }

    #[test]
    fn this_build_has_no_key_yet_or_a_valid_one() {
        // Either installing is off, or the key in update-key.txt reads.
        let lines: Vec<_> = BUILT_IN_KEY
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect();
        assert_eq!(lines.is_empty(), built_in_key().is_none());
    }
}
