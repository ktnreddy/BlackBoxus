//! Account flows: `client-core`'s steps joined up with a [`Transport`].
//!
//! Each runs on a worker thread, because key derivation takes a second or
//! two on purpose.

use client_core::ClientError;
use client_core::login::{Login, OfflineRecord, Unlocked};
use client_core::password::PasswordChange;
use client_core::recovery::{
    RecoveredAccount, Recovery, has_recovery_key, new_recovery_key, recovery_status_request,
    remove_recovery_key,
};
use client_core::signup::{EmergencyKit, Signup};
use vault_core::recovery::RecoveryKey;
use vault_core::{AccountId, KdfParams, SecretKey, ServerIdentity};

use crate::error::AppError;
use crate::http::Transport;

/// Creates an account, then signs in to it. Returns the signed-in account,
/// its Secret Key (to store) and the Emergency Kit (to show).
///
/// # Errors
///
/// Returns an error for invalid input, an address that is taken, or a
/// server or network failure.
pub fn create_account(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    password: &str,
) -> Result<(Unlocked, OfflineRecord, SecretKey, EmergencyKit), AppError> {
    let (signup, request) = Signup::start(email, password, server, KdfParams::DEFAULT)?;
    let (pending, request) = signup.register(&transport.send(&request)?)?;
    let account = pending.complete(&transport.send(&request)?)?;
    let kit = account.emergency_kit();
    let (unlocked, record) = sign_in(transport, server, email, &account.secret_key, password)?;
    // The account the server signed us in to must be the one just created.
    if unlocked.session.account_id() != &account.account_id {
        return Err(AppError::Tampered);
    }
    Ok((unlocked, record, account.secret_key, kit))
}

/// Signs in with an email address, Secret Key and master password. Also
/// returns the record for unlocking offline later.
///
/// # Errors
///
/// Returns [`AppError::WrongCredentials`] if any of the three is wrong,
/// or a server or network failure.
pub fn sign_in(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
) -> Result<(Unlocked, OfflineRecord), AppError> {
    sign_in_with_code(transport, server, email, secret_key, password, None)
}

/// [`sign_in`], with the two-step code (spec section 4.9) when the
/// account asks for one on this device.
///
/// # Errors
///
/// As [`sign_in`], and [`AppError::TwoStepNeeded`] when a code is needed
/// and none was given (the sign-in is ended; ask for the code and sign in
/// again with it), or [`AppError::WrongCode`].
pub fn sign_in_with_code(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    code: Option<&str>,
) -> Result<(Unlocked, OfflineRecord), AppError> {
    match sign_in_start(transport, server, email, secret_key, password)? {
        SignIn::Done(unlocked, record) => Ok((unlocked, record)),
        SignIn::NeedsCode(pending) => {
            let Some(code) = code.map(str::trim).filter(|c| !c.is_empty()) else {
                pending.abandon(transport);
                return Err(AppError::TwoStepNeeded);
            };
            pending.finish(transport, code).map_err(|(e, pending)| {
                if let Some(p) = pending {
                    p.abandon(transport);
                }
                e
            })
        }
    }
}

/// How a sign-in went: done, or waiting for a two-step code.
pub enum SignIn {
    /// Signed in.
    Done(Unlocked, OfflineRecord),
    /// The account asks for a two-step code on this device.
    NeedsCode(PendingCode),
}

/// A sign-in that passed the master password and waits for its two-step
/// code: kept in memory for a few minutes, so a code typed wrong can be
/// tried again without signing in from the start.
pub struct PendingCode {
    unlocking: client_core::login::Unlocking,
    key_set: client_core::Request,
    /// The email address it was for.
    pub email: String,
    /// When it was made.
    pub at: std::time::Instant,
}

impl core::fmt::Debug for PendingCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PendingCode").finish_non_exhaustive()
    }
}

/// Why a code was not accepted, with the sign-in back when it may be tried again.
pub type CodeError = (AppError, Option<Box<PendingCode>>);

impl PendingCode {
    /// Sends `code`. A wrong one gives the sign-in back, to try again.
    ///
    /// # Errors
    ///
    /// [`AppError::WrongCode`] with the sign-in to try again, or another
    /// error (the server ended the sign-in, say) without it.
    pub fn finish(
        mut self,
        transport: &impl Transport,
        code: &str,
    ) -> Result<(Unlocked, OfflineRecord), CodeError> {
        // A security key's answer comes as JSON in place of the code.
        let request = if code.trim_start().starts_with('{') {
            match serde_json::from_str(code) {
                Ok(answer) => self.unlocking.key_request(answer),
                Err(_) => return Err((AppError::WrongCode, Some(Box::new(self)))),
            }
        } else {
            self.unlocking.code_request(code)
        }
        .map_err(|e| (e.into(), None))?;
        let answer = transport.send(&request).map_err(|e| (e, None))?;
        match self.unlocking.code_accepted(&answer) {
            Ok(()) => {}
            Err(e) => {
                let e = AppError::from(e);
                return Err(if e == AppError::WrongCode {
                    (e, Some(Box::new(self)))
                } else {
                    (e, None)
                });
            }
        }
        let answer = transport.send(&self.key_set).map_err(|e| (e, None))?;
        self.unlocking
            .unlock_keeping_record(&answer)
            .map_err(|e| (e.into(), None))
    }

    /// Asks the server for a challenge for the account's security keys;
    /// `None` when it has none.
    ///
    /// # Errors
    ///
    /// Returns a server or network failure.
    pub fn key_challenge(
        &self,
        transport: &impl Transport,
    ) -> Result<Option<(String, Vec<String>)>, AppError> {
        let answer = transport.send(&self.unlocking.key_ask_request())?;
        Ok(client_core::two_step::key_challenge(&answer)?)
    }

    /// Ends the sign-in on the server. Best effort: it ends by itself after
    /// ten minutes anyway.
    pub fn abandon(self, transport: &impl Transport) {
        let _ = transport.send(&self.unlocking.abandon_request());
    }
}

/// Starts signing in: done, or waiting for a two-step code.
///
/// # Errors
///
/// As [`sign_in`].
pub fn sign_in_start(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
) -> Result<SignIn, AppError> {
    let (login, request) = Login::start(email, server)?;
    let (login, request) = login.prelogin(&transport.send(&request)?, password, secret_key)?;
    let device = transport.device();
    let (login, request) =
        login.key_exchange_from(&transport.send(&request)?, device.as_deref())?;
    let (login, request) = login.finished(&transport.send(&request)?)?;
    if login.needs_code() {
        return Ok(SignIn::NeedsCode(PendingCode {
            unlocking: login,
            key_set: request,
            email: email.to_owned(),
            at: std::time::Instant::now(),
        }));
    }
    let (unlocked, record) = login.unlock_keeping_record(&transport.send(&request)?)?;
    Ok(SignIn::Done(unlocked, record))
}

/// Signs in again with the master password for a session less than five
/// minutes old, checking it is the same account.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], or a server or network failure.
pub fn fresh_sign_in(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
) -> Result<Unlocked, AppError> {
    let (fresh, _) = match sign_in(transport, server, email, secret_key, password) {
        Err(AppError::WrongCredentials) => return Err(AppError::WrongPassword),
        other => other?,
    };
    if fresh.session.account_id() != account {
        return Err(AppError::Tampered);
    }
    Ok(fresh)
}

/// Signs in again with the master password to get a session less than five
/// minutes old, runs `job` with it, then ends that session. The server asks
/// for this before changing how the account can be unlocked, so a stolen
/// session token cannot.
pub(crate) fn with_fresh_session<T>(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
    job: impl FnOnce(&Unlocked) -> Result<T, AppError>,
) -> Result<T, AppError> {
    let fresh = fresh_sign_in(transport, server, email, secret_key, password, account)?;
    let result = job(&fresh);
    // Best effort: the session expires on its own anyway.
    let _ = transport.send(&fresh.session.logout_request());
    result
}

/// Creates a recovery key, replacing any earlier one. Returns it to show
/// once.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], or a server or network failure.
pub fn set_recovery_key(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
) -> Result<RecoveryKey, AppError> {
    with_fresh_session(
        transport,
        server,
        email,
        secret_key,
        password,
        account,
        |u| {
            let (key, request) = new_recovery_key(u, email)?;
            client_core::vaults::written(&transport.send(&request)?)?;
            Ok(key)
        },
    )
}

/// Removes the recovery key.
///
/// # Errors
///
/// As [`set_recovery_key`].
pub fn delete_recovery_key(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
) -> Result<(), AppError> {
    with_fresh_session(
        transport,
        server,
        email,
        secret_key,
        password,
        account,
        |u| {
            Ok(client_core::vaults::written(
                &transport.send(&remove_recovery_key(u))?,
            )?)
        },
    )
}

/// Whether the account has a recovery key.
///
/// # Errors
///
/// Returns a server or network failure.
pub fn recovery_key_set(transport: &impl Transport, unlocked: &Unlocked) -> Result<bool, AppError> {
    Ok(has_recovery_key(
        &transport.send(&recovery_status_request(unlocked))?,
    )?)
}

/// Sets a new master password with the recovery key (spec section 11.3).
/// Pass the Secret Key if this computer has the account's; otherwise a new
/// one is made. Every session the account had ends.
///
/// # Errors
///
/// Returns [`AppError::InvalidRecoveryKey`] or [`AppError::WrongRecoveryKey`]
/// for a recovery key that is mistyped or does not match the address, an
/// error for an unacceptable password, or a server or network failure.
pub fn recover(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    recovery_key: &str,
    password: &str,
    secret_key: Option<SecretKey>,
) -> Result<RecoveredAccount, AppError> {
    let (recovery, request) =
        Recovery::start(email, recovery_key, server).map_err(|e| match e {
            ClientError::Crypto(vault_core::Error::InvalidSecretKey(why)) => {
                AppError::InvalidRecoveryKey(why.to_string())
            }
            other => other.into(),
        })?;
    let recovered = recovery
        .open(&transport.send(&request)?)
        .map_err(|e| match e {
            ClientError::SignedOut => AppError::WrongRecoveryKey,
            other => other.into(),
        })?;
    let (setting, request) = recovered.choose_password(password, secret_key, KdfParams::DEFAULT)?;
    let (finishing, request) = setting.register(&transport.send(&request)?)?;
    Ok(finishing.complete(&transport.send(&request)?)?)
}

/// Changes the master password (spec section 3.9). Signs in with the
/// current password for a fresh session, registers the new password and
/// wraps the same key set with it. The server ends every other session, so
/// this returns the fresh session to carry on with, and the record for
/// unlocking offline with the new password.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`] if the current password is wrong,
/// an error for an unacceptable new password, or a server or network
/// failure.
pub fn change_password(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    current: &str,
    new: &str,
    account: &AccountId,
) -> Result<(Unlocked, OfflineRecord), AppError> {
    let (fresh, _) = match sign_in(transport, server, email, secret_key, current) {
        Err(AppError::WrongCredentials) => return Err(AppError::WrongPassword),
        other => other?,
    };
    if fresh.session.account_id() != account {
        return Err(AppError::Tampered);
    }
    let (change, request) =
        PasswordChange::start(email, new, secret_key, server, KdfParams::DEFAULT)?;
    let (changing, request) = change.register(&fresh, &transport.send(&request)?)?;
    let record = changing.complete(&transport.send(&request)?)?;
    Ok((fresh, record))
}

/// Moves the account to `new_email` (spec section 4.8), keeping the same
/// master password and Secret Key, after the master password is entered.
/// The server removes the recovery key, which is bound to the old address.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], [`AppError::EmailTaken`] if another
/// account uses the address, or a server or network failure.
pub fn change_email(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    new_email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
) -> Result<(Unlocked, OfflineRecord), AppError> {
    let (fresh, _) = match sign_in(transport, server, email, secret_key, password) {
        Err(AppError::WrongCredentials) => return Err(AppError::WrongPassword),
        other => other?,
    };
    if fresh.session.account_id() != account {
        return Err(AppError::Tampered);
    }
    let (change, request) =
        PasswordChange::start(new_email, password, secret_key, server, KdfParams::DEFAULT)?;
    let (changing, request) = change.register_email(&fresh, &transport.send(&request)?)?;
    let response = transport.send(&request)?;
    if response.status == 409 {
        return Err(AppError::EmailTaken);
    }
    Ok((fresh, changing.complete(&response)?))
}

/// Replaces the Secret Key with a new one (spec section 5.6), keeping the
/// master password, after it is entered. Other devices must be added
/// again; an old Emergency Kit stops working.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], or a server or network failure.
pub fn new_secret_key(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
) -> Result<(Unlocked, OfflineRecord, SecretKey), AppError> {
    let (fresh, _) = match sign_in(transport, server, email, secret_key, password) {
        Err(AppError::WrongCredentials) => return Err(AppError::WrongPassword),
        other => other?,
    };
    if fresh.session.account_id() != account {
        return Err(AppError::Tampered);
    }
    let new = SecretKey::generate()?;
    let (change, request) =
        PasswordChange::start(email, password, &new, server, KdfParams::DEFAULT)?;
    let (changing, request) = change.register(&fresh, &transport.send(&request)?)?;
    let record = changing.complete(&transport.send(&request)?)?;
    Ok((fresh, record, new))
}

/// Runs a two-step login change (on, off, new backup codes) with a fresh
/// session, after the master password is entered.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], [`AppError::WrongCode`], or a
/// server or network failure.
pub fn two_step_change<T>(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
    job: impl FnOnce(&Unlocked) -> Result<T, AppError>,
) -> Result<T, AppError> {
    with_fresh_session(transport, server, email, secret_key, password, account, job)
}

/// Names `contact` as the account's trusted contact (spec section 11.4),
/// replacing any earlier one, after the master password is entered.
/// `contact` must come from a key transparency lookup.
///
/// # Errors
///
/// Returns [`AppError::WrongPassword`], or a server or network failure.
#[expect(
    clippy::too_many_arguments,
    reason = "the same sign-in inputs as the other fresh-session flows"
)]
pub fn set_trusted_contact(
    transport: &impl Transport,
    server: &ServerIdentity,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    account: &AccountId,
    contact: &client_core::keys::VerifiedKeys,
    wait_days: u16,
) -> Result<(), AppError> {
    with_fresh_session(
        transport,
        server,
        email,
        secret_key,
        password,
        account,
        |u| {
            let request = client_core::emergency::grant_request(u, contact, wait_days)?;
            Ok(client_core::vaults::written(&transport.send(&request)?)?)
        },
    )
}
