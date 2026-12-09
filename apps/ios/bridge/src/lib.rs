//! The iPhone app's way into the shared Rust code: a small C interface
//! (`include/blackboxus.h`) that Swift calls.
//!
//! - `blackboxus_start(dataDir, platform)` once, with the app's data folder
//!   and the functions that do what only iOS can: the clipboard, what the
//!   device has for Face ID or Touch ID, and passing events to the screens.
//! - `blackboxus_invoke(command, argsJson)` for everything else, answering
//!   `{"ok": value}` or `{"error": {"code", "message"}}`, off the main
//!   thread; the answer is freed with `blackboxus_free`.
//!
//! Face ID and Touch ID unlock is the keychain item of
//! `app_core::hello::apple`: the keychain shows the system prompt itself.

// Only iOS (and macOS, for checking) build the interface; elsewhere the
// crate is empty, so the workspace still builds everywhere.
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple;
