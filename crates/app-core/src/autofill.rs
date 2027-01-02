//! Filling logins into other apps: on Android, through its autofill
//! framework (and saving what was typed there); on iPhones and iPads,
//! through the AutoFill extension (apps/ios/AutoFill).
//!
//! The autofill service and its picker are plain Android code. They hold
//! no vault data: they ask this side, which has the unlocked vaults, one
//! question at a time ([`answer_text`]), and nothing is answered while the
//! app is locked.
//!
//! What is offered follows the browser extension's rules (spec section
//! 14.5): in a browser, only logins saved for the same site; in other
//! apps, nothing is matched automatically and the person picks a login
//! themselves, after being shown which app is asking.

// On desktops only the saving code is used, by the browser extension's
// save offers; the rest serves Android's and iOS's autofill.
#![cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vault_core::{FieldKind, Item, ItemType};

use crate::error::AppError;
use crate::matching;
use crate::state::AppState;

/// The most logins one answer lists.
const MAX_LOGINS: usize = 500;

/// An Android app whose form is being filled or saved: its package name
/// and the SHA-256 fingerprint of the key it is signed with.
#[derive(Debug, Clone, Deserialize)]
pub struct AppId {
    /// The package name, such as `com.example.app`.
    pub package: String,
    /// Its signing key's SHA-256 ("AB:CD:…"), if Android gave it.
    #[serde(default)]
    pub fingerprint: Option<String>,
}

impl AppId {
    fn owns(&self, item: &Item) -> bool {
        item.fields.iter().any(|f| {
            f.kind == FieldKind::Url
                && matching::matches_app(&f.value, &self.package, self.fingerprint.as_deref())
        })
    }

    fn address(&self) -> Option<String> {
        matching::app_address(&self.package, self.fingerprint.as_deref())
    }
}

/// A question from the autofill picker.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ask {
    /// Whether the app is unlocked, so an autofill screen waiting for the
    /// person to unlock can carry on.
    Status,
    /// The logins to offer. `page` is the web page being filled
    /// (`https://example.com`), or `None` in an app that is not a browser.
    Logins {
        /// The web page, or `None` in an app.
        page: Option<String>,
        /// In an app, which one: its own logins come first, marked `for_app`.
        #[serde(default)]
        app: Option<AppId>,
    },
    /// The username and password of one login the person picked.
    Fill {
        /// The login's vault.
        vault: String,
        /// The login.
        item: String,
        /// The web page, or `None` in an app.
        page: Option<String>,
    },
    /// Every login the system may suggest above the keyboard (iOS keeps
    /// this list itself): its sites and username, never its password.
    Identities,
    /// The current one-time code of one login the person picked.
    Code {
        /// The login's vault.
        vault: String,
        /// The login.
        item: String,
        /// The web page, or `None` in an app.
        page: Option<String>,
    },
    /// The passkeys the caller may use for a sign-in request (the site's
    /// `PublicKeyCredentialRequestOptionsJSON`), for the system's list.
    PasskeyList {
        /// The site's request, as JSON.
        request: String,
        /// Who is asking.
        caller: crate::passkey::Caller,
    },
    /// Makes and saves a passkey for a site's request, after the person
    /// confirmed it and was verified (fingerprint or device PIN).
    PasskeyCreate {
        /// The site's request (`PublicKeyCredentialCreationOptionsJSON`).
        request: String,
        /// Who is asking.
        caller: crate::passkey::Caller,
        /// The browser's hash of its client data, base64url, when a
        /// browser asks; `None` for an app.
        #[serde(default)]
        client_data_hash: Option<String>,
        /// The vault chosen for it, or `None` for the first one owned.
        #[serde(default)]
        vault: Option<String>,
    },
    /// A site asks, without showing anything, to add a passkey to the
    /// login whose password was just filled (WebAuthn's conditional
    /// create, "passkey upgrades"). With `check` only says whether it would.
    PasskeyUpgrade {
        /// The site's request (`PublicKeyCredentialCreationOptionsJSON`).
        request: String,
        /// Who is asking.
        caller: crate::passkey::Caller,
        /// The browser's hash of its client data, base64url, or `None`.
        #[serde(default)]
        client_data_hash: Option<String>,
        /// Only check, don't make it.
        #[serde(default)]
        check: bool,
    },
    /// Signs a site's sign-in request with the passkey in one login, after
    /// the person was verified.
    PasskeyGet {
        /// The site's request, as JSON.
        request: String,
        /// Who is asking.
        caller: crate::passkey::Caller,
        /// The browser's hash of its client data, base64url, or `None`.
        #[serde(default)]
        client_data_hash: Option<String>,
        /// The login's vault.
        vault: String,
        /// The login.
        item: String,
    },
    /// Copies the current one-time code of a login just filled, so it's
    /// ready to paste on the next page. Cleared like any copied secret.
    CopyCode {
        /// The login's vault.
        vault: String,
        /// The login.
        item: String,
        /// The web page, or `None` in an app.
        page: Option<String>,
    },
    /// The payment cards to offer for a card form: never their numbers,
    /// only the last four digits.
    Cards,
    /// One card's details, to fill a card form the person chose it for.
    FillCard {
        /// The card's vault.
        vault: String,
        /// The card.
        item: String,
    },
    /// The addresses to offer for a delivery or contact form.
    Addresses,
    /// One address's details, by part (name, street, city…).
    FillAddress {
        /// The address's vault.
        vault: String,
        /// The address.
        item: String,
    },
    /// Which of the websites an app names as its own (in its manifest)
    /// say so too, in their asset links: their logins may be offered in
    /// the app.
    AppSites {
        /// The app's package name.
        package: String,
        /// The SHA-256 fingerprint of its signing certificate (hex).
        fingerprint: String,
        /// The websites the app names, such as `example.com`.
        sites: Vec<String>,
    },
    /// Whether saving logins is turned off for this app or website
    /// ("Never for this app"). Answered while locked too.
    NeverSave {
        /// The app's package name.
        app: String,
        /// The web page, in a browser.
        page: Option<String>,
    },
    /// Turns saving logins off for this app or website.
    NeverSaveAdd {
        /// The app's package name.
        app: String,
        /// The web page, in a browser.
        page: Option<String>,
    },
    /// Saves what the person just typed into another app's sign-in form,
    /// after they chose "Save" in Android's prompt and confirmed it here.
    /// A login for the same site (or with the same title, in apps) and the
    /// same username gets the new password; otherwise a new login is made
    /// in the vault chosen, or the usual one ([`crate::save_to`]).
    Save {
        /// The site or app, as the new login's title.
        title: String,
        /// What was typed as the username.
        username: String,
        /// What was typed as the password.
        password: zeroize::Zeroizing<String>,
        /// The web page, or `None` in an app.
        page: Option<String>,
        /// In an app, which one: the login is saved under it, so it's
        /// offered there next time.
        #[serde(default)]
        app: Option<AppId>,
        /// The vault chosen for it; otherwise wherever the login is
        /// already saved, or the usual one.
        #[serde(default)]
        vault: Option<String>,
    },
    /// Where such a login, or a new passkey, could be saved, and which
    /// vault to start with ([`crate::save_to::targets`]).
    SaveTo {
        /// The site or app, as the new login's title.
        title: String,
        /// What was typed as the username.
        username: String,
        /// The web page, or `None` in an app.
        page: Option<String>,
        /// In an app, which one.
        #[serde(default)]
        app: Option<AppId>,
    },
}

/// A question with the number its answer goes back under.
#[derive(Debug, Deserialize)]
pub struct Question {
    /// The number the answer goes back under.
    pub id: u64,
    /// The question.
    #[serde(flatten)]
    pub ask: Ask,
}

/// An answer, under its question's number.
#[derive(Serialize)]
pub struct Answer {
    /// The question's number.
    pub id: u64,
    /// The answer, as JSON.
    pub body: String,
}

/// The first non-empty field of a kind.
pub fn first(item: &Item, kind: FieldKind) -> Option<&str> {
    item.fields
        .iter()
        .find(|f| f.kind == kind && !f.value.is_empty())
        .map(|f| f.value.as_str())
}

/// Whether a login may be offered: on a web page, only when one of its
/// addresses is the same site; in other apps, any login, picked by hand.
fn offered(item: &Item, page: Option<&str>) -> bool {
    // Nothing in the trash or the archive is offered.
    item.item_type == ItemType::Login
        && item.is_active()
        && match page {
            None => true,
            Some(page) => item
                .fields
                .iter()
                .filter(|f| f.kind == FieldKind::Url)
                .any(|f| matching::matches(&f.value, page)),
        }
}

/// Whether `item` is the saved login for what is being saved: the same
/// site (or, in apps, the same app or title) and the same username.
pub(crate) fn same_login(
    item: &Item,
    title: &str,
    username: &str,
    page: Option<&str>,
    app: Option<&AppId>,
) -> bool {
    item.item_type == ItemType::Login
        && item.is_active()
        && first(item, FieldKind::Username).unwrap_or("") == username
        && match page {
            Some(page) => item
                .fields
                .iter()
                .any(|f| f.kind == FieldKind::Url && matching::matches(&f.value, page)),
            None => {
                app.is_some_and(|a| a.owns(item))
                    || first(item, FieldKind::Title).is_some_and(|t| t.eq_ignore_ascii_case(title))
            }
        }
}

/// The login to save, as an item: a new one, or `existing` with the new
/// password in place of its first one and the old one kept in its password
/// history.
fn login_to_save(
    existing: Option<Item>,
    title: &str,
    username: &str,
    password: &str,
    page: Option<&str>,
    app: Option<&AppId>,
    now: u64,
) -> Item {
    // In an app, the login is kept under it, so it's offered there again
    // (as well as on the website the app is proven to belong to, if any).
    let app_address = app.and_then(AppId::address);
    if let Some(mut item) = existing {
        if let Some(address) = app_address.filter(|_| !app.is_some_and(|a| a.owns(&item))) {
            item.fields
                .push(vault_core::Field::new(FieldKind::Url, &address));
        }
        item.remember_password(password, now);
        if let Some(field) = item
            .fields
            .iter_mut()
            .find(|f| f.kind == FieldKind::Password)
        {
            field.value = zeroize::Zeroizing::new(password.to_owned());
        } else {
            item.fields
                .push(vault_core::Field::new(FieldKind::Password, password));
        }
        item.modified_ms = now;
        return item;
    }
    let title = if title.trim().is_empty() {
        "Login"
    } else {
        title.trim()
    };
    let mut fields = vec![vault_core::Field::new(FieldKind::Title, title)];
    if !username.is_empty() {
        fields.push(vault_core::Field::new(FieldKind::Username, username));
    }
    fields.push(vault_core::Field::new(FieldKind::Password, password));
    if let Some(page) = page {
        fields.push(vault_core::Field::new(FieldKind::Url, page));
    }
    if let Some(address) = app_address {
        fields.push(vault_core::Field::new(FieldKind::Url, &address));
    }
    Item {
        item_type: ItemType::Login,
        created_ms: now,
        modified_ms: now,
        fields,
    }
}

/// What is already saved for a username on a page, before offering to
/// save what was typed there. Used by the browser extension's save offers.
#[cfg(desktop)]
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    /// No login for this site and username.
    Nothing,
    /// One with the same password: nothing to offer.
    Same,
    /// One with another password, in the named vault.
    Different(String),
}

/// Finds the login [`save`] would update, in a vault this account may
/// change.
///
/// # Errors
///
/// [`AppError::Locked`] while locked.
#[cfg(desktop)]
pub fn saved_login(
    state: &AppState,
    username: &str,
    password: &str,
    page: &str,
) -> Result<Saved, AppError> {
    state.read_session(|s| {
        for vault in s
            .vaults
            .summaries(&s.unlocked)
            .iter()
            .filter(|v| v.writable)
        {
            let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
                continue;
            };
            let items = s.vaults.items(&id).unwrap_or_default();
            if let Some((_, item)) = items
                .iter()
                .find(|(_, item)| same_login(item, "", username, Some(page), None))
            {
                return Ok(if first(item, FieldKind::Password) == Some(password) {
                    Saved::Same
                } else {
                    Saved::Different(vault.name.clone())
                });
            }
        }
        Ok(Saved::Nothing)
    })
}

/// Saves a login typed into another app ([`Ask::Save`]) or a web page
/// (the browser extension's save offers): a login for the same site (or,
/// in apps, the same title) and username gets the new password, with the
/// old one kept in its history; otherwise a new login is made in the
/// `chosen` vault, or the usual one ([`crate::save_to`]).
pub fn save(
    state: &AppState,
    title: &str,
    username: &str,
    password: &str,
    page: Option<&str>,
    app: Option<&AppId>,
    chosen: Option<&str>,
) -> Value {
    if password.is_empty() || password.len() > 4096 || title.len() > 512 || username.len() > 4096 {
        return json!({ "error": "invalid" });
    }
    let offline = state.is_offline();
    let now = crate::state::now_ms();
    let saved = state.with_session(|s| {
        let summaries = s.vaults.summaries(&s.unlocked);
        // An existing login for this, in any vault this account may change.
        let mut target = None;
        let allowed =
            |v: &crate::vaults::VaultSummary| v.writable && chosen.is_none_or(|c| c == v.id);
        for vault in summaries.iter().filter(|v| allowed(v)) {
            let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
                continue;
            };
            if let Some((item_id, item)) = s
                .vaults
                .items(&id)
                .unwrap_or_default()
                .into_iter()
                .find(|(_, item)| same_login(item, title, username, page, app))
            {
                target = Some((vault.name.clone(), id, Some(item_id), Some(item)));
                break;
            }
        }
        let (vault_name, id, item_id, existing) = match target {
            Some(found) => found,
            None => {
                let vault = match chosen {
                    Some(_) => summaries.iter().find(|v| allowed(v)),
                    None => crate::save_to::usual(state, &summaries),
                }
                .ok_or(AppError::NoSaveVault)?;
                let id = wire::unb64_array(&vault.id)
                    .map(vault_core::VaultId::from_bytes)
                    .ok_or(AppError::NotFound)?;
                (vault.name.clone(), id, None, None)
            }
        };
        let updated = existing.is_some();
        let item = login_to_save(existing, title, username, password, page, app, now);
        if offline {
            s.vaults.put_offline(&s.unlocked, id, item_id, &item)?;
        } else {
            match s
                .vaults
                .put(&state.transport, &s.unlocked, id, item_id, &item)
            {
                Err(AppError::Offline) => {
                    s.vaults.put_offline(&s.unlocked, id, item_id, &item)?;
                }
                other => {
                    other?;
                }
            }
        }
        Ok(json!({ "saved": true, "updated": updated, "vault_name": vault_name }))
    });
    saved.unwrap_or_else(|e| match e {
        AppError::Locked => json!({ "error": "locked" }),
        e => json!({ "error": "failed", "message": e.to_string() }),
    })
}

/// A saved site the page looks like, among the logins' sites.
fn look_alike(s: &crate::state::Session, page: &str) -> Option<String> {
    let mut sites = Vec::new();
    for vault in s.vaults.summaries(&s.unlocked) {
        let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
            continue;
        };
        for (_, item) in s.vaults.items(&id).unwrap_or_default() {
            if item.item_type == ItemType::Login && item.is_active() {
                sites.extend(
                    item.fields
                        .iter()
                        .filter(|f| f.kind == FieldKind::Url)
                        .map(|f| f.value.to_string()),
                );
            }
        }
    }
    matching::looks_like(page, sites.iter().map(String::as_str))
}

/// One item of a type, by vault and ID, if it's still in use.
fn pick(s: &crate::state::Session, vault: &str, item: &str, kind: ItemType) -> Option<Item> {
    let vault = wire::unb64_array(vault).map(vault_core::VaultId::from_bytes)?;
    let item = wire::unb64_array(item).map(vault_core::ItemId::from_bytes)?;
    s.vaults
        .item(&vault, &item)
        .ok()
        .filter(|i| i.item_type == kind && i.is_active())
}

/// Every item of a type, as `entry` describes it, by title.
fn listed(s: &crate::state::Session, kind: ItemType, entry: fn(&Item) -> Value) -> Vec<Value> {
    let mut found = Vec::new();
    for vault in s.vaults.summaries(&s.unlocked) {
        let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
            continue;
        };
        for (item_id, item) in s.vaults.items(&id).unwrap_or_default() {
            if item.item_type != kind || !item.is_active() {
                continue;
            }
            let mut e = entry(&item);
            if let Value::Object(map) = &mut e {
                map.insert("vault".into(), json!(vault.id));
                map.insert("vault_name".into(), json!(vault.name));
                map.insert("item".into(), json!(wire::b64(item_id.as_bytes())));
                map.insert(
                    "title".into(),
                    json!(first(&item, FieldKind::Title).unwrap_or("Untitled")),
                );
            }
            found.push(e);
        }
    }
    found.sort_by_cached_key(|e| {
        e.get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase()
    });
    found.truncate(MAX_LOGINS);
    found
}

/// A card in the list: the last four digits only.
fn card_entry(card: &Item) -> Value {
    let digits: String = first(card, FieldKind::CardNumber)
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let last4 = digits.get(digits.len().saturating_sub(4)..).unwrap_or("");
    json!({ "last4": last4, "expiry": first(card, FieldKind::CardExpiry).unwrap_or("") })
}

/// A card's expiry as month (`MM`) and year (`YYYY`), from what was typed
/// ("12/27", "12-2027", "1227").
pub(crate) fn expiry_parts(expiry: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = expiry
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .collect();
    let (month, year) = match parts.as_slice() {
        [m, y] => ((*m).to_owned(), (*y).to_owned()),
        [both] if both.len() == 4 || both.len() == 6 => {
            let (m, y) = both.split_at(2);
            (m.to_owned(), y.to_owned())
        }
        _ => return None,
    };
    let m: u8 = month.parse().ok().filter(|m| (1..=12).contains(m))?;
    let year = match year.len() {
        2 => format!("20{year}"),
        4 => year,
        _ => return None,
    };
    Some((format!("{m:02}"), year))
}

/// A card's details for filling.
fn card_details(card: &Item) -> Value {
    let expiry = first(card, FieldKind::CardExpiry).unwrap_or("");
    let (month, year) = expiry_parts(expiry).unwrap_or_default();
    json!({
        "name": first(card, FieldKind::CardholderName).unwrap_or(""),
        "number": first(card, FieldKind::CardNumber).unwrap_or("").chars().filter(char::is_ascii_digit).collect::<String>(),
        "expiry": if month.is_empty() { String::new() } else { format!("{month}/{}", year.get(2..).unwrap_or("")) },
        "month": month,
        "year": year,
        "code": first(card, FieldKind::CardSecurityCode).unwrap_or(""),
    })
}

/// The part of an address a field's name holds, from the names the
/// apps' Address form uses and the usual others (imports, older items).
fn address_part(label: &str) -> Option<&'static str> {
    let label = label.trim().to_lowercase();
    Some(match label.as_str() {
        "full name" | "name" => "name",
        "first name" | "given name" => "given_name",
        "last name" | "surname" | "family name" => "family_name",
        "email" | "email address" | "e-mail" => "email",
        "phone" | "phone number" | "mobile" | "telephone" => "phone",
        "address" | "address line 1" | "street" | "street address" => "street",
        "address line 2" | "apartment" | "flat" | "suite" => "line2",
        "city" | "town" | "city or town" => "city",
        "state" | "region" | "state or region" | "province" | "county" => "region",
        "postal code" | "postcode" | "zip" | "zip code" | "pin code" | "pincode" => "postal_code",
        "country" => "country",
        "company" | "organisation" | "organization" => "company",
        _ => return None,
    })
}

/// An address's parts, by what they hold.
pub(crate) fn address_parts(address: &Item) -> serde_json::Map<String, Value> {
    let mut parts = serde_json::Map::new();
    for f in &address.fields {
        if f.kind != FieldKind::CustomText || f.value.trim().is_empty() {
            continue;
        }
        if let Some(part) = address_part(&f.label) {
            parts.entry(part).or_insert_with(|| json!(f.value.trim()));
        }
    }
    // A full name fills first and last name fields too.
    if let Some(name) = parts.get("name").and_then(Value::as_str).map(str::to_owned) {
        let mut words = name.split_whitespace();
        if let (Some(given), Some(_)) = (words.next(), name.split_whitespace().nth(1)) {
            parts.entry("given_name").or_insert_with(|| json!(given));
            let family = name
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ");
            parts.entry("family_name").or_insert_with(|| json!(family));
        }
    }
    parts
}

/// An address in the list: who and where, briefly.
fn address_entry(address: &Item) -> Value {
    let parts = address_parts(address);
    let line = ["street", "city"]
        .iter()
        .filter_map(|p| parts.get(*p).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(", ");
    json!({ "name": parts.get("name").and_then(Value::as_str).unwrap_or(""), "line": line })
}

/// An address's details for filling.
fn address_details(address: &Item) -> Value {
    Value::Object(address_parts(address))
}

/// Copies the current one-time code of a login, for the next page.
fn copy_code(state: &AppState, vault: &str, item: &str, page: Option<&str>) -> Value {
    let code = state.read_session(|s| {
        let found = pick(s, vault, item, ItemType::Login).ok_or(AppError::NotFound)?;
        if !offered(&found, page) {
            return Err(AppError::NotFound);
        }
        let secret = first(&found, FieldKind::TotpSecret).ok_or(AppError::NotFound)?;
        crate::totp::Totp::parse(secret)
            .and_then(|t| t.code_at(crate::state::now_ms() / 1000))
            .map(|c| zeroize::Zeroizing::new(c.code.to_string()))
    });
    match code {
        Ok(code) => match state
            .clipboard
            .copy(code, state.storage.settings().clear_after())
        {
            Ok(()) => json!({ "copied": true }),
            Err(_) => json!({ "error": "failed" }),
        },
        Err(AppError::Locked) => json!({ "error": "locked" }),
        Err(_) => json!({ "error": "no_code" }),
    }
}

/// Answers one question, as JSON (an [`Ask`]), with JSON.
pub fn answer_text(state: &AppState, question: &str) -> String {
    match serde_json::from_str::<Ask>(question) {
        Ok(ask) => answer(state, &ask).to_string(),
        Err(_) => json!({ "error": "invalid" }).to_string(),
    }
}

/// What a "never save" entry is kept as: a website's host name without
/// `www.`, or the app's package name outside a browser.
fn never_key(app: &str, page: Option<&str>) -> String {
    page.and_then(crate::import_apps::host)
        .map(|h| h.to_lowercase().trim_start_matches("www.").to_owned())
        .unwrap_or_else(|| app.trim().to_lowercase())
}

/// Answers one question from what the vaults hold.
pub fn answer(state: &AppState, ask: &Ask) -> Value {
    // Settings on this device, not the vaults: answered while locked, since
    // Android offers to save whether or not BlackBoxus is unlocked.
    match ask {
        Ask::NeverSave { app, page } => {
            let key = never_key(app, page.as_deref());
            let never = state.storage.settings().never_save.contains(&key);
            return json!({ "never": never, "name": key });
        }
        Ask::NeverSaveAdd { app, page } => {
            let key = never_key(app, page.as_deref());
            let mut settings = state.storage.settings();
            if !settings.never_save.contains(&key) {
                settings.never_save.push(key.clone());
            }
            return match crate::api::set_settings(state, settings) {
                Ok(_) => json!({ "never": true, "name": key }),
                Err(_) => json!({ "error": "failed" }),
            };
        }
        _ => {}
    }
    let status = state.status();
    if status.account.is_none() || status.locked {
        return json!({ "error": "locked" });
    }
    if matches!(ask, Ask::Status) {
        return json!({ "unlocked": true });
    }
    match ask {
        Ask::SaveTo {
            title,
            username,
            page,
            app,
        } => {
            return match crate::save_to::targets(
                state,
                title,
                username,
                page.as_deref(),
                app.as_ref(),
            ) {
                Ok(to) => json!(to),
                Err(_) => json!({ "error": "locked" }),
            };
        }
        Ask::CopyCode { vault, item, page } => {
            return copy_code(state, vault, item, page.as_deref());
        }
        Ask::AppSites {
            package,
            fingerprint,
            sites,
        } => {
            // Asked of each site over the network, so kept short.
            let verified: Vec<&String> = sites
                .iter()
                .take(10)
                .filter(|site| crate::asset_links::app_belongs_to(site, package, fingerprint))
                .collect();
            return json!({ "sites": verified });
        }
        Ask::PasskeyList { request, caller } => {
            return crate::passkey::list(state, request, caller);
        }
        Ask::PasskeyCreate {
            request,
            caller,
            client_data_hash,
            vault,
        } => {
            return crate::passkey::create(
                state,
                request,
                caller,
                client_data_hash.as_deref(),
                vault.as_deref(),
            );
        }
        Ask::PasskeyUpgrade {
            request,
            caller,
            client_data_hash,
            check,
        } => {
            return crate::passkey::upgrade(
                state,
                request,
                caller,
                client_data_hash.as_deref(),
                *check,
            );
        }
        Ask::PasskeyGet {
            request,
            caller,
            client_data_hash,
            vault,
            item,
        } => {
            return crate::passkey::get(
                state,
                request,
                caller,
                client_data_hash.as_deref(),
                vault,
                item,
            );
        }
        _ => {}
    }
    if let Ask::Save {
        title,
        username,
        password,
        page,
        app,
        vault,
    } = ask
    {
        return save(
            state,
            title,
            username,
            password,
            page.as_deref(),
            app.as_ref(),
            vault.as_deref(),
        );
    }
    let answered = state.read_session(|s| {
        Ok(match ask {
            Ask::Logins { page, app } => {
                let mut logins = Vec::new();
                for vault in s.vaults.summaries(&s.unlocked) {
                    let Some(id) =
                        wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes)
                    else {
                        continue;
                    };
                    for (item_id, item) in s.vaults.items(&id).unwrap_or_default() {
                        if !offered(&item, page.as_deref())
                            || first(&item, FieldKind::Password).is_none()
                        {
                            continue;
                        }
                        logins.push(json!({
                            "vault": vault.id,
                            "vault_name": vault.name,
                            "item": wire::b64(item_id.as_bytes()),
                            "title": first(&item, FieldKind::Title).unwrap_or("Untitled"),
                            "username": first(&item, FieldKind::Username).unwrap_or(""),
                            "site": first(&item, FieldKind::Url).and_then(crate::items::host),
                            "logo": first(&item, FieldKind::Url)
                                .and_then(crate::items::host)
                                .and_then(|h| crate::logos::for_host(&h)),
                            "has_code": first(&item, FieldKind::TotpSecret).is_some(),
                            "for_app": page.is_none() && app.as_ref().is_some_and(|a| a.owns(&item)),
                        }));
                    }
                }
                // The app's own logins first, then by title.
                logins.sort_by_cached_key(|l| {
                    (
                        !l.get("for_app").and_then(Value::as_bool).unwrap_or(false),
                        l.get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_lowercase(),
                    )
                });
                logins.truncate(MAX_LOGINS);
                // Nothing saved for this page: say if it looks like a site
                // that has logins, which is how fake sign-in pages work.
                let lookalike = match page {
                    Some(page) if logins.is_empty() => look_alike(s, page),
                    _ => None,
                };
                json!({ "logins": logins, "lookalike": lookalike })
            }
            Ask::Fill { vault, item, page } => {
                let (Some(vault), Some(item_id)) = (
                    wire::unb64_array(vault).map(vault_core::VaultId::from_bytes),
                    wire::unb64_array(item).map(vault_core::ItemId::from_bytes),
                ) else {
                    return Ok(json!({ "error": "not_found" }));
                };
                let Ok(found) = s.vaults.item(&vault, &item_id) else {
                    return Ok(json!({ "error": "not_found" }));
                };
                // Checked again here: the picker's word is not enough.
                if !offered(&found, page.as_deref()) {
                    return Ok(json!({ "error": "no_match" }));
                }
                if let Ok(mut recent) = state.recent_fill.lock() {
                    *recent = Some(crate::passkey::RecentFill {
                        vault,
                        item: item_id,
                        at_ms: crate::state::now_ms(),
                    });
                }
                json!({
                    "username": first(&found, FieldKind::Username).unwrap_or(""),
                    "password": first(&found, FieldKind::Password).unwrap_or(""),
                })
            }
            Ask::Identities => {
                let mut identities = Vec::new();
                for vault in s.vaults.summaries(&s.unlocked) {
                    let Some(id) =
                        wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes)
                    else {
                        continue;
                    };
                    for (item_id, item) in s.vaults.items(&id).unwrap_or_default() {
                        if !offered(&item, None) {
                            continue;
                        }
                        let sites: Vec<String> = item
                            .fields
                            .iter()
                            .filter(|f| f.kind == FieldKind::Url)
                            .filter_map(|f| crate::items::host(&f.value))
                            .collect();
                        let passkey = crate::passkey::identity(&item);
                        if sites.is_empty() && passkey.is_none() {
                            continue;
                        }
                        identities.push(json!({
                            "vault": vault.id,
                            "item": wire::b64(item_id.as_bytes()),
                            "username": first(&item, FieldKind::Username).unwrap_or(""),
                            "sites": sites,
                            "has_password": first(&item, FieldKind::Password).is_some(),
                            "has_code": first(&item, FieldKind::TotpSecret).is_some(),
                            "passkey": passkey,
                        }));
                    }
                }
                json!({ "identities": identities })
            }
            Ask::Code { vault, item, page } => {
                let (Some(vault), Some(item_id)) = (
                    wire::unb64_array(vault).map(vault_core::VaultId::from_bytes),
                    wire::unb64_array(item).map(vault_core::ItemId::from_bytes),
                ) else {
                    return Ok(json!({ "error": "not_found" }));
                };
                let Ok(found) = s.vaults.item(&vault, &item_id) else {
                    return Ok(json!({ "error": "not_found" }));
                };
                if !offered(&found, page.as_deref()) {
                    return Ok(json!({ "error": "no_match" }));
                }
                let Some(secret) = first(&found, FieldKind::TotpSecret) else {
                    return Ok(json!({ "error": "no_code" }));
                };
                match crate::totp::Totp::parse(secret)
                    .and_then(|t| t.code_at(crate::state::now_ms() / 1000))
                {
                    Ok(code) => json!({ "code": code.code.as_str(), "remaining": code.remaining }),
                    Err(_) => json!({ "error": "no_code" }),
                }
            }
            Ask::Cards => json!({ "cards": listed(s, ItemType::Card, card_entry) }),
            Ask::Addresses => json!({ "addresses": listed(s, ItemType::Identity, address_entry) }),
            Ask::FillCard { vault, item } => match pick(s, vault, item, ItemType::Card) {
                Some(card) => card_details(&card),
                None => json!({ "error": "not_found" }),
            },
            Ask::FillAddress { vault, item } => match pick(s, vault, item, ItemType::Identity) {
                Some(address) => address_details(&address),
                None => json!({ "error": "not_found" }),
            },
            Ask::Save { .. }
            | Ask::NeverSave { .. }
            | Ask::NeverSaveAdd { .. }
            | Ask::CopyCode { .. }
            | Ask::AppSites { .. }
            | Ask::Status
            | Ask::PasskeyList { .. }
            | Ask::PasskeyCreate { .. }
            | Ask::PasskeyUpgrade { .. }
            | Ask::PasskeyGet { .. }
            | Ask::SaveTo { .. } => json!({ "error": "invalid" }),
        })
    });
    answered.unwrap_or_else(|_| json!({ "error": "locked" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_save_is_kept_per_site_or_app() {
        assert_eq!(
            never_key("com.android.chrome", Some("https://www.Bank.example/login")),
            "bank.example"
        );
        assert_eq!(
            never_key("com.android.chrome", Some("https://bank.example")),
            "bank.example"
        );
        assert_eq!(never_key(" Com.Bank.App ", None), "com.bank.app");
    }
    use vault_core::Field;

    fn login(url: &str, password: &str) -> Item {
        Item {
            item_type: ItemType::Login,
            created_ms: 0,
            modified_ms: 0,
            fields: vec![
                Field::new(FieldKind::Title, "Example"),
                Field::new(FieldKind::Url, url),
                Field::new(FieldKind::Password, password),
            ],
        }
    }

    #[test]
    fn web_pages_get_only_their_own_sites_logins() {
        let item = login("https://accounts.example.com/login", "pw");
        assert!(offered(&item, Some("https://www.example.com")));
        assert!(!offered(&item, Some("https://example.org")));
        assert!(!offered(&item, Some("https://example.com.evil.net")));
        // A login saved for https is never offered to an http page.
        assert!(!offered(&item, Some("http://www.example.com")));
        // Other apps pick by hand.
        assert!(offered(&item, None));
    }

    #[test]
    fn only_logins_are_offered() {
        let mut note = login("https://example.com", "pw");
        note.item_type = ItemType::SecureNote;
        assert!(!offered(&note, None));
    }

    #[test]
    fn questions_are_read() -> Result<(), serde_json::Error> {
        let q: Question = serde_json::from_str(r#"{"id":3,"kind":"status"}"#)?;
        assert!(matches!(q.ask, Ask::Status));
        let q: Question = serde_json::from_str(r#"{"id":4,"kind":"logins","page":null}"#)?;
        let q2: Question = serde_json::from_str(r#"{"id":5,"kind":"identities"}"#)?;
        assert!(matches!(q2.ask, Ask::Identities));
        let q3: Question =
            serde_json::from_str(r#"{"id":6,"kind":"code","vault":"v","item":"i","page":null}"#)?;
        assert!(matches!(q3.ask, Ask::Code { .. }));
        assert_eq!(q.id, 4);
        assert!(matches!(
            q.ask,
            Ask::Logins {
                page: None,
                app: None
            }
        ));
        let q: Question = serde_json::from_str(
            r#"{"id":5,"kind":"fill","vault":"v","item":"i","page":"https://a.com"}"#,
        )?;
        assert!(matches!(q.ask, Ask::Fill { .. }));
        Ok(())
    }

    #[test]
    fn card_expiry_is_read_however_it_was_typed() {
        let parts = |e: &str| expiry_parts(e);
        assert_eq!(parts("12/27"), Some(("12".into(), "2027".into())));
        assert_eq!(parts("3/2029"), Some(("03".into(), "2029".into())));
        assert_eq!(parts("06-28"), Some(("06".into(), "2028".into())));
        assert_eq!(parts("1227"), Some(("12".into(), "2027".into())));
        assert_eq!(parts("13/27"), None);
        assert_eq!(parts(""), None);
        let mut card = login("", "");
        card.item_type = ItemType::Card;
        card.fields = vec![
            Field::new(FieldKind::CardNumber, "4111 1111 1111 1234"),
            Field::new(FieldKind::CardExpiry, "1/29"),
            Field::new(FieldKind::CardSecurityCode, "123"),
        ];
        assert_eq!(card_entry(&card)["last4"], "1234");
        // The list never carries the number.
        assert!(!card_entry(&card).to_string().contains("4111"));
        let details = card_details(&card);
        assert_eq!(details["number"], "4111111111111234");
        assert_eq!(
            (details["month"].as_str(), details["year"].as_str()),
            (Some("01"), Some("2029"))
        );
        assert_eq!(details["expiry"], "01/29");
    }

    #[test]
    fn addresses_are_read_by_their_field_names() {
        let mut address = login("", "");
        address.item_type = ItemType::Identity;
        let named = |label: &str, value: &str| {
            let mut f = Field::new(FieldKind::CustomText, value);
            f.label = label.into();
            f
        };
        address.fields = vec![
            named("Full name", "Maya Rao"),
            named("Email", "maya@example.com"),
            named("Address", "12 Lake Road"),
            named("City", "Pune"),
            named("Postal code", "411001"),
            named("Favourite colour", "orange"),
        ];
        let parts = address_details(&address);
        assert_eq!(parts["name"], "Maya Rao");
        assert_eq!(parts["given_name"], "Maya");
        assert_eq!(parts["family_name"], "Rao");
        assert_eq!(parts["street"], "12 Lake Road");
        assert_eq!(parts["postal_code"], "411001");
        assert!(parts.get("Favourite colour").is_none());
        assert_eq!(address_entry(&address)["line"], "12 Lake Road, Pune");
    }

    #[test]
    fn saving_updates_the_same_login_or_makes_a_new_one() {
        let mut saved = login("https://example.com", "old");
        saved.fields.push(Field::new(FieldKind::Username, "alex"));
        // Same site and username: the password is replaced, nothing else.
        assert!(same_login(
            &saved,
            "x",
            "alex",
            Some("https://example.com"),
            None
        ));
        let updated = login_to_save(Some(saved.clone()), "x", "alex", "new", None, None, 7);
        assert_eq!(first(&updated, FieldKind::Password), Some("new"));
        // The old password is kept in the history, not lost.
        assert_eq!(updated.password_history(), vec![(7, "old")]);
        assert_eq!(first(&updated, FieldKind::Title), Some("Example"));
        assert_eq!(updated.modified_ms, 7);
        // Another username or another site is another login.
        assert!(!same_login(
            &saved,
            "x",
            "sam",
            Some("https://example.com"),
            None
        ));
        assert!(!same_login(
            &saved,
            "x",
            "alex",
            Some("https://example.org"),
            None
        ));
        // In apps, logins are told apart by title.
        assert!(same_login(&saved, "example", "alex", None, None));
        let fresh = login_to_save(None, "  Bank app ", "", "pw", None, None, 9);
        assert_eq!(first(&fresh, FieldKind::Title), Some("Bank app"));
        assert_eq!(first(&fresh, FieldKind::Username), None);
        assert_eq!(first(&fresh, FieldKind::Url), None);
        assert_eq!(fresh.created_ms, 9);
    }

    #[test]
    fn app_logins_are_kept_under_the_app() {
        let cert = "ab".repeat(32);
        let bank = AppId {
            package: "com.bank.app".into(),
            fingerprint: Some(cert.clone()),
        };
        let other = AppId {
            package: "com.other.app".into(),
            fingerprint: Some(cert.clone()),
        };
        let fresh = login_to_save(None, "Bank", "maya", "pw", None, Some(&bank), 3);
        assert_eq!(
            first(&fresh, FieldKind::Url),
            Some(format!("androidapp://com.bank.app?cert={cert}").as_str())
        );
        assert!(bank.owns(&fresh) && !other.owns(&fresh));
        // Found again in that app, whatever the title said.
        assert!(same_login(
            &fresh,
            "Something else",
            "maya",
            None,
            Some(&bank)
        ));
        // A login found by title gets the app added, once.
        let mut titled = login("https://bank.example", "old");
        titled.fields.push(Field::new(FieldKind::Username, "maya"));
        let updated = login_to_save(Some(titled), "Example", "maya", "new", None, Some(&bank), 4);
        assert!(bank.owns(&updated));
        let again = login_to_save(
            Some(updated.clone()),
            "Example",
            "maya",
            "newer",
            None,
            Some(&bank),
            5,
        );
        let urls = |item: &Item| {
            item.fields
                .iter()
                .filter(|f| f.kind == FieldKind::Url)
                .count()
        };
        assert_eq!(urls(&again), urls(&updated));
        // An app proven to be a website's own: kept under both.
        let both = login_to_save(
            None,
            "Bank",
            "maya",
            "pw",
            Some("https://bank.example"),
            Some(&bank),
            6,
        );
        assert!(bank.owns(&both));
        assert_eq!(first(&both, FieldKind::Url), Some("https://bank.example"));
    }
}
