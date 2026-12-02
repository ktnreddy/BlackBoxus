//! Deleting the account (spec section 12.13). The server deletes it 7
//! days after it asks, unless it signs in before then; it needs a session
//! less than five minutes old, and no vault shared with anyone else.

use crate::http::{Method, Request, Response};
use crate::{Result, Session};

/// `POST /v1/account/delete`, with a session less than five minutes old.
#[must_use]
pub fn delete_request(session: &Session) -> Request {
    Request {
        method: Method::Post,
        path: "/v1/account/delete".into(),
        body: None,
        authorization: Some(session.authorization()),
    }
}

/// When the account will be deleted, from the answer to
/// [`delete_request`].
///
/// # Errors
///
/// Returns the server's error: `conflict` (409) while a vault is still
/// shared with someone else, `not_allowed` for a session that isn't fresh.
pub fn deletion_scheduled(response: &Response) -> Result<u64> {
    Ok(response
        .parse::<wire::AccountDeleteResponse>()?
        .delete_after_ms)
}
