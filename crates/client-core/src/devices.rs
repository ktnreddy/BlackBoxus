//! Signed-in devices (spec section 12.7): the account's sessions, and
//! signing one or all of the others out.
//!
//! ```text
//! list_request       ─► GET /v1/sessions        ─► list
//! sign_out_request   ─► DELETE /v1/sessions/{id}
//! sign_out_others    ─► DELETE /v1/sessions     ─► signed_out
//! sign_ins_request   ─► GET /v1/sign-ins        ─► sign_ins
//! ```
//!
//! The server labels each session from its app's User-Agent with only the
//! platform and the app's version. A session signed out this way fails its
//! next request with `unauthenticated`, and that device asks for the
//! master password again.

use crate::http::{Method, Request, Response, Session};
use crate::{ClientError, Result};

/// One signed-in device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Identifies it for [`sign_out_request`].
    pub id: String,
    /// Its platform and app version, such as `Android · BlackBoxus 0.3.0`;
    /// empty if unknown.
    pub label: String,
    /// When it signed in.
    pub signed_in_ms: u64,
    /// When it was last used, to within an hour.
    pub last_used_ms: u64,
    /// This device.
    pub current: bool,
    /// A trusted contact's read-only access.
    pub read_only: bool,
}

/// `GET /v1/sessions`.
#[must_use]
pub fn list_request(session: &Session) -> Request {
    Request::get("/v1/sessions".into(), Some(session))
}

/// Reads the answer to [`list_request`], most recently used first.
///
/// # Errors
///
/// Returns a server error or [`ClientError::InvalidResponse`].
pub fn list(response: &Response) -> Result<Vec<Device>> {
    let answer: wire::SessionsResponse = response.parse()?;
    answer
        .sessions
        .into_iter()
        .map(|s| {
            // An ID is the hash the server keeps of a token: 32 bytes.
            if wire::unb64_array::<32>(&s.id).is_none() {
                return Err(ClientError::InvalidResponse);
            }
            Ok(Device {
                id: s.id,
                label: s.device.chars().take(64).collect(),
                signed_in_ms: s.created_ms,
                last_used_ms: s.last_used_ms,
                current: s.current,
                read_only: s.read_only,
            })
        })
        .collect()
}

/// `DELETE /v1/sessions/{id}`: signs one device out.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] for an ID that isn't one.
pub fn sign_out_request(session: &Session, id: &str) -> Result<Request> {
    if wire::unb64_array::<32>(id).is_none() {
        return Err(ClientError::InvalidResponse);
    }
    Ok(Request {
        method: Method::Delete,
        path: format!("/v1/sessions/{id}"),
        body: None,
        authorization: Some(session.authorization()),
    })
}

/// `POST /v1/lock`: locks every other device, now or once it's online.
#[must_use]
pub fn lock_others_request(session: &Session) -> Request {
    Request {
        method: Method::Post,
        path: "/v1/lock".into(),
        body: None,
        authorization: Some(session.authorization()),
    }
}

/// `DELETE /v1/sessions`: signs out every device but this one.
#[must_use]
pub fn sign_out_others_request(session: &Session) -> Request {
    Request {
        method: Method::Delete,
        path: "/v1/sessions".into(),
        body: None,
        authorization: Some(session.authorization()),
    }
}

/// Reads the answer to [`sign_out_others_request`]: how many were signed
/// out.
///
/// # Errors
///
/// Returns a server error or [`ClientError::InvalidResponse`].
pub fn signed_out(response: &Response) -> Result<u64> {
    let answer: wire::SessionsEndedResponse = response.parse()?;
    Ok(answer.ended)
}

/// A sign-in from a device the account hadn't used before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    /// The session, as in [`Device::id`], to sign it out.
    pub id: String,
    /// Its platform and app version; empty if unknown.
    pub label: String,
    /// When it signed in.
    pub signed_in_ms: u64,
}

/// `GET /v1/sign-ins`: recent sign-ins from new devices, other than this
/// one.
#[must_use]
pub fn sign_ins_request(session: &Session) -> Request {
    Request::get("/v1/sign-ins".into(), Some(session))
}

/// Reads the answer to [`sign_ins_request`], newest first.
///
/// # Errors
///
/// Returns a server error or [`ClientError::InvalidResponse`].
pub fn sign_ins(response: &Response) -> Result<Vec<SignIn>> {
    let answer: wire::SignInsResponse = response.parse()?;
    answer
        .sign_ins
        .into_iter()
        .map(|s| {
            if wire::unb64_array::<32>(&s.id).is_none() {
                return Err(ClientError::InvalidResponse);
            }
            Ok(SignIn {
                id: s.id,
                label: s.device.chars().take(64).collect(),
                signed_in_ms: s.created_ms,
            })
        })
        .collect()
}
