//! Feedback sent from the apps (spec section 12.6). It goes without a
//! session, so the server can't link it to an account; the app's platform
//! and version travel in its User-Agent.

use crate::Result;
use crate::http::{Method, Request, Response};

/// `POST /v1/feedback`, or `None` for a message the server would refuse:
/// empty, or longer than [`wire::MAX_FEEDBACK_CHARS`] characters.
#[must_use]
pub fn send_request(kind: wire::FeedbackKind, message: &str) -> Option<Request> {
    let message = message.trim();
    let length = message.chars().count();
    if !(1..=wire::MAX_FEEDBACK_CHARS).contains(&length) {
        return None;
    }
    Request::json(
        Method::Post,
        "/v1/feedback".into(),
        &wire::FeedbackRequest {
            kind,
            message: message.to_owned(),
        },
        None,
    )
    .ok()
}

/// Checks the answer to [`send_request`].
///
/// # Errors
///
/// Returns the server's error, such as [`ClientError::RateLimited`].
pub fn sent(response: &Response) -> Result<()> {
    response.parse::<serde::de::IgnoredAny>().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_checked_and_sent_without_a_session() {
        assert!(send_request(wire::FeedbackKind::Idea, "  ").is_none());
        assert!(
            send_request(
                wire::FeedbackKind::Idea,
                &"x".repeat(wire::MAX_FEEDBACK_CHARS + 1)
            )
            .is_none()
        );
        let request = send_request(wire::FeedbackKind::Problem, " It froze. ").unwrap();
        assert_eq!(request.path, "/v1/feedback");
        assert!(request.authorization.is_none());
        assert_eq!(
            request.body.as_deref(),
            Some(r#"{"kind":"problem","message":"It froze."}"#)
        );
    }
}
