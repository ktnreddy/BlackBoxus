//! The device-key providers for each platform (spec section 10.4): Windows
//! Hello, or Touch ID on a Mac.
//! What they implement is `app_core::hello::HelloKeys`.

#[cfg(not(windows))]
use app_core::hello::FakeHello;
pub(crate) use app_core::hello::HelloKeys;
#[cfg(not(any(windows, target_os = "macos")))]
use app_core::hello::Unavailable;

/// The provider for this build. A Mac uses `touch_id` instead.
#[cfg(not(target_os = "macos"))]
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

/// Touch ID on a Mac.
#[cfg(target_os = "macos")]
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
