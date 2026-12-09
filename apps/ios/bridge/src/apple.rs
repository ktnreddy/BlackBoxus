//! The C interface itself, on Apple platforms only.

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use app_core::Host;
use app_core::clipboard::SecretClipboard;
use app_core::device_unlock::DeviceUnlock;
use app_core::error::AppError;
use app_core::hello::apple::{Biometry, TouchId};
use app_core::state::AppState;
use app_core::storage::Storage;
use serde_json::Value;
use zeroize::Zeroizing;

const TOUCH_ID: i32 = 1;
const FACE_ID: i32 = 2;
const AVAILABLE: i32 = 4;
const SETUP_NEEDED: i32 = 8;

/// `BBPlatform` from the header: the app's functions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BBPlatform {
    context: *mut c_void,
    on_event: Option<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    copy_secret: Option<extern "C" fn(*mut c_void, *const c_char, u32) -> bool>,
    biometry: Option<extern "C" fn(*mut c_void) -> i32>,
}

// SAFETY: the app passes a context object that lives as long as the app
// and functions it documents as callable from any thread.
#[allow(unsafe_code)]
unsafe impl Send for BBPlatform {}
// SAFETY: as above.
#[allow(unsafe_code)]
unsafe impl Sync for BBPlatform {}

impl BBPlatform {
    fn event(&self, name: &str, payload: &str) {
        if let (Some(f), Ok(name), Ok(payload)) =
            (self.on_event, CString::new(name), CString::new(payload))
        {
            f(self.context, name.as_ptr(), payload.as_ptr());
        }
    }

    fn biometry(&self) -> Biometry {
        let flags = self.biometry.map_or(0, |f| f(self.context));
        Biometry {
            kind: if flags & FACE_ID != 0 {
                "face_id"
            } else if flags & TOUCH_ID != 0 {
                "touch_id"
            } else {
                "face_id"
            },
            available: flags & AVAILABLE != 0,
            setup_needed: flags & SETUP_NEEDED != 0,
        }
    }
}

/// The clipboard, through the app: local only, expiring by itself.
struct Clipboard(BBPlatform);

impl SecretClipboard for Clipboard {
    fn copy(
        &self,
        secret: Zeroizing<String>,
        clear_after: core::time::Duration,
    ) -> Result<(), AppError> {
        let seconds = u32::try_from(clear_after.as_secs()).unwrap_or(30);
        let text = CString::new(secret.as_bytes()).map_err(|_| AppError::Clipboard)?;
        let copied = self
            .0
            .copy_secret
            .is_some_and(|f| f(self.0.context, text.as_ptr(), seconds));
        // The copy handed to Swift is wiped here; Swift drops its own.
        let mut bytes = text.into_bytes();
        zeroize::Zeroize::zeroize(&mut bytes);
        if copied {
            Ok(())
        } else {
            Err(AppError::Clipboard)
        }
    }

    /// iOS removes it itself when it expires.
    fn clear_now(&self) {}
}

/// The running app, as the shared code sees it.
#[derive(Clone)]
struct IosHost(Arc<(AppState, BBPlatform)>);

impl Host for IosHost {
    fn state(&self) -> &AppState {
        &self.0.0
    }

    fn emit(&self, event: &str, payload: Value) {
        self.0.1.event(event, &payload.to_string());
    }
}

static HOST: OnceLock<IosHost> = OnceLock::new();

fn start(dir: PathBuf, platform: BBPlatform) -> Result<(), AppError> {
    app_core::storage::init_secret_store()?;
    std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
    let storage = Storage::new(dir.clone());
    let keys = TouchId::new(move || platform.biometry());
    let state = AppState::new(
        storage,
        app_core::http::Https::new(),
        DeviceUnlock::new(dir, Box::new(keys)),
    )
    .with_clipboard(Box::new(Clipboard(platform)));
    // Changes show at once and are sent in the background.
    state.outbox.enable();
    let _ = HOST.set(IosHost(Arc::new((state, platform))));
    Ok(())
}

/// Reads a C string from the app, or `None` if it's null or not UTF-8.
fn text(value: *const c_char) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: the app passes NUL-terminated strings that live for the call.
    #[allow(unsafe_code)]
    let value = unsafe { CStr::from_ptr(value) };
    value.to_str().ok().map(str::to_owned)
}

/// `bool blackboxus_start(const char *data_dir, BBPlatform platform)`
#[allow(unsafe_code)] // SAFETY: an exported name; the function itself is safe.
#[unsafe(no_mangle)]
pub extern "C" fn blackboxus_start(data_dir: *const c_char, platform: BBPlatform) -> bool {
    matches!(
        catch_unwind(AssertUnwindSafe(|| {
            let dir = text(data_dir).ok_or(AppError::Internal)?;
            start(PathBuf::from(dir), platform)
        })),
        Ok(Ok(()))
    )
}

/// `char *blackboxus_invoke(const char *command, const char *args)`
#[allow(unsafe_code)] // SAFETY: an exported name; the function itself is safe.
#[unsafe(no_mangle)]
pub extern "C" fn blackboxus_invoke(command: *const c_char, args: *const c_char) -> *mut c_char {
    let answer = catch_unwind(AssertUnwindSafe(|| {
        let command = text(command).unwrap_or_default();
        let args = text(args).unwrap_or_default();
        app_bridge::invoke(HOST.get(), &command, &args)
    }))
    .unwrap_or_else(|_| {
        r#"{"error":{"code":"internal","message":"Something went wrong."}}"#.to_owned()
    });
    CString::new(answer).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// `void blackboxus_free(char *answer)`
#[allow(unsafe_code)] // SAFETY: an exported name; the function itself is safe.
#[unsafe(no_mangle)]
pub extern "C" fn blackboxus_free(answer: *mut c_char) {
    if !answer.is_null() {
        // SAFETY: `answer` came from `CString::into_raw` in
        // `blackboxus_invoke`, and the app frees each one once.
        #[allow(unsafe_code)]
        drop(unsafe { CString::from_raw(answer) });
    }
}
