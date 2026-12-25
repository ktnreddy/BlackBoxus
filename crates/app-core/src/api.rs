//! What the apps' screens can ask for, one function each: the desktop
//! app's commands and the Android app's bridge both call these. Each runs
//! on a worker thread, one account flow at a time (the caller holds
//! [`AppState::begin`] where it matters), and never touches the screens.
//!
//! Secrets arrive as [`Zeroizing`] strings, so the copy here is wiped as
//! soon as a function returns.

use serde::Serialize;
use vault_core::{ClientIdentity, ItemId, SecretKey, ServerIdentity, VaultId};
use zeroize::Zeroizing;

use crate::Host;
use crate::breach;
use crate::error::AppError;
use crate::flows;
use crate::generator::{self, Generated, Options};
use crate::http::ORIGIN;
use crate::items::{self, ItemInput, ItemSummary, ItemView};
use crate::state::{AppState, AppStatus, now_ms};
use crate::storage::AccountRecord;
use crate::strength::{self, Rating};
use crate::vaults::{Keep, LookedUp, MemberView, OfferView, PendingView, VaultSummary};

/// The Emergency Kit, shown once after sign-up.
#[derive(Debug, Serialize)]
pub struct KitView {
    email: String,
    server: String,
    secret_key: Zeroizing<String>,
    /// A recovery key just created, shown only this once.
    recovery_key: Option<Zeroizing<String>>,
}

/// What [`create_account`] returns.
#[derive(Debug, Serialize)]
pub struct Created {
    status: AppStatus,
    kit: KitView,
}

/// The server this build talks to.
pub fn server() -> Result<ServerIdentity, AppError> {
    ServerIdentity::new(ORIGIN).map_err(|_| AppError::Internal)
}

/// Reports whether there is an account and whether it is locked.
pub fn app_status(state: &AppState) -> AppStatus {
    state.status()
}

/// Rates a new master password for the strength meter.
pub fn rate_password(password: Zeroizing<String>, email: String) -> Rating {
    let words: Vec<&str> = email.split(['@', '.', '_', '-', '+']).collect();
    strength::rate(&password, &words)
}

/// Checks a new master password is typed the same twice, is long and
/// strong enough, and has not appeared in a known data breach. If the
/// breach check can't run (offline, or the service is down), the password
/// is still accepted: the length and strength rules above already applied.
pub fn check_new_password(email: &str, password: &str, confirm: &str) -> Result<(), AppError> {
    if password != confirm {
        return Err(AppError::PasswordsDiffer);
    }
    let words: Vec<&str> = email.split(['@', '.', '_', '-', '+']).collect();
    let rating = strength::rate(password, &words);
    if rating.chars < rating.min_chars {
        return Err(AppError::PasswordTooShort(rating.min_chars));
    }
    if !rating.acceptable {
        return Err(AppError::WeakPassword);
    }
    if let breach::Outcome::Breached(_) = breach::check(password) {
        return Err(AppError::BreachedPassword);
    }
    Ok(())
}

/// The account ID stored with `record`.
pub fn account_id_of(record: &AccountRecord) -> Result<vault_core::AccountId, AppError> {
    wire::unb64_array(&record.account_id)
        .map(vault_core::AccountId::from_bytes)
        .ok_or(AppError::Storage)
}

/// Checks the address isn't one of the other accounts on this device,
/// before anything is asked of the server.
fn not_here_yet(state: &AppState, identity: &ClientIdentity) -> Result<(), AppError> {
    let here = state
        .status()
        .accounts
        .iter()
        .any(|a| !a.active && a.email == identity.as_str());
    if here {
        Err(AppError::AccountHere)
    } else {
        Ok(())
    }
}

/// Locks and switches to another account on this device.
pub fn switch_account(state: &AppState, id: String) -> Result<AppStatus, AppError> {
    state.switch_account(&id)?;
    Ok(state.status())
}

/// Locks and gets ready for another account to be signed in to or made.
/// [`switch_account`] goes back.
pub fn add_account(state: &AppState) -> Result<AppStatus, AppError> {
    state.add_account()?;
    Ok(state.status())
}

/// Creates an account, stores its Secret Key on this computer, signs in
/// and returns the Emergency Kit.
pub fn create_account(
    state: &AppState,
    email: String,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<Created, AppError> {
    if state.account().is_some() {
        return Err(AppError::AccountExists);
    }
    not_here_yet(state, &ClientIdentity::new(&email)?)?;
    check_new_password(&email, &password, &confirm)?;
    let server = server()?;
    let (unlocked, offline, secret_key, kit) =
        flows::create_account(&state.transport, &server, &email, &password)?;
    let identity = ClientIdentity::new(&email)?;
    let record = AccountRecord::new(&identity, unlocked.session.account_id(), ORIGIN);
    state.storage.save_account(&record, &secret_key)?;
    state.storage.save_offline(&offline)?;
    state.set_account(record, unlocked)?;
    Ok(Created {
        status: state.status(),
        kit: KitView {
            email: kit.email,
            server: kit.server,
            secret_key: kit.secret_key,
            recovery_key: None,
        },
    })
}

/// Signs in to an existing account on this computer with the Secret Key
/// from the Emergency Kit.
pub fn sign_in(
    state: &AppState,
    email: String,
    secret_key: Zeroizing<String>,
    password: Zeroizing<String>,
) -> Result<AppStatus, AppError> {
    sign_in_with_code(state, email, secret_key, password, None)
}

/// Whether an account can be made with `email`, asked at the first step of
/// signing up so a taken address is known before the password is chosen.
/// The server limits how often anyone may ask; the apps carry on without
/// the answer then, and creating the account still says the address is taken.
pub fn email_available(state: &AppState, email: String) -> Result<bool, AppError> {
    let request = client_core::signup::email_check_request(email.trim())?;
    let answer = crate::http::Transport::send(&state.transport, &request)?;
    Ok(client_core::signup::email_available(&answer)?)
}

/// [`sign_in`], with the two-step code when the account asked for one
/// ([`AppError::TwoStepNeeded`]).
pub fn sign_in_with_code(
    state: &AppState,
    email: String,
    secret_key: Zeroizing<String>,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    if state.account().is_some() {
        return Err(AppError::AccountExists);
    }
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let identity = ClientIdentity::new(&email)?;
    not_here_yet(state, &identity)?;
    let secret_key = SecretKey::parse(&secret_key)?;
    let (unlocked, offline) = signed_in(state, &email, &secret_key, &password, code)?;
    let record = AccountRecord::new(&identity, unlocked.session.account_id(), ORIGIN);
    state.storage.save_account(&record, &secret_key)?;
    state.storage.save_offline(&offline)?;
    state.set_account(record, unlocked)?;
    Ok(state.status())
}

/// How long a sign-in waits here for its two-step code (the server allows
/// ten minutes).
const CODE_WAIT: std::time::Duration = std::time::Duration::from_secs(9 * 60);

/// Signs in, asking for a two-step code when the account wants one: the
/// sign-in waits here meanwhile, so the code (and a code typed wrong) needs
/// only the code to be sent, not the whole sign-in again.
fn signed_in(
    state: &AppState,
    email: &str,
    secret_key: &SecretKey,
    password: &str,
    code: Option<Zeroizing<String>>,
) -> Result<
    (
        client_core::login::Unlocked,
        client_core::login::OfflineRecord,
    ),
    AppError,
> {
    let code = code.filter(|c| !c.trim().is_empty());
    let waiting = state
        .pending_code
        .lock()
        .map_err(|_| AppError::Internal)?
        .take();
    let pending = match (waiting, &code) {
        // The code for the sign-in already waiting.
        (Some(p), Some(_)) if p.email == email && p.at.elapsed() < CODE_WAIT => p,
        (old, _) => {
            if let Some(p) = old {
                p.abandon(&state.transport);
            }
            match flows::sign_in_start(&state.transport, &server()?, email, secret_key, password)? {
                flows::SignIn::Done(unlocked, record) => return Ok((unlocked, record)),
                flows::SignIn::NeedsCode(p) => p,
            }
        }
    };
    let Some(code) = code else {
        *state.pending_code.lock().map_err(|_| AppError::Internal)? = Some(pending);
        return Err(AppError::TwoStepNeeded);
    };
    pending
        .finish(&state.transport, &code)
        .map_err(|(e, back)| {
            // A wrong code: the same sign-in waits for another try.
            if let (Some(p), Ok(mut slot)) = (back, state.pending_code.lock()) {
                *slot = Some(*p);
            }
            e
        })
}

/// Unlocks the vaults with the master password.
pub fn unlock(state: &AppState, password: Zeroizing<String>) -> Result<AppStatus, AppError> {
    unlock_with_code(state, password, None)
}

/// [`unlock`], with the two-step code when the account asked for one
/// ([`AppError::TwoStepNeeded`]: after 30 days, it asks again here).
pub fn unlock_with_code(
    state: &AppState,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let had_code = code.is_some();
    let online = signed_in(state, &record.email, &secret_key, &password, code);
    match online {
        Ok((unlocked, offline)) => {
            if wire::b64(unlocked.session.account_id().as_bytes()) != record.account_id {
                return Err(AppError::Tampered);
            }
            state.storage.save_offline(&offline)?;
            state
                .device
                .password_used(&unlocked, crate::state::now_ms())?;
            state.set_unlocked(unlocked)?;
        }
        // No connection, or anyone who knows the email address used up its
        // sign-ins: unlock from the copy kept on this computer until a
        // sync reaches the server. Someone holding this computer could
        // always do the same by cutting its connection. Too many two-step
        // codes is not such a case: the account's owner is asked to wait.
        Err(refused)
            if refused == AppError::Offline
                || (matches!(refused, AppError::RateLimited(_)) && !had_code) =>
        {
            let limited = refused != AppError::Offline;
            let saved = state.storage.load_offline()?.ok_or(refused)?;
            let opened = saved.unlock(&password, &secret_key).map_err(|e| match e {
                client_core::ClientError::WrongCredentials => AppError::WrongPassword,
                other => other.into(),
            })?;
            if wire::b64(opened.account_id.as_bytes()) != record.account_id {
                return Err(AppError::Tampered);
            }
            let unlocked = client_core::login::Unlocked {
                // No session: every request would fail, and none is
                // made while offline.
                session: client_core::Session::restore(
                    vault_core::login::SessionToken::from_bytes([0; 32]),
                    opened.account_id,
                ),
                key_set: opened.key_set,
                key_set_version: opened.key_set_version,
                deletion_cancelled: false,
            };
            state.set_unlocked_offline(unlocked, limited)?;
        }
        // Only the password can be wrong: the email and Secret Key
        // were stored when this computer was set up.
        Err(AppError::WrongCredentials) => return Err(AppError::WrongPassword),
        Err(other) => return Err(other),
    }
    Ok(state.status())
}

/// Locks the vaults.
pub fn lock(state: &AppState) -> AppStatus {
    state.lock();
    state.status()
}

/// Reads a vault ID the screens sent.
pub fn vault_id(text: &str) -> Result<VaultId, AppError> {
    wire::unb64_array(text)
        .map(VaultId::from_bytes)
        .ok_or(AppError::NotFound)
}

/// Reads an item ID the screens sent.
pub fn item_id(text: &str) -> Result<ItemId, AppError> {
    wire::unb64_array(text)
        .map(ItemId::from_bytes)
        .ok_or(AppError::NotFound)
}

/// What [`sync_vaults`] returns.
#[derive(Debug, Serialize)]
pub struct Synced {
    /// The vaults, for the list.
    pub vaults: Vec<VaultSummary>,
    /// The server could not be reached: these are this device's copies.
    pub offline: bool,
    /// The key log records keys for this account that it did not publish
    /// (spec section 9.5).
    pub unknown_keys: bool,
    /// The trusted contact has asked for access (spec section 11.5).
    pub emergency_request: Option<crate::trusted::GrantView>,
    /// Changes made offline, still to be sent.
    pub waiting: usize,
    /// Items changed both here and elsewhere, for the user to settle.
    pub conflicts: usize,
    /// Vaults that couldn't be checked, so are missing or out of date here.
    pub unchecked: usize,
    /// Vaults others share with this account, not accepted yet.
    pub offers: Vec<OfferView>,
}

/// The vaults as this device has them, straight away and without the
/// server, so the screens can show them while the first sync runs.
pub fn local_vaults(state: &AppState) -> Result<Synced, AppError> {
    let offline = state.is_offline();
    state.read_session(|s| {
        if s.vaults.is_empty() {
            s.vaults.load_local(&s.unlocked);
        }
        let pending = s.vaults.pending(&s.unlocked)?;
        Ok(Synced {
            vaults: s.vaults.summaries(&s.unlocked),
            offline,
            unknown_keys: false,
            emergency_request: None,
            waiting: pending.waiting,
            conflicts: pending.conflicts.len(),
            unchecked: s.vaults.unchecked(),
            offers: s.vaults.offers(),
        })
    })
}

/// The vaults to read: the account's own, or with `owner`, those of the
/// account opened as its trusted contact.
fn vaults_of<'a>(
    s: &'a mut crate::state::Session,
    owner: Option<&str>,
) -> Result<&'a mut crate::vaults::Vaults, AppError> {
    match owner {
        None => Ok(&mut s.vaults),
        Some(owner) => {
            let owner = crate::sharing_id::decode(owner)?;
            s.emergency
                .as_mut()
                .filter(|e| e.owner == owner)
                .map(|e| &mut e.vaults)
                .ok_or(AppError::EmergencyUnavailable)
        }
    }
}

/// Lists a vault's items, sorted by title. Carries no secrets.
pub fn list_items(
    state: &AppState,
    vault: String,
    owner: Option<String>,
) -> Result<Vec<ItemSummary>, AppError> {
    let id = vault_id(&vault)?;
    // Online, a change kept here is on its way ([`crate::outbox`]): only a
    // clash is worth showing.
    let quiet = state.outbox.enabled() && !state.is_offline();
    state.read_session(|s| {
        let vaults = vaults_of(s, owner.as_deref())?;
        let mut list: Vec<ItemSummary> = vaults
            .items(&id)?
            .iter()
            .map(|(item_id, item)| {
                let mut summary = items::summary(item_id, item);
                summary.pending = vaults
                    .pending_kind(&id, item_id)
                    .filter(|kind| !quiet || *kind == "conflict");
                summary
            })
            .collect();
        list.sort_by_key(|i| i.title.to_lowercase());
        Ok(list)
    })
}

/// One item, with concealed values left out.
pub fn get_item(
    state: &AppState,
    vault: String,
    item: String,
    owner: Option<String>,
) -> Result<ItemView, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.read_session(|s| {
        Ok(items::view(
            &item_id,
            &vaults_of(s, owner.as_deref())?.item(&id, &item_id)?,
        ))
    })
}

/// The value of one concealed field, when the user asks to see it.
pub fn reveal_field(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<Zeroizing<String>, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.read_session(|s| {
        let item = vaults_of(s, owner.as_deref())?.item(&id, &item_id)?;
        Ok(items::field_at(&item, index)?.value.clone())
    })
}

/// Copies one field to the clipboard from here, so concealed values never
/// pass through the window. Cleared after 30 seconds.
pub fn copy_field(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    let value = state.read_session(|s| {
        let item = vaults_of(s, owner.as_deref())?.item(&id, &item_id)?;
        Ok(items::field_at(&item, index)?.value.clone())
    })?;
    state
        .clipboard
        .copy(value, state.storage.settings().clear_after())
}

/// What a field held before (the item's history, newest first), shown.
pub fn reveal_old_value(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<Zeroizing<String>, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.read_session(|s| {
        let item = vaults_of(s, owner.as_deref())?.item(&id, &item_id)?;
        let old = item.history().into_iter().nth(index);
        Ok(old.ok_or(AppError::NotFound)?.field.value)
    })
}

/// Copies what a field held before, like [`copy_field`].
pub fn copy_old_value(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<(), AppError> {
    let value = reveal_old_value(state, vault, item, index, owner)?;
    state
        .clipboard
        .copy(value, state.storage.settings().clear_after())
}

/// Puts what a field held before back in it. What it holds now joins the
/// history.
pub fn restore_old_value(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    let offline = state.is_offline();
    state.with_session(|s| {
        let mut changed = s.vaults.item(&id, &item_id)?;
        let now = now_ms();
        if !changed.restore_old(index, now) {
            return Err(AppError::NotFound);
        }
        changed.modified_ms = now;
        store(state, s, offline, id, Some(item_id), &changed).map(|_| ())
    })
}

/// Saves `item`, sending it now or, offline, keeping it until online.
fn store(
    state: &AppState,
    s: &mut crate::state::Session,
    offline: bool,
    id: vault_core::VaultId,
    existing: Option<vault_core::ItemId>,
    item: &vault_core::Item,
) -> Result<vault_core::ItemId, AppError> {
    if offline {
        return s.vaults.put_offline(&s.unlocked, id, existing, item);
    }
    // Kept here, and sent in the background straight after. A full queue
    // sends this one now instead.
    if state.outbox.enabled() {
        match s.vaults.put_offline(&s.unlocked, id, existing, item) {
            Ok(item_id) => {
                state.outbox.want();
                return Ok(item_id);
            }
            Err(AppError::TooManyChanges) => {}
            Err(e) => return Err(e),
        }
    }
    match s
        .vaults
        .put(&state.transport, &s.unlocked, id, existing, item)
    {
        // The connection dropped: keep it here instead.
        Err(AppError::Offline) => s.vaults.put_offline(&s.unlocked, id, existing, item),
        other => other,
    }
}

/// Deletes an item for good, sending it now or keeping it until online.
fn erase(
    state: &AppState,
    s: &mut crate::state::Session,
    offline: bool,
    id: vault_core::VaultId,
    item_id: &vault_core::ItemId,
) -> Result<(), AppError> {
    if offline {
        return s.vaults.delete_offline(&s.unlocked, id, item_id);
    }
    // A change to it is still on its way ([`crate::outbox`]): the deletion
    // follows it, after it, rather than overtaking it.
    if state.outbox.enabled() && s.vaults.has_waiting(&id, item_id) {
        s.vaults.delete_offline(&s.unlocked, id, item_id)?;
        state.outbox.want();
        return Ok(());
    }
    let files = s
        .vaults
        .item(&id, item_id)
        .map(|item| items::attachments(&item))
        .unwrap_or_default();
    match s.vaults.delete(&state.transport, &s.unlocked, id, item_id) {
        Err(AppError::Offline) => s.vaults.delete_offline(&s.unlocked, id, item_id),
        Ok(()) => {
            // Its files go too. Best effort: a file left behind can't be
            // opened without the deleted item, and counts until removed.
            for file in files {
                if let Some((file_id, _)) = file.parts() {
                    let request =
                        client_core::files::delete_request(&s.unlocked.session, &id, &file_id);
                    let _ = crate::http::Transport::send(&state.transport, &request);
                }
            }
            Ok(())
        }
        other => other,
    }
}

/// Reads a chosen file to attach: at most 5 MiB.
pub fn read_attachment(reader: impl std::io::Read) -> Result<Zeroizing<Vec<u8>>, AppError> {
    use std::io::Read as _;
    let max = vault_core::file::MAX_FILE_BYTES;
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take(u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| AppError::Storage)?;
    if bytes.len() > max {
        return Err(AppError::AttachmentTooLarge);
    }
    Ok(bytes)
}

/// A file name that is safe to show and save: no folders, no control
/// characters, at most 200 bytes.
pub fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base.chars().filter(|c| !c.is_control()).collect();
    let clean = crate::import_apps::cut(clean.trim(), 200);
    if clean.is_empty() || clean == "." || clean == ".." {
        "Attachment".to_owned()
    } else {
        clean.to_owned()
    }
}

/// Attaches a file to an item: seals it here, uploads it in pieces and
/// adds it to the item. `name` is cleaned before it's kept.
pub fn add_attachment(
    state: &AppState,
    vault: String,
    item: String,
    name: &str,
    file: impl std::io::Read,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.require_online()?;
    let bytes = read_attachment(file)?;
    let size = u64::try_from(bytes.len()).map_err(|_| AppError::AttachmentTooLarge)?;
    let sealed = vault_core::file::seal_file(&id, &bytes).map_err(|e| match e {
        vault_core::Error::ItemTooLarge => AppError::AttachmentTooLarge,
        other => AppError::from(other),
    })?;
    drop(bytes);
    state.with_session(|s| {
        let mut changed = s.vaults.item(&id, &item_id)?;
        let session = &s.unlocked.session;
        let create =
            client_core::files::create_request(session, &id, &sealed.id, sealed.sealed.len())?;
        let answer = crate::http::Transport::send(&state.transport, &create)?;
        if answer.status == 409 {
            return Err(AppError::AttachmentsFull);
        }
        client_core::vaults::written(&answer)?;
        let upload = || -> Result<(), AppError> {
            for piece in
                client_core::files::piece_requests(session, &id, &sealed.id, &sealed.sealed)?
            {
                client_core::vaults::written(&crate::http::Transport::send(
                    &state.transport,
                    &piece,
                )?)?;
            }
            Ok(())
        };
        let attachment = items::Attachment {
            id: wire::b64(&sealed.id),
            name: clean_file_name(name),
            size,
            key: Zeroizing::new(wire::b64(sealed.key.as_ref())),
        };
        let added = upload().and_then(|()| {
            items::add_attachment(&mut changed, &attachment)?;
            changed.modified_ms = now_ms();
            s.vaults
                .put(&state.transport, &s.unlocked, id, Some(item_id), &changed)
                .map(drop)
        });
        if added.is_err() {
            // Nothing points at it: take it back off the server.
            let undo = client_core::files::delete_request(&s.unlocked.session, &id, &sealed.id);
            let _ = crate::http::Transport::send(&state.transport, &undo);
        }
        added
    })
}

/// Downloads and decrypts an attached file: its cleaned name and contents.
/// A trusted contact (`owner`) reads with the owner's read-only session.
pub fn open_attachment(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<(String, Zeroizing<Vec<u8>>), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.require_online()?;
    state.read_session(|s| {
        let (item, session) = match owner.as_deref() {
            None => (s.vaults.item(&id, &item_id)?, &s.unlocked.session),
            Some(owner) => {
                let owner = crate::sharing_id::decode(owner)?;
                let access = s
                    .emergency
                    .as_mut()
                    .filter(|e| e.owner == owner)
                    .ok_or(AppError::EmergencyUnavailable)?;
                (access.vaults.item(&id, &item_id)?, &access.unlocked.session)
            }
        };
        let file = items::attachments(&item)
            .into_iter()
            .nth(index)
            .ok_or(AppError::NotFound)?;
        let (file_id, key) = file.parts().ok_or(AppError::NotFound)?;
        let requests =
            client_core::files::download_requests(session, &id, &file_id, file.sealed_size())?;
        let answers = crate::http::Transport::send_many(&state.transport, &requests)?;
        let sealed = client_core::files::join(&answers, file.sealed_size())?;
        let plain =
            vault_core::file::open_file(&id, &file_id, &key, &sealed).map_err(AppError::from)?;
        Ok((clean_file_name(&file.name), plain))
    })
}

/// An attached picture, to look at without saving it anywhere.
#[derive(Debug, serde::Serialize)]
pub struct Picture {
    /// Its cleaned file name.
    pub name: String,
    /// Its media type, from what the file is rather than what it's called.
    pub mime: &'static str,
    /// The file, in standard Base64.
    pub data: Zeroizing<String>,
}

/// The media type of a picture the screens can draw, by its first bytes.
/// Not SVG: that is a document, which can refer to others.
fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    let brand = bytes.get(4..12);
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if [b"ftypheic", b"ftypheix", b"ftypmif1"]
        .iter()
        .any(|b| brand == Some(b.as_slice()))
    {
        Some("image/heic")
    } else {
        None
    }
}

/// Downloads and decrypts an attached picture to show it. It is never
/// written to the disk.
pub fn view_attachment(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<Picture, AppError> {
    let (name, bytes) = open_attachment(state, vault, item, index, owner)?;
    let mime = picture_type(&bytes).ok_or(AppError::NotAPicture)?;
    let url_safe = Zeroizing::new(wire::b64(&bytes));
    let mut data = Zeroizing::new(String::with_capacity(url_safe.len().saturating_add(3)));
    data.extend(url_safe.chars().map(|c| match c {
        '-' => '+',
        '_' => '/',
        c => c,
    }));
    while !data.len().is_multiple_of(4) {
        data.push('=');
    }
    Ok(Picture { name, mime, data })
}

/// The named site logos ([`crate::logos`]), drawn `size` pixels square;
/// names the app doesn't know are left out. Needs nothing unlocked: logos
/// aren't secret.
#[must_use]
pub fn site_logos(
    names: Vec<String>,
    size: u32,
) -> std::collections::HashMap<String, crate::logos::LogoImage> {
    crate::logos::logos(&names, size)
}

/// An item's website, to open in the browser: only http and https links.
pub fn website(state: &AppState, vault: String, item: String) -> Result<String, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state
        .read_session(|s| Ok(items::website(&s.vaults.item(&id, &item_id)?)))?
        .ok_or(AppError::NotFound)
}

/// Removes an attached file from an item, and from the server.
pub fn remove_attachment(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.require_online()?;
    state.with_session(|s| {
        let mut changed = s.vaults.item(&id, &item_id)?;
        let file = items::remove_attachment(&mut changed, index)?;
        changed.modified_ms = now_ms();
        s.vaults
            .put(&state.transport, &s.unlocked, id, Some(item_id), &changed)?;
        if let Some((file_id, _)) = file.parts() {
            let request = client_core::files::delete_request(&s.unlocked.session, &id, &file_id);
            let _ = crate::http::Transport::send(&state.transport, &request);
        }
        Ok(())
    })
}

/// Favourites, trashes, restores or archives an item: `favorite`,
/// `unfavorite`, `trash`, `restore`, `archive` or `unarchive`. Trashed
/// items are deleted for good after 30 days ([`purge_old_trash`]).
pub fn mark_item(
    state: &AppState,
    vault: String,
    item: String,
    action: String,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    let offline = state.is_offline();
    state.with_session(|s| {
        let mut changed = s.vaults.item(&id, &item_id)?;
        let now = now_ms();
        match action.as_str() {
            "favorite" => changed.set_favorite(true),
            "unfavorite" => changed.set_favorite(false),
            "trash" => changed.set_trashed(Some(now)),
            "restore" => changed.set_trashed(None),
            "archive" => changed.set_archived(Some(now)),
            "unarchive" => changed.set_archived(None),
            // The login and its password stay; only the passkey goes.
            // Earlier values can hold secrets one wants gone.
            "clear_history" => changed.clear_history(),
            "remove_passkey" => crate::items::remove_passkey(&mut changed)?,
            _ => return Err(AppError::InvalidSetting),
        }
        changed.modified_ms = now;
        store(state, s, offline, id, Some(item_id), &changed).map(|_| ())
    })
}

/// The items named in `items`, each once.
fn item_ids(items: &[String]) -> Result<Vec<vault_core::ItemId>, AppError> {
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        let id = item_id(item)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// [`mark_item`] for several items of a vault. Stops at the first that
/// fails; the ones before it stay changed.
pub fn mark_items(
    state: &AppState,
    vault: String,
    items: Vec<String>,
    action: String,
) -> Result<(), AppError> {
    item_ids(&items)?;
    for item in items {
        mark_item(state, vault.clone(), item, action.clone())?;
    }
    Ok(())
}

/// Adds a tag to several items of a vault, or takes it off them. Items
/// that have it already (or don't) are left as they are.
pub fn tag_items(
    state: &AppState,
    vault: String,
    items: Vec<String>,
    tag: String,
    remove: bool,
) -> Result<(), AppError> {
    let id = vault_id(&vault)?;
    let ids = item_ids(&items)?;
    let tag = tag.trim().to_owned();
    if tag.is_empty() || tag.len() > vault_core::MAX_TAG_BYTES {
        return Err(AppError::InvalidItem);
    }
    let offline = state.is_offline();
    state.with_session(|s| {
        for item_id in ids {
            let mut changed = s.vaults.item(&id, &item_id)?;
            let mut tags: Vec<String> = changed.tags().iter().map(|t| (*t).to_owned()).collect();
            let has = tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase());
            if has != remove {
                continue;
            }
            if remove {
                tags.retain(|t| t.to_lowercase() != tag.to_lowercase());
            } else {
                tags.push(tag.clone());
            }
            changed.set_tags(tags.iter().map(String::as_str));
            changed.modified_ms = now_ms();
            store(state, s, offline, id, Some(item_id), &changed)?;
        }
        Ok(())
    })
}

/// What [`move_items`] did.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Moved {
    /// Items now in the other vault.
    pub moved: usize,
    /// Items left where they were because they have files attached, which
    /// are encrypted for their vault.
    pub with_files: usize,
}

/// Moves items to another vault. Each is written there first and only then
/// deleted here, so one that fails halfway is in both, never in neither;
/// for the same reason it needs a connection. Earlier values don't go
/// along to a vault other people can read.
pub fn move_items(
    state: &AppState,
    vault: String,
    items: Vec<String>,
    to: String,
) -> Result<Moved, AppError> {
    let (from, target) = (vault_id(&vault)?, vault_id(&to)?);
    let ids = item_ids(&items)?;
    if from == target {
        return Err(AppError::InvalidSetting);
    }
    state.require_online()?;
    state.with_session(|s| {
        let vaults = s.vaults.summaries(&s.unlocked);
        let writable = |id: &str| vaults.iter().find(|v| v.id == id).filter(|v| v.writable);
        // Both, before anything is written: a copy that can't be taken out
        // of the first vault isn't a move.
        writable(&vault).ok_or(AppError::ReadOnly)?;
        let shared = writable(&to).ok_or(AppError::ReadOnly)?.shared;
        let mut done = Moved {
            moved: 0,
            with_files: 0,
        };
        for item_id in ids {
            let mut item = s.vaults.item(&from, &item_id)?;
            if !items::attachments(&item).is_empty() {
                done.with_files = done.with_files.saturating_add(1);
                continue;
            }
            if shared {
                item.clear_history();
            }
            s.vaults
                .put(&state.transport, &s.unlocked, target, None, &item)?;
            erase(state, s, false, from, &item_id)?;
            done.moved = done.moved.saturating_add(1);
        }
        Ok(done)
    })
}

/// Deletes everything in a vault's trash for good. Returns how many.
pub fn empty_trash(state: &AppState, vault: String) -> Result<usize, AppError> {
    let id = vault_id(&vault)?;
    let offline = state.is_offline();
    state.with_session(|s| {
        let trashed: Vec<vault_core::ItemId> = s
            .vaults
            .items(&id)?
            .into_iter()
            .filter(|(_, item)| item.trashed_ms().is_some())
            .map(|(item_id, _)| item_id)
            .collect();
        for item_id in &trashed {
            erase(state, s, offline, id, item_id)?;
        }
        Ok(trashed.len())
    })
}

/// Deletes items that have been in the trash for 30 days, in every vault
/// this account can change. Runs after a sync; does nothing offline.
pub fn purge_old_trash(state: &AppState) -> Result<usize, AppError> {
    if state.is_offline() {
        return Ok(0);
    }
    state.with_session(|s| {
        let now = now_ms();
        let mut old = Vec::new();
        for vault in s
            .vaults
            .summaries(&s.unlocked)
            .iter()
            .filter(|v| v.writable)
        {
            let id = vault_id(&vault.id)?;
            for (item_id, item) in s.vaults.items(&id)? {
                if item.trash_expired(now) {
                    old.push((id, item_id));
                }
            }
        }
        for (id, item_id) in &old {
            erase(state, s, false, *id, item_id)?;
        }
        Ok(old.len())
    })
}

/// Adds an item (no `item`) or saves changes to one. Returns its ID.
/// Offline, the change is kept on this device and sent once online.
pub fn save_item(
    state: &AppState,
    vault: String,
    item: Option<String>,
    input: ItemInput,
) -> Result<String, AppError> {
    let id = vault_id(&vault)?;
    let existing = item.as_deref().map(item_id).transpose()?;
    let offline = state.is_offline();
    let saved = state.with_session(|s| {
        let old = existing
            .as_ref()
            .map(|item_id| s.vaults.item(&id, item_id))
            .transpose()?;
        let created_ms = old.as_ref().map_or_else(now_ms, |o| o.created_ms);
        let built = items::build(&input, old.as_ref(), created_ms, now_ms())?;
        store(state, s, offline, id, existing, &built)
    });
    Ok(wire::b64(saved?.as_bytes()))
}

/// Deletes an item. Offline, the deletion is kept and sent once online.
pub fn delete_item(state: &AppState, vault: String, item: String) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    let offline = state.is_offline();
    state.with_session(|s| erase(state, s, offline, id, &item_id))
}

/// Changes made offline that are waiting, and conflicts to settle.
pub fn pending_changes(state: &AppState) -> Result<PendingView, AppError> {
    state.read_session(|s| s.vaults.pending(&s.unlocked))
}

/// One field of either version of a conflict, to compare them.
pub fn conflict_field(
    state: &AppState,
    vault: String,
    item: String,
    mine: bool,
    index: usize,
) -> Result<Zeroizing<String>, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.read_session(|s| {
        s.vaults
            .conflict_field(&s.unlocked, &id, &item_id, mine, index)
    })
}

/// Settles a conflict by keeping one version, or both.
pub fn resolve_conflict(
    state: &AppState,
    vault: String,
    item: String,
    keep: Keep,
) -> Result<(), AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .resolve(&state.transport, &s.unlocked, id, item_id, keep)
    })
}

/// Generates a random password.
pub fn generate_password(options: Options) -> Result<Generated, AppError> {
    generator::generate(&options)
}

/// This account's sharing ID, for others to share vaults with it.
pub fn my_sharing_id(state: &AppState) -> Result<String, AppError> {
    state.read_session(|s| Ok(crate::sharing_id::encode(s.unlocked.session.account_id())))
}

/// The members of a vault.
pub fn vault_members(state: &AppState, vault: String) -> Result<Vec<MemberView>, AppError> {
    let id = vault_id(&vault)?;
    state.read_session(|s| s.vaults.members(&id, &s.unlocked))
}

/// Looks someone up by sharing ID and returns the safety number.
pub fn look_up_member(
    state: &AppState,
    vault: String,
    sharing_id: String,
) -> Result<LookedUp, AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .look_up(&state.transport, &s.unlocked, id, &sharing_id)
    })
}

/// Shares a vault with the person just looked up.
pub fn share_vault(
    state: &AppState,
    vault: String,
    sharing_id: String,
    role: String,
) -> Result<Vec<MemberView>, AppError> {
    let id = vault_id(&vault)?;
    let role = match role.as_str() {
        "editor" | "viewer" => role_from(&role)?,
        _ => return Err(AppError::Internal),
    };
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .share(&state.transport, &s.unlocked, id, &sharing_id, role)?;
        s.vaults.members(&id, &s.unlocked)
    })
}

/// The safety number with a member, to compare with them.
pub fn compare_safety_number(state: &AppState, sharing_id: String) -> Result<LookedUp, AppError> {
    state.with_session(|s| s.vaults.compare(&state.transport, &s.unlocked, &sharing_id))
}

/// Copies text the window already shows, such as a newly generated
/// password, with the same protections as copying a field.
pub fn copy_text(state: &AppState, text: Zeroizing<String>) -> Result<(), AppError> {
    state
        .clipboard
        .copy(text, state.storage.settings().clear_after())
}

/// What [`import_choose_file`] returns.
#[derive(Debug, Serialize)]
pub struct ImportChosen {
    /// The file's name.
    pub file_name: String,
    /// What it holds.
    pub preview: crate::import::Preview,
    /// Whether the app can delete the file afterwards. Files picked on a
    /// phone come through the system's document picker, which only lets
    /// the app read them.
    pub can_delete: bool,
    /// A BlackBoxus export or KeePass database: give its password to
    /// [`import_open_export`].
    pub needs_password: bool,
    /// Which password: `blackboxus` (the export password) or `keepass`
    /// (the database's master password). Empty when none is needed.
    pub password_for: &'static str,
}

/// Opens the chosen BlackBoxus export with its password, so its items
/// can be imported like any other file's.
pub fn import_open_export(
    state: &AppState,
    password: Zeroizing<String>,
) -> Result<crate::import::Preview, AppError> {
    let sealed = state.with_session(|s| {
        let pending = s.pending_import.as_ref().ok_or(AppError::NotFound)?;
        pending.sealed.clone().ok_or(AppError::NotFound)
    })?;
    let (items, preview) = if crate::keepass::is_kdbx(&sealed) {
        let parsed = crate::keepass::from_kdbx(&sealed, &password, now_ms())?;
        (parsed.items, parsed.preview)
    } else {
        let password = vault_core::MasterPassword::new(&password).map_err(AppError::from)?;
        let vaults = vault_core::export::open_export(&password, &sealed).map_err(|e| match e {
            vault_core::Error::Decryption => AppError::WrongExportPassword,
            vault_core::Error::NewerItemFormat => AppError::NeedsUpdate,
            _ => AppError::ImportUnreadable,
        })?;
        crate::export::preview(&vaults)
    };
    state.with_session(|s| {
        let pending = s.pending_import.as_mut().ok_or(AppError::NotFound)?;
        pending.items = items;
        pending.preview = preview.clone();
        pending.sealed = None;
        Ok(())
    })?;
    Ok(preview)
}

/// What to export, with the master password typed again.
#[derive(serde::Deserialize)]
pub struct ExportRequest {
    /// `encrypted` or `csv`.
    pub format: String,
    /// The master password, to confirm it's the account's owner.
    pub master: Zeroizing<String>,
    /// The export password, for an encrypted export.
    pub password: Option<Zeroizing<String>>,
    /// The export password again.
    pub confirm: Option<Zeroizing<String>>,
    /// Today's date where the person is, `YYYY-MM-DD`, for the file name.
    pub day: String,
}

/// An export that was saved.
#[derive(Serialize)]
pub struct ExportDone {
    /// How many vaults went into the file.
    pub vaults: usize,
    /// How many items went into the file.
    pub items: usize,
    /// Items left out because they need a newer version of the app.
    pub left_out: usize,
}

/// A chosen export, read in full.
pub struct ExportFile {
    /// The file's name.
    pub name: String,
    /// Its contents.
    pub bytes: Zeroizing<Vec<u8>>,
    /// Where it is on disk, if the app may delete it.
    pub path: Option<std::path::PathBuf>,
}

/// Builds an export of every vault: its file name, contents, and what went
/// in. The master password is checked on this device, so it works offline.
pub fn export_file(
    state: &AppState,
    request: ExportRequest,
) -> Result<(String, Zeroizing<Vec<u8>>, ExportDone), AppError> {
    let encrypted = match request.format.as_str() {
        "encrypted" => true,
        "csv" => false,
        _ => return Err(AppError::InvalidSetting),
    };
    if request.master.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let saved = state.storage.load_offline()?.ok_or(AppError::Storage)?;
    let opened = saved
        .unlock(&request.master, &secret_key)
        .map_err(|e| match e {
            client_core::ClientError::WrongCredentials => AppError::WrongPassword,
            other => other.into(),
        })?;
    if wire::b64(opened.account_id.as_bytes()) != record.account_id {
        return Err(AppError::Tampered);
    }
    let export_password = if encrypted {
        let (Some(password), Some(confirm)) = (&request.password, &request.confirm) else {
            return Err(AppError::EmptyPassword);
        };
        check_new_password(&record.email, password, confirm)?;
        Some(
            vault_core::MasterPassword::new_for_account_creation(password)
                .map_err(AppError::from)?,
        )
    } else {
        None
    };
    let (vaults, left_out) = state.read_session(|s| {
        let mut vaults = Vec::new();
        let mut left_out = 0_usize;
        for summary in s.vaults.summaries(&s.unlocked) {
            let id = vault_id(&summary.id)?;
            left_out = left_out.saturating_add(summary.newer);
            vaults.push(vault_core::export::ExportedVault {
                name: summary.name,
                // The trash isn't exported; archived items are.
                items: s
                    .vaults
                    .items(&id)?
                    .into_iter()
                    .filter(|(_, item)| item.trashed_ms().is_none())
                    .map(|(_, item)| item)
                    .collect(),
            });
        }
        Ok((vaults, left_out))
    })?;
    let done = ExportDone {
        vaults: vaults.len(),
        items: vaults.iter().map(|v| v.items.len()).sum(),
        left_out,
    };
    let bytes = match &export_password {
        Some(password) => Zeroizing::new(
            vault_core::export::seal_export(password, &vaults, &vault_core::KdfParams::DEFAULT)
                .map_err(AppError::from)?,
        ),
        None => crate::export::csv(&vaults)?,
    };
    Ok((export_name(encrypted, &request.day), bytes, done))
}

/// The suggested name of an export made on `day` (`YYYY-MM-DD`).
pub fn export_name(encrypted: bool, day: &str) -> String {
    let day: String = day
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-')
        .take(10)
        .collect();
    if encrypted {
        format!("BlackBoxus export {day}.blackboxus")
    } else {
        format!("BlackBoxus export {day} UNENCRYPTED.csv")
    }
}

/// Logins, passkeys, cards and addresses another app on this device
/// handed over through the system (Credential Exchange), shown on the
/// usual import screen before anything is saved. `from` names the app.
pub fn import_transfer(
    state: &AppState,
    from: &str,
    json: Zeroizing<String>,
) -> Result<ImportChosen, AppError> {
    if !crate::cxf::is_cxf(json.as_bytes()) {
        return Err(AppError::ImportUnreadable);
    }
    let name: String = from.chars().filter(|c| !c.is_control()).take(64).collect();
    import_chosen(
        state,
        ExportFile {
            name: if name.is_empty() {
                "Another app".into()
            } else {
                name
            },
            bytes: Zeroizing::new(json.as_bytes().to_vec()),
            path: None,
        },
    )
}

/// Every vault's items (not the trash) as Credential Exchange JSON, for
/// another app on this device to import. The app asks for the
/// fingerprint or screen lock first. Returns the JSON and how many items.
pub fn export_transfer(state: &AppState) -> Result<(Zeroizing<String>, usize), AppError> {
    let record = state.account().ok_or(AppError::NoAccount)?;
    let items = state.read_session(|s| {
        let mut items = Vec::new();
        for summary in s.vaults.summaries(&s.unlocked) {
            let id = vault_id(&summary.id)?;
            items.extend(s.vaults.items(&id)?.into_iter().map(|(_, item)| item));
        }
        Ok(items)
    })?;
    crate::cxf::write(&record.email, &items, now_ms())
}

/// Reads a chosen export and keeps its items until the user confirms. A
/// BlackBoxus export or KeePass database is kept sealed; its password is
/// asked for next ([`import_open_export`]).
pub fn import_chosen(state: &AppState, file: ExportFile) -> Result<ImportChosen, AppError> {
    let can_delete = file.path.is_some();
    let kind = crate::import::kind(&file.bytes);
    if kind != crate::import::Kind::Plain {
        let (_, preview) = crate::export::preview(&[]);
        state.with_session(|s| {
            s.pending_import = Some(crate::importer::PendingImport {
                // An encrypted export or a KeePass database is kept: the
                // app never deletes it.
                path: None,
                items: Vec::new(),
                preview: preview.clone(),
                sealed: Some(file.bytes),
            });
            Ok(())
        })?;
        return Ok(ImportChosen {
            file_name: file.name,
            preview,
            can_delete,
            needs_password: true,
            password_for: if kind == crate::import::Kind::KeePass {
                "keepass"
            } else {
                "blackboxus"
            },
        });
    }
    let parsed = crate::import::parse_any(&file.bytes, now_ms())?;
    let preview = parsed.preview.clone();
    state.with_session(|s| {
        s.pending_import = Some(crate::importer::PendingImport {
            path: file.path,
            items: parsed.items,
            preview: parsed.preview,
            sealed: None,
        });
        Ok(())
    })?;
    Ok(ImportChosen {
        file_name: file.name,
        preview,
        can_delete,
        needs_password: false,
        password_for: "",
    })
}

/// Reads at most one byte more than the import limit, so a larger file is
/// refused without reading all of it.
pub fn read_capped(reader: impl std::io::Read) -> Result<Zeroizing<Vec<u8>>, AppError> {
    use std::io::Read as _;
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take(crate::import::MAX_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| AppError::ImportUnreadable)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > crate::import::MAX_FILE_BYTES {
        return Err(AppError::ImportTooLarge);
    }
    Ok(bytes)
}

/// How many of the chosen file's items are already in `vault`, exactly,
/// and would be left out.
pub fn import_duplicates(state: &AppState, vault: String) -> Result<usize, AppError> {
    let id = vault_id(&vault)?;
    state.read_session(|s| {
        let existing: Vec<vault_core::Item> = s
            .vaults
            .items(&id)?
            .into_iter()
            .map(|(_, item)| item)
            .collect();
        let pending = s.pending_import.as_ref().ok_or(AppError::NotFound)?;
        Ok(crate::import::already_there(&pending.items, &existing)
            .into_iter()
            .filter(|&skip| skip)
            .count())
    })
}

/// How the import is going.
pub fn import_progress(state: &AppState) -> crate::importer::Progress {
    state.import.get()
}

/// Forgets the chosen file. With `delete_file`, also deletes it, since it
/// holds passwords in plain text.
pub fn import_finish(state: &AppState, delete_file: bool) -> Result<(), AppError> {
    let pending = state.with_session(|s| Ok(s.pending_import.take()))?;
    if let (true, Some(path)) = (delete_file, pending.and_then(|p| p.path)) {
        std::fs::remove_file(path).map_err(|_| AppError::Storage)?;
    }
    Ok(())
}

fn account_of(state: &AppState) -> Result<vault_core::AccountId, AppError> {
    let record = state.account().ok_or(AppError::NoAccount)?;
    wire::unb64_array(&record.account_id)
        .map(vault_core::AccountId::from_bytes)
        .ok_or(AppError::Storage)
}

/// Turns off unlocking with Windows Hello and deletes its key.
pub fn hello_disable(state: &AppState) -> Result<AppStatus, AppError> {
    state.device.disable(&account_of(state)?)?;
    Ok(state.status())
}

/// Unlocks with Windows Hello. Windows asks the user to verify.
pub fn unlock_with_hello(state: &AppState) -> Result<AppStatus, AppError> {
    let account = account_of(state)?;
    let unlocked = {
        let _screen = state.away.system_screen();
        state.device.unlock(&account, crate::state::now_ms())?
    };
    state.set_unlocked(unlocked)?;
    Ok(state.status())
}

/// The current one-time code from an item's code secret.
pub fn totp_code(
    state: &AppState,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<crate::totp::Code, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    let totp = state.read_session(|s| {
        let item = vaults_of(s, owner.as_deref())?.item(&id, &item_id)?;
        crate::totp::Totp::parse(&items::field_at(&item, index)?.value)
    })?;
    totp.code_at(now_ms() / 1000)
}

/// This computer's settings.
pub fn get_settings(state: &AppState) -> crate::storage::Settings {
    state.storage.settings()
}

/// Changes this computer's settings.
pub fn set_settings(
    state: &AppState,
    settings: crate::storage::Settings,
) -> Result<crate::storage::Settings, AppError> {
    if !crate::storage::AUTO_LOCK_CHOICES.contains(&settings.auto_lock_minutes)
        || !crate::storage::CLIPBOARD_CHOICES.contains(&settings.clipboard_seconds)
    {
        return Err(AppError::InvalidSetting);
    }
    let mut never: Vec<String> = Vec::new();
    for entry in &settings.never_save {
        let clean = entry.trim().to_lowercase();
        if clean.is_empty() || clean.len() > 253 || never.contains(&clean) {
            continue;
        }
        never.push(clean);
    }
    never.truncate(crate::storage::MAX_NEVER_SAVE);
    // The browser bridge is changed only by `set_browser_integration`.
    let settings = crate::storage::Settings {
        browser_integration: state.storage.settings().browser_integration,
        never_save: never,
        ..settings
    };
    state.storage.save_settings(&settings)?;
    Ok(settings)
}

/// Changes some of this computer's settings: `changes` holds only the
/// ones to change, and the rest stay as they are. (An app that sent a
/// whole settings object it didn't fully know would otherwise reset the
/// others, such as the "never save" list, to their defaults.)
pub fn update_settings(
    state: &AppState,
    changes: &serde_json::Value,
) -> Result<crate::storage::Settings, AppError> {
    let changes = changes.as_object().ok_or(AppError::InvalidSetting)?;
    let mut current =
        serde_json::to_value(state.storage.settings()).map_err(|_| AppError::Internal)?;
    let fields = current.as_object_mut().ok_or(AppError::Internal)?;
    for (key, value) in changes {
        if !fields.contains_key(key) {
            return Err(AppError::InvalidSetting);
        }
        fields.insert(key.clone(), value.clone());
    }
    let settings = serde_json::from_value(current).map_err(|_| AppError::InvalidSetting)?;
    set_settings(state, settings)
}

/// The Emergency Kit, shown again after the master password is entered.
/// The password is checked on this computer against the offline unlock
/// record, so this works offline too.
pub fn show_emergency_kit(
    state: &AppState,
    password: Zeroizing<String>,
) -> Result<KitView, AppError> {
    state.with_session(|_| Ok(()))?;
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let offline = state.storage.load_offline()?.ok_or(AppError::Storage)?;
    offline
        .unlock(&password, &secret_key)
        .map_err(|e| match e {
            client_core::ClientError::WrongCredentials => AppError::WrongPassword,
            other => other.into(),
        })?;
    Ok(KitView {
        email: record.email,
        server: record.server,
        secret_key: secret_key.to_display_string(),
        recovery_key: None,
    })
}

fn role_from(text: &str) -> Result<vault_core::log::Role, AppError> {
    match text {
        "owner" => Ok(vault_core::log::Role::Owner),
        "editor" => Ok(vault_core::log::Role::Editor),
        "viewer" => Ok(vault_core::log::Role::Viewer),
        _ => Err(AppError::Internal),
    }
}

/// Changes a member's role.
pub fn change_member_role(
    state: &AppState,
    vault: String,
    sharing_id: String,
    role: String,
) -> Result<Vec<MemberView>, AppError> {
    let id = vault_id(&vault)?;
    let role = role_from(&role)?;
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .change_role(&state.transport, &s.unlocked, id, &sharing_id, role)?;
        s.vaults.members(&id, &s.unlocked)
    })
}

/// Removes a member and replaces the vault key.
pub fn remove_member(
    state: &AppState,
    vault: String,
    sharing_id: String,
) -> Result<Vec<MemberView>, AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .remove_member(&state.transport, &s.unlocked, id, &sharing_id)?;
        s.vaults.members(&id, &s.unlocked)
    })
}

/// Accepts a vault someone shares with this account, and returns the
/// vaults with it.
pub fn accept_offer(state: &AppState, vault: String) -> Result<Vec<VaultSummary>, AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| {
        s.vaults.accept_offer(&state.transport, &s.unlocked, id)?;
        Ok(s.vaults.summaries(&s.unlocked))
    })
}

/// Declines a vault someone shares with this account.
pub fn decline_offer(state: &AppState, vault: String) -> Result<(), AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| s.vaults.decline_offer(&state.transport, &s.unlocked, id))
}

/// Leaves a vault shared with this account.
pub fn leave_vault(state: &AppState, vault: String) -> Result<(), AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| s.vaults.leave(&state.transport, &s.unlocked, id))
}

/// Deletes a vault for good, with its items and files, after the master
/// password is entered. Only its owner may, once no one else is in it,
/// and not the account's only vault of its own. Returns the vaults left.
pub fn delete_vault(
    state: &AppState,
    vault: String,
    password: Zeroizing<String>,
) -> Result<Vec<VaultSummary>, AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let account = account_id_of(&record)?;
    let server = server()?;
    state.with_session(|s| {
        // Who's in it now, not when this device last looked.
        s.vaults.sync(&state.transport, &s.unlocked)?;
        flows::with_fresh_session(
            &state.transport,
            &server,
            &record.email,
            &secret_key,
            &password,
            &account,
            |fresh| {
                s.vaults
                    .delete_vault(&state.transport, &s.unlocked, fresh, id)
            },
        )?;
        Ok(s.vaults.summaries(&s.unlocked))
    })
}

/// Whether the account has a recovery key. Needs a connection.
pub fn recovery_key_status(state: &AppState) -> Result<bool, AppError> {
    state.require_online()?;
    state.with_session(|s| flows::recovery_key_set(&state.transport, &s.unlocked))
}

/// Creates a recovery key, replacing any earlier one, after the master
/// password is entered. Returns a new Emergency Kit holding it, shown once.
pub fn create_recovery_key(
    state: &AppState,
    password: Zeroizing<String>,
) -> Result<KitView, AppError> {
    state.require_online()?;
    state.with_session(|_| Ok(()))?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let key = flows::set_recovery_key(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &password,
        &account_id_of(&record)?,
    )?;
    Ok(KitView {
        email: record.email,
        server: record.server,
        secret_key: secret_key.to_display_string(),
        recovery_key: Some(key.to_display_string()),
    })
}

/// Removes the recovery key, after the master password is entered.
pub fn remove_recovery_key(state: &AppState, password: Zeroizing<String>) -> Result<(), AppError> {
    state.require_online()?;
    state.with_session(|_| Ok(()))?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    flows::delete_recovery_key(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &password,
        &account_id_of(&record)?,
    )
}

/// Changes the master password after the current one is entered. The
/// account carries on with the session used for the change, since the
/// server ends every other one; the offline unlock record and the Windows
/// Hello session are replaced too.
pub fn change_password(
    state: &AppState,
    current: Zeroizing<String>,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<(), AppError> {
    state.require_online()?;
    state.with_session(|_| Ok(()))?;
    if current.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    if *password == *current {
        return Err(AppError::SamePassword);
    }
    check_new_password(&record.email, &password, &confirm)?;
    let secret_key = state.storage.secret_key(&record)?;
    let (unlocked, offline) = flows::change_password(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &current,
        &password,
        &account_id_of(&record)?,
    )?;
    state.storage.save_offline(&offline)?;
    state
        .device
        .password_used(&unlocked, crate::state::now_ms())?;
    state.with_session(|s| {
        s.unlocked = std::sync::Arc::new(unlocked);
        Ok(())
    })
}

/// Moves the account to a new email address, after the master password is
/// entered. Other devices are signed out and sign in with the new address;
/// the recovery key stops working (it's bound to the address), so the app
/// offers to make a new one. Returns whether there was one.
pub fn change_email(
    state: &AppState,
    password: Zeroizing<String>,
    new_email: String,
) -> Result<bool, AppError> {
    state.require_online()?;
    state.with_session(|_| Ok(()))?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let identity =
        vault_core::ClientIdentity::new(new_email.trim()).map_err(|_| AppError::InvalidEmail)?;
    if identity.as_str() == record.email {
        return Err(AppError::SameEmail);
    }
    let had_recovery = recovery_key_status(state).unwrap_or(false);
    let secret_key = state.storage.secret_key(&record)?;
    let (unlocked, offline) = flows::change_email(
        &state.transport,
        &server()?,
        &record.email,
        identity.as_str(),
        &secret_key,
        &password,
        &account_id_of(&record)?,
    )?;
    let changed = AccountRecord {
        email: identity.as_str().to_owned(),
        ..record
    };
    state.storage.save_account(&changed, &secret_key)?;
    state.storage.save_offline(&offline)?;
    state
        .device
        .password_used(&unlocked, crate::state::now_ms())?;
    state.replace_account(changed, unlocked)?;
    Ok(had_recovery)
}

/// Replaces the Secret Key, after the master password is entered, and
/// returns the new Emergency Kit to save or print. Other devices must be
/// added again, and an old Emergency Kit no longer works.
pub fn new_secret_key(state: &AppState, password: Zeroizing<String>) -> Result<KitView, AppError> {
    state.require_online()?;
    state.with_session(|_| Ok(()))?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let (unlocked, offline, new) = flows::new_secret_key(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &password,
        &account_id_of(&record)?,
    )?;
    // The server has the new key now: the kit below is returned even if
    // keeping it on this device fails, so it can still be written down.
    let kit = KitView {
        email: record.email.clone(),
        server: record.server.clone(),
        secret_key: new.to_display_string(),
        recovery_key: None,
    };
    // If keeping it here fails, this device asks for the Secret Key next
    // time, and the kit shown now has it.
    let _ = state.storage.save_account(&record, &new);
    let _ = state.storage.save_offline(&offline);
    let _ = state
        .device
        .password_used(&unlocked, crate::state::now_ms());
    state.replace_account(record, unlocked)?;
    Ok(kit)
}

/// Two-step login: on or off, and backup codes left.
#[derive(Debug, Serialize)]
pub struct TwoStepView {
    enabled: bool,
    backup_codes_left: u32,
    keys: Vec<wire::SecurityKeyJson>,
}

/// Whether two-step login is on.
pub fn two_step_status(state: &AppState) -> Result<TwoStepView, AppError> {
    state.require_online()?;
    let request =
        state.read_session(|s| Ok(client_core::two_step::status_request(&s.unlocked.session)))?;
    let status =
        client_core::two_step::status(&crate::http::Transport::send(&state.transport, &request)?)?;
    Ok(TwoStepView {
        enabled: status.enabled,
        backup_codes_left: status.backup_codes_left,
        keys: status.keys,
    })
}

/// What a security key is asked (spec section 4.9), as Web Authentication
/// describes. Every value but `rp_id` is base64url.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct KeyAsk {
    /// The name keys are bound to.
    pub rp_id: String,
    /// The client data the key signs, to send back with its answer.
    pub client_data: String,
    /// Its SHA-256, which is what the key is given.
    pub client_data_hash: String,
    /// The credential IDs on the account: the ones that may answer, or when
    /// adding a key, the ones that must not be added again.
    pub keys: Vec<String>,
}

/// The name security keys are bound to. It stays this whatever address the
/// website moves to, or keys added before would stop working.
const KEY_RP_ID: &str = "blackboxus.pages.dev";

fn key_ask(kind: &str, challenge: &str, keys: Vec<String>) -> KeyAsk {
    // The challenge is checked to be base64url, so nothing needs escaping.
    let client_data = format!(
        r#"{{"type":"{kind}","challenge":"{challenge}","origin":"https://{KEY_RP_ID}","crossOrigin":false}}"#
    );
    KeyAsk {
        rp_id: KEY_RP_ID.into(),
        client_data_hash: wire::b64(
            <sha2::Sha256 as sha2::Digest>::digest(&client_data).as_slice(),
        ),
        client_data: wire::b64(client_data.as_bytes()),
        keys,
    }
}

/// What to ask a security key for the sign-in waiting for its second step;
/// `None` when the account has no key. The key's answer
/// ([`wire::KeyAnswer`] as JSON) is then given in place of the code.
pub fn sign_in_key_ask(state: &AppState) -> Result<Option<KeyAsk>, AppError> {
    let slot = state.pending_code.lock().map_err(|_| AppError::Internal)?;
    let Some(pending) = slot.as_ref() else {
        return Ok(None);
    };
    Ok(pending
        .key_challenge(&state.transport)?
        .map(|(challenge, keys)| key_ask("webauthn.get", &challenge, keys)))
}

/// What to ask a new security key, to add it with [`security_key_add`].
/// Two-step login must be on already.
pub fn security_key_start(state: &AppState) -> Result<KeyAsk, AppError> {
    state.require_online()?;
    let request = state.read_session(|s| {
        Ok(client_core::two_step::key_start_request(
            &s.unlocked.session,
        ))
    })?;
    let answer = crate::http::Transport::send(&state.transport, &request)?;
    let (challenge, keys) =
        client_core::two_step::key_challenge(&answer)?.ok_or(AppError::Internal)?;
    Ok(key_ask("webauthn.create", &challenge, keys))
}

/// Adds the security key that answered [`security_key_start`], after the
/// master password.
pub fn security_key_add(
    state: &AppState,
    password: Zeroizing<String>,
    client_data: String,
    auth_data: String,
) -> Result<(), AppError> {
    state.require_online()?;
    let key = wire::KeyAddRequest {
        client_data,
        auth_data,
    };
    two_step_job(state, &password, |u| {
        let request = client_core::two_step::key_add_request(&u.session, &key)?;
        Ok(client_core::two_step::turned_off(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })
}

/// Adds a security key in one go, for computers: checks the master
/// password first, then `touch` asks the key and returns the client data
/// and authenticator data (base64url).
pub fn security_key_add_with(
    state: &AppState,
    password: &str,
    touch: impl FnOnce(&KeyAsk) -> Result<(String, String), AppError>,
) -> Result<(), AppError> {
    state.require_online()?;
    two_step_job(state, password, |u| {
        let ask = security_key_start(state)?;
        let (client_data, auth_data) = touch(&ask)?;
        let request = client_core::two_step::key_add_request(
            &u.session,
            &wire::KeyAddRequest {
                client_data,
                auth_data,
            },
        )?;
        Ok(client_core::two_step::turned_off(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })
}

/// The authenticator data inside an attestation object, which is where
/// Windows puts it: the last entry of the CBOR map, `"authData"` and a byte
/// string that runs to the end.
#[must_use]
pub fn auth_data_of(attestation: &[u8]) -> Option<&[u8]> {
    const NAME: &[u8] = b"\x68authData";
    attestation
        .windows(NAME.len())
        .enumerate()
        .filter(|(_, w)| *w == NAME)
        .find_map(|(at, _)| {
            let rest = attestation.get(at.checked_add(NAME.len())?..)?;
            let (len, data) = match rest {
                [0x58, n, data @ ..] => (usize::from(*n), data),
                [0x59, a, b, data @ ..] => (usize::from(u16::from_be_bytes([*a, *b])), data),
                _ => return None,
            };
            (data.len() == len).then_some(data)
        })
}

/// Removes a security key from the account, after the master password.
pub fn security_key_remove(
    state: &AppState,
    password: Zeroizing<String>,
    id: String,
) -> Result<(), AppError> {
    state.require_online()?;
    two_step_job(state, &password, |u| {
        let request = client_core::two_step::key_remove_request(&u.session, &id)?;
        Ok(client_core::two_step::turned_off(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })
}

/// A new authenticator secret to show, for turning two-step login on.
#[derive(Debug, Serialize)]
pub struct TwoStepSetup {
    /// The secret in base32, to type into the authenticator app.
    secret: Zeroizing<String>,
    /// The same as an `otpauth://` link, for a QR code.
    link: Zeroizing<String>,
}

/// Makes a new authenticator secret, kept here until
/// [`two_step_turn_on`] confirms a code from it.
pub fn two_step_setup(state: &AppState) -> Result<TwoStepSetup, AppError> {
    let record = state.account().ok_or(AppError::NoAccount)?;
    let mut secret = Zeroizing::new([0_u8; 20]);
    getrandom::fill(secret.as_mut_slice()).map_err(|_| AppError::Internal)?;
    let text = crate::totp::to_base32(secret.as_slice());
    let label: String = record
        .email
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "@._-+".contains(c) {
                c.to_string()
            } else {
                format!("%{:02X}", u32::from(c) & 0xff)
            }
        })
        .collect();
    let link = Zeroizing::new(format!(
        "otpauth://totp/BlackBoxus:{label}?secret={}&issuer=BlackBoxus&algorithm=SHA1&digits=6&period=30",
        text.as_str()
    ));
    *state
        .two_step_secret
        .lock()
        .map_err(|_| AppError::Internal)? = Some(secret);
    Ok(TwoStepSetup { secret: text, link })
}

/// Turns two-step login on, once `code` from the authenticator shows it
/// has the secret from [`two_step_setup`], after the master password.
/// Returns the backup codes, shown once.
pub fn two_step_turn_on(
    state: &AppState,
    password: Zeroizing<String>,
    code: String,
) -> Result<Vec<String>, AppError> {
    state.require_online()?;
    let secret = state
        .two_step_secret
        .lock()
        .map_err(|_| AppError::Internal)?
        .clone()
        .ok_or(AppError::WrongCode)?;
    // Checked here first, so a code typed wrong doesn't cost a sign-in.
    let totp = crate::totp::Totp::parse(&crate::totp::to_base32(secret.as_slice()))?;
    let now = crate::state::now_ms() / 1000;
    let typed: String = code.chars().filter(char::is_ascii_digit).collect();
    let matches = [now.saturating_sub(30), now, now.saturating_add(30)]
        .iter()
        .filter_map(|t| totp.code_at(*t).ok())
        .any(|c| c.code.as_str() == typed);
    if !matches {
        return Err(AppError::WrongCode);
    }
    let codes = two_step_job(state, &password, |u| {
        let request = client_core::two_step::turn_on_request(&u.session, &secret, &code)?;
        Ok(client_core::two_step::backup_codes(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })?;
    *state
        .two_step_secret
        .lock()
        .map_err(|_| AppError::Internal)? = None;
    Ok(codes)
}

/// Turns two-step login off, after the master password.
pub fn two_step_turn_off(state: &AppState, password: Zeroizing<String>) -> Result<(), AppError> {
    state.require_online()?;
    two_step_job(state, &password, |u| {
        let request = client_core::two_step::turn_off_request(&u.session);
        Ok(client_core::two_step::turned_off(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })
}

/// New backup codes, replacing those left, after the master password.
pub fn two_step_new_codes(
    state: &AppState,
    password: Zeroizing<String>,
) -> Result<Vec<String>, AppError> {
    state.require_online()?;
    two_step_job(state, &password, |u| {
        let request = client_core::two_step::new_codes_request(&u.session);
        Ok(client_core::two_step::backup_codes(
            &crate::http::Transport::send(&state.transport, &request)?,
        )?)
    })
}

fn two_step_job<T>(
    state: &AppState,
    password: &str,
    job: impl FnOnce(&client_core::login::Unlocked) -> Result<T, AppError>,
) -> Result<T, AppError> {
    state.with_session(|_| Ok(()))?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    flows::two_step_change(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        password,
        &account_id_of(&record)?,
        job,
    )
}

/// One sign-in or failed attempt.
#[derive(Debug, Serialize)]
pub struct SignInEntry {
    at_ms: u64,
    device: String,
    /// `signed_in`, `new_device`, `wrong_password` or `wrong_code`.
    outcome: String,
}

/// The account's recent sign-ins and failed attempts, newest first.
pub fn sign_in_history(state: &AppState) -> Result<Vec<SignInEntry>, AppError> {
    state.require_online()?;
    let request =
        state.read_session(|s| Ok(client_core::two_step::history_request(&s.unlocked.session)))?;
    Ok(
        client_core::two_step::history(&crate::http::Transport::send(&state.transport, &request)?)?
            .into_iter()
            .map(|e| SignInEntry {
                at_ms: e.at_ms,
                device: e.device,
                outcome: e.outcome,
            })
            .collect(),
    )
}

/// Trusted contacts: the one this account named, and people who named it.
pub fn emergency_status(state: &AppState) -> Result<crate::trusted::EmergencyView, AppError> {
    state.require_online()?;
    state.with_session(|s| {
        let status = crate::trusted::emergency_status(&state.transport, &s.unlocked)?;
        Ok(crate::trusted::EmergencyView::from(&status))
    })
}

/// Looks someone up to be the trusted contact, for comparing the safety
/// number.
pub fn look_up_contact(state: &AppState, sharing_id: String) -> Result<LookedUp, AppError> {
    state.require_online()?;
    state.with_session(|s| {
        s.vaults
            .look_up_contact(&state.transport, &s.unlocked, &sharing_id)
    })
}

/// Names the person just looked up as the trusted contact, after the
/// master password is entered.
pub fn set_trusted_contact(
    state: &AppState,
    sharing_id: String,
    wait_days: u16,
    password: Zeroizing<String>,
) -> Result<crate::trusted::EmergencyView, AppError> {
    state.require_online()?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    if !(1..=90).contains(&wait_days) {
        return Err(AppError::EmergencyUnavailable);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let contact = state.with_session(|s| s.vaults.take_contact(&sharing_id))?;
    flows::set_trusted_contact(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &password,
        &account_id_of(&record)?,
        &contact,
        wait_days,
    )?;
    state.with_session(|s| {
        let status = crate::trusted::emergency_status(&state.transport, &s.unlocked)?;
        Ok(crate::trusted::EmergencyView::from(&status))
    })
}

/// Removes the trusted contact, ending any access they were given.
pub fn remove_trusted_contact(state: &AppState) -> Result<crate::trusted::EmergencyView, AppError> {
    state.require_online()?;
    state.with_session(|s| {
        crate::trusted::remove_contact(&state.transport, &s.unlocked)?;
        let status = crate::trusted::emergency_status(&state.transport, &s.unlocked)?;
        Ok(crate::trusted::EmergencyView::from(&status))
    })
}

/// A share link just made: shown once, then only its ID is kept.
#[derive(Debug, Serialize)]
pub struct LinkMade {
    url: Zeroizing<String>,
    expires_ms: u64,
    max_views: u32,
}

/// Hours a share link may last: 1 hour to 30 days.
const LINK_HOURS: core::ops::RangeInclusive<u32> = 1..=720;

/// Makes a share link for some fields of an item (spec section 6.10). The
/// fields are numbered as in the item pane. One-time code secrets can't be
/// shared this way.
pub fn create_share_link(
    state: &AppState,
    vault: String,
    item: String,
    fields: Vec<usize>,
    hours: u32,
    max_views: u32,
) -> Result<LinkMade, AppError> {
    let (id, item_id) = (vault_id(&vault)?, item_id(&item)?);
    if !LINK_HOURS.contains(&hours) || !(1..=100).contains(&max_views) || fields.is_empty() {
        return Err(AppError::InvalidItem);
    }
    state.require_online()?;
    let payload = state.read_session(|s| {
        let item = s.vaults.item(&id, &item_id)?;
        crate::items::link_payload(&item, &fields)
    })?;
    let sealed = vault_core::link::seal_link(payload.as_bytes()).map_err(AppError::from)?;
    let expires_ms = now_ms().saturating_add(u64::from(hours).saturating_mul(3_600_000));
    let request = state.read_session(|s| {
        Ok(client_core::links::create_request(
            &s.unlocked.session,
            &sealed,
            expires_ms,
            max_views,
        )?)
    })?;
    let answer = crate::http::Transport::send(&state.transport, &request)?;
    client_core::vaults::written(&answer)?;
    Ok(LinkMade {
        url: Zeroizing::new(client_core::links::url(&sealed.id, &sealed.key)),
        expires_ms,
        max_views,
    })
}

/// One live share link, for the list in Settings.
#[derive(Debug, Serialize)]
pub struct LinkView {
    id: String,
    created_ms: u64,
    expires_ms: u64,
    views: u32,
    max_views: u32,
}

/// The account's live share links, newest first.
pub fn list_share_links(state: &AppState) -> Result<Vec<LinkView>, AppError> {
    state.require_online()?;
    let request =
        state.read_session(|s| Ok(client_core::links::list_request(&s.unlocked.session)))?;
    let links =
        client_core::links::list(&crate::http::Transport::send(&state.transport, &request)?)?;
    Ok(links
        .into_iter()
        .map(|l| LinkView {
            id: l.id,
            created_ms: l.created_ms,
            expires_ms: l.expires_ms,
            views: l.views,
            max_views: l.max_views,
        })
        .collect())
}

/// Stops a share link working.
pub fn delete_share_link(state: &AppState, id: String) -> Result<(), AppError> {
    state.require_online()?;
    let request = state.read_session(|s| {
        Ok(client_core::links::delete_request(
            &s.unlocked.session,
            &id,
        )?)
    })?;
    Ok(client_core::vaults::written(
        &crate::http::Transport::send(&state.transport, &request)?,
    )?)
}

/// A newer version of BlackBoxus, if one has been published, such as
/// `0.3.1`; nothing if this is the latest or the server can't be reached.
pub fn check_for_update(state: &AppState) -> Result<Option<String>, AppError> {
    let answer = match crate::http::Transport::send(
        &state.transport,
        &client_core::updates::latest_request(),
    ) {
        Ok(answer) => answer,
        Err(AppError::Offline) => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(client_core::updates::newer_than(env!("CARGO_PKG_VERSION"), &answer).unwrap_or(None))
}

/// Sends feedback to the server (spec section 12.6), without a session, so
/// it isn't linked to the account. `kind` is "problem", "idea" or "other".
pub fn send_feedback(state: &AppState, kind: String, message: String) -> Result<(), AppError> {
    let kind = match kind.as_str() {
        "problem" => wire::FeedbackKind::Problem,
        "idea" => wire::FeedbackKind::Idea,
        "other" => wire::FeedbackKind::Other,
        _ => return Err(AppError::InvalidFeedback),
    };
    let request =
        client_core::feedback::send_request(kind, &message).ok_or(AppError::InvalidFeedback)?;
    let answer = crate::http::Transport::send(&state.transport, &request)?;
    client_core::feedback::sent(&answer).map_err(AppError::from)
}

/// The website's pages the app may open, and the source code. The window
/// names one; the address itself is fixed here, never taken from the
/// window.
pub const SITE_PAGES: [(&str, &str); 5] = [
    ("download", "https://blackboxus.pages.dev/download"),
    ("whats-new", "https://blackboxus.pages.dev/whats-new"),
    ("privacy", "https://blackboxus.pages.dev/privacy"),
    ("security", "https://blackboxus.pages.dev/security"),
    ("source", "https://github.com/ktnreddy/BlackBoxus"),
];

/// One signed-in device, for Settings.
#[derive(Debug, Serialize)]
pub struct DeviceView {
    id: String,
    /// Platform and app version, such as `Android · BlackBoxus 0.3.0`.
    label: String,
    signed_in_ms: u64,
    last_used_ms: u64,
    /// This device.
    current: bool,
    /// The trusted contact's read-only access.
    read_only: bool,
}

/// The account's signed-in devices, most recently used first.
pub fn list_devices(state: &AppState) -> Result<Vec<DeviceView>, AppError> {
    state.require_online()?;
    let request =
        state.read_session(|s| Ok(client_core::devices::list_request(&s.unlocked.session)))?;
    let devices =
        client_core::devices::list(&crate::http::Transport::send(&state.transport, &request)?)?;
    Ok(devices
        .into_iter()
        .map(|d| DeviceView {
            id: d.id,
            label: d.label,
            signed_in_ms: d.signed_in_ms,
            last_used_ms: d.last_used_ms,
            current: d.current,
            read_only: d.read_only,
        })
        .collect())
}

/// A sign-in from a device the account hadn't used before.
#[derive(Debug, Serialize)]
pub struct SignInNotice {
    /// The session, to sign it out with [`sign_out_device`].
    id: String,
    /// Platform and app version, such as `Windows · BlackBoxus 1.0.0`.
    label: String,
    signed_in_ms: u64,
}

/// New-device sign-ins not yet seen on this device, newest first; empty
/// when offline. The app shows them as a notice, so someone who didn't
/// sign in can sign that device out.
pub fn sign_in_notices(state: &AppState) -> Result<Vec<SignInNotice>, AppError> {
    if state.is_offline() {
        return Ok(Vec::new());
    }
    let request =
        state.read_session(|s| Ok(client_core::devices::sign_ins_request(&s.unlocked.session)))?;
    let seen = state.storage.sign_ins_seen_ms();
    Ok(
        client_core::devices::sign_ins(&crate::http::Transport::send(&state.transport, &request)?)?
            .into_iter()
            .filter(|s| s.signed_in_ms > seen)
            .map(|s| SignInNotice {
                id: s.id,
                label: s.label,
                signed_in_ms: s.signed_in_ms,
            })
            .collect(),
    )
}

/// Notes the notices up to `until_ms` were seen ("That was me").
pub fn sign_in_notices_seen(state: &AppState, until_ms: u64) -> Result<(), AppError> {
    let until = until_ms.min(crate::state::now_ms());
    if until > state.storage.sign_ins_seen_ms() {
        state.storage.save_sign_ins_seen_ms(until)?;
    }
    Ok(())
}

/// Signs one of the account's other devices out. It asks for the master
/// password next time.
pub fn sign_out_device(state: &AppState, id: String) -> Result<(), AppError> {
    state.require_online()?;
    let request = state.read_session(|s| {
        Ok(client_core::devices::sign_out_request(
            &s.unlocked.session,
            &id,
        )?)
    })?;
    Ok(client_core::vaults::written(
        &crate::http::Transport::send(&state.transport, &request)?,
    )?)
}

/// Locks every other device: at once if it's online, or else once it is.
pub fn lock_other_devices(state: &AppState) -> Result<(), AppError> {
    state.require_online()?;
    state.read_session(|s| {
        let request = client_core::devices::lock_others_request(&s.unlocked.session);
        client_core::vaults::written(&crate::http::Transport::send(&state.transport, &request)?)?;
        Ok(())
    })
}

/// Signs out every device but this one, and answers how many.
pub fn sign_out_other_devices(state: &AppState) -> Result<u64, AppError> {
    state.require_online()?;
    let request = state.read_session(|s| {
        Ok(client_core::devices::sign_out_others_request(
            &s.unlocked.session,
        ))
    })?;
    Ok(client_core::devices::signed_out(
        &crate::http::Transport::send(&state.transport, &request)?,
    )?)
}

/// Denies the trusted contact's pending request.
pub fn deny_emergency(
    state: &AppState,
    sharing_id: String,
) -> Result<crate::trusted::EmergencyView, AppError> {
    state.require_online()?;
    let contact = crate::sharing_id::decode(&sharing_id)?;
    state.with_session(|s| {
        crate::trusted::deny(&state.transport, &s.unlocked, &contact)?;
        let status = crate::trusted::emergency_status(&state.transport, &s.unlocked)?;
        Ok(crate::trusted::EmergencyView::from(&status))
    })
}

/// Asks for access to the account of someone who named this account as
/// their trusted contact.
pub fn request_emergency(
    state: &AppState,
    sharing_id: String,
) -> Result<crate::trusted::EmergencyView, AppError> {
    state.require_online()?;
    let owner = crate::sharing_id::decode(&sharing_id)?;
    state.with_session(|s| {
        crate::trusted::request(&state.transport, &s.unlocked, &owner)?;
        let status = crate::trusted::emergency_status(&state.transport, &s.unlocked)?;
        Ok(crate::trusted::EmergencyView::from(&status))
    })
}

/// Opens, read-only, the account of someone who named this account as
/// their trusted contact, once the waiting period is over. Returns their
/// vaults.
pub fn open_emergency(state: &AppState, sharing_id: String) -> Result<Vec<VaultSummary>, AppError> {
    state.require_online()?;
    let owner = crate::sharing_id::decode(&sharing_id)?;
    let dir = state.emergency_dir();
    let log_key = crate::vaults::log_key()?;
    state.with_session(|s| {
        s.emergency = None;
        let access = crate::trusted::open(
            &state.transport,
            &s.unlocked,
            &mut s.vaults,
            &owner,
            &dir,
            log_key,
        )?;
        let mut list = access.vaults.summaries(&access.unlocked);
        for v in &mut list {
            v.writable = false;
        }
        s.emergency = Some(access);
        Ok(list)
    })
}

/// Closes an account opened as its trusted contact, ending the read-only
/// session and deleting its vault copies from this computer.
pub fn close_emergency(state: &AppState) -> Result<(), AppError> {
    let closed = state.with_session(|s| Ok(s.emergency.take()))?;
    if let Some(access) = closed {
        // Best effort: the session expires within a day anyway.
        let _ = crate::http::Transport::send(
            &state.transport,
            &access.unlocked.session.logout_request(),
        );
    }
    state.remove_emergency_copies();
    Ok(())
}

/// Sets a new master password with the recovery key, signs in, and makes a
/// new recovery key, because the old one has been typed here. Works with
/// no account on this computer, or for the account already set up on it,
/// whose Secret Key is then kept. Returns a new Emergency Kit to save.
pub fn recover_account(
    state: &AppState,
    email: String,
    recovery_key: Zeroizing<String>,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<Created, AppError> {
    let identity = ClientIdentity::new(&email)?;
    let existing = state.account();
    if existing
        .as_ref()
        .is_some_and(|r| r.email != identity.as_str())
    {
        return Err(AppError::AccountExists);
    }
    not_here_yet(state, &identity)?;
    check_new_password(&email, &password, &confirm)?;
    let kept = existing
        .as_ref()
        .and_then(|r| state.storage.secret_key(r).ok());
    let server = server()?;
    let account = flows::recover(
        &state.transport,
        &server,
        &email,
        &recovery_key,
        &password,
        kept,
    )?;
    let (unlocked, offline) = flows::sign_in(
        &state.transport,
        &server,
        &email,
        &account.secret_key,
        &password,
    )?;
    if unlocked.session.account_id() != &account.account_id {
        return Err(AppError::Tampered);
    }
    // The old key was typed on this computer, so replace it at once,
    // while the session is fresh.
    let (key, request) = client_core::recovery::new_recovery_key(&unlocked, identity.as_str())?;
    client_core::vaults::written(&crate::http::Transport::send(&state.transport, &request)?)?;

    // Windows Hello unlock held the old session, which has ended.
    state.device.disable(&account.account_id)?;
    let record = AccountRecord::new(&identity, &account.account_id, ORIGIN);
    state.storage.save_account(&record, &account.secret_key)?;
    state.storage.save_offline(&offline)?;
    state.set_account(record, unlocked)?;
    let kit = account.emergency_kit();
    Ok(Created {
        status: state.status(),
        kit: KitView {
            email: kit.email,
            server: kit.server,
            secret_key: kit.secret_key,
            recovery_key: Some(key.to_display_string()),
        },
    })
}

/// What [`create_vault`] returns.
#[derive(Debug, Serialize)]
pub struct NewVault {
    id: String,
    vaults: Vec<VaultSummary>,
}

/// Creates a vault with a name. Needs a connection.
pub fn create_vault(state: &AppState, name: String) -> Result<NewVault, AppError> {
    state.require_online()?;
    state.with_session(|s| {
        let id = s.vaults.create(&state.transport, &s.unlocked, &name)?;
        Ok(NewVault {
            id: wire::b64(id.as_bytes()),
            vaults: s.vaults.summaries(&s.unlocked),
        })
    })
}

/// Renames a vault. Needs a connection.
pub fn rename_vault(
    state: &AppState,
    vault: String,
    name: String,
) -> Result<Vec<VaultSummary>, AppError> {
    let id = vault_id(&vault)?;
    state.require_online()?;
    state.with_session(|s| {
        s.vaults.rename(&state.transport, &s.unlocked, id, &name)?;
        Ok(s.vaults.summaries(&s.unlocked))
    })
}

/// Syncs every vault with the server and lists them. Without a connection,
/// lists this computer's copies instead, read-only.
///
/// The sync works on its own copy of the vaults, so the app stays usable
/// while it talks to the server: reading, copying and locking don't wait.
/// Changes wait for it to finish (see [`AppState::with_session`]).
pub fn sync_vaults(host: &impl Host) -> Result<Synced, AppError> {
    let state = host.state();
    let _gate = state.sync_gate();
    let (id, unlocked, mut synced) =
        state.read_session(|s| Ok((s.id, s.unlocked.clone(), s.vaults.for_sync())))?;
    // The trusted contact's status is read in the same round trip.
    let extra = [crate::trusted::emergency_status_request(&unlocked)];
    let sent = if state.is_limited() {
        // Unlocked from this computer's copy, with no session to sync with.
        Err(AppError::Offline)
    } else {
        synced.sync_with(&state.transport, &unlocked, &extra)
    };
    let (offline, status) = match sent {
        Ok(answers) => (false, answers.into_iter().next()),
        Err(AppError::Offline) => {
            synced.load_local(&unlocked);
            (true, None)
        }
        Err(e) => return Err(e),
    };
    let unknown_keys = if offline {
        false
    } else {
        match synced.check_own_keys(&state.transport, &unlocked, now_ms()) {
            // A lost connection only postpones the check.
            Err(AppError::Offline) => false,
            other => other?,
        }
    };
    // A pending request from the trusted contact is shown on every
    // sync, so the owner can deny it in time (spec section 11.6).
    let emergency_request = match status {
        None => None,
        Some(answer) => {
            let status = crate::trusted::read_emergency_status(&unlocked, &answer)?;
            crate::trusted::EmergencyView::from(&status)
                .contact
                .filter(|c| c.stage == "requested")
        }
    };
    state.set_offline_in(id, offline);
    state.read_session(|s| {
        // Locked meanwhile, and perhaps unlocked again: the synced copy
        // belongs to a session that has ended.
        if s.id != id {
            return Err(AppError::Locked);
        }
        s.vaults.replace_with(synced);
        // Listen for changes while online, starting again after the
        // server refused an expired session and a new one was made.
        if !offline && s.live.as_ref().is_none_or(crate::live::Live::finished) {
            s.live = crate::live::Live::start(
                host.clone(),
                state.transport.base(),
                s.unlocked.session.authorization(),
            );
        }
        let pending = s.vaults.pending(&s.unlocked)?;
        Ok(Synced {
            vaults: s.vaults.summaries(&s.unlocked),
            offline,
            unknown_keys,
            emergency_request,
            waiting: pending.waiting,
            conflicts: pending.conflicts.len(),
            unchecked: s.vaults.unchecked(),
            offers: s.vaults.offers(),
        })
    })
}

/// Starts importing the chosen file into a vault.
pub fn import_start(host: &impl Host, vault: String) -> Result<(), AppError> {
    let state = host.state();
    let id = vault_id(&vault)?;
    state.require_online()?;
    let items = state.with_session(|s| {
        let existing: Vec<vault_core::Item> = s
            .vaults
            .items(&id)?
            .into_iter()
            .map(|(_, item)| item)
            .collect();
        let pending = s.pending_import.as_mut().ok_or(AppError::NotFound)?;
        if pending.items.is_empty() {
            return Err(AppError::NotFound);
        }
        // Items exactly like ones already in the vault are left out.
        let skip = crate::import::already_there(&pending.items, &existing);
        let items: Vec<vault_core::Item> = std::mem::take(&mut pending.items)
            .into_iter()
            .zip(skip)
            .filter_map(|(item, skip)| (!skip).then_some(item))
            .collect();
        Ok(items)
    })?;
    if items.is_empty() {
        return Err(AppError::NothingNew);
    }
    state.import.start(items.len())?;
    crate::importer::spawn(host.clone(), id, items);
    Ok(())
}

/// Turns on unlocking with Windows Hello. Windows asks the user to verify.
pub fn hello_enable(state: &AppState) -> Result<AppStatus, AppError> {
    // An offline unlock has no session to keep for Hello unlocks.
    state.require_online()?;
    // The prompt can take a while: the rest of the app keeps working,
    // and the prompt pausing the app doesn't count as leaving it.
    let unlocked = state.read_session(|s| Ok(s.unlocked.clone()))?;
    let _screen = state.away.system_screen();
    state.device.enable(&unlocked, crate::state::now_ms())?;
    Ok(state.status())
}

/// Signs out and removes the account from this computer: its Secret Key,
/// vault copies, offline record and Windows Hello unlock. The account and
/// its vaults stay on the server.
pub fn sign_out(state: &AppState) -> Result<AppStatus, AppError> {
    let record = state.account().ok_or(AppError::NoAccount)?;
    // Best effort: end the session on the server too.
    if state.status().offline {
        // No session to end.
    } else if let Ok(request) = state.with_session(|s| Ok(s.unlocked.session.logout_request())) {
        let _ = crate::http::Transport::send(&state.transport, &request);
    }
    if let Some(account) = wire::unb64_array(&record.account_id) {
        state
            .device
            .disable(&vault_core::AccountId::from_bytes(account))?;
    }
    // A sync still running would write its copies back after they're gone.
    let _gate = state.sync_gate();
    state.storage.remove_account(&record)?;
    state.forget_account();
    Ok(state.status())
}

/// Asks for the account to be deleted in 7 days (spec section 12.13),
/// after the master password is entered again. Leaves the vaults shared
/// with others first, refusing if it is the only owner of any, then
/// removes the account from this device. Signing in again within the 7
/// days cancels it. Returns when it will be deleted.
pub fn delete_account(state: &AppState, password: Zeroizing<String>) -> Result<u64, AppError> {
    state.require_online()?;
    if password.is_empty() {
        return Err(AppError::EmptyPassword);
    }
    let record = state.account().ok_or(AppError::NoAccount)?;
    let shared = state.with_session(|s| {
        s.vaults.sync(&state.transport, &s.unlocked)?;
        Ok(s.vaults.shared_vaults(&s.unlocked))
    })?;
    let owned: Vec<&str> = shared
        .iter()
        .filter(|(_, _, only_owner)| *only_owner)
        .map(|(_, name, _)| name.as_str())
        .collect();
    if !owned.is_empty() {
        return Err(AppError::SoleOwner(owned.join(", ")));
    }
    let secret_key = state.storage.secret_key(&record)?;
    let fresh = flows::fresh_sign_in(
        &state.transport,
        &server()?,
        &record.email,
        &secret_key,
        &password,
        &account_id_of(&record)?,
    )?;
    state.with_session(|s| s.vaults.leave_all_unaccepted(&state.transport, &s.unlocked))?;
    for (id, _, _) in shared {
        state.with_session(|s| s.vaults.leave(&state.transport, &s.unlocked, id))?;
    }
    let answer = crate::http::Transport::send(
        &state.transport,
        &client_core::account::delete_request(&fresh.session),
    )?;
    let after = client_core::account::deletion_scheduled(&answer).map_err(|e| match e {
        client_core::ClientError::Server { status: 409, .. } => AppError::StillShared,
        other => other.into(),
    })?;
    // The server has signed out every device; forget this one's copy.
    state.device.disable(fresh.session.account_id())?;
    state.storage.remove_account(&record)?;
    state.forget_account();
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_authenticator_data_in_an_attestation() {
        let mut object = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58\x25".to_vec();
        object.extend([7; 37]);
        assert_eq!(auth_data_of(&object), Some(&[7_u8; 37][..]));
        object.pop();
        assert_eq!(auth_data_of(&object), None);
        assert_eq!(auth_data_of(b""), None);
    }

    #[test]
    fn actions_asked_together_take_turns() -> Result<(), AppError> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = std::env::temp_dir().join(format!("blackboxus-turns-{}", std::process::id()));
        let state = AppState::new(
            crate::storage::Storage::new(dir.clone()),
            crate::http::Https::new(),
            crate::device_unlock::DeviceUnlock::new(
                dir.join("unlock"),
                Box::new(crate::hello::Unavailable),
            ),
        );
        let running = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..6)
                .map(|_| {
                    s.spawn(|| -> Result<(), AppError> {
                        let _turn = state.begin()?;
                        let now = running.fetch_add(1, Ordering::SeqCst).saturating_add(1);
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        running.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                })
                .collect();
            // Every one gets its turn, none is refused, and never two at once.
            for job in jobs {
                assert_eq!(job.join().ok(), Some(Ok(())));
            }
        });
        assert_eq!(most.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn changing_one_setting_keeps_the_others() -> Result<(), AppError> {
        let dir = std::env::temp_dir().join(format!("blackboxus-settings-{}", std::process::id()));
        let state = AppState::new(
            crate::storage::Storage::new(dir.clone()),
            crate::http::Https::new(),
            crate::device_unlock::DeviceUnlock::new(
                dir.join("unlock"),
                Box::new(crate::hello::Unavailable),
            ),
        );
        update_settings(
            &state,
            &serde_json::json!({ "never_save": ["Bank.example", " bank.example ", ""], "clipboard_seconds": 90 }),
        )?;
        let after = update_settings(&state, &serde_json::json!({ "auto_lock_minutes": 5 }))?;
        assert_eq!(after.auto_lock_minutes, 5);
        assert_eq!(after.clipboard_seconds, 90);
        assert_eq!(after.never_save, vec!["bank.example".to_owned()]);
        // Unknown names and choices not on offer are refused.
        assert_eq!(
            update_settings(&state, &serde_json::json!({ "colour": "red" })).err(),
            Some(AppError::InvalidSetting)
        );
        assert_eq!(
            update_settings(&state, &serde_json::json!({ "clipboard_seconds": 7 })).err(),
            Some(AppError::InvalidSetting)
        );
        assert_eq!(state.storage.settings().clipboard_seconds, 90);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn attached_file_names_are_safe_to_save() {
        assert_eq!(clean_file_name("passport.pdf"), "passport.pdf");
        assert_eq!(clean_file_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_file_name("C:\\Users\\me\\scan.png"), "scan.png");
        assert_eq!(clean_file_name("bad\u{0}\u{1b}name.txt"), "badname.txt");
        assert_eq!(clean_file_name(".."), "Attachment");
        assert_eq!(clean_file_name("  "), "Attachment");
        assert!(clean_file_name(&"x".repeat(500)).len() <= 200);
    }
}
