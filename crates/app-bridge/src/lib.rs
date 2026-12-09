//! The table of commands the native apps' screens send to the shared core,
//! and the JSON they come and go in. The Android app (`apps/android/bridge`,
//! through JNI) and the iPhone app (`apps/ios/bridge`, through C) both call
//! [`invoke`]; only how they are called, and what the platform does for
//! them (biometric prompts, the clipboard, events), differs.

mod dispatch;

use app_core::error::AppError;
use serde_json::{Map, Value, json};

/// Runs `command` with `args` (a JSON object, or empty) for `host`, and
/// answers `{"ok": value}` or `{"error": {"code", "message"}}`.
pub fn invoke<H: app_core::Host>(host: Option<&H>, command: &str, args: &str) -> String {
    let args = match serde_json::from_str::<Value>(args) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(Value::Null) | Err(_) if args.trim().is_empty() => Ok(Map::new()),
        _ => Err(AppError::InvalidRequest),
    };
    let result = args.and_then(|mut args| match (host, command) {
        // Logos aren't secret and need no account, so they work before
        // the app has started too.
        (_, "site_logos") => dispatch::site_logos(&mut args),
        (Some(host), _) => dispatch::dispatch(host, command, args),
        (None, _) => Err(AppError::Internal),
    });
    // A change kept on this device goes to the server in the background.
    if let Some(host) = host {
        app_core::outbox::send_soon(host);
    }
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error }),
    }
    .to_string()
}

/// Takes a file the app opened and handed over (Android's
/// `ParcelFileDescriptor.detachFd()`, or a duplicated descriptor on iOS),
/// so file contents pass straight between the system's file picker and
/// here, never through Kotlin or Swift strings. Closed when dropped.
#[cfg(unix)]
pub(crate) fn take_file(fd: i32) -> Result<std::fs::File, AppError> {
    use std::os::fd::{FromRawFd as _, OwnedFd};
    if fd < 0 {
        return Err(AppError::InvalidRequest);
    }
    // SAFETY: the app gives up its ownership of an open descriptor and
    // passes each one here exactly once, so this is its only owner.
    #[allow(unsafe_code)]
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    Ok(std::fs::File::from(owned))
}

/// Files are passed as descriptors only on Android and iOS.
#[cfg(not(unix))]
pub(crate) fn take_file(_fd: i32) -> Result<std::fs::File, AppError> {
    Err(AppError::InvalidRequest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct NoHost;
    impl app_core::Host for NoHost {
        fn state(&self) -> &app_core::state::AppState {
            unreachable!()
        }
        fn emit(&self, _: &str, _: Value) {}
    }

    #[test]
    fn logos_work_before_start() {
        let answer: Value = serde_json::from_str(&invoke::<NoHost>(
            None,
            "site_logos",
            r#"{"names": ["github", "no-such-logo"], "size": 48}"#,
        ))
        .unwrap_or_default();
        let logos = answer
            .get("ok")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        assert_eq!(logos.len(), 1);
        assert!(logos.contains_key("github"));
    }

    #[test]
    fn before_start_other_commands_answer_with_an_error() {
        let answer: Value =
            serde_json::from_str(&invoke::<NoHost>(None, "app_status", "{}")).unwrap_or_default();
        let code = answer.get("error").and_then(|e| e.get("code"));
        assert_eq!(code.and_then(Value::as_str), Some("internal"));
    }
}
