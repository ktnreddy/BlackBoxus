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

/// Preferences for this computer. Nothing secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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
#[derive(Debug, Clone)]
pub struct Storage {
    dir: PathBuf,
}

impl Storage {
    /// Storage in `dir`, which is created when first written.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Where vault copies are kept.
    pub fn vault_dir(&self) -> PathBuf {
        self.dir.join("vaults")
    }

    /// Reads the account record, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if the file exists but cannot be read
    /// or is not a valid record.
    pub fn load_account(&self) -> Result<Option<AccountRecord>, AppError> {
        let path = self.dir.join(ACCOUNT_FILE);
        let text = match fs::read_to_string(&path) {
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

    /// Saves the account record and its Secret Key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if either cannot be written.
    pub fn save_account(
        &self,
        record: &AccountRecord,
        secret_key: &SecretKey,
    ) -> Result<(), AppError> {
        entry(record)?
            .set_password(&secret_key.to_display_string())
            .map_err(|_| AppError::Storage)?;
        let json = serde_json::to_vec_pretty(record).map_err(|_| AppError::Storage)?;
        write_atomically(&self.dir, ACCOUNT_FILE, &json)
    }

    /// Saves what is needed to unlock without the server.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it cannot be written.
    pub fn save_offline(&self, record: &client_core::login::OfflineRecord) -> Result<(), AppError> {
        let json = record.to_json().map_err(|_| AppError::Storage)?;
        write_atomically(&self.dir, OFFLINE_FILE, json.as_bytes())
    }

    /// Reads the record for unlocking without the server, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it exists but cannot be read.
    pub fn load_offline(&self) -> Result<Option<client_core::login::OfflineRecord>, AppError> {
        match fs::read_to_string(self.dir.join(OFFLINE_FILE)) {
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

    /// This install's random ID, made the first time it's asked for. It
    /// isn't secret: it only lets the server tell a device the account has
    /// signed in from before from a new one, for the new sign-in notice.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if it can't be kept, or
    /// [`AppError::Internal`] without randomness.
    pub fn device_id(&self) -> Result<String, AppError> {
        if let Ok(text) = fs::read_to_string(self.dir.join(DEVICE_FILE))
            && wire::unb64_array::<16>(text.trim()).is_some()
        {
            return Ok(text.trim().to_owned());
        }
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| AppError::Internal)?;
        let id = wire::b64(&bytes);
        fs::create_dir_all(&self.dir).map_err(|_| AppError::Storage)?;
        write_atomically(&self.dir, DEVICE_FILE, id.as_bytes())?;
        Ok(id)
    }

    /// When the new sign-in notices were last looked at, in Unix ms.
    pub fn sign_ins_seen_ms(&self) -> u64 {
        fs::read_to_string(self.dir.join(SIGN_INS_SEEN_FILE))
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
        write_atomically(&self.dir, SIGN_INS_SEEN_FILE, ms.to_string().as_bytes())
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
        for file in [ACCOUNT_FILE, OFFLINE_FILE] {
            match fs::remove_file(self.dir.join(file)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(AppError::Storage),
            }
        }
        match fs::remove_dir_all(self.vault_dir()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(AppError::Storage),
        }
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

/// Writes a file so a crash leaves either the old or the new contents.
pub fn write_atomically(dir: &Path, name: &str, contents: &[u8]) -> Result<(), AppError> {
    fs::create_dir_all(dir).map_err(|_| AppError::Storage)?;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut file = fs::File::create(&tmp).map_err(|_| AppError::Storage)?;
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

        // Settings files from before the browser bridge still load.
        std::fs::write(
            storage.dir.join(SETTINGS_FILE),
            br#"{"auto_lock_minutes":15}"#,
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
