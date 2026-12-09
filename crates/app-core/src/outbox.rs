//! Changes are kept on this device first and sent in the background, so
//! the screens don't wait for the server (spec section 6.8).
//!
//! An app that can run work in the background turns this on with
//! [`Outbox::enable`]. Saving, starring, archiving or trashing an item then
//! records the change in the same queue used offline, and the command
//! returns at once. After the command, the app calls [`send_soon`], which
//! sends the queue from a background thread and tells the screens when it's
//! done ([`SENT_EVENT`]). A change that clashes with one made elsewhere waits
//! for the person, as it does after being offline.
//!
//! Without it (tests, and anything that never calls [`Outbox::enable`]),
//! changes go to the server before the command returns, as before.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use serde_json::json;

use crate::Host;
use crate::error::AppError;
use crate::state::AppState;

/// What the screens are told when the waiting changes were sent, or
/// sending stopped (no connection, a clash to settle).
pub const SENT_EVENT: &str = "changes-sent";

/// Whether changes are kept here first, and whether a send is wanted or
/// running.
#[derive(Debug, Default)]
pub struct Outbox {
    enabled: AtomicBool,
    wanted: AtomicBool,
    running: AtomicBool,
}

impl Outbox {
    /// Keeps changes on this device first from now on.
    pub fn enable(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    /// Whether changes are kept on this device first.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Notes that a change is waiting to be sent.
    pub(crate) fn want(&self) {
        self.wanted.store(true, Ordering::SeqCst);
    }

    /// Whether a send is wanted and not yet started.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }
}

/// Sends the waiting changes from a background thread, if a command just
/// kept one here. One thread at a time: a change made while it runs is sent
/// by the same thread before it ends.
pub fn send_soon(host: &impl Host) {
    let outbox = &host.state().outbox;
    if !outbox.wanted() || outbox.running.swap(true, Ordering::SeqCst) {
        return;
    }
    let worker = host.clone();
    let started = thread::Builder::new().name("outbox".into()).spawn(move || {
        let host = worker;
        loop {
            let state = host.state();
            state.outbox.wanted.store(false, Ordering::SeqCst);
            let result = send_waiting(state);
            host.emit(SENT_EVENT, json!({ "ok": result.is_ok() }));
            state.outbox.running.store(false, Ordering::SeqCst);
            // Another change came in while sending, and no other
            // thread has taken it: send that too.
            if !state.outbox.wanted() || state.outbox.running.swap(true, Ordering::SeqCst) {
                break;
            }
        }
    });
    if started.is_err() {
        // No thread: the next sync sends the changes instead.
        host.state().outbox.running.store(false, Ordering::SeqCst);
    }
}

/// Sends the changes kept on this device ([`crate::outbox`]). The vaults
/// stay readable meanwhile; other changes wait for it to finish.
///
/// # Errors
///
/// Returns [`AppError::Locked`] if the vaults were locked meanwhile, or a
/// server or storage error. Without a connection the changes just wait.
fn send_waiting(state: &AppState) -> Result<(), AppError> {
    if state.is_offline() {
        return Ok(());
    }
    let _gate = state.sync_gate();
    let (id, unlocked, mut copy) =
        state.read_session(|s| Ok((s.id, s.unlocked.clone(), s.vaults.for_sync())))?;
    copy.load_local(&unlocked);
    let result = copy.send_waiting(&state.transport, &unlocked);
    state.read_session(|s| {
        if s.id != id {
            return Err(AppError::Locked);
        }
        s.vaults.replace_with(copy);
        Ok(())
    })?;
    result
}
