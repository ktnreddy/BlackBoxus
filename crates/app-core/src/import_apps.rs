//! Reads the native exports of other password managers, which keep more
//! than their CSV files: Bitwarden's JSON export, 1Password's `.1pux`
//! file, and (through [`crate::keepass`]) KeePass databases.
//!
//! Cards, identities, folders, tags, favourites, archived items, custom
//! fields and password history come across as BlackBoxus has them. Values
//! from the file are held in memory that is wiped when dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use serde::Deserialize;
use serde::de::IgnoredAny;
use vault_core::{
    Field, FieldKind, Item, ItemType, MAX_FIELDS, MAX_LABEL_BYTES, MAX_VALUE_BYTES, is_date,
};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::import::Parsed;

/// Most items accepted from one file.
pub const MAX_ITEMS: usize = 10_000;

/// Largest file inside a `.1pux` archive that is read.
const MAX_INNER_BYTES: u64 = 64 << 20;

type Text = Zeroizing<String>;

/// Cuts `v` to at most `max` bytes, at a character boundary.
pub fn cut(v: &str, max: usize) -> &str {
    let mut end = v.len().min(max);
    while !v.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    v.get(..end).unwrap_or_default()
}

/// A host name, to use as the title when an entry has none.
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#', ':']).next()?.trim();
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_owned())
}

/// One entry being read from a file, before it becomes an [`Item`].
pub struct Draft {
    item_type: ItemType,
    title: Text,
    fields: Vec<Field>,
    tags: Vec<String>,
    favorite: bool,
    archived: bool,
    expires: Option<String>,
    /// Old passwords, with when they stopped being used.
    history: Vec<(u64, Text)>,
    created_ms: Option<u64>,
    modified_ms: Option<u64>,
    custom: usize,
}

impl Draft {
    /// An empty entry of `item_type`.
    #[must_use]
    pub fn new(item_type: ItemType) -> Self {
        Self {
            item_type,
            title: Zeroizing::new(String::new()),
            fields: Vec::new(),
            tags: Vec::new(),
            favorite: false,
            archived: false,
            expires: None,
            history: Vec::new(),
            created_ms: None,
            modified_ms: None,
            custom: 0,
        }
    }

    /// Sets the title, trimmed.
    pub fn title(&mut self, title: &str) {
        let title = title.trim();
        if self.title.is_empty() && !title.is_empty() {
            self.title = Zeroizing::new(cut(title, MAX_VALUE_BYTES).to_owned());
        }
    }

    /// Adds a field unless the value is empty. Values longer than an item
    /// allows are cut.
    pub fn add(&mut self, kind: FieldKind, value: &str) {
        self.add_labelled(kind, "", value);
    }

    /// Adds a labelled field unless the value is empty.
    pub fn add_labelled(&mut self, kind: FieldKind, label: &str, value: &str) {
        let value = if kind == FieldKind::Notes {
            value.trim_end()
        } else {
            value.trim()
        };
        if value.is_empty() {
            return;
        }
        if matches!(kind, FieldKind::CustomText | FieldKind::CustomConcealed) {
            self.custom = self.custom.saturating_add(1);
        }
        self.fields.push(Field::labelled(
            kind,
            cut(label.trim(), MAX_LABEL_BYTES),
            cut(value, MAX_VALUE_BYTES),
        ));
    }

    /// Adds a custom field, hidden if `concealed`.
    pub fn custom(&mut self, label: &str, value: &str, concealed: bool) {
        let kind = if concealed {
            FieldKind::CustomConcealed
        } else {
            FieldKind::CustomText
        };
        let label = if label.trim().is_empty() {
            "Field"
        } else {
            label
        };
        self.add_labelled(kind, label, value);
    }

    /// Whether a field of `kind` was added.
    #[must_use]
    pub fn has(&self, kind: FieldKind) -> bool {
        self.fields.iter().any(|f| f.kind == kind)
    }

    /// Adds a tag (a folder or label in the other app), trimmed.
    pub fn tag(&mut self, tag: &str) {
        let tag = tag.trim();
        if !tag.is_empty() {
            self.tags.push(tag.to_owned());
        }
    }

    /// Marks the item a favourite, or not.
    pub fn favorite(&mut self, favorite: bool) {
        self.favorite = favorite;
    }

    /// Marks the item archived, or not.
    pub fn archived(&mut self, archived: bool) {
        self.archived = archived;
    }

    /// Sets the change-by date, if `date` is one (`YYYY-MM-DD`).
    pub fn expires(&mut self, date: &str) {
        if is_date(date) {
            self.expires = Some(date.to_owned());
        }
    }

    /// Records a password the entry used before, until `at_ms`.
    pub fn old_password(&mut self, at_ms: u64, password: &str) {
        if !password.is_empty() {
            self.history.push((
                at_ms,
                Zeroizing::new(cut(password, MAX_VALUE_BYTES).to_owned()),
            ));
        }
    }

    /// Keeps when the item was made and last changed, where the file says.
    pub fn times(&mut self, created_ms: Option<u64>, modified_ms: Option<u64>) {
        self.created_ms = created_ms.or(self.created_ms);
        self.modified_ms = modified_ms.or(self.modified_ms);
    }

    /// The item, or `None` if the entry holds nothing worth keeping.
    #[must_use]
    pub fn finish(mut self, now_ms: u64) -> Option<(Item, usize)> {
        if self.fields.is_empty() {
            return None;
        }
        if self.title.is_empty() {
            let fallback = self
                .fields
                .iter()
                .find(|f| f.kind == FieldKind::Url)
                .and_then(|f| host(&f.value))
                .or_else(|| {
                    self.fields
                        .iter()
                        .find(|f| f.kind == FieldKind::Username)
                        .map(|f| f.value.to_string())
                })
                .unwrap_or_else(|| "Untitled".to_owned());
            self.title = Zeroizing::new(fallback);
        }
        let mut fields = vec![Field::new(FieldKind::Title, &self.title)];
        fields.append(&mut self.fields);
        // The newest old passwords, as many as an item keeps.
        self.history.sort_by_key(|(at, _)| core::cmp::Reverse(*at));
        self.history.dedup_by(|a, b| a.1 == b.1);
        if self.item_type == ItemType::Login {
            for (at, old) in self.history.iter().take(vault_core::MAX_PASSWORD_HISTORY) {
                fields.push(Field::labelled(
                    FieldKind::PasswordHistory,
                    &at.to_string(),
                    old,
                ));
            }
        }
        fields.truncate(MAX_FIELDS.saturating_sub(64));
        let created = self.created_ms.unwrap_or(now_ms).min(now_ms);
        let mut item = Item {
            item_type: self.item_type,
            created_ms: created,
            modified_ms: self.modified_ms.unwrap_or(created).clamp(created, now_ms),
            fields,
        };
        item.set_tags(self.tags.iter().map(String::as_str));
        item.set_favorite(self.favorite);
        if self.archived {
            item.set_archived(Some(now_ms));
        }
        if let Some(date) = &self.expires {
            item.set_expires(Some(date));
        }
        Some((item, self.custom))
    }
}

/// Puts drafts together into what the import screen shows.
pub struct Collected {
    source: &'static str,
    items: Vec<Item>,
    skipped: usize,
    folders: BTreeSet<String>,
    custom: usize,
    now_ms: u64,
}

impl Collected {
    /// Collects the items of a file from `source` (the app's name), read
    /// at `now_ms`.
    #[must_use]
    pub fn new(source: &'static str, now_ms: u64) -> Self {
        Self {
            source,
            items: Vec::new(),
            skipped: 0,
            folders: BTreeSet::new(),
            custom: 0,
            now_ms,
        }
    }

    /// Adds an entry; one with nothing in it is counted as skipped.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::ImportTooLarge`] past [`MAX_ITEMS`].
    pub fn push(&mut self, draft: Draft) -> Result<(), AppError> {
        for tag in &draft.tags {
            self.folders.insert(tag.to_lowercase());
        }
        match draft.finish(self.now_ms) {
            Some((item, custom)) => {
                if self.items.len() >= MAX_ITEMS {
                    return Err(AppError::ImportTooLarge);
                }
                self.custom = self.custom.saturating_add(custom);
                self.items.push(item);
            }
            None => self.skip(),
        }
        Ok(())
    }

    /// Counts an entry left out (empty or deleted).
    pub fn skip(&mut self) {
        self.skipped = self.skipped.saturating_add(1);
    }

    /// The items and their preview.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::ImportUnreadable`] if nothing was found.
    pub fn finish(self) -> Result<Parsed, AppError> {
        if self.items.is_empty() {
            return Err(AppError::ImportUnreadable);
        }
        Ok(crate::import::parsed(
            self.source,
            self.items,
            self.skipped,
            self.folders.len(),
            self.custom,
        ))
    }
}

/// Milliseconds since 1970 for a date and time in UTC.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "the year is checked to be between 1970 and 9999 first"
)]
pub fn utc_ms(year: u64, month: u64, day: u64, seconds_of_day: u64) -> Option<u64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Howard Hinnant's days-from-civil, with March as the first month.
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000 + seconds_of_day.min(86_399) * 1000)
}

/// Reads an ISO 8601 time such as `2024-05-01T10:20:30.123Z`, as
/// milliseconds since 1970. Only UTC (`Z`) times are read.
#[must_use]
pub fn iso_ms(text: &str) -> Option<u64> {
    let text = text.trim();
    let (date, time) = text.split_once('T').unwrap_or((text, "00:00:00Z"));
    if !is_date(date) {
        return None;
    }
    let number = |s: Option<&str>| s.and_then(|s| s.parse::<u64>().ok());
    let mut d = date.split('-');
    let (year, month, day) = (number(d.next())?, number(d.next())?, number(d.next())?);
    let time = time.strip_suffix('Z')?;
    let time = time.split('.').next()?;
    let mut t = time.split(':');
    let (h, m, s) = (
        number(t.next())?,
        number(t.next())?,
        number(t.next()).unwrap_or(0),
    );
    if h > 23 || m > 59 || s > 60 {
        return None;
    }
    utc_ms(
        year,
        month,
        day,
        h.saturating_mul(3600)
            .saturating_add(m.saturating_mul(60))
            .saturating_add(s),
    )
}

// ---------------------------------------------------------------------------
// Bitwarden JSON

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwExport {
    #[serde(default)]
    encrypted: bool,
    #[serde(default)]
    folders: Vec<BwFolder>,
    items: Option<Vec<BwItem>>,
}

#[derive(Deserialize)]
struct BwFolder {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwItem {
    #[serde(rename = "type")]
    kind: Option<u8>,
    name: Option<Text>,
    notes: Option<Text>,
    #[serde(default)]
    favorite: bool,
    folder_id: Option<String>,
    #[serde(default)]
    fields: Option<Vec<BwField>>,
    login: Option<BwLogin>,
    card: Option<BwCard>,
    identity: Option<BwIdentity>,
    ssh_key: Option<BwSshKey>,
    password_history: Option<Vec<BwHistory>>,
    creation_date: Option<String>,
    revision_date: Option<String>,
    deleted_date: Option<String>,
    archived_date: Option<String>,
}

#[derive(Deserialize)]
struct BwField {
    name: Option<Text>,
    value: Option<Text>,
    #[serde(rename = "type")]
    kind: Option<u8>,
}

#[derive(Deserialize)]
struct BwLogin {
    username: Option<Text>,
    password: Option<Text>,
    totp: Option<Text>,
    uris: Option<Vec<BwUri>>,
}

#[derive(Deserialize)]
struct BwUri {
    uri: Option<Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwCard {
    cardholder_name: Option<Text>,
    number: Option<Text>,
    exp_month: Option<Text>,
    exp_year: Option<Text>,
    code: Option<Text>,
    brand: Option<Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwIdentity {
    title: Option<Text>,
    first_name: Option<Text>,
    middle_name: Option<Text>,
    last_name: Option<Text>,
    address1: Option<Text>,
    address2: Option<Text>,
    address3: Option<Text>,
    city: Option<Text>,
    state: Option<Text>,
    postal_code: Option<Text>,
    country: Option<Text>,
    company: Option<Text>,
    email: Option<Text>,
    phone: Option<Text>,
    ssn: Option<Text>,
    username: Option<Text>,
    passport_number: Option<Text>,
    license_number: Option<Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwSshKey {
    private_key: Option<Text>,
    public_key: Option<Text>,
    key_fingerprint: Option<Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BwHistory {
    last_used_date: Option<String>,
    password: Option<Text>,
}

fn s(v: Option<&Text>) -> &str {
    v.map_or("", |t| t.as_str())
}

/// Whether `bytes` look like a Bitwarden JSON export.
#[must_use]
pub fn is_bitwarden(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = text.iter().position(|b| !b.is_ascii_whitespace());
    let head = text.get(..text.len().min(1 << 16)).unwrap_or_default();
    let has = |word: &[u8]| head.windows(word.len()).any(|w| w == word);
    start.and_then(|i| text.get(i)) == Some(&b'{') && (has(b"\"items\"") || has(b"\"encrypted\""))
}

/// Reads a Bitwarden JSON export (not the password-protected kind).
///
/// # Errors
///
/// Returns [`AppError::ImportPasswordProtected`] for an encrypted export,
/// [`AppError::ImportUnreadable`] or [`AppError::ImportTooLarge`].
pub fn bitwarden(bytes: &[u8], now_ms: u64) -> Result<Parsed, AppError> {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let export: BwExport = serde_json::from_slice(text).map_err(|_| AppError::ImportUnreadable)?;
    if export.encrypted {
        return Err(AppError::ImportPasswordProtected);
    }
    let folders: BTreeMap<String, String> =
        export.folders.into_iter().map(|f| (f.id, f.name)).collect();
    let mut out = Collected::new("Bitwarden", now_ms);
    for item in export.items.ok_or(AppError::ImportUnreadable)? {
        // Items in Bitwarden's trash aren't brought over.
        if item.deleted_date.is_some() {
            out.skip();
            continue;
        }
        let mut d = Draft::new(match item.kind {
            Some(1) => ItemType::Login,
            Some(3) => ItemType::Card,
            Some(4) => ItemType::Identity,
            _ => ItemType::SecureNote,
        });
        d.title(s(item.name.as_ref()));
        if let Some(login) = &item.login {
            d.add(FieldKind::Username, s(login.username.as_ref()));
            d.add(FieldKind::Password, s(login.password.as_ref()));
            let mut uris = login.uris.iter().flatten().filter_map(|u| u.uri.as_ref());
            if let Some(first) = uris.next() {
                d.add(FieldKind::Url, first);
            }
            for other in uris {
                d.custom("Website", other, false);
            }
            d.add(FieldKind::TotpSecret, s(login.totp.as_ref()));
        }
        if let Some(card) = &item.card {
            d.add(FieldKind::CardholderName, s(card.cardholder_name.as_ref()));
            d.add(FieldKind::CardNumber, s(card.number.as_ref()));
            let (month, year) = (s(card.exp_month.as_ref()), s(card.exp_year.as_ref()));
            if !month.is_empty() || !year.is_empty() {
                let year = year.get(year.len().saturating_sub(2)..).unwrap_or(year);
                d.add(FieldKind::CardExpiry, &format!("{month:0>2}/{year}"));
            }
            d.add(FieldKind::CardSecurityCode, s(card.code.as_ref()));
            d.custom("Brand", s(card.brand.as_ref()), false);
        }
        if let Some(id) = &item.identity {
            let name: Vec<&str> = [&id.title, &id.first_name, &id.middle_name, &id.last_name]
                .into_iter()
                .map(|p| s(p.as_ref()))
                .filter(|p| !p.is_empty())
                .collect();
            d.custom("Name", &name.join(" "), false);
            let address: Vec<&str> = [
                &id.address1,
                &id.address2,
                &id.address3,
                &id.city,
                &id.state,
                &id.postal_code,
                &id.country,
            ]
            .into_iter()
            .map(|p| s(p.as_ref()))
            .filter(|p| !p.is_empty())
            .collect();
            d.custom("Address", &address.join(", "), false);
            for (label, value, concealed) in [
                ("Company", &id.company, false),
                ("Email", &id.email, false),
                ("Phone", &id.phone, false),
                ("Username", &id.username, false),
                ("Social Security number", &id.ssn, true),
                ("Passport number", &id.passport_number, true),
                ("Licence number", &id.license_number, true),
            ] {
                d.custom(label, s(value.as_ref()), concealed);
            }
        }
        if let Some(key) = &item.ssh_key {
            d.custom("Private key", s(key.private_key.as_ref()), true);
            d.custom("Public key", s(key.public_key.as_ref()), false);
            d.custom("Fingerprint", s(key.key_fingerprint.as_ref()), false);
        }
        for field in item.fields.iter().flatten() {
            // Types: 0 text, 1 hidden, 2 a checkbox, 3 linked to another field.
            if field.kind == Some(3) {
                continue;
            }
            d.custom(
                s(field.name.as_ref()),
                s(field.value.as_ref()),
                field.kind == Some(1),
            );
        }
        d.add(FieldKind::Notes, s(item.notes.as_ref()));
        for old in item.password_history.iter().flatten() {
            let at = old.last_used_date.as_deref().and_then(iso_ms).unwrap_or(0);
            d.old_password(at, s(old.password.as_ref()));
        }
        if let Some(folder) = item.folder_id.as_ref().and_then(|f| folders.get(f)) {
            // Bitwarden writes nested folders as "Parent/Child".
            d.tag(folder);
        }
        d.favorite(item.favorite);
        d.archived(item.archived_date.is_some());
        d.times(
            item.creation_date.as_deref().and_then(iso_ms),
            item.revision_date.as_deref().and_then(iso_ms),
        );
        out.push(d)?;
    }
    out.finish()
}

// ---------------------------------------------------------------------------
// 1Password .1pux

/// Whether `bytes` are a ZIP archive, as `.1pux` files are.
#[must_use]
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

fn le16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(
        *b.get(at..)?.first_chunk()?,
    )))
}

fn le32(b: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(*b.get(at..)?.first_chunk()?)).ok()
}

/// Reads the file `name` out of a ZIP archive, if it is there, stored or
/// deflated, and no larger than `max` bytes.
fn zip_entry(zip: &[u8], name: &str, max: u64) -> Result<Option<Zeroizing<Vec<u8>>>, AppError> {
    const BAD: AppError = AppError::ImportUnreadable;
    // The end of central directory record is in the last 64 KiB.
    let search_from = zip.len().saturating_sub(65_557);
    let tail = zip.get(search_from..).ok_or(BAD)?;
    let end = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .and_then(|i| i.checked_add(search_from))
        .ok_or(BAD)?;
    let count = le16(zip, end.saturating_add(10)).ok_or(BAD)?;
    let mut at = le32(zip, end.saturating_add(16)).ok_or(BAD)?;
    for _ in 0..count {
        if zip.get(at..at.saturating_add(4)) != Some(b"PK\x01\x02") {
            return Err(BAD);
        }
        let method = le16(zip, at.saturating_add(10)).ok_or(BAD)?;
        let packed = le32(zip, at.saturating_add(20)).ok_or(BAD)?;
        let size = le32(zip, at.saturating_add(24)).ok_or(BAD)?;
        let name_len = le16(zip, at.saturating_add(28)).ok_or(BAD)?;
        let extra_len = le16(zip, at.saturating_add(30)).ok_or(BAD)?;
        let comment_len = le16(zip, at.saturating_add(32)).ok_or(BAD)?;
        let local = le32(zip, at.saturating_add(42)).ok_or(BAD)?;
        let entry_name = zip
            .get(at.saturating_add(46)..at.saturating_add(46).saturating_add(name_len))
            .ok_or(BAD)?;
        at = at
            .saturating_add(46)
            .saturating_add(name_len)
            .saturating_add(extra_len)
            .saturating_add(comment_len);
        if entry_name != name.as_bytes() {
            continue;
        }
        if u64::try_from(size).unwrap_or(u64::MAX) > max {
            return Err(AppError::ImportTooLarge);
        }
        if zip.get(local..local.saturating_add(4)) != Some(b"PK\x03\x04") {
            return Err(BAD);
        }
        let start = local
            .saturating_add(30)
            .saturating_add(le16(zip, local.saturating_add(26)).ok_or(BAD)?)
            .saturating_add(le16(zip, local.saturating_add(28)).ok_or(BAD)?);
        let data = zip.get(start..start.saturating_add(packed)).ok_or(BAD)?;
        let mut out = Zeroizing::new(Vec::with_capacity(size.min(1 << 24)));
        match method {
            0 => out.extend_from_slice(data),
            8 => {
                flate2::read::DeflateDecoder::new(data)
                    .take(max.saturating_add(1))
                    .read_to_end(&mut out)
                    .map_err(|_| BAD)?;
            }
            _ => return Err(BAD),
        }
        if u64::try_from(out.len()).unwrap_or(u64::MAX) > max {
            return Err(AppError::ImportTooLarge);
        }
        return Ok(Some(out));
    }
    Ok(None)
}

#[derive(Deserialize)]
struct OpExport {
    accounts: Vec<OpAccount>,
}

#[derive(Deserialize)]
struct OpAccount {
    #[serde(default)]
    vaults: Vec<OpVault>,
}

#[derive(Deserialize)]
struct OpVault {
    attrs: Option<OpVaultAttrs>,
    #[serde(default)]
    items: Vec<OpItem>,
}

#[derive(Deserialize)]
struct OpVaultAttrs {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpItem {
    #[serde(default)]
    fav_index: i64,
    created_at: Option<u64>,
    updated_at: Option<u64>,
    #[serde(default)]
    state: String,
    #[serde(default)]
    category_uuid: String,
    details: Option<OpDetails>,
    overview: Option<OpOverview>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpDetails {
    #[serde(default)]
    login_fields: Vec<OpLoginField>,
    notes_plain: Option<Text>,
    #[serde(default)]
    sections: Vec<OpSection>,
    #[serde(default)]
    password_history: Vec<OpHistory>,
    password: Option<Text>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpLoginField {
    value: Option<Text>,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    field_type: String,
}

#[derive(Deserialize)]
struct OpSection {
    #[serde(default)]
    fields: Vec<OpField>,
}

#[derive(Deserialize)]
struct OpField {
    #[serde(default)]
    title: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    value: BTreeMap<String, OpValue>,
}

/// A field value: an object with one key naming its kind.
#[derive(Deserialize)]
#[serde(untagged)]
enum OpValue {
    Text(Text),
    Number(i64),
    Email { email_address: Text },
    Other(IgnoredAny),
}

#[derive(Deserialize)]
struct OpHistory {
    value: Option<Text>,
    time: Option<u64>,
}

#[derive(Deserialize)]
struct OpOverview {
    title: Option<String>,
    url: Option<String>,
    #[serde(default)]
    urls: Vec<OpUrl>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct OpUrl {
    url: Option<String>,
}

fn seconds_ms(seconds: Option<u64>) -> Option<u64> {
    seconds.and_then(|s| s.checked_mul(1000))
}

/// Reads one section field of a 1Password item into `d`.
fn op_field(d: &mut Draft, card: bool, field: &OpField) {
    let label = if field.title.trim().is_empty() {
        field.id.as_str()
    } else {
        field.title.as_str()
    };
    for (kind, value) in &field.value {
        match (kind.as_str(), value) {
            ("totp", OpValue::Text(v)) => {
                if d.has(FieldKind::TotpSecret) {
                    d.custom(label, v, true);
                } else {
                    d.add(FieldKind::TotpSecret, v);
                }
            }
            ("concealed", OpValue::Text(v)) if card && field.id == "cvv" => {
                d.add(FieldKind::CardSecurityCode, v);
            }
            ("concealed", OpValue::Text(v)) => d.custom(label, v, true),
            ("creditCardNumber", OpValue::Text(v)) => d.add(FieldKind::CardNumber, v),
            ("monthYear", OpValue::Number(n)) if *n > 0 => {
                // Written as YYYYMM.
                let (year, month) = (n / 100, n % 100);
                let text = format!("{month:02}/{:02}", year % 100);
                if card && !d.has(FieldKind::CardExpiry) {
                    d.add(FieldKind::CardExpiry, &text);
                } else {
                    d.custom(label, &text, false);
                }
            }
            ("date", OpValue::Number(n)) if *n > 0 => {
                let ms = u64::try_from(*n).ok().and_then(|s| s.checked_mul(1000));
                if let Some(ms) = ms {
                    d.custom(label, &crate::health::date_of(ms), false);
                }
            }
            ("string", OpValue::Text(v)) if card && field.id == "cardholder" => {
                d.add(FieldKind::CardholderName, v);
            }
            ("email", OpValue::Email { email_address }) => d.custom(label, email_address, false),
            (_, OpValue::Text(v)) => d.custom(label, v, false),
            _ => {}
        }
    }
}

/// Reads a 1Password `.1pux` export.
///
/// # Errors
///
/// Returns [`AppError::ImportUnreadable`] or [`AppError::ImportTooLarge`].
pub fn one_password(bytes: &[u8], now_ms: u64) -> Result<Parsed, AppError> {
    let data =
        zip_entry(bytes, "export.data", MAX_INNER_BYTES)?.ok_or(AppError::ImportUnreadable)?;
    let export: OpExport = serde_json::from_slice(&data).map_err(|_| AppError::ImportUnreadable)?;
    let vault_count = export
        .accounts
        .iter()
        .map(|a| a.vaults.len())
        .sum::<usize>();
    let mut out = Collected::new("1Password", now_ms);
    for vault in export.accounts.iter().flat_map(|a| &a.vaults) {
        let vault_name = vault.attrs.as_ref().and_then(|a| a.name.as_deref());
        for item in &vault.items {
            if item.state == "deleted" {
                out.skip();
                continue;
            }
            let category = item.category_uuid.as_str();
            let card = category == "002";
            let mut d = Draft::new(match category {
                "001" | "005" => ItemType::Login,
                "002" => ItemType::Card,
                "004" => ItemType::Identity,
                "112" => ItemType::ApiCredential,
                _ => ItemType::SecureNote,
            });
            if let Some(o) = &item.overview {
                d.title(o.title.as_deref().unwrap_or_default());
                let mut urls = o
                    .url
                    .iter()
                    .chain(o.urls.iter().filter_map(|u| u.url.as_ref()))
                    .map(String::as_str)
                    .filter(|u| !u.trim().is_empty())
                    .collect::<Vec<_>>();
                urls.dedup();
                if let Some((first, rest)) = urls.split_first() {
                    d.add(FieldKind::Url, first);
                    for other in rest {
                        d.custom("Website", other, false);
                    }
                }
                for tag in &o.tags {
                    d.tag(tag);
                }
            }
            if let Some(details) = &item.details {
                for f in &details.login_fields {
                    let value = s(f.value.as_ref());
                    match f.designation.as_str() {
                        "username" if !d.has(FieldKind::Username) => {
                            d.add(FieldKind::Username, value);
                        }
                        "password" if !d.has(FieldKind::Password) => {
                            d.add(FieldKind::Password, value);
                        }
                        // Other form fields, such as a remembered checkbox.
                        _ if f.field_type == "P" => d.custom(&f.name, value, true),
                        _ if matches!(f.field_type.as_str(), "T" | "E" | "N" | "U") => {
                            d.custom(&f.name, value, false);
                        }
                        _ => {}
                    }
                }
                if !d.has(FieldKind::Password) {
                    d.add(FieldKind::Password, s(details.password.as_ref()));
                }
                for section in &details.sections {
                    for field in &section.fields {
                        op_field(&mut d, card, field);
                    }
                }
                d.add(FieldKind::Notes, s(details.notes_plain.as_ref()));
                for old in &details.password_history {
                    d.old_password(seconds_ms(old.time).unwrap_or(0), s(old.value.as_ref()));
                }
            }
            if vault_count > 1
                && let Some(name) = vault_name
            {
                d.tag(name);
            }
            d.favorite(item.fav_index > 0);
            d.archived(item.state == "archived");
            d.times(seconds_ms(item.created_at), seconds_ms(item.updated_at));
            out.push(d)?;
        }
    }
    out.finish()
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_761_600_000;

    fn title(item: &Item) -> &str {
        item.fields
            .iter()
            .find(|f| f.kind == FieldKind::Title)
            .map_or("", |f| f.value.as_str())
    }

    #[test]
    fn times_are_read_in_utc() {
        assert_eq!(iso_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_ms("2027-01-01T00:00:00.000Z"), Some(NOW));
        assert_eq!(iso_ms("2027-01-01T00:00:01Z"), Some(NOW + 1000));
        assert_eq!(iso_ms("2027-01-01"), Some(NOW));
        assert_eq!(iso_ms("2027-02-30T00:00:00Z"), None);
        assert_eq!(iso_ms("2027-01-01T25:00:00Z"), None);
        assert_eq!(iso_ms("2027-01-01T00:00:00+05:30"), None);
    }

    #[test]
    fn bitwarden_keeps_everything_it_can() {
        let file = br#"{
          "encrypted": false,
          "folders": [{"id": "f1", "name": "Banking"}],
          "items": [
            {"type": 1, "name": "HDFC", "favorite": true, "folderId": "f1",
             "notes": "Branch: Koramangala",
             "login": {"username": "arivera", "password": "new-pass-1",
                       "totp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
                       "uris": [{"uri": "https://netbanking.hdfcbank.com"}, {"uri": "https://hdfc.bank.in"}]},
             "fields": [{"name": "PIN", "value": "4321", "type": 1},
                        {"name": "Branch code", "value": "0042", "type": 0},
                        {"name": "Linked", "value": null, "type": 3}],
             "passwordHistory": [{"lastUsedDate": "2026-01-01T00:00:00.000Z", "password": "old-pass-0"}],
             "creationDate": "2025-01-01T00:00:00.000Z", "revisionDate": "2026-02-01T00:00:00.000Z"},
            {"type": 3, "name": "Visa", "card": {"cardholderName": "A Rivera", "number": "4111111111111111",
             "expMonth": "8", "expYear": "2029", "code": "123", "brand": "Visa"}},
            {"type": 2, "name": "Wi-Fi", "notes": "hunter2", "secureNote": {"type": 0}},
            {"type": 4, "name": "Me", "identity": {"firstName": "Alex", "lastName": "Rivera",
             "city": "Bengaluru", "country": "IN", "passportNumber": "Z1234567"}},
            {"type": 1, "name": "Gone", "deletedDate": "2026-01-01T00:00:00.000Z",
             "login": {"password": "x"}},
            {"type": 1, "name": "Old site", "archivedDate": "2026-01-01T00:00:00.000Z",
             "login": {"password": "y"}}
          ]
        }"#;
        assert!(is_bitwarden(file));
        let parsed = bitwarden(file, NOW).unwrap();
        let items = &parsed.items;
        assert_eq!(items.len(), 5);
        assert_eq!(parsed.preview.skipped, 1);
        assert_eq!(parsed.preview.source, "Bitwarden");

        let hdfc = &items[0];
        assert_eq!(title(hdfc), "HDFC");
        assert!(hdfc.is_favorite());
        assert_eq!(hdfc.tags(), vec!["Banking"]);
        assert_eq!(hdfc.password_history().len(), 1);
        assert_eq!(hdfc.password_history()[0].1, "old-pass-0");
        let kinds: Vec<FieldKind> = hdfc.fields.iter().map(|f| f.kind).collect();
        assert!(kinds.contains(&FieldKind::TotpSecret));
        let pin = hdfc.fields.iter().find(|f| f.label == "PIN").unwrap();
        assert_eq!(pin.kind, FieldKind::CustomConcealed);
        assert!(
            hdfc.fields
                .iter()
                .any(|f| f.label == "Website" && f.value.as_str() == "https://hdfc.bank.in")
        );
        assert!(!hdfc.fields.iter().any(|f| f.label == "Linked"));
        assert_eq!(hdfc.created_ms, iso_ms("2025-01-01T00:00:00Z").unwrap());

        let visa = &items[1];
        assert_eq!(visa.item_type, ItemType::Card);
        let expiry = visa
            .fields
            .iter()
            .find(|f| f.kind == FieldKind::CardExpiry)
            .unwrap();
        assert_eq!(expiry.value.as_str(), "08/29");

        assert_eq!(items[2].item_type, ItemType::SecureNote);
        let me = &items[3];
        assert_eq!(me.item_type, ItemType::Identity);
        assert!(
            me.fields
                .iter()
                .any(|f| f.label == "Name" && f.value.as_str() == "Alex Rivera")
        );
        let passport = me
            .fields
            .iter()
            .find(|f| f.label == "Passport number")
            .unwrap();
        assert_eq!(passport.kind, FieldKind::CustomConcealed);

        assert!(!items[4].is_active());
        assert!(items[4].archived_ms().is_some());
    }

    #[test]
    fn password_protected_bitwarden_exports_are_refused() {
        let file = br#"{"encrypted": true, "passwordProtected": true, "salt": "x", "data": "y"}"#;
        assert!(is_bitwarden(file));
        assert!(matches!(
            bitwarden(file, NOW),
            Err(AppError::ImportPasswordProtected)
        ));
    }

    /// A ZIP archive holding `files`, stored or deflated.
    fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        use std::io::Write;
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in files {
            let packed = if *deflate {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 8]);
            central.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let start = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn one_password_exports_are_read_from_their_archive() {
        let data = br#"{"accounts": [{"attrs": {}, "vaults": [
          {"attrs": {"name": "Private"}, "items": [
            {"uuid": "a", "favIndex": 1, "createdAt": 1700000000, "updatedAt": 1700000500,
             "state": "active", "categoryUuid": "001",
             "details": {"loginFields": [
                 {"value": "arivera", "name": "username", "fieldType": "T", "designation": "username"},
                 {"value": "s3cret!", "name": "password", "fieldType": "P", "designation": "password"}],
               "notesPlain": "hello",
               "sections": [{"title": "", "fields": [
                 {"title": "one-time password", "id": "TOTP_x", "value": {"totp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP"}},
                 {"title": "recovery code", "id": "x", "value": {"concealed": "ABCD-EFGH"}},
                 {"title": "email", "id": "y", "value": {"email": {"email_address": "a@b.c", "provider": null}}}]}],
               "passwordHistory": [{"value": "older", "time": 1690000000}]},
             "overview": {"title": "GitHub", "url": "https://github.com", "urls": [{"url": "https://github.com"}], "tags": ["Work"]}},
            {"uuid": "b", "favIndex": 0, "state": "archived", "categoryUuid": "002",
             "details": {"sections": [{"title": "", "fields": [
                 {"title": "cardholder name", "id": "cardholder", "value": {"string": "A Rivera"}},
                 {"title": "number", "id": "ccnum", "value": {"creditCardNumber": "4111111111111111"}},
                 {"title": "verification number", "id": "cvv", "value": {"concealed": "123"}},
                 {"title": "expiry date", "id": "expiry", "value": {"monthYear": 202908}}]}]},
             "overview": {"title": "Visa"}}
          ]},
          {"attrs": {"name": "Shared"}, "items": [
            {"uuid": "c", "state": "active", "categoryUuid": "003",
             "details": {"notesPlain": "door code 1234"}, "overview": {"title": "Door"}}
          ]}
        ]}]}"#;
        for deflate in [false, true] {
            let file = zip(&[
                ("export.attributes", b"{}", false),
                ("export.data", data, deflate),
            ]);
            assert!(is_zip(&file));
            let parsed = one_password(&file, NOW).unwrap();
            assert_eq!(parsed.preview.source, "1Password");
            let items = &parsed.items;
            assert_eq!(items.len(), 3);
            let gh = &items[0];
            assert_eq!(title(gh), "GitHub");
            assert!(gh.is_favorite());
            // Two vaults: each item is tagged with its vault too.
            assert_eq!(gh.tags(), vec!["Work", "Private"]);
            assert!(gh.fields.iter().any(|f| f.kind == FieldKind::TotpSecret));
            assert!(
                gh.fields.iter().any(
                    |f| f.kind == FieldKind::CustomConcealed && f.value.as_str() == "ABCD-EFGH"
                )
            );
            assert!(
                gh.fields
                    .iter()
                    .any(|f| f.label == "email" && f.value.as_str() == "a@b.c")
            );
            assert_eq!(gh.password_history()[0].1, "older");
            assert_eq!(gh.created_ms, 1_700_000_000_000);
            let visa = &items[1];
            assert_eq!(visa.item_type, ItemType::Card);
            assert!(visa.archived_ms().is_some());
            let get = |k| {
                visa.fields
                    .iter()
                    .find(|f| f.kind == k)
                    .map(|f| f.value.to_string())
            };
            assert_eq!(get(FieldKind::CardExpiry).as_deref(), Some("08/29"));
            assert_eq!(get(FieldKind::CardSecurityCode).as_deref(), Some("123"));
            assert_eq!(get(FieldKind::CardholderName).as_deref(), Some("A Rivera"));
            assert_eq!(items[2].item_type, ItemType::SecureNote);
        }
        // An archive without the export is not one.
        let other = zip(&[("hello.txt", b"hi", false)]);
        assert!(one_password(&other, NOW).is_err());
    }
}
