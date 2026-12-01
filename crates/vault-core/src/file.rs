//! Attached files (spec section 6.11).
//!
//! Each file is encrypted on its own, with a fresh random key that is kept
//! in the item's attachment field, so only someone who can open the item
//! can open the file, and sharing the vault shares its files:
//!
//! ```text
//! sealed = nonce (24 bytes) || XChaCha20-Poly1305(key, nonce, file, aad)
//! aad    = "BlackBoxus file v1" || vault_id || file_id
//! ```
//!
//! The server stores the sealed file in pieces under the vault and the
//! file's random ID, and never sees the key.

use zeroize::Zeroizing;

use crate::VaultId;
use crate::error::{Error, Result};
use crate::key::SymmetricKey;
use crate::{aead, random};

/// Bytes in a file's ID.
pub const FILE_ID_LEN: usize = 16;
/// Largest file that can be attached: 5 MiB.
pub const MAX_FILE_BYTES: usize = 5 << 20;
/// Largest sealed file: the file, its nonce and tag.
pub const MAX_SEALED_FILE_BYTES: usize = MAX_FILE_BYTES + aead::NONCE_LEN + aead::TAG_LEN;

const AAD_PREFIX: &[u8] = b"BlackBoxus file v1";

/// A file encrypted for upload: its new ID and key, and the sealed bytes.
pub struct SealedFile {
    /// Its ID, random, used to store it.
    pub id: [u8; FILE_ID_LEN],
    /// Its key, kept only in the item.
    pub key: Zeroizing<[u8; 32]>,
    /// Nonce and ciphertext, sent to the server.
    pub sealed: Vec<u8>,
}

fn aad(vault: &VaultId, id: &[u8; FILE_ID_LEN]) -> Vec<u8> {
    [AAD_PREFIX, vault.as_bytes(), id].concat()
}

/// Encrypts a file to attach to an item in `vault`.
///
/// # Errors
///
/// Returns [`Error::ItemTooLarge`] past [`MAX_FILE_BYTES`], or
/// [`Error::RandomUnavailable`].
pub fn seal_file(vault: &VaultId, file: &[u8]) -> Result<SealedFile> {
    if file.len() > MAX_FILE_BYTES {
        return Err(Error::ItemTooLarge);
    }
    let id = random::bytes::<FILE_ID_LEN>()?;
    let key = Zeroizing::new(random::bytes::<32>()?);
    let sealed = aead::seal(&SymmetricKey::from_bytes(*key), file, &aad(vault, &id))?;
    Ok(SealedFile { id, key, sealed })
}

/// Decrypts an attached file.
///
/// # Errors
///
/// Returns [`Error::Decryption`] if the key, vault, ID or bytes don't match.
pub fn open_file(
    vault: &VaultId,
    id: &[u8; FILE_ID_LEN],
    key: &[u8; 32],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    aead::open(&SymmetricKey::from_bytes(*key), sealed, &aad(vault, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_open_only_where_they_were_attached() {
        let vault = VaultId::from_bytes([1; 16]);
        let file = seal_file(&vault, b"%PDF-1.7 passport scan").unwrap();
        assert_eq!(
            open_file(&vault, &file.id, &file.key, &file.sealed)
                .unwrap()
                .as_slice(),
            b"%PDF-1.7 passport scan"
        );
        // Another vault, another ID, another key, or changed bytes: refused.
        let other = VaultId::from_bytes([2; 16]);
        assert!(open_file(&other, &file.id, &file.key, &file.sealed).is_err());
        let mut id = file.id;
        id[0] ^= 1;
        assert!(open_file(&vault, &id, &file.key, &file.sealed).is_err());
        let mut key = *file.key;
        key[0] ^= 1;
        assert!(open_file(&vault, &file.id, &key, &file.sealed).is_err());
        let mut sealed = file.sealed.clone();
        sealed[30] ^= 1;
        assert!(open_file(&vault, &file.id, &file.key, &sealed).is_err());

        assert!(seal_file(&vault, &vec![0; MAX_FILE_BYTES + 1]).is_err());
        let big = seal_file(&vault, &vec![7; MAX_FILE_BYTES]).unwrap();
        assert_eq!(big.sealed.len(), MAX_SEALED_FILE_BYTES);
    }
}
