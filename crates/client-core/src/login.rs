//! Signing in and unlocking (spec sections 3.8, 4.5 and 5.4).
//!
//! ```text
//! Login::start ─► POST /v1/prelogin ─► Login::prelogin
//!   ─► POST /v1/login/start ─► LoginStarted::key_exchange
//!   ─► POST /v1/login/finish ─► LoginFinishing::finished
//!   ─► GET /v1/keyset ─► Unlocking::unlock ─► Unlocked
//! ```

use serde::{Deserialize, Serialize};
use vault_core::login::{LoginState, start_login};
use vault_core::{
    AccountId, AccountKeys, AccountSalt, ClientIdentity, KdfParams, KeySet, MasterPassword,
    SecretKey, ServerIdentity, UnlockMethod, WRAPPED_KEY_SET_LEN, derive_account_keys,
};
use wire::{
    KdfJson, KeySetResponse, LoginFinishRequest, LoginStartRequest, LoginStartResponse,
    PreloginRequest, PreloginResponse, b64,
};

use crate::http::{Method, Request, Response, Session, field, field_array};
use crate::{ClientError, Result};

const MAX_OPAQUE_BYTES: usize = 1024;

/// A login waiting for the account's salt and parameters.
#[derive(Debug)]
pub struct Login {
    identity: ClientIdentity,
    server: ServerIdentity,
}

impl Login {
    /// Starts signing in.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Crypto`] for an invalid email address.
    pub fn start(email: &str, server: &ServerIdentity) -> Result<(Self, Request)> {
        let identity = ClientIdentity::new(email)?;
        let request = Request::json(
            Method::Post,
            "/v1/prelogin".into(),
            &PreloginRequest {
                email: identity.as_str().into(),
            },
            None,
        )?;
        Ok((
            Self {
                identity,
                server: server.clone(),
            },
            request,
        ))
    }

    /// Derives the account keys with the salt and parameters the server
    /// sent. The parameters are checked against fixed bounds first, so a
    /// malicious server cannot weaken the derivation (spec section 3.4).
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Crypto`] for parameters out of bounds, or a
    /// server error.
    pub fn prelogin(
        self,
        response: &Response,
        password: &str,
        secret_key: &SecretKey,
    ) -> Result<(LoginStarted, Request)> {
        let answer: PreloginResponse = response.parse()?;
        let salt = AccountSalt::from_bytes(field_array(&answer.salt)?);
        let kdf = KdfParams::from(answer.kdf);
        let password = MasterPassword::new(password)?;
        let keys = derive_account_keys(&password, secret_key, &salt, &kdf)?;
        let (state, ke1) = start_login(&keys.opaque_password)?;
        let request = Request::json(
            Method::Post,
            "/v1/login/start".into(),
            &LoginStartRequest {
                email: self.identity.as_str().into(),
                ke1: b64(&ke1),
            },
            None,
        )?;
        Ok((
            LoginStarted {
                identity: self.identity,
                server: self.server,
                keys,
                state,
                salt,
                kdf,
            },
            request,
        ))
    }
}

/// A login waiting for the server's `KE2`.
pub struct LoginStarted {
    identity: ClientIdentity,
    server: ServerIdentity,
    keys: AccountKeys,
    state: LoginState,
    salt: AccountSalt,
    kdf: KdfParams,
}

impl core::fmt::Debug for LoginStarted {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoginStarted").finish_non_exhaustive()
    }
}

impl LoginStarted {
    /// Checks the server's `KE2`, which proves it holds this account's
    /// registration and the client holds the right credentials.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::WrongCredentials`] if the password or Secret
    /// Key is wrong or the address has no account (indistinguishable by
    /// design), or [`ClientError::RateLimited`].
    pub fn key_exchange(self, response: &Response) -> Result<(LoginFinishing, Request)> {
        self.key_exchange_from(response, None)
    }

    /// As [`Self::key_exchange`], naming the device signing in with the
    /// random ID it keeps (16 bytes, base64url), so the server can tell
    /// whether the account has used it before.
    ///
    /// # Errors
    ///
    /// As [`Self::key_exchange`].
    pub fn key_exchange_from(
        self,
        response: &Response,
        device: Option<&str>,
    ) -> Result<(LoginFinishing, Request)> {
        let answer: LoginStartResponse = response.parse()?;
        let ke2 = field(&answer.ke2, MAX_OPAQUE_BYTES)?;
        let finish = self
            .state
            .finish(
                &self.keys.opaque_password,
                &ke2,
                &self.identity,
                &self.server,
            )
            .map_err(|_| ClientError::WrongCredentials)?;
        let request = Request::json(
            Method::Post,
            "/v1/login/finish".into(),
            &LoginFinishRequest {
                login_id: answer.login_id,
                ke3: b64(&finish.ke3),
                device: device.map(str::to_owned),
            },
            None,
        )?;
        Ok((
            LoginFinishing {
                keys: self.keys,
                token: finish.session_token,
                salt: self.salt,
                kdf: self.kdf,
            },
            request,
        ))
    }
}

/// A login waiting for the server to accept `KE3`.
pub struct LoginFinishing {
    keys: AccountKeys,
    token: vault_core::login::SessionToken,
    salt: AccountSalt,
    kdf: KdfParams,
}

impl core::fmt::Debug for LoginFinishing {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoginFinishing").finish_non_exhaustive()
    }
}

impl LoginFinishing {
    /// Checks the server accepted the login, and returns the request that
    /// downloads the wrapped key set.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::WrongCredentials`] if the server rejected
    /// `KE3`, or [`ClientError::RateLimited`].
    pub fn finished(self, response: &Response) -> Result<(Unlocking, Request)> {
        response.ok().map_err(|e| match e {
            ClientError::SignedOut => ClientError::WrongCredentials,
            other => other,
        })?;
        // Older servers answer `{}`; anything unreadable means nothing was
        // cancelled.
        let answer = response
            .parse::<wire::LoginFinishResponse>()
            .unwrap_or_default();
        let deletion_cancelled = answer.deletion_cancelled;
        let two_step = answer.two_step;
        let request = Request {
            method: Method::Get,
            path: "/v1/keyset".into(),
            body: None,
            authorization: Some(format!("Bearer {}", b64(self.token.as_bytes()))),
        };
        Ok((
            Unlocking {
                keys: self.keys,
                token: self.token,
                salt: self.salt,
                kdf: self.kdf,
                deletion_cancelled,
                two_step,
            },
            request,
        ))
    }
}

/// A signed-in login waiting for the wrapped key set.
pub struct Unlocking {
    keys: AccountKeys,
    token: vault_core::login::SessionToken,
    salt: AccountSalt,
    kdf: KdfParams,
    deletion_cancelled: bool,
    two_step: bool,
}

impl core::fmt::Debug for Unlocking {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Unlocking").finish_non_exhaustive()
    }
}

impl Unlocking {
    /// Whether the server asks for a two-step code (spec section 4.9)
    /// before the key set can be downloaded.
    #[must_use]
    pub const fn needs_code(&self) -> bool {
        self.two_step
    }

    /// `POST /v1/login/two-step` with `code`, for a sign-in that
    /// [needs one](Self::needs_code).
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidResponse`] if the request can't be made.
    pub fn code_request(&self, code: &str) -> Result<Request> {
        self.second_step(&wire::TwoStepCodeRequest {
            code: Some(code.trim().into()),
            key: None,
        })
    }

    /// `POST /v1/login/two-step` with a security key's answer.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidResponse`] if it can't be encoded.
    pub fn key_request(&self, answer: wire::KeyAnswer) -> Result<Request> {
        self.second_step(&wire::TwoStepCodeRequest {
            code: None,
            key: Some(answer),
        })
    }

    /// `POST /v1/login/two-step/key`: asks for a challenge for the account's
    /// security keys, read with [`crate::two_step::key_challenge`].
    #[must_use]
    pub fn key_ask_request(&self) -> Request {
        Request {
            method: Method::Post,
            path: "/v1/login/two-step/key".into(),
            body: Some("{}".into()),
            authorization: Some(format!("Bearer {}", b64(self.token.as_bytes()))),
        }
    }

    fn second_step(&self, body: &wire::TwoStepCodeRequest) -> Result<Request> {
        Request::json(Method::Post, "/v1/login/two-step".into(), body, None).map(|r| Request {
            authorization: Some(format!("Bearer {}", b64(self.token.as_bytes()))),
            ..r
        })
    }

    /// Checks the server accepted the code; a deletion it cancelled is
    /// reported like one cancelled at sign-in.
    ///
    /// # Errors
    ///
    /// Returns the server's error: `wrong_code`, or rate limited.
    pub fn code_accepted(&mut self, response: &Response) -> Result<()> {
        let answer: wire::TwoStepCodeResponse = response.parse()?;
        self.deletion_cancelled |= answer.deletion_cancelled;
        self.two_step = false;
        Ok(())
    }

    /// `POST /v1/logout` for this sign-in, to end it when no code is given.
    #[must_use]
    pub fn abandon_request(&self) -> Request {
        Request {
            method: Method::Post,
            path: "/v1/logout".into(),
            body: None,
            authorization: Some(format!("Bearer {}", b64(self.token.as_bytes()))),
        }
    }

    /// Unwraps the key set with the Account Unlock Key. The wrapped key set
    /// is bound to the account ID, so a server that lies about the ID only
    /// makes this fail.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidResponse`] if the key set does not
    /// decrypt, or a server error.
    pub fn unlock(self, response: &Response) -> Result<Unlocked> {
        self.unlock_keeping_record(response)
            .map(|(unlocked, _)| unlocked)
    }

    /// Like [`Unlocking::unlock`], and also returns an [`OfflineRecord`] for
    /// unlocking on this device later without the server.
    ///
    /// # Errors
    ///
    /// As [`Unlocking::unlock`].
    pub fn unlock_keeping_record(self, response: &Response) -> Result<(Unlocked, OfflineRecord)> {
        let answer: KeySetResponse = response.parse()?;
        let account_id = AccountId::from_bytes(field_array(&answer.account_id)?);
        let wrapped = answer
            .wrapped
            .iter()
            .find(|w| w.method == UnlockMethod::MasterPassword.code())
            .ok_or(ClientError::InvalidResponse)?;
        let wrapped = field(&wrapped.data, WRAPPED_KEY_SET_LEN)?;
        let (key_set, key_set_version) = KeySet::unwrap(
            &wrapped,
            &self.keys.account_unlock_key,
            &account_id,
            UnlockMethod::MasterPassword,
            1,
        )
        .map_err(|_| ClientError::InvalidResponse)?;
        if key_set_version != answer.key_set_version {
            return Err(ClientError::InvalidResponse);
        }
        let record = OfflineRecord {
            account_id,
            salt: self.salt,
            kdf: self.kdf,
            wrapped,
        };
        Ok((
            Unlocked {
                session: Session::new(self.token, account_id),
                key_set,
                key_set_version,
                deletion_cancelled: self.deletion_cancelled,
            },
            record,
        ))
    }
}

/// What a device keeps to unlock without the server (spec section 6.8):
/// the account's salt and KDF parameters and its key set wrapped for the
/// master password, exactly as the server sent them. It holds nothing
/// readable without the master password and the Secret Key.
#[derive(Clone)]
pub struct OfflineRecord {
    account_id: AccountId,
    salt: AccountSalt,
    kdf: KdfParams,
    wrapped: Vec<u8>,
}

impl OfflineRecord {
    /// A record for a key set just wrapped under a new master password.
    pub(crate) const fn new(
        account_id: AccountId,
        salt: AccountSalt,
        kdf: KdfParams,
        wrapped: Vec<u8>,
    ) -> Self {
        Self {
            account_id,
            salt,
            kdf,
            wrapped,
        }
    }
}

impl core::fmt::Debug for OfflineRecord {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OfflineRecord")
            .field("account_id", &self.account_id)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfflineJson {
    account_id: String,
    salt: String,
    kdf: KdfJson,
    wrapped: String,
}

/// The key set unlocked from an [`OfflineRecord`], without a session.
pub struct OfflineUnlocked {
    /// The account.
    pub account_id: AccountId,
    /// The account's key set.
    pub key_set: KeySet,
    /// Its version.
    pub key_set_version: u32,
}

impl core::fmt::Debug for OfflineUnlocked {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OfflineUnlocked")
            .field("account_id", &self.account_id)
            .finish_non_exhaustive()
    }
}

impl OfflineRecord {
    /// The account it unlocks.
    #[must_use]
    pub const fn account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// The record as JSON, for local storage.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidResponse`] if encoding fails.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string(&OfflineJson {
            account_id: b64(self.account_id.as_bytes()),
            salt: b64(self.salt.as_bytes()),
            kdf: self.kdf.into(),
            wrapped: b64(&self.wrapped),
        })
        .map_err(|_| ClientError::InvalidResponse)
    }

    /// Reads a record saved with [`OfflineRecord::to_json`].
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidResponse`] if it is malformed.
    pub fn from_json(json: &str) -> Result<Self> {
        let r: OfflineJson =
            serde_json::from_str(json).map_err(|_| ClientError::InvalidResponse)?;
        Ok(Self {
            account_id: AccountId::from_bytes(field_array(&r.account_id)?),
            salt: AccountSalt::from_bytes(field_array(&r.salt)?),
            kdf: KdfParams::from(r.kdf),
            wrapped: field(&r.wrapped, WRAPPED_KEY_SET_LEN)?,
        })
    }

    /// Unlocks the key set on this device. The KDF parameters are checked
    /// against the same bounds as at login, so a tampered record cannot
    /// weaken the derivation.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::WrongCredentials`] if the password or Secret
    /// Key is wrong (or the record was tampered with), or
    /// [`ClientError::Crypto`] for parameters out of bounds.
    pub fn unlock(&self, password: &str, secret_key: &SecretKey) -> Result<OfflineUnlocked> {
        let password = MasterPassword::new(password)?;
        let keys = derive_account_keys(&password, secret_key, &self.salt, &self.kdf)?;
        let (key_set, key_set_version) = KeySet::unwrap(
            &self.wrapped,
            &keys.account_unlock_key,
            &self.account_id,
            UnlockMethod::MasterPassword,
            1,
        )
        .map_err(|_| ClientError::WrongCredentials)?;
        Ok(OfflineUnlocked {
            account_id: self.account_id,
            key_set,
            key_set_version,
        })
    }
}

/// A signed-in, unlocked account.
pub struct Unlocked {
    /// The session for further requests.
    pub session: Session,
    /// The account's key set.
    pub key_set: KeySet,
    /// Its version.
    pub key_set_version: u32,
    /// This sign-in cancelled the account's deletion (spec section 12.13).
    pub deletion_cancelled: bool,
}

impl core::fmt::Debug for Unlocked {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Unlocked")
            .field("account_id", self.session.account_id())
            .field("key_set_version", &self.key_set_version)
            .finish_non_exhaustive()
    }
}
