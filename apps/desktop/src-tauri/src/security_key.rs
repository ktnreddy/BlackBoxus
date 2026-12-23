//! Security keys plugged into the computer (spec section 4.9).
//!
//! Windows lets only itself talk to them, in its own window, which also
//! asks for the key's PIN. On a Mac and Linux the app talks to the key over
//! USB with Mozilla's library, the one in Firefox, and asks for the PIN.

use app_core::api::KeyAsk;
use zeroize::Zeroizing;

use crate::error::AppError;

/// How long a key has to answer.
const WAIT_MS: u32 = 60_000;
/// ES256, the one signature every security key makes.
const ES256: i64 = -7;

/// Asks a security key to add this account. Returns the client data and the
/// authenticator data (base64url).
///
/// # Errors
///
/// Returns why the key didn't answer; [`AppError::KeyPinNeeded`] to ask for
/// the PIN and try again.
pub(crate) fn add(
    ask: &KeyAsk,
    pin: Option<&Zeroizing<String>>,
) -> Result<(String, String), AppError> {
    let ids = ids(ask)?;
    let (client_data, auth_data) = device::add(ask, ids, pin)?;
    Ok((client_data, wire::b64(&auth_data)))
}

/// Asks one of the account's security keys to sign this sign-in. Returns
/// its answer as JSON, to give in place of a code.
///
/// # Errors
///
/// As [`add`].
pub(crate) fn sign(ask: &KeyAsk, pin: Option<&Zeroizing<String>>) -> Result<String, AppError> {
    let answer = device::sign(ask, ids(ask)?, pin)?;
    serde_json::to_string(&answer).map_err(|_| AppError::Internal)
}

/// Stops waiting for a key.
pub(crate) fn cancel() {
    device::cancel(true);
}

/// Forgets an earlier [`cancel`], before anything that ends with a key.
pub(crate) fn begin() {
    device::cancel(false);
}

fn ids(ask: &KeyAsk) -> Result<Vec<Vec<u8>>, AppError> {
    ask.keys
        .iter()
        .map(|k| wire::unb64(k, 1023).ok_or(AppError::KeyFailed))
        .collect()
}

#[cfg(windows)]
mod device {
    use webauthn_authenticator_rs::AuthenticatorBackend;
    use webauthn_authenticator_rs::prelude::Url;
    use webauthn_authenticator_rs::win10::Win10;
    use webauthn_rs_proto::{
        AllowCredentials, AuthenticatorAttachment, AuthenticatorSelectionCriteria,
        PubKeyCredParams, PublicKeyCredentialCreationOptions, PublicKeyCredentialDescriptor,
        PublicKeyCredentialRequestOptions, RelyingParty, ResidentKeyRequirement, User,
        UserVerificationPolicy,
    };

    use super::{AppError, ES256, KeyAsk, WAIT_MS, Zeroizing};

    const PUBLIC_KEY: &str = "public-key";

    /// The library writes the client data itself, from these two.
    fn parts(ask: &KeyAsk) -> Result<(Url, Vec<u8>), AppError> {
        let data = wire::unb64(&ask.client_data, 1024).ok_or(AppError::Internal)?;
        let data: serde_json::Value =
            serde_json::from_slice(&data).map_err(|_| AppError::Internal)?;
        let text = |name: &str| data.get(name).and_then(serde_json::Value::as_str);
        let origin = text("origin")
            .and_then(|o| Url::parse(o).ok())
            .ok_or(AppError::Internal)?;
        let challenge = text("challenge")
            .and_then(|c| wire::unb64(c, 64))
            .ok_or(AppError::Internal)?;
        Ok((origin, challenge))
    }

    pub(super) fn add(
        ask: &KeyAsk,
        ids: Vec<Vec<u8>>,
        _pin: Option<&Zeroizing<String>>,
    ) -> Result<(String, Vec<u8>), AppError> {
        let (origin, challenge) = parts(ask)?;
        let mut user = [0_u8; 16];
        getrandom::fill(&mut user).map_err(|_| AppError::Internal)?;
        let options = PublicKeyCredentialCreationOptions {
            rp: RelyingParty {
                name: "BlackBoxus".into(),
                id: ask.rp_id.clone(),
            },
            // Nothing about the account is left on the key.
            user: User {
                id: user.to_vec(),
                name: "BlackBoxus".into(),
                display_name: "BlackBoxus".into(),
            },
            challenge,
            pub_key_cred_params: vec![PubKeyCredParams {
                alg: ES256,
                type_: PUBLIC_KEY.into(),
            }],
            timeout: Some(WAIT_MS),
            exclude_credentials: Some(
                ids.into_iter()
                    .map(|id| PublicKeyCredentialDescriptor {
                        type_: PUBLIC_KEY.into(),
                        id,
                        transports: None,
                    })
                    .collect(),
            ),
            authenticator_selection: Some(AuthenticatorSelectionCriteria {
                authenticator_attachment: Some(AuthenticatorAttachment::CrossPlatform),
                resident_key: Some(ResidentKeyRequirement::Discouraged),
                require_resident_key: false,
                // A second step: having the key is what counts.
                user_verification: UserVerificationPolicy::Discouraged_DO_NOT_USE,
            }),
            hints: None,
            attestation: None,
            attestation_formats: None,
            extensions: None,
        };
        let made = Win10::default()
            .perform_register(origin, options, WAIT_MS)
            .map_err(|_| AppError::KeyFailed)?;
        let auth_data = app_core::api::auth_data_of(&made.response.attestation_object)
            .ok_or(AppError::KeyFailed)?;
        Ok((
            wire::b64(&made.response.client_data_json),
            auth_data.to_vec(),
        ))
    }

    pub(super) fn sign(
        ask: &KeyAsk,
        ids: Vec<Vec<u8>>,
        _pin: Option<&Zeroizing<String>>,
    ) -> Result<wire::KeyAnswer, AppError> {
        let (origin, challenge) = parts(ask)?;
        let options = PublicKeyCredentialRequestOptions {
            challenge,
            timeout: Some(WAIT_MS),
            rp_id: ask.rp_id.clone(),
            allow_credentials: ids
                .into_iter()
                .map(|id| AllowCredentials {
                    type_: PUBLIC_KEY.into(),
                    id,
                    transports: None,
                })
                .collect(),
            user_verification: UserVerificationPolicy::Discouraged_DO_NOT_USE,
            hints: None,
            extensions: None,
        };
        let answer = Win10::default()
            .perform_auth(origin, options, WAIT_MS)
            .map_err(|_| AppError::KeyFailed)?;
        Ok(wire::KeyAnswer {
            id: wire::b64(&answer.raw_id),
            client_data: wire::b64(&answer.response.client_data_json),
            auth_data: wire::b64(&answer.response.authenticator_data),
            signature: wire::b64(&answer.response.signature),
        })
    }

    /// Windows' window has its own Cancel.
    pub(super) const fn cancel(_stop: bool) {}
}

#[cfg(not(windows))]
mod device {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::time::Duration;

    use authenticator::authenticatorservice::{AuthenticatorService, RegisterArgs, SignArgs};
    use authenticator::crypto::COSEAlgorithm;
    use authenticator::ctap2::server::{
        AuthenticationExtensionsClientInputs, PublicKeyCredentialDescriptor,
        PublicKeyCredentialParameters, PublicKeyCredentialUserEntity, RelyingParty,
        ResidentKeyRequirement, Transport, UserVerificationRequirement,
    };
    use authenticator::errors::{AuthenticatorError, PinError};
    use authenticator::statecallback::StateCallback;
    use authenticator::{Pin, StatusPinUv, StatusUpdate};

    use super::{AppError, ES256, KeyAsk, WAIT_MS, Zeroizing};

    static CANCELLED: AtomicBool = AtomicBool::new(false);

    pub(super) fn cancel(stop: bool) {
        CANCELLED.store(stop, Ordering::SeqCst);
    }

    fn service() -> Result<AuthenticatorService, AppError> {
        let mut service = AuthenticatorService::new().map_err(|_| AppError::KeyFailed)?;
        service.add_u2f_usb_hid_platform_transports();
        Ok(service)
    }

    fn hash(ask: &KeyAsk) -> Result<[u8; 32], AppError> {
        wire::unb64_array(&ask.client_data_hash).ok_or(AppError::Internal)
    }

    fn descriptors(ids: Vec<Vec<u8>>) -> Vec<PublicKeyCredentialDescriptor> {
        ids.into_iter()
            .map(|id| PublicKeyCredentialDescriptor {
                id,
                transports: vec![Transport::USB],
            })
            .collect()
    }

    fn origin(ask: &KeyAsk) -> String {
        format!("https://{}", ask.rp_id)
    }

    /// Waits for `done`, answering the key's questions meanwhile. Whatever
    /// goes wrong, the key is told to stop.
    fn wait<T>(
        service: &mut AuthenticatorService,
        status: &Receiver<StatusUpdate>,
        done: &Receiver<Result<T, AuthenticatorError>>,
        pin: Option<&Zeroizing<String>>,
    ) -> Result<T, AppError> {
        let mut pin = pin;
        let result = loop {
            if CANCELLED.load(Ordering::SeqCst) {
                break Err(AppError::KeyNoAnswer);
            }
            while let Ok(update) = status.try_recv() {
                let StatusUpdate::PinUvError(question) = update else {
                    continue;
                };
                let refused = match question {
                    // Tried once: asking again would use up the key's tries.
                    StatusPinUv::PinRequired(send) => match pin.take() {
                        Some(p) => {
                            let _ = send.send(Pin::new(p));
                            continue;
                        }
                        None => AppError::KeyPinNeeded,
                    },
                    StatusPinUv::InvalidPin(..)
                    | StatusPinUv::PinIsTooShort
                    | StatusPinUv::PinIsTooLong(_) => AppError::KeyWrongPin,
                    StatusPinUv::PinAuthBlocked | StatusPinUv::PinBlocked => AppError::KeyLocked,
                    // A finger not recognised: the key lets it be tried again.
                    _ => continue,
                };
                let _ = service.cancel();
                return Err(refused);
            }
            match done.recv_timeout(Duration::from_millis(100)) {
                Ok(answer) => break answer.map_err(refusal),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break Err(AppError::KeyFailed),
            }
        };
        if result.is_err() {
            let _ = service.cancel();
        }
        result
    }

    fn refusal(e: AuthenticatorError) -> AppError {
        match e {
            AuthenticatorError::CredentialExcluded => AppError::KeyAlreadyAdded,
            AuthenticatorError::PinError(PinError::PinRequired) => AppError::KeyPinNeeded,
            AuthenticatorError::PinError(PinError::PinAuthBlocked | PinError::PinBlocked) => {
                AppError::KeyLocked
            }
            AuthenticatorError::PinError(PinError::InvalidPin(_)) => AppError::KeyWrongPin,
            // How the library says that the time ran out.
            AuthenticatorError::U2FToken(_) | AuthenticatorError::CancelledByUser => {
                AppError::KeyNoAnswer
            }
            _ => AppError::KeyFailed,
        }
    }

    /// Where the library sends its one answer.
    fn answer_to<T: Send + 'static>(
        send: Sender<Result<T, AuthenticatorError>>,
    ) -> StateCallback<Result<T, AuthenticatorError>> {
        StateCallback::new(Box::new(move |r| {
            let _ = send.send(r);
        }))
    }

    pub(super) fn add(
        ask: &KeyAsk,
        ids: Vec<Vec<u8>>,
        pin: Option<&Zeroizing<String>>,
    ) -> Result<(String, Vec<u8>), AppError> {
        let mut user = [0_u8; 16];
        getrandom::fill(&mut user).map_err(|_| AppError::Internal)?;
        let args = RegisterArgs {
            client_data_hash: hash(ask)?,
            relying_party: RelyingParty {
                id: ask.rp_id.clone(),
                name: Some("BlackBoxus".into()),
            },
            origin: origin(ask),
            // Nothing about the account is left on the key.
            user: PublicKeyCredentialUserEntity {
                id: user.to_vec(),
                name: Some("BlackBoxus".into()),
                display_name: None,
            },
            pub_cred_params: vec![PublicKeyCredentialParameters {
                alg: COSEAlgorithm::try_from(ES256).map_err(|_| AppError::Internal)?,
            }],
            exclude_list: descriptors(ids),
            // A second step: having the key is what counts.
            user_verification_req: UserVerificationRequirement::Discouraged,
            resident_key_req: ResidentKeyRequirement::Discouraged,
            extensions: AuthenticationExtensionsClientInputs::default(),
            pin: None,
            use_ctap1_fallback: false,
        };
        let mut service = service()?;
        let (status_to, status) = channel();
        let (done_to, done) = channel();
        service
            .register(WAIT_MS.into(), args, status_to, answer_to(done_to))
            .map_err(|_| AppError::KeyFailed)?;
        let made = wait(&mut service, &status, &done, pin)?;
        Ok((ask.client_data.clone(), made.att_obj.auth_data.to_vec()))
    }

    pub(super) fn sign(
        ask: &KeyAsk,
        ids: Vec<Vec<u8>>,
        pin: Option<&Zeroizing<String>>,
    ) -> Result<wire::KeyAnswer, AppError> {
        let only = match ids.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        };
        let args = SignArgs {
            client_data_hash: hash(ask)?,
            origin: origin(ask),
            relying_party_id: ask.rp_id.clone(),
            allow_list: descriptors(ids),
            user_verification_req: UserVerificationRequirement::Discouraged,
            user_presence_req: true,
            extensions: AuthenticationExtensionsClientInputs::default(),
            pin: None,
            use_ctap1_fallback: false,
        };
        let mut service = service()?;
        let (status_to, status) = channel();
        let (done_to, done) = channel();
        service
            .sign(WAIT_MS.into(), args, status_to, answer_to(done_to))
            .map_err(|_| AppError::KeyFailed)?;
        let made = wait(&mut service, &status, &done, pin)?.assertion;
        // A key may leave its ID out when there was only one to choose.
        let id = made
            .credentials
            .map(|c| c.id)
            .or(only)
            .ok_or(AppError::KeyFailed)?;
        Ok(wire::KeyAnswer {
            id: wire::b64(&id),
            client_data: ask.client_data.clone(),
            auth_data: wire::b64(&made.auth_data.to_vec()),
            signature: wire::b64(&made.signature),
        })
    }
}
