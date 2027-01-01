//! Two-step login settings and the sign-in history (spec sections 4.9 and
//! 12.7). Turning two-step login on or off, and new backup codes, need a
//! session less than five minutes old.
//!
//! ```text
//! status_request    ─► GET /v1/two-step            ─► status
//! turn_on_request   ─► POST /v1/two-step           ─► backup_codes
//! turn_off_request  ─► DELETE /v1/two-step         ─► (ok)
//! new_codes_request ─► POST /v1/two-step/backup    ─► backup_codes
//! history_request   ─► GET /v1/sign-ins/history    ─► history
//! ```

use wire::b64;

use crate::Result;
use crate::http::{Method, Request, Response, Session};

/// Whether two-step login is on, and backup codes left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// On.
    pub enabled: bool,
    /// Backup codes not yet used.
    pub backup_codes_left: u32,
    /// Security keys, oldest first.
    pub keys: Vec<wire::SecurityKeyJson>,
}

/// Security keys an account can have; more in an answer are left out.
const MAX_KEYS: usize = 5;

/// `GET /v1/two-step`.
#[must_use]
pub fn status_request(session: &Session) -> Request {
    Request::get("/v1/two-step".into(), Some(session))
}

/// Reads the answer to [`status_request`].
///
/// # Errors
///
/// Returns a server error or [`crate::ClientError::InvalidResponse`].
pub fn status(response: &Response) -> Result<Status> {
    let answer: wire::TwoStepStatusResponse = response.parse()?;
    Ok(Status {
        enabled: answer.enabled,
        backup_codes_left: answer.backup_codes_left,
        keys: answer.keys.into_iter().take(MAX_KEYS).collect(),
    })
}

/// `POST /v1/two-step/keys/start`: asks for a challenge for adding a
/// security key.
#[must_use]
pub fn key_start_request(session: &Session) -> Request {
    Request {
        method: Method::Post,
        path: "/v1/two-step/keys/start".into(),
        body: Some("{}".into()),
        authorization: Some(session.authorization()),
    }
}

/// Reads a challenge and the account's credential IDs. `None` when the
/// account has no security key to sign in with.
///
/// # Errors
///
/// Returns a server error or [`crate::ClientError::InvalidResponse`].
pub fn key_challenge(response: &Response) -> Result<Option<(String, Vec<String>)>> {
    let answer: wire::KeyChallengeResponse = response.parse()?;
    if answer.challenge.is_empty() {
        return Ok(None);
    }
    // It goes into the client data as text, so only a real one is taken.
    let right = wire::unb64_array::<32>(&answer.challenge).is_some()
        && answer.keys.len() <= MAX_KEYS
        && answer.keys.iter().all(|k| wire::unb64(k, 1023).is_some());
    if !right {
        return Err(crate::ClientError::InvalidResponse);
    }
    Ok(Some((answer.challenge, answer.keys)))
}

/// `POST /v1/two-step/keys`: adds the security key that answered.
///
/// # Errors
///
/// Returns [`crate::ClientError::InvalidResponse`] if it can't be encoded.
pub fn key_add_request(session: &Session, key: &wire::KeyAddRequest) -> Result<Request> {
    Request::json(Method::Post, "/v1/two-step/keys".into(), key, Some(session))
}

/// `DELETE /v1/two-step/keys/{hash}`, by the SHA-256 of its ID; check the answer with [`turned_off`].
///
/// # Errors
///
/// Returns [`crate::ClientError::InvalidResponse`] for an ID that isn't one.
pub fn key_remove_request(session: &Session, id: &str) -> Result<Request> {
    let id = wire::unb64(id, 1023).ok_or(crate::ClientError::InvalidResponse)?;
    let hash = <sha2::Sha256 as sha2::Digest>::digest(id);
    Ok(Request {
        method: Method::Delete,
        path: format!("/v1/two-step/keys/{}", b64(hash.as_slice())),
        body: None,
        authorization: Some(session.authorization()),
    })
}

/// `POST /v1/two-step`: turns it on with `secret` (made by the client and
/// shown to the authenticator app), once `code` from it checks out.
///
/// # Errors
///
/// Returns [`crate::ClientError::InvalidResponse`] if the request can't be made.
pub fn turn_on_request(session: &Session, secret: &[u8; 20], code: &str) -> Result<Request> {
    Request::json(
        Method::Post,
        "/v1/two-step".into(),
        &wire::TwoStepOnRequest {
            secret: b64(secret),
            code: code.trim().into(),
        },
        Some(session),
    )
}

/// `DELETE /v1/two-step`.
#[must_use]
pub fn turn_off_request(session: &Session) -> Request {
    Request {
        method: Method::Delete,
        path: "/v1/two-step".into(),
        body: None,
        authorization: Some(session.authorization()),
    }
}

/// Checks the answer to [`turn_off_request`].
///
/// # Errors
///
/// Returns the server's error.
pub fn turned_off(response: &Response) -> Result<()> {
    response.ok()
}

/// `POST /v1/two-step/backup`: new backup codes, replacing any left.
#[must_use]
pub fn new_codes_request(session: &Session) -> Request {
    Request {
        method: Method::Post,
        path: "/v1/two-step/backup".into(),
        body: Some("{}".into()),
        authorization: Some(session.authorization()),
    }
}

/// Reads backup codes from [`turn_on_request`] or [`new_codes_request`].
///
/// # Errors
///
/// Returns a server error (`wrong_code` when turning on) or
/// [`crate::ClientError::InvalidResponse`].
pub fn backup_codes(response: &Response) -> Result<Vec<String>> {
    let answer: wire::BackupCodesResponse = response.parse()?;
    Ok(answer.backup_codes.into_iter().take(20).collect())
}

/// One entry of the sign-in history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// When.
    pub at_ms: u64,
    /// Platform and app version.
    pub device: String,
    /// `signed_in`, `new_device`, `wrong_password` or `wrong_code`.
    pub outcome: String,
}

/// `GET /v1/sign-ins/history`.
#[must_use]
pub fn history_request(session: &Session) -> Request {
    Request::get("/v1/sign-ins/history".into(), Some(session))
}

/// Reads the answer to [`history_request`], newest first.
///
/// # Errors
///
/// Returns a server error or [`crate::ClientError::InvalidResponse`].
pub fn history(response: &Response) -> Result<Vec<HistoryEntry>> {
    let answer: wire::SignInHistoryResponse = response.parse()?;
    Ok(answer
        .entries
        .into_iter()
        .take(100)
        .map(|e| HistoryEntry {
            at_ms: e.at_ms,
            device: e.device.chars().take(64).collect(),
            outcome: e.outcome,
        })
        .collect())
}
