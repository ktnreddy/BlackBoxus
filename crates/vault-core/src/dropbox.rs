//! Drop in: sealing something for one's own account while it's locked
//! (spec section 6.12).
//!
//! Anyone holding the unlocked phone can add something this way, and no one
//! can read it back without unlocking: it is sealed to the account's own
//! public X-Wing key, and only the key set, which exists in memory while
//! the vaults are open, can open it.
//!
//! ```text
//! sealed = version (2) || account_id (16) || enc (1120) || nonce (24) || ciphertext
//! key    = HKDF-SHA256(salt = SHA-256(pk), ikm = ss, info = label || header || enc)
//! ```

use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::aead;
use crate::error::{Error, Result};
use crate::key::SymmetricKey;
use crate::keyset::{ACCOUNT_ID_LEN, AccountId, KeySet};
use crate::xwing::{XWING_CIPHERTEXT_LEN, XWingPublicKey};

const LABEL: &[u8] = b"BlackBoxus v1 drop-in";
const FORMAT_VERSION: u16 = 1;
const HEADER_LEN: usize = 2 + ACCOUNT_ID_LEN;

/// Contents are padded to a multiple of this, so a file on the device says
/// little about how long a note or password is.
const PAD_TO: usize = 1024;

/// Seals `contents` for the account whose public key this is.
///
/// # Errors
///
/// Returns [`Error::InvalidPublicKey`], [`Error::RandomUnavailable`],
/// [`Error::ItemTooLarge`] or [`Error::Encryption`].
pub fn seal(account: &AccountId, public: &XWingPublicKey, contents: &[u8]) -> Result<Vec<u8>> {
    let (enc, ss) = public.encapsulate()?;
    let header = header(account);
    let key = key(&ss, public.as_bytes(), &header, &enc)?;
    let length = u32::try_from(contents.len()).map_err(|_| Error::ItemTooLarge)?;
    let whole = contents
        .len()
        .saturating_add(4)
        .checked_next_multiple_of(PAD_TO)
        .ok_or(Error::ItemTooLarge)?;
    let mut padded = Zeroizing::new(Vec::with_capacity(whole));
    padded.extend_from_slice(&length.to_be_bytes());
    padded.extend_from_slice(contents);
    padded.resize(whole, 0);
    let sealed = aead::seal(&key, &padded, &header)?;
    let mut out = Vec::with_capacity(
        HEADER_LEN
            .saturating_add(XWING_CIPHERTEXT_LEN)
            .saturating_add(sealed.len()),
    );
    out.extend_from_slice(&header);
    out.extend_from_slice(&enc);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Opens what [`seal`] made, with the account's key set.
///
/// # Errors
///
/// Returns [`Error::MalformedMessage`], [`Error::WrongRecipient`] if it was
/// sealed for another account, or [`Error::Decryption`].
pub fn open(account: &AccountId, keys: &KeySet, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (head, rest) = sealed
        .split_at_checked(HEADER_LEN)
        .ok_or(Error::MalformedMessage)?;
    let (enc, body) = rest
        .split_at_checked(XWING_CIPHERTEXT_LEN)
        .ok_or(Error::MalformedMessage)?;
    if !head.starts_with(&FORMAT_VERSION.to_be_bytes()) {
        return Err(Error::MalformedMessage);
    }
    if head != header(account) {
        return Err(Error::WrongRecipient);
    }
    let enc: [u8; XWING_CIPHERTEXT_LEN] = enc.try_into().map_err(|_| Error::MalformedMessage)?;
    let ss = keys.xwing_secret().decapsulate(&enc);
    let key = key(&ss, keys.xwing_public_key().as_bytes(), head, &enc)?;
    let padded = aead::open(&key, body, head)?;
    let (length, contents) = padded
        .split_first_chunk::<4>()
        .ok_or(Error::MalformedMessage)?;
    let length =
        usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Error::MalformedMessage)?;
    let contents = contents.get(..length).ok_or(Error::MalformedMessage)?;
    Ok(Zeroizing::new(contents.to_vec()))
}

fn header(account: &AccountId) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN);
    out.extend_from_slice(&FORMAT_VERSION.to_be_bytes());
    out.extend_from_slice(account.as_bytes());
    out
}

fn key(ss: &[u8; 32], public: &[u8], header: &[u8], enc: &[u8]) -> Result<SymmetricKey> {
    let salt = Sha256::digest(public);
    let mut info = Vec::new();
    info.extend_from_slice(LABEL);
    info.extend_from_slice(header);
    info.extend_from_slice(enc);
    let mut key = SymmetricKey::zeroed();
    Hkdf::<Sha256>::new(Some(&salt), ss)
        .expand(&info, key.as_mut_bytes())
        .map_err(|_| Error::KeyDerivation)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_accounts_key_set_opens_it() -> Result<()> {
        let account = AccountId::from_bytes([7; 16]);
        let keys = KeySet::generate()?;
        let sealed = seal(&account, &keys.xwing_public_key(), b"gate code 4711")?;
        assert_eq!(*open(&account, &keys, &sealed)?, b"gate code 4711");

        assert!(matches!(
            open(&account, &KeySet::generate()?, &sealed),
            Err(Error::Decryption)
        ));
        assert!(matches!(
            open(&AccountId::from_bytes([8; 16]), &keys, &sealed),
            Err(Error::WrongRecipient)
        ));
        Ok(())
    }

    #[test]
    fn any_change_is_noticed() -> Result<()> {
        let account = AccountId::from_bytes([7; 16]);
        let keys = KeySet::generate()?;
        let sealed = seal(&account, &keys.xwing_public_key(), b"x")?;
        for at in [
            0,
            5,
            HEADER_LEN,
            HEADER_LEN + XWING_CIPHERTEXT_LEN,
            sealed.len() - 1,
        ] {
            let mut bad = sealed.clone();
            if let Some(b) = bad.get_mut(at) {
                *b ^= 1;
            }
            assert!(open(&account, &keys, &bad).is_err(), "byte {at}");
        }
        for short in [0, 1, HEADER_LEN, HEADER_LEN + XWING_CIPHERTEXT_LEN] {
            assert!(open(&account, &keys, sealed.get(..short).unwrap_or_default()).is_err());
        }
        Ok(())
    }

    #[test]
    fn the_size_says_little() -> Result<()> {
        let account = AccountId::from_bytes([7; 16]);
        let public = KeySet::generate()?.xwing_public_key();
        let len = |n: usize| seal(&account, &public, &vec![1; n]).map(|s| s.len());
        assert_eq!(len(0)?, len(1000)?);
        assert_ne!(len(1000)?, len(1100)?);
        Ok(())
    }
}
