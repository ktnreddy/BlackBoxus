//! The device-key providers for each platform (spec section 10.4): Windows
//! Hello, a fingerprint on Android, Touch ID or Face ID on Apple devices.
//! What they implement is `app_core::hello::HelloKeys`.

#[cfg(not(any(windows, target_os = "android")))]
use app_core::hello::FakeHello;
pub(crate) use app_core::hello::HelloKeys;
#[cfg(not(any(windows, target_os = "android", target_os = "macos", target_os = "ios")))]
use app_core::hello::Unavailable;

/// The provider for this build. Android uses [`fingerprint`] and Apple
/// devices [`touch_id`] instead.
#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "ios")))]
pub fn provider() -> Box<dyn HelloKeys> {
    #[cfg(windows)]
    {
        Box::new(windows_hello::WindowsHello)
    }
    #[cfg(not(windows))]
    {
        if cfg!(debug_assertions) && std::env::var_os("BLACKBOXUS_FAKE_HELLO").is_some() {
            Box::new(FakeHello::default())
        } else {
            Box::new(Unavailable)
        }
    }
}

/// Fingerprint (or face) unlock on Android, keeping its secret in files
/// in `dir`.
#[cfg(target_os = "android")]
pub fn fingerprint(app: tauri::AppHandle, dir: std::path::PathBuf) -> Box<dyn HelloKeys> {
    Box::new(app_core::hello::Fingerprint::new(
        android::PluginCipher::new(app),
        dir,
    ))
}

/// Touch ID or Face ID on a Mac, iPhone or iPad.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn touch_id(app: tauri::AppHandle) -> Box<dyn HelloKeys> {
    if cfg!(debug_assertions) && std::env::var_os("BLACKBOXUS_FAKE_HELLO").is_some() {
        Box::new(FakeHello::default())
    } else {
        Box::new(app_core::hello::apple::TouchId::new(move || {
            use tauri_plugin_biometric::BiometricExt;
            let status = app.biometric().status();
            app_core::hello::apple::Biometry {
                kind: if status.as_ref().is_ok_and(|s| {
                    matches!(
                        s.biometry_type,
                        tauri_plugin_biometric::BiometryType::FaceID
                    )
                }) {
                    "face_id"
                } else {
                    "touch_id"
                },
                available: status.as_ref().is_ok_and(|s| s.is_available),
                setup_needed: status.as_ref().is_ok_and(|s| {
                    !s.is_available
                        && matches!(
                            s.error_code.as_deref(),
                            Some("biometryNotEnrolled" | "passcodeNotSet")
                        )
                }),
            }
        }))
    }
}

#[cfg(windows)]
mod windows_hello {
    use windows::Security::Credentials::{
        KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
    };
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::core::{Array, HSTRING};
    use zeroize::Zeroizing;

    use super::HelloKeys;
    use crate::error::AppError;

    fn status_error(status: KeyCredentialStatus) -> AppError {
        if status == KeyCredentialStatus::UserCanceled {
            AppError::HelloCancelled
        } else if status == KeyCredentialStatus::NotFound {
            AppError::HelloMissing
        } else {
            AppError::HelloUnavailable
        }
    }

    pub(super) struct WindowsHello;

    impl HelloKeys for WindowsHello {
        fn available(&self) -> bool {
            KeyCredentialManager::IsSupportedAsync()
                .and_then(|op| op.join())
                .unwrap_or(false)
        }

        fn create(&self, name: &str) -> Result<(), AppError> {
            let result = KeyCredentialManager::RequestCreateAsync(
                &HSTRING::from(name),
                KeyCredentialCreationOption::ReplaceExisting,
            )
            .and_then(|op| op.join())
            .map_err(|_| AppError::HelloUnavailable)?;
            let status = result.Status().map_err(|_| AppError::HelloUnavailable)?;
            if status == KeyCredentialStatus::Success {
                Ok(())
            } else {
                Err(status_error(status))
            }
        }

        fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
            let opened = KeyCredentialManager::OpenAsync(&HSTRING::from(name))
                .and_then(|op| op.join())
                .map_err(|_| AppError::HelloUnavailable)?;
            let status = opened.Status().map_err(|_| AppError::HelloUnavailable)?;
            if status != KeyCredentialStatus::Success {
                return Err(status_error(status));
            }
            let credential = opened
                .Credential()
                .map_err(|_| AppError::HelloUnavailable)?;
            let data = CryptographicBuffer::CreateFromByteArray(challenge)
                .map_err(|_| AppError::HelloUnavailable)?;
            let signed = credential
                .RequestSignAsync(&data)
                .and_then(|op| op.join())
                .map_err(|_| AppError::HelloUnavailable)?;
            let status = signed.Status().map_err(|_| AppError::HelloUnavailable)?;
            if status != KeyCredentialStatus::Success {
                return Err(status_error(status));
            }
            let buffer = signed.Result().map_err(|_| AppError::HelloUnavailable)?;
            let mut bytes = Array::<u8>::new();
            CryptographicBuffer::CopyToByteArray(&buffer, &mut bytes)
                .map_err(|_| AppError::HelloUnavailable)?;
            Ok(Zeroizing::new(bytes.to_vec()))
        }

        fn delete(&self, name: &str) {
            // Best effort: the key may already be gone.
            let _ =
                KeyCredentialManager::DeleteAsync(&HSTRING::from(name)).and_then(|op| op.join());
        }
    }
}

/// Android's fingerprint or face unlock, through the Keystore.
///
/// Android has no deterministic signing key like Windows Hello's, so each
/// credential is a random 32-byte secret, encrypted with an AES-256-GCM
/// Keystore key that only works right after a strong biometric check
/// (`BiometricPrompt` with a `CryptoObject`). Android deletes that key when
/// someone adds a new fingerprint or face, which turns fingerprint unlock
/// off until it is set up again with the master password. The "signature"
/// is HMAC-SHA256 of the challenge under the secret: the same every time,
/// and only computable after the biometric check.
#[cfg(target_os = "android")]
mod android {
    use app_core::hello::{CipherStatus, FingerprintCipher};
    use tauri_plugin_biometric::{AuthOptions, BiometricExt};
    use zeroize::Zeroizing;

    use crate::error::AppError;

    /// The biometric plugin's Keystore key, which needs a fingerprint (or
    /// face) for each use.
    pub(super) struct PluginCipher {
        app: tauri::AppHandle,
    }

    impl PluginCipher {
        pub(super) fn new(app: tauri::AppHandle) -> Self {
            Self { app }
        }

        fn options(title: &str) -> AuthOptions {
            AuthOptions {
                title: Some(title.to_owned()),
                subtitle: Some("BlackBoxus".to_owned()),
                cancel_title: Some("Use master password".to_owned()),
                ..AuthOptions::default()
            }
        }
    }

    /// Sorts the plugin's failure into the app's errors, by the error
    /// codes in its Android code (BiometricPlugin.kt).
    fn failure(error: &tauri_plugin_biometric::Error) -> AppError {
        let text = format!("{error:?}");
        if text.contains("userCancel") || text.contains("systemCancel") {
            AppError::HelloCancelled
        } else if text.contains("biometryLockout") {
            AppError::HelloLockedOut
        } else if text.contains("biometryNotEnrolled") || text.contains("passcodeNotSet") {
            AppError::HelloUnavailable
        } else if text.contains("Failed to initialize the cipher")
            || text.contains("Failed to decrypt")
        {
            // The Keystore key no longer opens: Android invalidates it when
            // a fingerprint or face is added, or the screen lock removed.
            AppError::HelloMissing
        } else {
            AppError::HelloUnavailable
        }
    }

    impl FingerprintCipher for PluginCipher {
        fn status(&self) -> CipherStatus {
            match self.app.biometric().status() {
                Ok(s) if s.is_available => CipherStatus::Ready,
                Ok(s)
                    if matches!(
                        s.error_code.as_deref(),
                        Some("biometryNotEnrolled" | "passcodeNotSet")
                    ) =>
                {
                    CipherStatus::NotSetUp
                }
                _ => CipherStatus::Unavailable,
            }
        }

        fn seal(&self, plain: &str) -> Result<String, AppError> {
            let options = AuthOptions {
                data_to_encrypt: Some(plain.to_owned()),
                ..Self::options("Turn on fingerprint unlock")
            };
            self.app
                .biometric()
                .biometric_cipher("Confirm it's you".to_owned(), options)
                .map(|sealed| sealed.data)
                .map_err(|e| failure(&e))
        }

        fn open(&self, sealed: &str) -> Result<Zeroizing<String>, AppError> {
            let options = AuthOptions {
                data_to_decrypt: Some(sealed.to_owned()),
                ..Self::options("Unlock BlackBoxus")
            };
            self.app
                .biometric()
                .biometric_cipher("Use your fingerprint".to_owned(), options)
                .map(|opened| Zeroizing::new(opened.data))
                .map_err(|e| failure(&e))
        }
    }
}
