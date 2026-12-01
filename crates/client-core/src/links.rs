//! Share links (spec section 6.10): one item's chosen fields, for someone
//! without BlackBoxus, until the link expires or runs out of views.
//!
//! ```text
//! vault_core::link::seal_link ─► create_request ─► POST /v1/links
//! list_request   ─► GET /v1/links            ─► list
//! delete_request ─► DELETE /v1/links/{id}
//! ```
//!
//! The link itself, [`url`], carries the key after `#`. It is shown to the
//! person once and never sent to the server.

use vault_core::link::{LINK_ID_LEN, LINK_KEY_LEN, SealedLink};

use crate::http::{Method, Request, Response, Session};
use crate::{ClientError, Result};

/// Where share links are opened.
pub const SITE: &str = "https://blackboxus.pages.dev/s";

/// The link to give someone.
#[must_use]
pub fn url(id: &[u8; LINK_ID_LEN], key: &[u8; LINK_KEY_LEN]) -> String {
    format!("{SITE}#{}.{}", wire::b64(id), wire::b64(key))
}

/// `POST /v1/links`, storing `link` until `expires_ms` or `max_views`.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] if the request can't be encoded.
pub fn create_request(
    session: &Session,
    link: &SealedLink,
    expires_ms: u64,
    max_views: u32,
) -> Result<Request> {
    let body = wire::LinkPostRequest {
        id: wire::b64(&link.id),
        sealed: wire::b64(&link.sealed),
        expires_ms,
        max_views,
    };
    Ok(Request {
        method: Method::Post,
        path: "/v1/links".into(),
        body: Some(serde_json::to_string(&body).map_err(|_| ClientError::InvalidResponse)?),
        authorization: Some(session.authorization()),
    })
}

/// One of the account's live links. Its contents and key aren't kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Identifies it for [`delete_request`].
    pub id: String,
    /// When it was made.
    pub created_ms: u64,
    /// When it stops opening.
    pub expires_ms: u64,
    /// Times opened.
    pub views: u32,
    /// Openings allowed.
    pub max_views: u32,
}

/// `GET /v1/links`.
#[must_use]
pub fn list_request(session: &Session) -> Request {
    Request::get("/v1/links".into(), Some(session))
}

/// Reads the answer to [`list_request`], newest first.
///
/// # Errors
///
/// Returns a server error or [`ClientError::InvalidResponse`].
pub fn list(response: &Response) -> Result<Vec<Link>> {
    let answer: wire::LinksResponse = response.parse()?;
    answer
        .links
        .into_iter()
        .map(|l| {
            wire::unb64_array::<LINK_ID_LEN>(&l.id).ok_or(ClientError::InvalidResponse)?;
            Ok(Link {
                id: l.id,
                created_ms: l.created_ms,
                expires_ms: l.expires_ms,
                views: l.views,
                max_views: l.max_views,
            })
        })
        .collect()
}

/// `DELETE /v1/links/{id}`: stops the link working.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] for an ID that isn't one.
pub fn delete_request(session: &Session, id: &str) -> Result<Request> {
    wire::unb64_array::<LINK_ID_LEN>(id).ok_or(ClientError::InvalidResponse)?;
    Ok(Request {
        method: Method::Delete,
        path: format!("/v1/links/{id}"),
        body: None,
        authorization: Some(session.authorization()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_carry_the_key_after_the_hash() {
        let link = url(&[0; LINK_ID_LEN], &[255; LINK_KEY_LEN]);
        assert_eq!(
            link,
            "https://blackboxus.pages.dev/s#AAAAAAAAAAAAAAAAAAAAAA.__________________________________________8"
        );
        let (_, fragment) = link.split_once('#').unwrap();
        let (id, key) = fragment.split_once('.').unwrap();
        assert_eq!(wire::unb64_array::<LINK_ID_LEN>(id), Some([0; LINK_ID_LEN]));
        assert_eq!(
            wire::unb64_array::<LINK_KEY_LEN>(key),
            Some([255; LINK_KEY_LEN])
        );
    }
}
