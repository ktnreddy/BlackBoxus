//! What only Android can do, done by the app's `Platform` object in
//! Kotlin and called from here on any thread:
//!
//! ```kotlin
//! interface Platform {
//!     fun onEvent(name: String, payload: String)
//!     fun fingerprintStatus(): Int            // 0 ready, 1 not set up, 2 none
//!     fun fingerprintSeal(plain: String): String   // "ok:…" or "error:code"
//!     fun fingerprintOpen(sealed: String): String  // "ok:…" or "error:code"
//!     fun copySecret(text: String): Boolean
//!     fun clearClipboard()
//! }
//! ```
//!
//! The fingerprint calls show the system prompt and wait for it. Secrets
//! cross into Java as strings there and for copying, which can't be
//! wiped; Kotlin drops them as soon as it is done.

use std::sync::Arc;

use app_core::clipboard::SecretClipboard;
use app_core::error::AppError;
use app_core::hello::{CipherStatus, FingerprintCipher};
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use zeroize::Zeroizing;

/// The app's `Platform` object.
#[derive(Clone)]
pub(crate) struct Platform(Arc<(JavaVM, GlobalRef)>);

impl Platform {
    /// Keeps `object` for calls from any thread.
    pub(crate) fn new(env: &mut JNIEnv<'_>, object: &JObject<'_>) -> Option<Self> {
        let vm = env.get_java_vm().ok()?;
        let object = env.new_global_ref(object).ok()?;
        Some(Self(Arc::new((vm, object))))
    }

    /// Calls `method` with string arguments and returns what it returns,
    /// or `None` if the call failed (an exception is cleared).
    fn call<T>(
        &self,
        method: &str,
        signature: &str,
        args: &[&str],
        read: impl FnOnce(&mut JNIEnv<'_>, jni::objects::JValueOwned<'_>) -> Option<T>,
    ) -> Option<T> {
        let (vm, object) = &*self.0;
        // Threads this library starts (sync hints, imports) stay attached.
        let mut env = vm.attach_current_thread_permanently().ok()?;
        let strings: Vec<JString<'_>> = args
            .iter()
            .map(|a| env.new_string(a))
            .collect::<Result<_, _>>()
            .ok()?;
        let values: Vec<JValue<'_, '_>> = strings.iter().map(|s| JValue::Object(s)).collect();
        let result = env.call_method(object.as_obj(), method, signature, &values);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        read(&mut env, result.ok()?)
    }

    fn string(env: &mut JNIEnv<'_>, value: jni::objects::JValueOwned<'_>) -> Option<String> {
        let object = value.l().ok()?;
        if object.is_null() {
            return None;
        }
        env.get_string(&JString::from(object)).ok().map(Into::into)
    }

    /// Tells the screens about `event`.
    pub(crate) fn event(&self, name: &str, payload: &str) {
        let _ = self.call(
            "onEvent",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[name, payload],
            |_, _| Some(()),
        );
    }

    /// Runs a fingerprint call and reads its `ok:` or `error:` answer.
    fn fingerprint(&self, method: &str, argument: &str) -> Result<Zeroizing<String>, AppError> {
        let answer = self
            .call(
                method,
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[argument],
                Self::string,
            )
            .map(Zeroizing::new)
            .ok_or(AppError::HelloUnavailable)?;
        if let Some(value) = answer.strip_prefix("ok:") {
            return Ok(Zeroizing::new(value.to_owned()));
        }
        Err(match answer.strip_prefix("error:") {
            Some("cancelled") => AppError::HelloCancelled,
            Some("locked_out") => AppError::HelloLockedOut,
            Some("missing") => AppError::HelloMissing,
            _ => AppError::HelloUnavailable,
        })
    }
}

impl FingerprintCipher for Platform {
    fn status(&self) -> CipherStatus {
        match self.call("fingerprintStatus", "()I", &[], |_, v| v.i().ok()) {
            Some(0) => CipherStatus::Ready,
            Some(1) => CipherStatus::NotSetUp,
            _ => CipherStatus::Unavailable,
        }
    }

    fn seal(&self, plain: &str) -> Result<String, AppError> {
        self.fingerprint("fingerprintSeal", plain)
            .map(|sealed| sealed.to_string())
    }

    fn open(&self, sealed: &str) -> Result<Zeroizing<String>, AppError> {
        self.fingerprint("fingerprintOpen", sealed)
    }
}

impl SecretClipboard for Platform {
    fn copy(
        &self,
        secret: Zeroizing<String>,
        clear_after: core::time::Duration,
    ) -> Result<(), AppError> {
        let seconds = clear_after.as_secs().to_string();
        match self.call(
            "copySecret",
            "(Ljava/lang/String;Ljava/lang/String;)Z",
            &[&secret, &seconds],
            |_, v| v.z().ok(),
        ) {
            Some(true) => Ok(()),
            _ => Err(AppError::Clipboard),
        }
    }

    fn clear_now(&self) {
        let _ = self.call("clearClipboard", "()V", &[], |_, _| Some(()));
    }
}
