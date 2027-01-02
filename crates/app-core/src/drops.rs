//! Drop in: adding something while the vaults are locked, to be put away
//! at the next unlock (spec section 6.12).
//!
//! While locked the app has no key that opens anything. It does have the
//! account's *public* key, kept here at each unlock, and seals to that. What
//! was dropped in waits as sealed files, and becomes ordinary items once
//! the vaults are open.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vault_core::{AccountId, XWING_PUBLIC_LEN, XWingPublicKey};
use zeroize::Zeroizing;

use crate::api;
use crate::error::AppError;
use crate::items::{FieldInput, ItemInput};
use crate::state::{AppState, now_ms};
use crate::storage::write_atomically;

/// The account's public key, beside its other files.
pub(crate) const KEY_FILE: &str = "drop-in.key";

/// Where what was dropped in waits.
pub(crate) const DIR: &str = "drop-in";

/// Most that can wait, so nobody can fill the phone from the home screen.
const MOST: usize = 50;

/// Most characters of a name.
const MAX_NAME: usize = 200;

/// Most bytes of a note or password.
const MAX_TEXT: usize = 20_000;

/// The tag what was dropped in is saved with.
const TAG: &str = "Dropped in";

/// What was dropped in.
#[derive(Serialize, Deserialize)]
struct Drop {
    /// `note`, `password`, `code` (a scanned QR code) or `file`.
    kind: String,
    at_ms: u64,
    /// The text, or a file's name.
    text: Zeroizing<String>,
    /// What to call it, if a name was given.
    #[serde(default)]
    name: String,
    /// A file's contents, base64url.
    #[serde(default)]
    file: Option<Zeroizing<String>>,
}

/// How many were put away, and where.
#[derive(Debug, Default, Serialize)]
pub struct Filed {
    /// How many became items.
    pub count: usize,
    /// The vault they are in.
    pub vault: String,
    /// Still waiting: files need a connection.
    pub waiting: usize,
}

fn dir(state: &AppState) -> PathBuf {
    state.storage.account_dir().join(DIR)
}

/// What waits, oldest first: names start with the time.
fn files(state: &AppState) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(dir(state))
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "sealed"))
        .collect();
    all.sort();
    all
}

/// How many are waiting. Works while locked.
pub fn waiting(state: &AppState) -> usize {
    files(state).len()
}

/// Whether anything can be dropped in yet: after the first unlock with a
/// version that keeps the key.
pub fn ready(state: &AppState) -> bool {
    public_key(state).is_some()
}

/// What a locked app may know about them.
#[derive(Debug, Serialize)]
pub struct Waiting {
    /// How many wait.
    pub count: usize,
    /// Whether more can be dropped in.
    pub ready: bool,
}

impl Waiting {
    /// Counts them.
    pub fn of(state: &AppState) -> Self {
        Self {
            count: waiting(state),
            ready: ready(state),
        }
    }
}

fn public_key(state: &AppState) -> Option<XWingPublicKey> {
    let bytes = fs::read(state.storage.account_dir().join(KEY_FILE)).ok()?;
    let bytes: [u8; XWING_PUBLIC_LEN] = bytes.try_into().ok()?;
    Some(XWingPublicKey::from_bytes(bytes))
}

/// Keeps the account's public key for later. Written again at each unlock,
/// from the key set itself, so a changed file doesn't stay changed.
fn keep_key(state: &AppState) -> Result<(), AppError> {
    let key = state.read_session(|s| Ok(s.unlocked.key_set.xwing_public_key()))?;
    let folder = state.storage.account_dir();
    if fs::read(folder.join(KEY_FILE)).is_ok_and(|b| b == key.as_bytes()) {
        return Ok(());
    }
    write_atomically(&folder, KEY_FILE, key.as_bytes())
}

/// Seals it, and returns the name it waits under.
fn put(state: &AppState, drop: &Drop) -> Result<String, AppError> {
    if waiting(state) >= MOST {
        return Err(AppError::DropInFull);
    }
    let record = state.storage.load_account()?.ok_or(AppError::NoAccount)?;
    let account = wire::unb64_array(&record.account_id)
        .map(AccountId::from_bytes)
        .ok_or(AppError::Storage)?;
    let key = public_key(state).ok_or(AppError::DropInNotReady)?;
    let json = Zeroizing::new(serde_json::to_vec(drop).map_err(|_| AppError::Internal)?);
    let sealed = vault_core::dropbox::seal(&account, &key, &json)?;
    let mut salt = [0_u8; 8];
    getrandom::fill(&mut salt).map_err(|_| AppError::Internal)?;
    // The time first, to sort by; `at_ms` inside is the one that counts.
    let id = format!("{:015}-{}", drop.at_ms, wire::b64(&salt));
    write_atomically(&dir(state), &format!("{id}.sealed"), &sealed)?;
    Ok(id)
}

/// Drops in a note, a password or what a QR code said, called `name` unless
/// that is empty. Works while locked. Returns what [`put_one_away`] knows it
/// by.
///
/// # Errors
///
/// Returns [`AppError::InvalidItem`] for an unknown kind, or nothing or too
/// much in it, [`AppError::DropInFull`], [`AppError::DropInNotReady`] or
/// [`AppError::Storage`].
pub fn add_text(
    state: &AppState,
    kind: &str,
    text: Zeroizing<String>,
    name: &str,
) -> Result<String, AppError> {
    if !["note", "password", "code"].contains(&kind)
        || text.trim().is_empty()
        || text.len() > MAX_TEXT
    {
        return Err(AppError::InvalidItem);
    }
    put(
        state,
        &Drop {
            kind: kind.to_owned(),
            at_ms: now_ms(),
            text,
            name: name.trim().chars().take(MAX_NAME).collect(),
            file: None,
        },
    )
}

/// Drops in a file, at most as large as an attached one.
///
/// # Errors
///
/// As [`add_text`], and [`AppError::AttachmentTooLarge`].
pub fn add_file(
    state: &AppState,
    name: &str,
    file: impl std::io::Read,
) -> Result<String, AppError> {
    let bytes = api::read_attachment(file)?;
    put(
        state,
        &Drop {
            kind: "file".into(),
            at_ms: now_ms(),
            text: Zeroizing::new(api::clean_file_name(name)),
            name: String::new(),
            file: Some(Zeroizing::new(wire::b64(&bytes))),
        },
    )
}

/// What waits at `path`; `None` if it can't be opened by anyone: damaged,
/// or not made by this app.
fn open(state: &AppState, path: &std::path::Path) -> Result<Option<Drop>, AppError> {
    let sealed = fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => AppError::NotFound,
        _ => AppError::Storage,
    })?;
    let opened = state.read_session(|s| {
        Ok(vault_core::dropbox::open(
            s.unlocked.session.account_id(),
            &s.unlocked.key_set,
            &sealed,
        ))
    })?;
    Ok(opened
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok()))
}

/// Puts one thing away now, in the vault chosen for it: for adding it
/// straight after dropping it in. If that fails it stays waiting.
///
/// # Errors
///
/// Returns [`AppError::Locked`], [`AppError::NotFound`] if it was already
/// put away, [`AppError::Offline`] for a file without a connection, or the
/// error from saving.
pub fn put_one_away(state: &AppState, id: &str, vault: &str) -> Result<(), AppError> {
    // The name of one of the waiting files, never a path.
    let path = files(state)
        .into_iter()
        .find(|p| p.file_stem().is_some_and(|s| s == id))
        .ok_or(AppError::NotFound)?;
    let drop = open(state, &path)?.ok_or(AppError::NotFound)?;
    if drop.file.is_some() && state.is_offline() {
        return Err(AppError::Offline);
    }
    save(state, vault, &drop)?;
    fs::remove_file(&path).map_err(|_| AppError::Storage)
}

/// Turns what was dropped in into items, in the usual vault
/// ([`crate::save_to`]), and keeps the public key for next time. For after
/// each unlock.
///
/// # Errors
///
/// Returns [`AppError::Locked`], [`AppError::NoSaveVault`], or the error
/// from saving. What wasn't saved stays waiting.
pub fn put_away(state: &AppState) -> Result<Filed, AppError> {
    keep_key(state)?;
    let waiting_files = files(state);
    if waiting_files.is_empty() {
        return Ok(Filed::default());
    }
    let (vault, vault_name) = state.read_session(|s| {
        let all = s.vaults.summaries(&s.unlocked);
        let into = crate::save_to::usual(state, &all).ok_or(AppError::NoSaveVault)?;
        Ok((into.id.clone(), into.name.clone()))
    })?;
    let mut count: usize = 0;
    let mut failed = None;
    for path in waiting_files {
        let Some(drop) = open(state, &path)? else {
            fs::remove_file(&path).map_err(|_| AppError::Storage)?;
            continue;
        };
        if drop.file.is_some() && state.is_offline() {
            continue;
        }
        // One that can't be saved (no room for its file, say) stays, and
        // doesn't hold up the others.
        match save(state, &vault, &drop) {
            Ok(()) => {}
            Err(e @ (AppError::Locked | AppError::Offline)) => return Err(e),
            Err(e) => {
                failed = Some(e);
                continue;
            }
        }
        fs::remove_file(&path).map_err(|_| AppError::Storage)?;
        count = count.saturating_add(1);
    }
    if let (0, Some(e)) = (count, failed) {
        return Err(e);
    }
    Ok(Filed {
        count,
        vault: vault_name,
        waiting: waiting(state),
    })
}

fn save(state: &AppState, vault: &str, drop: &Drop) -> Result<(), AppError> {
    let input = item(drop);
    let id = api::save_item(state, vault.to_owned(), None, input)?;
    if let Some(file) = &drop.file {
        let bytes = Zeroizing::new(
            wire::unb64(file, vault_core::file::MAX_FILE_BYTES).ok_or(AppError::Internal)?,
        );
        let added = api::add_attachment(
            state,
            vault.to_owned(),
            id.clone(),
            &drop.text,
            bytes.as_slice(),
        );
        if added.is_err() {
            // Tried again next time, so not half of it now.
            let _ = api::delete_item(state, vault.to_owned(), id);
        }
        added?;
    }
    Ok(())
}

/// The item for what was dropped in.
fn item(drop: &Drop) -> ItemInput {
    let day = crate::health::date_of(drop.at_ms);
    let field = |kind: &str, value: &Zeroizing<String>| FieldInput {
        kind: kind.to_owned(),
        label: String::new(),
        value: value.clone(),
    };
    let (item_type, title, fields) = match drop.kind.as_str() {
        "password" => (
            "login",
            format!("Password from {day}"),
            vec![field("password", &drop.text)],
        ),
        "code" if crate::totp::Totp::parse(&drop.text).is_ok() => (
            "login",
            code_name(&drop.text).unwrap_or_else(|| format!("One-time code from {day}")),
            vec![field("totp", &drop.text)],
        ),
        "file" => ("note", drop.text.to_string(), Vec::new()),
        _ => (
            "note",
            format!("Note from {day}"),
            vec![field("notes", &drop.text)],
        ),
    };
    ItemInput {
        item_type: item_type.to_owned(),
        title: if drop.name.is_empty() {
            title
        } else {
            drop.name.clone()
        },
        fields,
        tags: Some(vec![TAG.to_owned()]),
        expires: None,
    }
}

/// Whose code it is, from an `otpauth://` link: its issuer.
fn code_name(link: &str) -> Option<String> {
    let query = link.split_once('?')?.1;
    let issuer = query.split('&').find_map(|p| p.strip_prefix("issuer="))?;
    let name = crate::totp::percent_decode(issuer)?;
    let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
    (!name.trim().is_empty()).then(|| name.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop(kind: &str, text: &str) -> Drop {
        Drop {
            kind: kind.into(),
            at_ms: 1_798_070_400_000,
            text: Zeroizing::new(text.into()),
            name: String::new(),
            file: None,
        }
    }

    #[test]
    fn each_kind_becomes_the_right_item() {
        let note = item(&drop("note", "Gate code is with the guard"));
        assert_eq!(note.item_type, "note");
        // The text itself stays out of the title, which lists show.
        assert_eq!(note.title, "Note from 2026-12-24");
        assert_eq!(
            item(&drop("password", "x")).title,
            "Password from 2026-12-24"
        );

        let code = "otpauth://totp/Mail%3Aalex?secret=JBSWY3DPEHPK3PXP&issuer=My%20Mail";
        let code = item(&drop("code", code));
        assert_eq!(
            (code.item_type.as_str(), code.title.as_str()),
            ("login", "My Mail")
        );
        assert_eq!(code.fields.first().map(|f| f.kind.as_str()), Some("totp"));
        // Any other QR code is a note.
        assert_eq!(item(&drop("code", "https://example.com")).item_type, "note");
        assert_eq!(note.tags, Some(vec!["Dropped in".to_owned()]));

        let named = Drop {
            name: "Wi-Fi at the office".into(),
            ..drop("password", "x")
        };
        assert_eq!(item(&named).title, "Wi-Fi at the office");
    }

    #[test]
    fn what_an_earlier_version_sealed_still_opens() {
        let old = r#"{"kind":"note","at_ms":1798070400000,"text":"x"}"#;
        assert!(serde_json::from_str::<Drop>(old).is_ok_and(|d| d.name.is_empty()));
    }
}
