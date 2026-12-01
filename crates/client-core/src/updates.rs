//! Whether a newer version of the apps has been published (spec section
//! 12.6). The server answers from GitHub's latest release, so the apps
//! never contact GitHub themselves; no session is sent.

use crate::Result;
use crate::http::{Request, Response};

/// `GET /v1/version`.
#[must_use]
pub fn latest_request() -> Request {
    Request::get("/v1/version".into(), None)
}

/// The newer version, if the answer to [`latest_request`] names one that
/// is newer than `current`. Never an older one: nothing suggests going
/// back.
///
/// # Errors
///
/// Returns a server error, or [`crate::ClientError::InvalidResponse`].
pub fn newer_than(current: &str, response: &Response) -> Result<Option<String>> {
    let answer: wire::VersionResponse = response.parse()?;
    let (Some(latest), Some(now)) = (answer.latest, wire::version_parts(current)) else {
        return Ok(None);
    };
    Ok(wire::version_parts(&latest)
        .filter(|parts| *parts > now)
        .map(|_| latest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(latest: Option<&str>) -> Response {
        Response {
            status: 200,
            retry_after: None,
            body: serde_json::to_vec(&wire::VersionResponse {
                latest: latest.map(Into::into),
            })
            .unwrap(),
        }
    }

    #[test]
    fn only_newer_versions_are_offered() {
        assert_eq!(
            newer_than("0.3.0", &answer(Some("0.3.1")))
                .unwrap()
                .as_deref(),
            Some("0.3.1")
        );
        assert_eq!(
            newer_than("0.3.0", &answer(Some("0.10.0")))
                .unwrap()
                .as_deref(),
            Some("0.10.0")
        );
        assert_eq!(
            newer_than("0.9.9", &answer(Some("1.0.0")))
                .unwrap()
                .as_deref(),
            Some("1.0.0")
        );
        assert_eq!(newer_than("0.3.0", &answer(Some("0.3.0"))).unwrap(), None);
        assert_eq!(newer_than("0.3.0", &answer(Some("0.2.1"))).unwrap(), None);
        assert_eq!(
            newer_than("0.3.0", &answer(Some("1.0.0-beta"))).unwrap(),
            None
        );
        assert_eq!(newer_than("0.3.0", &answer(None)).unwrap(), None);
    }

    #[test]
    fn answers_with_more_fields_still_work() {
        let response = Response {
            status: 200,
            retry_after: None,
            body: br#"{"latest":"0.4.0","notes":"later"}"#.to_vec(),
        };
        assert_eq!(
            newer_than("0.3.0", &response).unwrap().as_deref(),
            Some("0.4.0")
        );
    }
}
