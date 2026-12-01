//! Share links (spec section 6.10): one item's chosen fields, readable by
//! anyone with the link until it expires or runs out of views.
//!
//! The fields are encrypted here with a fresh 256-bit key and AES-256-GCM,
//! which browsers decrypt with WebCrypto, so the recipient needs nothing
//! but the link. The link holds the key after `#`, which browsers never
//! send to a server; the server stores only the ciphertext, its expiry and
//! its view limit.
//!
//! ```text
//! sealed = nonce (12 bytes) || AES-256-GCM(key, nonce, payload, aad)
//! aad    = "BlackBoxus link v1" || id
//! link   = https://blackboxus.pages.dev/s#{base64url(id)}.{base64url(key)}
//! ```
//!
//! The ID is chosen here too, at random, and bound to the ciphertext, so a
//! server can't serve one link's contents under another's ID.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::random;

/// Bytes in a link's ID.
pub const LINK_ID_LEN: usize = 16;
/// Bytes in a link's key.
pub const LINK_KEY_LEN: usize = 32;
/// Largest payload a link holds.
pub const MAX_LINK_PAYLOAD: usize = 32 * 1024;

const AAD_PREFIX: &[u8] = b"BlackBoxus link v1";
const NONCE_LEN: usize = 12;

/// A new link: its ID, its key, and the sealed payload to upload.
pub struct SealedLink {
    /// Its ID, random, sent to the server.
    pub id: [u8; LINK_ID_LEN],
    /// Its key, only ever in the link itself.
    pub key: Zeroizing<[u8; LINK_KEY_LEN]>,
    /// The nonce and ciphertext, sent to the server.
    pub sealed: Vec<u8>,
}

fn aad(id: &[u8; LINK_ID_LEN]) -> Vec<u8> {
    [AAD_PREFIX, id].concat()
}

/// Encrypts `payload` for a new link.
///
/// # Errors
///
/// Returns [`Error::ItemTooLarge`] past [`MAX_LINK_PAYLOAD`], or
/// [`Error::RandomUnavailable`].
pub fn seal_link(payload: &[u8]) -> Result<SealedLink> {
    if payload.len() > MAX_LINK_PAYLOAD {
        return Err(Error::ItemTooLarge);
    }
    let id = random::bytes::<LINK_ID_LEN>()?;
    let key = Zeroizing::new(random::bytes::<LINK_KEY_LEN>()?);
    let nonce = random::bytes::<NONCE_LEN>()?;
    let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| Error::Encryption)?;
    let body = cipher
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: payload,
                aad: &aad(&id),
            },
        )
        .map_err(|_| Error::Encryption)?;
    let mut sealed = nonce.to_vec();
    sealed.extend_from_slice(&body);
    Ok(SealedLink { id, key, sealed })
}

/// Decrypts a link's payload, as the website does.
///
/// # Errors
///
/// Returns [`Error::Decryption`] if the key, ID or ciphertext don't match.
pub fn open_link(
    id: &[u8; LINK_ID_LEN],
    key: &[u8; LINK_KEY_LEN],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let (nonce, body) = sealed
        .split_at_checked(NONCE_LEN)
        .ok_or(Error::Decryption)?;
    let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| Error::Decryption)?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| Error::Decryption)?;
    cipher
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: body,
                aad: &aad(id),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| Error::Decryption)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_only_with_their_key_and_id() {
        let link = seal_link(br#"{"title":"Wi-Fi"}"#).unwrap();
        let opened = open_link(&link.id, &link.key, &link.sealed).unwrap();
        assert_eq!(opened.as_slice(), br#"{"title":"Wi-Fi"}"#);

        let mut other_id = link.id;
        other_id[0] ^= 1;
        assert!(open_link(&other_id, &link.key, &link.sealed).is_err());
        let mut other_key = *link.key;
        other_key[0] ^= 1;
        assert!(open_link(&link.id, &other_key, &link.sealed).is_err());
        let mut changed = link.sealed.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert!(open_link(&link.id, &link.key, &changed).is_err());
        assert!(open_link(&link.id, &link.key, &[0; 5]).is_err());

        // Every link gets its own ID and key.
        let again = seal_link(b"x").unwrap();
        assert_ne!(again.id, link.id);
        assert_ne!(*again.key, *link.key);
        assert!(seal_link(&vec![0; MAX_LINK_PAYLOAD + 1]).is_err());
    }

    /// The website decrypts with WebCrypto; this pins the format it reads.
    #[test]
    fn the_format_matches_the_website() {
        let id = [7_u8; LINK_ID_LEN];
        let key = [9_u8; LINK_KEY_LEN];
        let nonce = [1_u8; NONCE_LEN];
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let body = cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: b"hi",
                    aad: &aad(&id),
                },
            )
            .unwrap();
        let sealed = [&nonce[..], &body].concat();
        assert_eq!(open_link(&id, &key, &sealed).unwrap().as_slice(), b"hi");
        assert_eq!(sealed.len(), NONCE_LEN + 2 + 16);
    }
}
