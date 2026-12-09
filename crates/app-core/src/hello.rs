//! Unlocking with a key the device keeps behind a user check: Windows
//! Hello, a fingerprint, Touch ID or Face ID (spec section 10.4). This is
//! what the apps implement for their platform.
//!
//! Windows Hello keeps a non-exportable RSA key in the TPM for each named
//! credential and only uses it after the user's face, fingerprint or PIN.
//! Signing a fixed challenge with it gives the same signature every time
//! (RSA with PKCS #1 v1.5 padding is deterministic), and the device key is
//! derived from that signature. The signature, and so the device key, can
//! only be produced on this computer, by this Windows user, after Hello.
//!
//! Android (fingerprint) and Apple devices (Touch ID, Face ID) keep a random
//! secret that the system releases only after a biometric check, and "sign"
//! with an HMAC keyed by it, which is just as deterministic.

use zeroize::Zeroizing;

use crate::error::AppError;

/// Something that holds a key behind a user check and signs with it.
pub trait HelloKeys: Send + Sync {
    /// Whether it can be used on this computer.
    fn available(&self) -> bool;
    /// Whether the hardware is there but nothing is set up yet (no
    /// fingerprint, face or screen lock), so the user can be told how.
    fn setup_needed(&self) -> bool {
        false
    }
    /// What the person knows it as, for the screens: `windows_hello`,
    /// `fingerprint`, `touch_id` or `face_id`.
    fn kind(&self) -> &'static str {
        "windows_hello"
    }
    /// Creates (or replaces) the named key, asking the user to verify.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::HelloCancelled`] or [`AppError::HelloUnavailable`].
    fn create(&self, name: &str) -> Result<(), AppError>;
    /// Signs `challenge` with the named key, asking the user to verify.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::HelloCancelled`], or [`AppError::HelloMissing`]
    /// if the key no longer exists.
    fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError>;
    /// Deletes the named key, if it exists.
    fn delete(&self, name: &str);
}

/// Nothing to unlock with: systems without a method yet.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unavailable;

impl HelloKeys for Unavailable {
    fn available(&self) -> bool {
        false
    }
    fn create(&self, _: &str) -> Result<(), AppError> {
        Err(AppError::HelloUnavailable)
    }
    fn sign(&self, _: &str, _: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
        Err(AppError::HelloUnavailable)
    }
    fn delete(&self, _: &str) {}
}

/// The development stand-in, for tests.
#[cfg(test)]
pub fn fake() -> Box<dyn HelloKeys> {
    Box::new(FakeHello::default())
}

/// A stand-in for development on Linux, enabled with
/// `BLACKBOXUS_FAKE_HELLO=1` in debug builds only. It has no user check
/// and its keys live in memory.
mod fake {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    use sha2::{Digest, Sha256};
    use zeroize::Zeroizing;

    use super::HelloKeys;
    use crate::error::AppError;

    /// Keys in memory, with no user check.
    #[derive(Default)]
    pub struct FakeHello {
        keys: Mutex<HashMap<String, [u8; 32]>>,
    }

    impl HelloKeys for FakeHello {
        fn available(&self) -> bool {
            true
        }
        fn create(&self, name: &str) -> Result<(), AppError> {
            let mut key = [0_u8; 32];
            getrandom::fill(&mut key).map_err(|_| AppError::Internal)?;
            self.keys
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(name.to_owned(), key);
            Ok(())
        }
        fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
            let keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
            let key = keys.get(name).ok_or(AppError::HelloMissing)?;
            Ok(Zeroizing::new(
                Sha256::new()
                    .chain_update(key)
                    .chain_update(challenge)
                    .finalize()
                    .to_vec(),
            ))
        }
        fn delete(&self, name: &str) {
            self.keys
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(name);
        }
    }
}

pub use fake::FakeHello;

/// What [`FingerprintCipher::status`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherStatus {
    /// The device can check a fingerprint or face now.
    Ready,
    /// It could, once a fingerprint or a screen lock is set up.
    NotSetUp,
    /// It can't.
    Unavailable,
}

/// A key in the phone's Keystore that encrypts and decrypts only after a
/// fingerprint or face check. The app implements it with the system's
/// prompt; [`Fingerprint`] does the rest.
pub trait FingerprintCipher: Send + Sync {
    /// Whether the key can be used.
    fn status(&self) -> CipherStatus;

    /// Encrypts `plain` after a check. The result is text, kept in a file.
    ///
    /// # Errors
    ///
    /// [`AppError::HelloCancelled`] if the person cancels, or another
    /// `Hello` error.
    fn seal(&self, plain: &str) -> Result<String, AppError>;

    /// Decrypts what [`FingerprintCipher::seal`] returned, after a check.
    ///
    /// # Errors
    ///
    /// [`AppError::HelloMissing`] if the key no longer opens it (the
    /// phone's fingerprints or screen lock changed), or as `seal`.
    fn open(&self, sealed: &str) -> Result<Zeroizing<String>, AppError>;
}

/// Device keys on a phone: a random 32-byte secret per name, encrypted
/// by a [`FingerprintCipher`] and kept in a file in the app's folder.
/// Signing is an HMAC of the challenge with that secret.
pub struct Fingerprint<C> {
    cipher: C,
    dir: std::path::PathBuf,
    /// The secret just created, so turning unlock on needs one
    /// fingerprint check, not two. Taken by the next `sign`.
    fresh: std::sync::Mutex<Option<(String, Zeroizing<[u8; 32]>)>>,
}

impl<C: FingerprintCipher> Fingerprint<C> {
    /// Keys encrypted by `cipher`, kept in `dir`.
    pub fn new(cipher: C, dir: std::path::PathBuf) -> Self {
        Self {
            cipher,
            dir,
            fresh: std::sync::Mutex::new(None),
        }
    }

    /// The file holding the encrypted secret for `name`.
    fn file_name(name: &str) -> String {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(name.as_bytes());
        let short: Vec<u8> = digest.iter().take(12).copied().collect();
        format!("fingerprint-{}.txt", wire::b64(&short))
    }
}

impl<C: FingerprintCipher> HelloKeys for Fingerprint<C> {
    fn kind(&self) -> &'static str {
        "fingerprint"
    }

    fn available(&self) -> bool {
        self.cipher.status() == CipherStatus::Ready
    }

    fn setup_needed(&self) -> bool {
        self.cipher.status() == CipherStatus::NotSetUp
    }

    fn create(&self, name: &str) -> Result<(), AppError> {
        let mut secret = Zeroizing::new([0_u8; 32]);
        getrandom::fill(secret.as_mut()).map_err(|_| AppError::Internal)?;
        let plain = Zeroizing::new(wire::b64(secret.as_ref()));
        let sealed = self.cipher.seal(&plain)?;
        crate::storage::write_atomically(&self.dir, &Self::file_name(name), sealed.as_bytes())?;
        *self
            .fresh
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((name.to_owned(), secret));
        Ok(())
    }

    fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
        use hmac::{Hmac, KeyInit, Mac};
        let fresh = self
            .fresh
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .filter(|(n, _)| n == name);
        let secret = if let Some((_, secret)) = fresh {
            secret
        } else {
            let sealed = std::fs::read_to_string(self.dir.join(Self::file_name(name)))
                .map_err(|_| AppError::HelloMissing)?;
            let opened = self.cipher.open(&sealed)?;
            let bytes = wire::unb64_array::<32>(&opened).ok_or(AppError::HelloMissing)?;
            Zeroizing::new(bytes)
        };
        let mut mac = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(secret.as_ref())
            .map_err(|_| AppError::Internal)?;
        mac.update(challenge);
        Ok(Zeroizing::new(mac.finalize().into_bytes().to_vec()))
    }

    fn delete(&self, name: &str) {
        // Best effort: the file may already be gone.
        let _ = std::fs::remove_file(self.dir.join(Self::file_name(name)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Encrypts" by reversing, and counts the checks asked for.
    #[derive(Default)]
    struct Reverse {
        checks: std::sync::atomic::AtomicUsize,
    }

    impl FingerprintCipher for &Reverse {
        fn status(&self) -> CipherStatus {
            CipherStatus::Ready
        }
        fn seal(&self, plain: &str) -> Result<String, AppError> {
            self.checks
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(plain.chars().rev().collect())
        }
        fn open(&self, sealed: &str) -> Result<Zeroizing<String>, AppError> {
            self.checks
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Zeroizing::new(sealed.chars().rev().collect()))
        }
    }

    fn checks(cipher: &Reverse) -> usize {
        cipher.checks.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[test]
    fn a_new_key_signs_once_without_asking_again_then_opens_its_file() {
        let dir = std::env::temp_dir().join(format!("bbx-fp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cipher = Reverse::default();
        let keys = Fingerprint::new(&cipher, dir.clone());

        keys.create("account").unwrap_or_else(|e| panic!("{e:?}"));
        let first = keys
            .sign("account", b"challenge")
            .unwrap_or_else(|e| panic!("{e:?}"));
        // Turning unlock on asked once, to seal.
        assert_eq!(checks(&cipher), 1);

        let again = keys
            .sign("account", b"challenge")
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(*first, *again);
        assert_eq!(checks(&cipher), 2);
        // Another challenge, another answer.
        let other = keys
            .sign("account", b"other")
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_ne!(*first, *other);

        keys.delete("account");
        assert_eq!(
            keys.sign("account", b"challenge").err(),
            Some(AppError::HelloMissing)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn files_keep_the_names_earlier_versions_gave_them() {
        // Changing this would turn fingerprint unlock off after an update.
        // The first 12 bytes of SHA-256("account"), in base64url.
        assert_eq!(
            Fingerprint::<&Reverse>::file_name("account"),
            "fingerprint-mvIRMpsvyC5e_pBg.txt"
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod apple {
    //! The secret is a keychain item in the "data protection" keychain with
    //! an access control of `biometryCurrentSet`: the system hands it over
    //! only after Touch ID or Face ID with the fingers or face enrolled when
    //! it was made. Enrolling another one, or removing the passcode, makes
    //! it unreadable for good, so unlock turns off (as on Android). It is
    //! "this device only": never in backups or on another device.
    //!
    //! On a Mac the data protection keychain needs a signed app; an
    //! unsigned build reports Touch ID as unavailable.

    use std::sync::OnceLock;

    use hmac::{Hmac, KeyInit, Mac};
    use security_framework::access_control::{ProtectionMode, SecAccessControl};
    use security_framework::passwords::{
        AccessControlOptions, PasswordOptions, delete_generic_password_options, generic_password,
        set_generic_password_options,
    };
    use sha2::Sha256;
    use zeroize::Zeroizing;

    use super::HelloKeys;
    use crate::error::AppError;

    /// What the device says about Touch ID or Face ID right now.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Biometry {
        /// `face_id` or `touch_id`.
        pub kind: &'static str,
        /// Set up and allowed for this app.
        pub available: bool,
        /// Not set up yet: no face or fingers enrolled, or no passcode.
        pub setup_needed: bool,
    }

    const SERVICE: &str = "BlackBoxus device unlock";

    // Security framework result codes (SecBase.h).
    const USER_CANCELED: i32 = -128;
    const AUTH_FAILED: i32 = -25293;
    const ITEM_NOT_FOUND: i32 = -25300;

    /// Touch ID or Face ID unlock. The app says what the device has
    /// (from `LAContext`, or Tauri's biometric plugin); the keychain does
    /// the rest, and shows the system's prompt itself.
    pub struct TouchId {
        status: Box<dyn Fn() -> Biometry + Send + Sync>,
    }

    impl TouchId {
        /// Touch ID or Face ID, with `status` saying what the device has.
        pub fn new(status: impl Fn() -> Biometry + Send + Sync + 'static) -> Self {
            Self {
                status: Box::new(status),
            }
        }
    }

    fn options(name: &str) -> PasswordOptions {
        let mut options = PasswordOptions::new_generic_password(SERVICE, name);
        options.use_protected_keychain();
        options
    }

    /// Whether this build may use the data protection keychain: always on
    /// iOS; on a Mac only when the app is signed with an application
    /// identifier. Tried once with a harmless item.
    fn keychain_usable() -> bool {
        static USABLE: OnceLock<bool> = OnceLock::new();
        *USABLE.get_or_init(|| {
            let probe = "probe";
            let written = set_generic_password_options(b"probe", options(probe)).is_ok();
            // Best effort: the probe may not have been written.
            let _ = delete_generic_password_options(options(probe));
            written
        })
    }

    fn failure(code: i32) -> AppError {
        match code {
            USER_CANCELED => AppError::HelloCancelled,
            AUTH_FAILED => AppError::HelloLockedOut,
            // Gone, or made unreadable by a change to Touch ID or Face ID.
            ITEM_NOT_FOUND => AppError::HelloMissing,
            _ => AppError::HelloUnavailable,
        }
    }

    impl HelloKeys for TouchId {
        fn kind(&self) -> &'static str {
            (self.status)().kind
        }

        fn available(&self) -> bool {
            (self.status)().available && keychain_usable()
        }

        fn setup_needed(&self) -> bool {
            (self.status)().setup_needed
        }

        fn create(&self, name: &str) -> Result<(), AppError> {
            if !self.available() {
                return Err(AppError::HelloUnavailable);
            }
            let mut secret = Zeroizing::new([0_u8; 32]);
            getrandom::fill(secret.as_mut()).map_err(|_| AppError::Internal)?;
            let access = SecAccessControl::create_with_protection(
                Some(ProtectionMode::AccessibleWhenPasscodeSetThisDeviceOnly),
                AccessControlOptions::BIOMETRY_CURRENT_SET.bits(),
            )
            .map_err(|_| AppError::HelloUnavailable)?;
            // Replacing an item behind Touch ID would ask for it; a fresh one
            // doesn't, so the first unlock is the only check.
            let _ = delete_generic_password_options(options(name));
            let mut item = options(name);
            item.set_access_control(access);
            item.set_label("BlackBoxus unlock");
            set_generic_password_options(secret.as_ref(), item).map_err(|e| failure(e.code()))
        }

        fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
            let secret =
                Zeroizing::new(generic_password(options(name)).map_err(|e| failure(e.code()))?);
            if secret.len() != 32 {
                return Err(AppError::HelloMissing);
            }
            let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&secret)
                .map_err(|_| AppError::Internal)?;
            mac.update(challenge);
            Ok(Zeroizing::new(mac.finalize().into_bytes().to_vec()))
        }

        fn delete(&self, name: &str) {
            // Best effort: it may already be gone.
            let _ = delete_generic_password_options(options(name));
        }
    }
}
