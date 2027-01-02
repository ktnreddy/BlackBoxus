//! What the app keeps on this computer between runs.
//!
//! - `account.json` in the app's data folder: the email address, account
//!   ID and server. Nothing secret.
//! - The Secret Key, in the Windows Credential Manager, which encrypts it
//!   for the signed-in Windows user. Other builds keep it in memory only,
//!   for development.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use keyring_core::Entry;
use serde::{Deserialize, Serialize};
use vault_core::{AccountId, ClientIdentity, SecretKey};
use zeroize::Zeroizing;

use crate::error::AppError;

const ACCOUNT_FILE: &str = "account.json";
const OFFLINE_FILE: &str = "offline-unlock.json";
const SETTINGS_FILE: &str = "settings.json";
const DEVICE_FILE: &str = "device-id";
const SIGN_INS_SEEN_FILE: &str = "sign-ins-seen";
/// Which account's folder is in use; missing for the first account.
const ACTIVE_FILE: &str = "active-account";
/// Where the second and later accounts' folders are.
const ACCOUNTS_DIR: &str = "accounts";
/// Most accounts on one device.
pub const MAX_ACCOUNTS: usize = 5;

/// Preferences for this computer. Nothing secret. Fields a newer version
/// wrote are ignored, so going back to an older one keeps the rest, such as
/// the auto-lock time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Lock after this many minutes without keyboard or mouse input.
    pub auto_lock_minutes: u32,
    /// Whether the browser extension may ask for logins (spec section 14).
    pub browser_integration: bool,
    /// Seconds before a copied secret is cleared from the clipboard.
    pub clipboard_seconds: u32,
    /// Whether screenshots and screen recording may show the app (phones).
    pub allow_screenshots: bool,
    /// Apps (package names) and websites (host names) where saving logins
    /// is never offered.
    pub never_save: Vec<String>,
    /// Whether a site may add a passkey by itself to a login whose
    /// password was just filled ("passkey upgrades").
    pub passkey_upgrades: bool,
    /// Whether a keyboard shortcut opens quick search from any app
    /// (desktops).
    pub quick_search: bool,
}

impl Settings {
    /// How long a copied secret stays on the clipboard.
    #[must_use]
    pub fn clear_after(&self) -> core::time::Duration {
        let seconds = if CLIPBOARD_CHOICES.contains(&self.clipboard_seconds) {
            self.clipboard_seconds
        } else {
            30
        };
        core::time::Duration::from_secs(u64::from(seconds))
    }
}

/// The clipboard times on offer, in seconds.
pub const CLIPBOARD_CHOICES: [u32; 5] = [15, 30, 60, 90, 120];
/// Most entries kept in [`Settings::never_save`].
pub const MAX_NEVER_SAVE: usize = 200;

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: 10,
            browser_integration: false,
            clipboard_seconds: 30,
            allow_screenshots: false,
            never_save: Vec::new(),
            passkey_upgrades: true,
            quick_search: false,
        }
    }
}

/// The auto-lock times on offer, in minutes. 0 means as soon as the app
/// is left (phones only).
pub const AUTO_LOCK_CHOICES: [u32; 7] = [0, 1, 5, 10, 15, 30, 60];
const SERVICE: &str = "BlackBoxus";
const FORMAT: u32 = 1;

/// The account set up on this computer, as stored in `account.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountRecord {
    /// File format version.
    pub format: u32,
    /// The canonical email address.
    pub email: String,
    /// The account ID, base64url.
    pub account_id: String,
    /// The server origin.
    pub server: String,
}

impl AccountRecord {
    /// A record for a signed-in account.
    pub fn new(identity: &ClientIdentity, account_id: &AccountId, server: &str) -> Self {
        Self {
            format: FORMAT,
            email: identity.as_str().into(),
            account_id: wire::b64(account_id.as_bytes()),
            server: server.into(),
        }
    }
}

/// Picks the credential store for this platform. Does nothing if one is
/// already set.
///
/// # Errors
///
/// Returns [`AppError::Storage`] if the store cannot be opened.
pub fn init_secret_store() -> Result<(), AppError> {
    static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = INIT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if keyring_core::get_default_store().is_some() {
        return Ok(());
    }
    keyring_core::set_default_store(platform_store()?);
    Ok(())
}

type Store = std::sync::Arc<keyring_core::CredentialStore>;

/// An entry in the store. On iPhones and iPads it can be read only while
/// the device is unlocked, and never leaves it: it isn't restored from a
/// backup or moved to a new device, like the Android Keystore's keys.
fn keychain_entry(user: &str) -> Result<Entry, AppError> {
    #[cfg(all(target_os = "ios", not(test)))]
    {
        let modifiers =
            std::collections::HashMap::from([("access-policy", "WhenUnlockedThisDeviceOnly")]);
        Entry::new_with_modifiers(SERVICE, user, &modifiers).map_err(|_| AppError::Storage)
    }
    #[cfg(not(all(target_os = "ios", not(test))))]
    {
        Entry::new(SERVICE, user).map_err(|_| AppError::Storage)
    }
}

/// A store that keeps entries in memory only, until the app closes.
#[cfg(any(test, not(any(windows, target_os = "macos", target_os = "ios"))))]
fn memory_store() -> Result<Store, AppError> {
    Ok(keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?)
}

/// The Windows Credential Manager.
#[cfg(all(windows, not(test)))]
fn platform_store() -> Result<Store, AppError> {
    Ok(windows_native_keyring_store::Store::new().map_err(|_| AppError::Storage)?)
}

/// The macOS keychain.
#[cfg(all(target_os = "macos", not(test)))]
fn platform_store() -> Result<Store, AppError> {
    Ok(apple_native_keyring_store::keychain::Store::new().map_err(|_| AppError::Storage)?)
}

/// The iPhone's or iPad's keychain (its only one, the "data protection"
/// keychain), in the app's own access group.
#[cfg(all(target_os = "ios", not(test)))]
fn platform_store() -> Result<Store, AppError> {
    Ok(apple_native_keyring_store::protected::Store::new().map_err(|_| AppError::Storage)?)
}

/// The desktop's Secret Service (GNOME Keyring or KWallet). Without one,
/// the Secret Key is kept in memory and must be entered at each start.
#[cfg(all(target_os = "linux", not(test)))]
fn platform_store() -> Result<Store, AppError> {
    match zbus_secret_service_keyring_store::Store::new() {
        Ok(store) => Ok(store),
        Err(_) => memory_store(),
    }
}

/// Android's Keystore holds the key that encrypts each entry, in hardware
/// where the phone has it. Without it, entries are kept in memory.
#[cfg(all(target_os = "android", not(test)))]
fn platform_store() -> Result<Store, AppError> {
    match android_native_keyring_store::Store::new() {
        Ok(store) => Ok(store),
        Err(_) => memory_store(),
    }
}

/// Tests, and other systems, keep entries in memory.
#[cfg(any(
    test,
    not(any(
        windows,
        target_os = "macos",
        target_os = "linux",
        target_os = "android",
        target_os = "ios"
    ))
))]
fn platform_store() -> Result<Store, AppError> {
    memory_store()
}

/// Where the app keeps its files.
///
/// The first account's files are in the data folder itself, as they were
/// when there could be only one. Each later account has a folder of its own
/// with a random name, `accounts/<slot>`, holding the same files. One small
/// file says which account is in use, so switching is a single write and
/// the accounts' files never mix. Settings are for the device, so they
/// stay in the data folder.
#[derive(Debug, Clone)]
pub struct Storage {
    dir: PathBuf,
    /// The slot in use; empty for the data folder itself.
    slot: std::sync::Arc<std::sync::RwLock<String>>,
}

fn valid_slot(slot: &str) -> bool {
    slot.is_empty() || wire::unb64_array::<16>(slot).is_some()
}

fn read_account(dir: &Path) -> Result<Option<AccountRecord>, AppError> {
    let text = match fs::read_to_string(dir.join(ACCOUNT_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(AppError::Storage),
    };
    let record: AccountRecord = serde_json::from_str(&text).map_err(|_| AppError::Storage)?;
    if record.format != FORMAT {
        return Err(AppError::Storage);
    }
    Ok(Some(record))
}

fn remove_file(path: &Path) -> Result<(), AppError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::Storage),
        _ => Ok(()),
    }
}

fn remove_dir(path: &Path) -> Result<(), AppError> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::Storage),
        _ => Ok(()),
    }
}

impl Storage {
    /// Storage in `dir`, which is created when first written.
    pub fn new(dir: PathBuf) -> Self {
        let storage = Self {
            dir,
            slot: std::sync::Arc::default(),
        };
        let active = fs::read_to_string(storage.dir.join(ACTIVE_FILE)).unwrap_or_default();
        let active = active.trim();
        if valid_slot(active) && storage.slot_dir(active).join(ACCOUNT_FILE).exists() {
            storage.set_slot(active);
        } else if !storage.dir.join(ACCOUNT_FILE).exists()
            && let Some((slot, _)) = storage.accounts().first()
        {
            storage.set_slot(slot);
        }
        storage
    }

    fn slot(&self) -> String {
        self.slot
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn set_slot(&self, slot: &str) {
        slot.clone_into(
            &mut self
                .slot
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }

    fn slot_dir(&self, slot: &str) -> PathBuf {
        if slot.is_empty() {
            self.dir.clone()
        } else {
            self.dir.join(ACCOUNTS_DIR).join(slot)
        }
    }

    /// The folder of the account in use.
    pub(crate) fn account_dir(&self) -> PathBuf {
        self.slot_dir(&self.slot())
    }

    /// Every account on this device with its slot, the first one first and
    /// the others by email address. Folders without a readable account are
    /// left out.
    pub fn accounts(&self) -> Vec<(String, AccountRecord)> {
        let mut others: Vec<(String, AccountRecord)> = fs::read_dir(self.dir.join(ACCOUNTS_DIR))
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|slot| !slot.is_empty() && valid_slot(slot))
            .filter_map(|slot| {
                let record = read_account(&self.slot_dir(&slot)).ok()??;
                Some((slot, record))
            })
            .collect();
        others.sort_by(|a, b| a.1.email.cmp(&b.1.email));
        let first = read_account(&self.dir).ok().flatten();
        first
            .map(|r| (String::new(), r))
            .into_iter()
            .chain(others)
            .collect()
    }

    /// Uses the account with this ID from now on, and after a restart.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NoAccount`] if it isn't on this device, or
    /// [`AppError::Storage`].
    pub fn switch_to(&self, account_id: &str) -> Result<AccountRecord, AppError> {
        let (slot, record) = self
            .accounts()
            .into_iter()
            .find(|(_, r)| r.account_id == account_id)
            .ok_or(AppError::NoAccount)?;
        write_atomically(&self.dir, ACTIVE_FILE, slot.as_bytes())?;
        self.set_slot(&slot);
        Ok(record)
    }

    /// Makes room for another account. The one in use stays the one opened
    /// after a restart until the new one is saved.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TooManyAccounts`], or [`AppError::Internal`]
    /// without randomness.
    pub fn new_slot(&self) -> Result<(), AppError> {
        if self.accounts().len() >= MAX_ACCOUNTS {
            return Err(AppError::TooManyAccounts);
        }
        // What an account that was never finished left behind.
        for entry in fs::read_dir(self.dir.join(ACCOUNTS_DIR))
            .into_iter()
            .flatten()
            .flatten()
        {
            if !entry.path().join(ACCOUNT_FILE).exists() {
                remove_dir(&entry.path())?;
            }
        }
        let slot = if self.dir.join(ACCOUNT_FILE).exists() {
            let mut bytes = [0_u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| AppError::Internal)?;
            wire::b64(&bytes)
        } else {
            String::new()
        };
        self.set_slot(&slot);
        Ok(())
    }

    /// Where vault copies are kept.
    pub fn vault_dir(&self) -> PathBuf {
        self.account_dir().join("vaults")
    }

    /// Reads the account record, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if the file exists but cannot be read
    /// or is not a valid record.
    pub fn load_account(&self) -> Result<Option<AccountRecord>, AppError> {
        read_account(&self.account_dir())
    }

    /// Saves the account record and its Secret Key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if either cannot be written, or
    /// [`AppError::AccountHere`] if it is on this device already.
    pub fn save_account(
        &self,
        record: &AccountRecord,
        secret_key: &SecretKey,
    ) -> Result<(), AppError> {
        let slot = self.slot();
        if self
            .accounts()
            .iter()
            .any(|(s, r)| *s != slot && r.account_id == record.account_id)
        {
            return Err(AppError::AccountHere);
        }
        entry(record)?
            .set_password(&secret_key.to_display_string())
            .map_err(|_| AppError::Storage)?;
        let json = serde_json::to_vec_pretty(record).map_err(|_| AppError::Storage)?;
        write_atomically(&self.account_dir(), ACCOUNT_FILE, &json)?;
        write_atomically(&self.dir, ACTIVE_FILE, slot.as_bytes())
    }

    /// Saves what is needed to unlock without the server.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it cannot be written.
    pub fn save_offline(&self, record: &client_core::login::OfflineRecord) -> Result<(), AppError> {
        let json = record.to_json().map_err(|_| AppError::Storage)?;
        write_atomically(&self.account_dir(), OFFLINE_FILE, json.as_bytes())
    }

    /// Reads the record for unlocking without the server, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it exists but cannot be read.
    pub fn load_offline(&self) -> Result<Option<client_core::login::OfflineRecord>, AppError> {
        match fs::read_to_string(self.account_dir().join(OFFLINE_FILE)) {
            Ok(text) => client_core::login::OfflineRecord::from_json(&text)
                .map(Some)
                .map_err(|_| AppError::Storage),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(AppError::Storage),
        }
    }

    /// Reads this computer's settings, or the defaults.
    pub fn settings(&self) -> Settings {
        fs::read_to_string(self.dir.join(SETTINGS_FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Saves this computer's settings.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if they cannot be written.
    pub fn save_settings(&self, settings: &Settings) -> Result<(), AppError> {
        let json = serde_json::to_vec_pretty(settings).map_err(|_| AppError::Storage)?;
        write_atomically(&self.dir, SETTINGS_FILE, &json)
    }

    /// The account's random ID for this install, made the first time it's
    /// asked for. Each account has its own, so the server can't tell that
    /// two are on the same device. It isn't secret: it only lets the server tell a device the account has
    /// signed in from before from a new one, for the new sign-in notice.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it can't be kept, or
    /// [`AppError::Internal`] without randomness.
    pub fn device_id(&self) -> Result<String, AppError> {
        if let Ok(text) = fs::read_to_string(self.account_dir().join(DEVICE_FILE))
            && wire::unb64_array::<16>(text.trim()).is_some()
        {
            return Ok(text.trim().to_owned());
        }
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| AppError::Internal)?;
        let id = wire::b64(&bytes);
        write_atomically(&self.account_dir(), DEVICE_FILE, id.as_bytes())?;
        Ok(id)
    }

    /// When the new sign-in notices were last looked at, in Unix ms.
    pub fn sign_ins_seen_ms(&self) -> u64 {
        fs::read_to_string(self.account_dir().join(SIGN_INS_SEEN_FILE))
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Notes the new sign-in notices were looked at, at `ms`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it can't be written.
    pub fn save_sign_ins_seen_ms(&self, ms: u64) -> Result<(), AppError> {
        write_atomically(
            &self.account_dir(),
            SIGN_INS_SEEN_FILE,
            ms.to_string().as_bytes(),
        )
    }

    /// Removes the account from this computer: its Secret Key, the account
    /// record, the offline unlock record and every vault copy. Settings
    /// stay. Nothing on the server changes.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if something cannot be deleted.
    pub fn remove_account(&self, record: &AccountRecord) -> Result<(), AppError> {
        match entry(record)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => {}
            Err(_) => return Err(AppError::Storage),
        }
        let slot = self.slot();
        if slot.is_empty() {
            // The device ID too, as in the other accounts' folders: the
            // server would tell the next account from this one's device.
            for file in [
                ACCOUNT_FILE,
                OFFLINE_FILE,
                DEVICE_FILE,
                SIGN_INS_SEEN_FILE,
                crate::drops::KEY_FILE,
                crate::save_to::FILE,
            ] {
                remove_file(&self.dir.join(file))?;
            }
            remove_dir(&self.vault_dir())?;
            remove_dir(&self.dir.join(crate::drops::DIR))?;
        } else {
            // The account first, so a failure never leaves half of one.
            remove_file(&self.account_dir().join(ACCOUNT_FILE))?;
            remove_dir(&self.account_dir())?;
        }
        Ok(())
    }

    /// Reads the account's Secret Key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::SecretKeyMissing`] if the credential store has
    /// no Secret Key for the account, or [`AppError::Storage`].
    pub fn secret_key(&self, record: &AccountRecord) -> Result<SecretKey, AppError> {
        let text = match entry(record)?.get_password() {
            Ok(text) => Zeroizing::new(text),
            Err(keyring_core::Error::NoEntry) => return Err(AppError::SecretKeyMissing),
            Err(_) => return Err(AppError::Storage),
        };
        SecretKey::parse(&text).map_err(|_| AppError::SecretKeyMissing)
    }
}

fn pairings_entry() -> Result<Entry, AppError> {
    keychain_entry("browser-pairings")
}

/// The paired browsers' keys, as JSON, kept in the credential store.
///
/// # Errors
///
/// Returns [`AppError::Storage`] if the store cannot be read.
pub fn load_browser_pairings() -> Result<Option<Zeroizing<String>>, AppError> {
    match pairings_entry()?.get_password() {
        Ok(json) => Ok(Some(Zeroizing::new(json))),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(_) => Err(AppError::Storage),
    }
}

/// Saves the paired browsers' keys.
///
/// # Errors
///
/// Returns [`AppError::Storage`] if the store cannot be written.
pub fn save_browser_pairings(json: &str) -> Result<(), AppError> {
    pairings_entry()?
        .set_password(json)
        .map_err(|_| AppError::Storage)
}

/// Forgets every paired browser.
///
/// # Errors
///
/// Returns [`AppError::Storage`] if the store cannot be changed.
pub fn delete_browser_pairings() -> Result<(), AppError> {
    match pairings_entry()?.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(_) => Err(AppError::Storage),
    }
}

fn entry(record: &AccountRecord) -> Result<Entry, AppError> {
    keychain_entry(&format!("secret-key/{}", record.account_id))
}

/// Writes a file so a crash leaves either the old or the new contents. Where
/// other people have accounts on the computer, only this one can read it.
pub fn write_atomically(dir: &Path, name: &str, contents: &[u8]) -> Result<(), AppError> {
    fs::create_dir_all(dir).map_err(|_| AppError::Storage)?;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(|_| AppError::Storage)?;
    file.write_all(contents).map_err(|_| AppError::Storage)?;
    file.sync_all().map_err(|_| AppError::Storage)?;
    drop(file);
    fs::rename(&tmp, dir.join(name)).map_err(|_| AppError::Storage)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("blackboxus-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn account_round_trip() -> Result<(), AppError> {
        init_secret_store()?;
        let storage = Storage::new(temp_dir("round-trip"));
        assert_eq!(storage.load_account()?, None);

        let identity = ClientIdentity::new("Alex@Example.com")?;
        let account_id = AccountId::from_bytes([7; 16]);
        let record = AccountRecord::new(&identity, &account_id, "https://api.example.org");
        let key = SecretKey::generate()?;
        storage.save_account(&record, &key)?;

        assert_eq!(storage.load_account()?, Some(record.clone()));
        assert!(storage.secret_key(&record)? == key);
        Ok(())
    }

    #[test]
    fn accounts_are_kept_apart() -> Result<(), AppError> {
        init_secret_store()?;
        let dir = temp_dir("several");
        let storage = Storage::new(dir.clone());
        let add = |email: &str, id: u8| -> Result<AccountRecord, AppError> {
            let identity = ClientIdentity::new(email)?;
            let record = AccountRecord::new(&identity, &AccountId::from_bytes([id; 16]), "x");
            storage.save_account(&record, &SecretKey::generate()?)?;
            write_atomically(&storage.vault_dir(), "a.vault", email.as_bytes())?;
            Ok(record)
        };
        let one = add("one@example.com", 21)?;
        let device = storage.device_id()?;
        storage.save_settings(&Settings {
            auto_lock_minutes: 5,
            ..Settings::default()
        })?;

        // Adding a second: until it's saved, a restart opens the first.
        storage.new_slot()?;
        assert_eq!(storage.load_account()?, None);
        assert_eq!(Storage::new(dir.clone()).load_account()?, Some(one.clone()));
        // Not the same account twice.
        assert_eq!(
            storage.save_account(&one, &SecretKey::generate()?),
            Err(AppError::AccountHere)
        );
        let two = add("two@example.com", 22)?;
        assert_ne!(storage.device_id()?, device);
        assert_eq!(storage.settings().auto_lock_minutes, 5);
        assert_eq!(Storage::new(dir.clone()).load_account()?, Some(two.clone()));
        assert_eq!(storage.accounts().len(), 2);

        storage.switch_to(&one.account_id)?;
        assert_eq!(storage.load_account()?, Some(one.clone()));
        assert_eq!(storage.device_id()?, device);
        assert_eq!(
            fs::read(storage.vault_dir().join("a.vault")).ok(),
            Some(b"one@example.com".to_vec())
        );
        assert_eq!(storage.switch_to("elsewhere"), Err(AppError::NoAccount));

        // Removing the first leaves the second alone, and opens it next.
        storage.remove_account(&one)?;
        let again = Storage::new(dir.clone());
        assert_eq!(again.load_account()?, Some(two.clone()));
        assert!(again.secret_key(&two).is_ok());
        // A new one takes the first's place; a damaged pointer is ignored.
        again.new_slot()?;
        assert_eq!(again.vault_dir(), dir.join("vaults"));
        write_atomically(&dir, ACTIVE_FILE, b"../../elsewhere")?;
        assert_eq!(Storage::new(dir.clone()).load_account()?, Some(two.clone()));

        let again = Storage::new(dir.clone());
        again.remove_account(&two)?;
        assert!(again.accounts().is_empty());
        for id in 0..5 {
            again.new_slot()?;
            let identity = ClientIdentity::new(&format!("{id}@example.com"))?;
            let record = AccountRecord::new(&identity, &AccountId::from_bytes([30 + id; 16]), "x");
            again.save_account(&record, &SecretKey::generate()?)?;
        }
        assert_eq!(again.new_slot(), Err(AppError::TooManyAccounts));
        Ok(())
    }

    #[test]
    fn missing_secret_key_is_reported() -> Result<(), AppError> {
        init_secret_store()?;
        let identity = ClientIdentity::new("sam@example.com")?;
        let record = AccountRecord::new(&identity, &AccountId::from_bytes([9; 16]), "x");
        let storage = Storage::new(temp_dir("missing"));
        assert_eq!(storage.secret_key(&record), Err(AppError::SecretKeyMissing));
        Ok(())
    }

    #[test]
    fn settings_and_removing_the_account() -> Result<(), AppError> {
        init_secret_store()?;
        let storage = Storage::new(temp_dir("remove"));
        assert_eq!(storage.settings().auto_lock_minutes, 10);
        storage.save_settings(&Settings {
            auto_lock_minutes: 5,
            browser_integration: true,
            ..Settings::default()
        })?;
        assert_eq!(storage.settings().auto_lock_minutes, 5);
        assert!(storage.settings().browser_integration);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(storage.dir.join(SETTINGS_FILE))
                .map_err(|_| AppError::Storage)?
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        // Settings files from before the browser bridge still load, and so
        // do those from a newer version.
        std::fs::write(
            storage.dir.join(SETTINGS_FILE),
            br#"{"auto_lock_minutes":15,"from_a_newer_version":true}"#,
        )
        .map_err(|_| AppError::Storage)?;
        assert_eq!(
            storage.settings(),
            Settings {
                auto_lock_minutes: 15,
                ..Settings::default()
            }
        );

        // Paired browsers live in the credential store.
        save_browser_pairings("[]")?;
        assert_eq!(
            load_browser_pairings()?.as_deref().map(String::as_str),
            Some("[]")
        );
        delete_browser_pairings()?;
        assert_eq!(load_browser_pairings()?, None);

        let identity = ClientIdentity::new("remove@example.com")?;
        let record = AccountRecord::new(&identity, &AccountId::from_bytes([8; 16]), "x");
        storage.save_account(&record, &SecretKey::generate()?)?;
        write_atomically(&storage.vault_dir(), "a.vault", b"sealed")?;
        storage.remove_account(&record)?;
        assert_eq!(storage.load_account()?, None);
        assert_eq!(storage.secret_key(&record), Err(AppError::SecretKeyMissing));
        assert!(!storage.vault_dir().exists());
        // Settings are kept for whoever signs in next.
        assert_eq!(storage.settings().auto_lock_minutes, 15);
        Ok(())
    }

    #[test]
    fn rejects_a_damaged_record() {
        let dir = temp_dir("damaged");
        assert!(write_atomically(&dir, ACCOUNT_FILE, b"{\"format\":1}").is_ok());
        assert_eq!(Storage::new(dir).load_account(), Err(AppError::Storage));
    }
}
