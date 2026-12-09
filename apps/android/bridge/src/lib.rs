//! The Android app's way into the shared Rust code (docs/native-android.md).
//!
//! The app loads this library and talks to it through two calls on its
//! `Core` object:
//!
//! - `start(dataDir, platform)` once, with the app's data folder and an
//!   object that does what only Android can: the fingerprint prompt, the
//!   clipboard, and passing events to the screens.
//! - `invoke(command, argsJson)` for everything else. It returns
//!   `{"ok": value}` or `{"error": {"code", "message"}}`, and is called on
//!   a background thread, never the main one.
//!
//! Before `start`, the app calls `io.crates.keyring.Keyring.initializeNdkContext`
//! (exported by the Keystore store this library includes), so stored
//! entries can reach Android's Keystore.

mod platform;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use app_core::Host;
use app_core::device_unlock::DeviceUnlock;
use app_core::error::AppError;
use app_core::hello::Fingerprint;
use app_core::state::AppState;
use app_core::storage::Storage;
use jni::JNIEnv;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jstring};
use serde_json::{Value, json};

use crate::platform::Platform;

/// The running app, as the shared code sees it.
#[derive(Clone)]
pub struct AndroidHost(Arc<Inner>);

struct Inner {
    state: AppState,
    platform: Platform,
}

impl Host for AndroidHost {
    fn state(&self) -> &AppState {
        &self.0.state
    }

    fn emit(&self, event: &str, payload: Value) {
        self.0.platform.event(event, &payload.to_string());
    }
}

static HOST: OnceLock<AndroidHost> = OnceLock::new();

/// Builds the app's state on `dir`, the folder Tauri used, so an update
/// from the earlier app keeps its account.
fn start(dir: PathBuf, platform: Platform) -> Result<(), AppError> {
    app_core::storage::init_secret_store()?;
    let storage = Storage::new(dir.clone());
    let keys = Fingerprint::new(platform.clone(), dir.clone());
    let state = AppState::new(
        storage,
        app_core::http::Https::new(),
        DeviceUnlock::new(dir, Box::new(keys)),
    )
    .with_clipboard(Box::new(platform.clone()));
    // Changes show at once and are sent in the background.
    state.outbox.enable();
    // A second start (the activity made again) keeps the first state.
    let _ = HOST.set(AndroidHost(Arc::new(Inner { state, platform })));
    Ok(())
}

fn text(env: &mut JNIEnv<'_>, value: &JString<'_>) -> Option<String> {
    env.get_string(value).ok().map(Into::into)
}

/// `Core.start(dataDir: String, platform: Platform): Boolean`
#[allow(unsafe_code)] // SAFETY: an exported name; the function itself is safe.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_ktnreddy_blackboxus_core_Core_start<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    data_dir: JString<'l>,
    platform: JObject<'l>,
) -> jboolean {
    let started = catch_unwind(AssertUnwindSafe(|| {
        let dir = text(&mut env, &data_dir).ok_or(AppError::Internal)?;
        let platform = Platform::new(&mut env, &platform).ok_or(AppError::Internal)?;
        start(PathBuf::from(dir), platform)
    }));
    u8::from(matches!(started, Ok(Ok(()))))
}

/// `Core.invoke(command: String, args: String): String`
#[allow(unsafe_code)] // SAFETY: an exported name; the function itself is safe.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_ktnreddy_blackboxus_core_Core_invoke<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    command: JString<'l>,
    args: JString<'l>,
) -> jstring {
    let answer = catch_unwind(AssertUnwindSafe(|| {
        let command = text(&mut env, &command).unwrap_or_default();
        let args = text(&mut env, &args).unwrap_or_default();
        app_bridge::invoke(HOST.get(), &command, &args)
    }))
    .unwrap_or_else(|_| json!({ "error": AppError::Internal }).to_string());
    env.new_string(answer)
        .map_or(std::ptr::null_mut(), JString::into_raw)
}
