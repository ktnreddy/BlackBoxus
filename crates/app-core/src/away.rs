//! Locking when the app leaves the screen, on phones.
//!
//! The window can't be trusted to notice: Android's web view doesn't
//! reliably report being hidden, and a backgrounded app's timers stop. So
//! the Rust side watches the app itself: Android's `onPause` and
//! `onResume` (iOS: resign active, enter foreground).
//!
//! - "Lock after: straight away" erases the keys as the app leaves the
//!   screen.
//! - Any other time is checked when the app comes back, and before every
//!   question from outside it (autofill, the lock tile, a widget): away
//!   that long, it locks before anything is answered ([`check`]). Android
//!   also wakes the app once the time is up, so the keys don't stay in
//!   memory until someone asks.
//!
//! Some system screens pause the app without the person leaving it: the
//! fingerprint prompt, the camera permission, the file picker. While the
//! app itself has one open ([`SystemScreen`]), leaving doesn't lock straight
//! away, but only after [`PICKING_MINUTES`] if "Lock after" is shorter: the
//! phone may have been put down with the picker still open.

#![cfg_attr(desktop, allow(dead_code))]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

use crate::Host;
use crate::state::{AppState, now_ms};

/// What the window is told when the vaults were locked by leaving the app.
pub const LOCKED_EVENT: &str = "locked-away";
/// What the window is told when the app comes back, still unlocked.
pub const BACK_EVENT: &str = "app-back";

/// How long a system screen of the app's own may stay open, at least.
const PICKING_MINUTES: u32 = 5;

/// The app is off the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Left {
    /// Since when, Unix milliseconds.
    at: u64,
    /// Behind a system screen the app opened itself.
    behind: bool,
}

impl Left {
    /// The minutes away that lock, with "Lock after" set to `minutes`.
    fn limit(self, minutes: u32) -> u32 {
        if self.behind {
            minutes.max(PICKING_MINUTES)
        } else {
            minutes
        }
    }

    fn overdue(self, minutes: u32, now: u64) -> bool {
        locks_after(self.limit(minutes), now.saturating_sub(self.at))
    }
}

/// When the app left the screen, and how many system screens the app
/// itself has open.
#[derive(Default)]
pub struct Away {
    since: Mutex<Option<Left>>,
    system_screens: AtomicU32,
}

/// Marks a system screen the app opens itself, for as long as it lives.
pub struct SystemScreen<'a>(&'a Away);

impl Drop for SystemScreen<'_> {
    fn drop(&mut self) {
        self.0.closed();
    }
}

impl Away {
    /// The app is about to show a system screen over itself.
    pub fn system_screen(&self) -> SystemScreen<'_> {
        self.system_screens.fetch_add(1, Ordering::AcqRel);
        SystemScreen(self)
    }

    /// The same as [`Away::system_screen`], for apps whose system screens
    /// open and close in separate calls (Android's file pickers): each
    /// [`Away::opened`] is matched by one [`Away::closed`].
    pub fn opened(&self) {
        self.system_screens.fetch_add(1, Ordering::AcqRel);
    }

    /// A system screen opened with [`Away::opened`] has closed.
    pub fn closed(&self) {
        let _ = self
            .system_screens
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }

    /// Whether the app is away, and has been for its time.
    fn overdue(&self, minutes: u32, now: u64) -> bool {
        self.since().is_some_and(|left| left.overdue(minutes, now))
    }

    fn since(&self) -> std::sync::MutexGuard<'_, Option<Left>> {
        self.since
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Whether being away `away_ms` locks, with "Lock after" set to
/// `minutes`: straight away (0) locks as soon as the app leaves.
fn locks_after(minutes: u32, away_ms: u64) -> bool {
    away_ms >= u64::from(minutes).saturating_mul(60_000)
}

/// The app left the screen. Answers how many milliseconds later it locks,
/// if it isn't locked by leaving, so the system can be asked to wake it.
pub fn left(host: &impl Host) -> Option<u64> {
    let state = host.state();
    let away = &state.away;
    let left = Left {
        at: now_ms(),
        behind: away.system_screens.load(Ordering::Acquire) > 0,
    };
    *away.since() = Some(left);
    let minutes = left.limit(state.storage.settings().auto_lock_minutes);
    if minutes == 0 {
        // What was just copied is usually why the app was left. It has its
        // own time, which runs outside the app, so it stays until then.
        if !state.status().locked {
            state.lock_keeping_copied();
            host.emit(LOCKED_EVENT, Value::Null);
        }
        return None;
    }
    Some(u64::from(minutes) * 60_000)
}

/// The app is back on the screen.
pub fn back(host: &impl Host) {
    let state = host.state();
    let Some(left) = state.away.since().take() else {
        return;
    };
    // Back on the screen, so nothing covers it any more: a picker whose
    // screen was closed meanwhile never says so.
    state.away.system_screens.store(0, Ordering::Release);
    let minutes = state.storage.settings().auto_lock_minutes;
    if left.overdue(minutes, now_ms()) {
        lock(host, state);
    } else if !left.behind {
        host.emit(BACK_EVENT, Value::Null);
    }
}

/// Locks if the app has been away for its time. Asked before anything is
/// answered, so what reaches the vaults without opening the app (autofill,
/// passkeys, widgets) can't find them open for longer than was chosen.
pub fn check(host: &impl Host) {
    let state = host.state();
    // On the screen, as most questions are: nothing to look up.
    if state.away.since().is_none() {
        return;
    }
    let minutes = state.storage.settings().auto_lock_minutes;
    if state.away.overdue(minutes, now_ms()) {
        lock(host, state);
    }
}

/// Locks from outside the app's own screens (the lock tile), and tells the
/// screens, which may be showing.
pub fn lock_now(host: &impl Host) {
    let state = host.state();
    if !state.status().locked {
        state.lock();
        host.emit(LOCKED_EVENT, Value::from("asked"));
    }
}

/// Another of the account's devices asked this one to lock, `ago_ms` ago
/// (spec section 12.12). Opened since then, it stays open. Answers whether
/// it locked.
pub fn lock_asked(host: &impl Host, ago_ms: u64) -> bool {
    let state = host.state();
    let opened = state.read_session(|s| Ok(s.opened_ms));
    let before = opened.is_ok_and(|at| at <= now_ms().saturating_sub(ago_ms));
    if before {
        state.lock();
        host.emit(LOCKED_EVENT, Value::from("elsewhere"));
    }
    before
}

fn lock(host: &impl Host, state: &AppState) {
    if !state.status().locked {
        state.lock();
        host.emit(LOCKED_EVENT, Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::{Away, Left, locks_after};

    #[test]
    fn straight_away_locks_on_leaving_and_others_after_their_time() {
        assert!(locks_after(0, 0));
        assert!(!locks_after(1, 59_999));
        assert!(locks_after(1, 60_000));
        assert!(!locks_after(15, 10 * 60_000));
        assert!(locks_after(15, 16 * 60_000));
    }

    #[test]
    fn only_an_app_that_was_left_runs_out_of_time() {
        let away = Away::default();
        // On the screen: never, however long it stays there.
        assert!(!away.overdue(0, u64::MAX));
        *away.since() = Some(Left {
            at: 1_000,
            behind: false,
        });
        assert!(!away.overdue(5, 1_000 + 299_999));
        assert!(away.overdue(5, 1_000 + 300_000));
        // Asking doesn't restart the clock.
        assert!(away.overdue(5, 1_000 + 300_001));
        // Behind a file picker, "straight away" waits, but not for ever.
        *away.since() = Some(Left {
            at: 1_000,
            behind: true,
        });
        assert!(!away.overdue(0, 1_000 + 299_999));
        assert!(away.overdue(0, 1_000 + 300_000));
        assert!(!away.overdue(10, 1_000 + 300_000));
    }
}
