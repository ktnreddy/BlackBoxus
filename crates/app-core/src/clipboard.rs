//! Copying secrets. Each app provides the clipboard for its platform,
//! which also clears what it copied again after a while, and when the
//! vaults lock.

use core::time::Duration;

use zeroize::Zeroizing;

use crate::error::AppError;

/// A clipboard for secrets.
pub trait SecretClipboard: Send + Sync {
    /// Copies `secret` and schedules clearing it after `clear_after`, as
    /// chosen in Settings.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Clipboard`] if the clipboard is unavailable.
    fn copy(&self, secret: Zeroizing<String>, clear_after: Duration) -> Result<(), AppError>;

    /// Clears the last secret copied now, if it is still on the clipboard.
    fn clear_now(&self);
}

/// No clipboard: copying fails. For tests and tools without one.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoClipboard;

impl SecretClipboard for NoClipboard {
    fn copy(&self, _: Zeroizing<String>, _: Duration) -> Result<(), AppError> {
        Err(AppError::Clipboard)
    }

    fn clear_now(&self) {}
}
