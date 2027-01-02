//! What the app holds in memory while it runs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

use client_core::login::Unlocked;
use serde::Serialize;

use crate::clipboard::{NoClipboard, SecretClipboard};
use crate::device_unlock::{DeviceUnlock, HelloStatus};
use crate::error::AppError;
use crate::http::{Https, ORIGIN};
use crate::importer::{ImportStatus, PendingImport};
use crate::storage::{AccountRecord, Storage};
use crate::vaults::{VaultFiles, Vaults, log_key};

/// An unlocked account: its session, key set and vaults. Dropping it
/// erases the keys and decrypted vault keys.
pub struct Session {
    /// Which unlock this is, so a sync that finishes after the vaults were
    /// locked (and perhaps unlocked again) leaves the new session alone.
    pub id: u64,
    /// The signed-in session and key set. Shared, not copied, with a sync
    /// running in the background.
    pub unlocked: Arc<Unlocked>,
    /// The account's vaults.
    pub vaults: Vaults,
    /// A file chosen for import, until imported or cancelled.
    pub pending_import: Option<PendingImport>,
    /// Another account opened as its trusted contact, read-only.
    pub emergency: Option<crate::trusted::EmergencyAccess>,
    /// When the vaults were opened.
    pub opened_ms: u64,
    /// The connection listening for the server's hints.
    pub live: Option<crate::live::Live>,
}

/// The account set up on this computer, as shown in the window.
#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    /// The account's email address.
    pub email: String,
}

/// One of the accounts on this device, to switch to.
#[derive(Debug, Clone, Serialize)]
pub struct AccountChoice {
    /// The account's ID, base64url.
    pub id: String,
    /// Its email address.
    pub email: String,
    /// Whether it is the one in use.
    pub active: bool,
}

/// What the window is told about the app.
#[derive(Debug, Clone, Serialize)]
pub struct AppStatus {
    /// The app's version.
    pub version: &'static str,
    /// The server, without `https://`.
    pub server: &'static str,
    /// The account on this computer, if one has been set up.
    pub account: Option<AccountView>,
    /// Every account on this device. While another is being added, none is
    /// in use.
    pub accounts: Vec<AccountChoice>,
    /// Whether the vaults are locked.
    pub locked: bool,
    /// Whether the vaults are shown read-only from this computer's copy.
    pub offline: bool,
    /// Windows Hello unlock.
    pub hello: HelloStatus,
    /// Whether this is a phone, where there is no browser extension.
    pub mobile: bool,
    /// The system: `windows`, `macos`, `linux`, `android` or `ios`.
    pub platform: &'static str,
    /// Signing in to unlock cancelled the account's deletion (spec 12.13).
    pub deletion_cancelled: bool,
}

#[derive(Default)]
struct Inner {
    account: Option<AccountRecord>,
    /// Every account on this device: ID and email address.
    accounts: Vec<(String, String)>,
    /// The session while unlocked.
    session: Option<Session>,
    /// The vaults are shown from this computer's copy because the server
    /// could not be reached; they are read-only until a sync succeeds.
    offline: bool,
    /// Unlocked from this computer's copy because the server refused more
    /// sign-ins for now: no sync asks it before this.
    limited_until: Option<Instant>,
}

/// Shared app state. Keys live here, never in the window.
pub struct AppState {
    inner: Mutex<Inner>,
    /// Whether an action is running ([`AppState::begin`]), and the signal
    /// that wakes the next one when it ends.
    busy: Mutex<bool>,
    turn: Condvar,
    /// Held by a sync for as long as it runs, and by anything that changes
    /// the vaults, so the two never overlap. Reading never waits for it,
    /// and neither does locking: a sync talks to the server without
    /// holding `inner`.
    sync_gate: Mutex<()>,
    sessions: AtomicU64,
    /// Where the account record and Secret Key are kept.
    pub storage: Storage,
    /// How requests reach the server.
    pub transport: Https,
    /// Copies secrets and clears them again.
    pub clipboard: Box<dyn SecretClipboard>,
    /// Progress of the running import.
    pub import: ImportStatus,
    /// Windows Hello unlock.
    pub device: DeviceUnlock,
    /// When a phone app left the screen.
    pub away: crate::away::Away,
    /// A sign-in waiting for its two-step code ([`crate::api::unlock_with_code`]).
    pub pending_code: Mutex<Option<crate::flows::PendingCode>>,
    /// An authenticator secret being set up, until a code confirms it.
    pub two_step_secret: Mutex<Option<Zeroizing<[u8; 20]>>>,
    /// A code this device is showing to be added by another ([`crate::enrol`]).
    pub enrolling: Mutex<Option<crate::enrol::Enrolling>>,
    /// The login whose password was last filled, and when: a site may ask
    /// to add a passkey to it straight after ([`crate::passkey::upgrade`]).
    pub recent_fill: Mutex<Option<crate::passkey::RecentFill>>,
    /// Changes kept here first and sent in the background ([`crate::outbox`]).
    pub outbox: crate::outbox::Outbox,
}

impl core::fmt::Debug for AppState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AppState").finish_non_exhaustive()
    }
}

/// Held while an account flow runs, so two cannot overlap.
#[derive(Debug)]
pub struct BusyGuard<'a>(&'a AppState);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.0.turn.notify_one();
    }
}

/// How long an action waits for the one before it to end
/// ([`AppState::begin`]): longer than any request's timeout.
const BUSY_WAIT: Duration = Duration::from_secs(90);

/// The server's window for limits on sign-ins (spec section 12.5).
const LIMIT_WINDOW: Duration = Duration::from_secs(15 * 60);

impl AppState {
    /// State for an app keeping its files in `storage`. A damaged account
    /// record is treated as no account, so the user can sign in again.
    pub fn new(storage: Storage, transport: Https, device: DeviceUnlock) -> Self {
        let account = storage.load_account().ok().flatten();
        if let Ok(id) = storage.device_id() {
            transport.set_device(id);
        }
        Self {
            inner: Mutex::new(Inner {
                account,
                accounts: known_accounts(&storage),
                session: None,
                offline: false,
                limited_until: None,
            }),
            busy: Mutex::new(false),
            turn: Condvar::new(),
            sync_gate: Mutex::new(()),
            sessions: AtomicU64::new(0),
            storage,
            transport,
            clipboard: Box::new(NoClipboard),
            import: ImportStatus::default(),
            device,
            away: crate::away::Away::default(),
            enrolling: Mutex::new(None),
            two_step_secret: Mutex::new(None),
            pending_code: Mutex::new(None),
            recent_fill: Mutex::new(None),
            outbox: crate::outbox::Outbox::default(),
        }
    }

    /// Uses `clipboard` to copy secrets; without it, copying fails.
    #[must_use]
    pub fn with_clipboard(mut self, clipboard: Box<dyn SecretClipboard>) -> Self {
        self.clipboard = clipboard;
        self
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding the lock cannot leave this state half
        // written, so a poisoned lock is safe to keep using.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Marks an action as running, so actions run one at a time. If one
    /// already is, waits for it to end: screens ask for several things at
    /// once, and each should get its answer, not an error.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Busy`] if the running action hasn't ended
    /// after [`BUSY_WAIT`].
    pub fn begin(&self) -> Result<BusyGuard<'_>, AppError> {
        let running = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut running, waited) = self
            .turn
            .wait_timeout_while(running, BUSY_WAIT, |running| *running)
            .unwrap_or_else(PoisonError::into_inner);
        if *running {
            debug_assert!(waited.timed_out());
            return Err(AppError::Busy);
        }
        *running = true;
        Ok(BusyGuard(self))
    }

    /// The status to show in the window.
    pub fn status(&self) -> AppStatus {
        let inner = self.inner();
        let account_id = inner
            .account
            .as_ref()
            .and_then(|a| wire::unb64_array(&a.account_id))
            .map(vault_core::AccountId::from_bytes);
        AppStatus {
            version: env!("CARGO_PKG_VERSION"),
            server: ORIGIN.trim_start_matches("https://"),
            account: inner.account.as_ref().map(|a| AccountView {
                email: a.email.clone(),
            }),
            accounts: inner
                .accounts
                .iter()
                .map(|(id, email)| AccountChoice {
                    id: id.clone(),
                    email: email.clone(),
                    active: inner.account.as_ref().is_some_and(|a| a.account_id == *id),
                })
                .collect(),
            locked: inner.session.is_none(),
            offline: inner.offline,
            hello: self.device.status(account_id.as_ref(), now_ms()),
            mobile: cfg!(any(target_os = "android", target_os = "ios")),
            platform: std::env::consts::OS,
            deletion_cancelled: inner
                .session
                .as_ref()
                .is_some_and(|s| s.unlocked.deletion_cancelled),
        }
    }

    /// The account record, if there is one.
    pub fn account(&self) -> Option<AccountRecord> {
        self.inner().account.clone()
    }

    fn session_for(&self, unlocked: Unlocked) -> Result<Session, AppError> {
        Ok(Session {
            id: self.sessions.fetch_add(1, Ordering::Relaxed),
            unlocked: Arc::new(unlocked),
            vaults: Vaults::new(VaultFiles::new(self.storage.vault_dir()), log_key()?),
            pending_import: None,
            emergency: None,
            opened_ms: now_ms(),
            live: None,
        })
    }

    /// The same with this device's copies of the vaults, so whatever
    /// unlocked can use them at once: a widget, autofill and a passkey sheet
    /// unlock without the app's own screens, which would sync first.
    fn session_with_vaults(&self, unlocked: Unlocked) -> Result<Session, AppError> {
        let mut session = self.session_for(unlocked)?;
        session.vaults.load_local(&session.unlocked);
        Ok(session)
    }

    /// Records a newly set-up account and unlocks it.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotConfigured`] if this build has no log key.
    pub fn set_account(&self, account: AccountRecord, unlocked: Unlocked) -> Result<(), AppError> {
        let session = self.session_for(unlocked)?;
        let accounts = known_accounts(&self.storage);
        let mut inner = self.inner();
        inner.account = Some(account);
        inner.accounts = accounts;
        inner.session = Some(session);
        Ok(())
    }

    /// After the account's email address or Secret Key changed: the new
    /// record, and the session used for the change (every other one ended).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Locked`] if nothing is unlocked.
    pub fn replace_account(
        &self,
        account: AccountRecord,
        unlocked: Unlocked,
    ) -> Result<(), AppError> {
        let accounts = known_accounts(&self.storage);
        let mut inner = self.inner();
        let session = inner.session.as_mut().ok_or(AppError::Locked)?;
        session.unlocked = Arc::new(unlocked);
        inner.accounts = accounts;
        inner.account = Some(account);
        Ok(())
    }

    /// Unlocks with a signed-in session.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotConfigured`] if this build has no log key.
    pub fn set_unlocked(&self, unlocked: Unlocked) -> Result<(), AppError> {
        let session = self.session_with_vaults(unlocked)?;
        let mut inner = self.inner();
        inner.session = Some(session);
        inner.offline = false;
        inner.limited_until = None;
        Ok(())
    }

    /// Unlocks from this computer's copy, with no session on the server.
    /// `limited`: the server was reached, but refused more sign-ins for
    /// this address, so syncing waits for [`LIMIT_WINDOW`].
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotConfigured`] if this build has no log key.
    pub fn set_unlocked_offline(&self, unlocked: Unlocked, limited: bool) -> Result<(), AppError> {
        let session = self.session_with_vaults(unlocked)?;
        let mut inner = self.inner();
        inner.session = Some(session);
        inner.offline = true;
        inner.limited_until = if limited {
            Instant::now().checked_add(LIMIT_WINDOW)
        } else {
            None
        };
        Ok(())
    }

    /// Whether syncing waits because the server refused more sign-ins.
    pub fn is_limited(&self) -> bool {
        self.inner()
            .limited_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// Records whether the last sync reached the server.
    pub fn set_offline(&self, offline: bool) {
        self.inner().offline = offline;
    }

    /// The same, unless the session that synced has ended: another one, of
    /// another account perhaps, may have begun.
    pub fn set_offline_in(&self, session: u64, offline: bool) {
        let mut inner = self.inner();
        if inner.session.as_ref().is_some_and(|s| s.id == session) {
            inner.offline = offline;
        }
    }

    /// Whether the last sync failed to reach the server.
    pub fn is_offline(&self) -> bool {
        self.inner().offline
    }

    /// Fails with [`AppError::ReadOnlyOffline`] while offline, before any
    /// change is attempted.
    ///
    /// # Errors
    ///
    /// As described.
    pub fn require_online(&self) -> Result<(), AppError> {
        if self.inner().offline {
            Err(AppError::ReadOnlyOffline)
        } else {
            Ok(())
        }
    }

    /// Runs `f` with the unlocked session, after any sync that is running:
    /// for anything that changes the vaults or talks to the server.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Locked`] if the vaults are locked, or `f`'s error.
    pub fn with_session<T>(
        &self,
        f: impl FnOnce(&mut Session) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let _gate = self.sync_gate();
        self.read_session(f)
    }

    /// Runs `f` with the unlocked session straight away, even while a sync
    /// runs: for reading what the vaults hold now. `f` must not talk to the
    /// server, which would hold everything else up.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Locked`] if the vaults are locked, or `f`'s error.
    pub fn read_session<T>(
        &self,
        f: impl FnOnce(&mut Session) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut inner = self.inner();
        let session = inner.session.as_mut().ok_or(AppError::Locked)?;
        f(session)
    }

    /// Waits for any running sync and keeps others from starting.
    pub fn sync_gate(&self) -> MutexGuard<'_, ()> {
        self.sync_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// After the account was removed from this device: another one on it is
    /// used next, locked, or none.
    pub fn forget_account(&self) {
        let next = self
            .storage
            .accounts()
            .first()
            .and_then(|(_, r)| self.storage.switch_to(&r.account_id).ok());
        self.use_account(next);
    }

    /// Locks, and uses another account on this device.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NoAccount`] if it isn't on this device.
    pub fn switch_account(&self, account_id: &str) -> Result<(), AppError> {
        self.lock();
        let record = self.storage.switch_to(account_id)?;
        self.use_account(Some(record));
        Ok(())
    }

    /// Locks, and makes room for another account to be signed in to or
    /// made. [`Self::switch_account`] goes back.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TooManyAccounts`].
    pub fn add_account(&self) -> Result<(), AppError> {
        self.lock();
        self.storage.new_slot()?;
        self.use_account(None);
        Ok(())
    }

    /// Nothing of the account used before may reach the next one.
    fn use_account(&self, account: Option<AccountRecord>) {
        if let Ok(mut slot) = self.pending_code.lock()
            && let Some(waiting) = slot.take()
        {
            waiting.abandon(&self.transport);
        }
        for clear in [
            self.two_step_secret.lock().map(|mut s| *s = None).is_ok(),
            self.enrolling.lock().map(|mut s| *s = None).is_ok(),
            self.recent_fill.lock().map(|mut s| *s = None).is_ok(),
        ] {
            debug_assert!(clear);
        }
        if let Ok(id) = self.storage.device_id() {
            self.transport.set_device(id);
        }
        let accounts = known_accounts(&self.storage);
        let session = {
            let mut inner = self.inner();
            inner.offline = false;
            inner.limited_until = None;
            inner.account = account;
            inner.accounts = accounts;
            inner.session.take()
        };
        drop(session);
        self.clipboard.clear_now();
    }

    /// Locks the vaults, erasing the keys from memory and any secret left
    /// on the clipboard.
    pub fn lock(&self) {
        self.lock_keeping_copied();
        self.clipboard.clear_now();
    }

    /// The same, but leaves what was last copied until its own time is up.
    pub fn lock_keeping_copied(&self) {
        let session = {
            let mut inner = self.inner();
            inner.offline = false;
            inner.session.take()
        };
        drop(session);
        self.remove_emergency_copies();
    }

    /// Where the vaults of an account opened as a trusted contact are kept
    /// while open.
    pub fn emergency_dir(&self) -> std::path::PathBuf {
        self.storage.vault_dir().join("emergency")
    }

    /// Deletes the copies of another account's vaults opened as its
    /// trusted contact. They are sealed with that account's keys, but
    /// there is no reason to keep them once closed.
    pub fn remove_emergency_copies(&self) {
        let _ = std::fs::remove_dir_all(self.emergency_dir());
    }
}

fn known_accounts(storage: &Storage) -> Vec<(String, String)> {
    storage
        .accounts()
        .into_iter()
        .map(|(_, r)| (r.account_id, r.email))
        .collect()
}

/// The time, Unix milliseconds.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}
