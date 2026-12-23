//! Vault items: content encoding, padding and encrypted envelopes
//! (spec section 6).

use zeroize::{Zeroize, Zeroizing};

use crate::aead::{self, NONCE_LEN, TAG_LEN};
use crate::error::{Error, Result};
use crate::key::{KEY_LEN, SymmetricKey};
use crate::random;

/// Length of vault and item IDs in bytes.
pub const ID_LEN: usize = 16;

/// Maximum number of fields in an item.
pub const MAX_FIELDS: usize = 256;

/// Maximum length of a field label in bytes.
pub const MAX_LABEL_BYTES: usize = 256;

/// Maximum length of a field value in bytes.
pub const MAX_VALUE_BYTES: usize = 16_384;

/// Padding buckets for encrypted content, in bytes.
pub const PADDING_BUCKETS: [usize; 8] = [256, 512, 1024, 2048, 4096, 8192, 16_384, 32_768];

/// Smallest possible envelope, in bytes.
pub const MIN_ENVELOPE_LEN: usize = 410;

/// Largest possible envelope, in bytes.
pub const MAX_ENVELOPE_LEN: usize = 32_922;

const FORMAT_VERSION: u16 = 1;
/// The newest content schema this version reads and writes (spec 6.3).
/// Items are written in the oldest schema that has all their field kinds,
/// so older apps keep reading those that use nothing newer.
const SCHEMA_VERSION: u8 = 3;
const HEADER_LEN: usize = 42;
const WRAPPED_KEY_LEN: usize = 72;
const LABEL_ITEM_KEY: &[u8] = b"BlackBoxus v1 item-key";
const LABEL_ITEM: &[u8] = b"BlackBoxus v1 item";

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; ID_LEN]);

        impl $name {
            /// Generates a new random ID.
            ///
            /// # Errors
            ///
            /// Returns [`Error::RandomUnavailable`] if the generator fails.
            pub fn generate() -> Result<Self> {
                random::bytes().map(Self)
            }

            /// Wraps ID bytes.
            #[must_use]
            pub const fn from_bytes(bytes: [u8; ID_LEN]) -> Self {
                Self(bytes)
            }

            /// The ID bytes.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; ID_LEN] {
                &self.0
            }
        }
    };
}

id_type!(
    /// Identifies a vault. Not secret.
    VaultId
);
id_type!(
    /// Identifies an item within a vault. Not secret.
    ItemId
);

/// The kind of item (spec section 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ItemType {
    /// A website or app login.
    Login,
    /// A free-form secure note.
    SecureNote,
    /// A payment card.
    Card,
    /// Personal identity details.
    Identity,
    /// An API key or other credential.
    ApiCredential,
    /// The vault's own details: its name in the title, and an optional
    /// description in the notes. Stored only under [`VAULT_DETAILS_ITEM`];
    /// clients do not list it as an item.
    VaultDetails,
}

/// The reserved item ID of a vault's details (spec section 6.3). Item IDs
/// are otherwise random, so no ordinary item has it.
pub const VAULT_DETAILS_ITEM: ItemId = ItemId::from_bytes([0; ID_LEN]);

impl ItemType {
    const fn code(self) -> u8 {
        match self {
            Self::Login => 1,
            Self::SecureNote => 2,
            Self::Card => 3,
            Self::Identity => 4,
            Self::ApiCredential => 5,
            Self::VaultDetails => 6,
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Login),
            2 => Some(Self::SecureNote),
            3 => Some(Self::Card),
            4 => Some(Self::Identity),
            5 => Some(Self::ApiCredential),
            6 => Some(Self::VaultDetails),
            _ => None,
        }
    }
}

/// The kind of a field (spec section 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldKind {
    /// The item's title.
    Title,
    /// A username or email used to sign in.
    Username,
    /// A password.
    Password,
    /// A website address.
    Url,
    /// Free-form notes.
    Notes,
    /// A TOTP secret for one-time codes.
    TotpSecret,
    /// The name on a payment card.
    CardholderName,
    /// A payment card number.
    CardNumber,
    /// A payment card expiry date.
    CardExpiry,
    /// A payment card security code.
    CardSecurityCode,
    /// User-defined text.
    CustomText,
    /// User-defined text hidden by default.
    CustomConcealed,

    // Schema 2 (spec section 6.3).
    /// A password this login used before. The label is when it was
    /// replaced, Unix milliseconds as decimal digits.
    PasswordHistory,
    /// Marks the item as a favourite. The value is `1`.
    Favorite,
    /// A tag, used like a folder. One field per tag.
    Tag,
    /// The item is in the trash, since this time (Unix milliseconds).
    Trashed,
    /// The item is archived (hidden from lists and autofill), since this
    /// time (Unix milliseconds).
    Archived,
    /// When the password should be changed, as `YYYY-MM-DD`.
    Expires,
    /// An attached file: a JSON description with its ID, name, size and
    /// key. The file itself is stored and encrypted separately.
    Attachment,
    /// A passkey's relying party, such as `github.com`.
    PasskeyRpId,
    /// A passkey's credential ID, base64url.
    PasskeyCredentialId,
    /// The relying party's user handle for a passkey, base64url.
    PasskeyUserHandle,
    /// The account name a passkey was made for.
    PasskeyUserName,
    /// The name shown for a passkey's account.
    PasskeyUserDisplayName,
    /// A passkey's private key: PKCS#8, base64url.
    PasskeyPrivateKey,
    /// A passkey's COSE algorithm, as decimal digits (`-7` or `-8`).
    PasskeyAlgorithm,

    // Schema 3 (spec section 6.3).
    /// What another field held before it was changed or removed. The label
    /// is when, Unix milliseconds, a space, and the field's kind code; the
    /// value is the field's own label, a line break, and what it held.
    FieldHistory,
}

impl FieldKind {
    const fn code(self) -> u8 {
        match self {
            Self::Title => 1,
            Self::Username => 2,
            Self::Password => 3,
            Self::Url => 4,
            Self::Notes => 5,
            Self::TotpSecret => 6,
            Self::CardholderName => 7,
            Self::CardNumber => 8,
            Self::CardExpiry => 9,
            Self::CardSecurityCode => 10,
            Self::CustomText => 11,
            Self::CustomConcealed => 12,
            Self::PasswordHistory => 13,
            Self::Favorite => 14,
            Self::Tag => 15,
            Self::Trashed => 16,
            Self::Archived => 17,
            Self::Expires => 18,
            Self::Attachment => 19,
            Self::PasskeyRpId => 20,
            Self::PasskeyCredentialId => 21,
            Self::PasskeyUserHandle => 22,
            Self::PasskeyUserName => 23,
            Self::PasskeyUserDisplayName => 24,
            Self::PasskeyPrivateKey => 25,
            Self::PasskeyAlgorithm => 26,
            Self::FieldHistory => 27,
        }
    }

    /// The first schema version with this kind.
    const fn schema(self) -> u8 {
        match self.code() {
            0..=12 => 1,
            13..=26 => 2,
            _ => 3,
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Title),
            2 => Some(Self::Username),
            3 => Some(Self::Password),
            4 => Some(Self::Url),
            5 => Some(Self::Notes),
            6 => Some(Self::TotpSecret),
            7 => Some(Self::CardholderName),
            8 => Some(Self::CardNumber),
            9 => Some(Self::CardExpiry),
            10 => Some(Self::CardSecurityCode),
            11 => Some(Self::CustomText),
            12 => Some(Self::CustomConcealed),
            13 => Some(Self::PasswordHistory),
            14 => Some(Self::Favorite),
            15 => Some(Self::Tag),
            16 => Some(Self::Trashed),
            17 => Some(Self::Archived),
            18 => Some(Self::Expires),
            19 => Some(Self::Attachment),
            20 => Some(Self::PasskeyRpId),
            21 => Some(Self::PasskeyCredentialId),
            22 => Some(Self::PasskeyUserHandle),
            23 => Some(Self::PasskeyUserName),
            24 => Some(Self::PasskeyUserDisplayName),
            25 => Some(Self::PasskeyPrivateKey),
            26 => Some(Self::PasskeyAlgorithm),
            27 => Some(Self::FieldHistory),
            _ => None,
        }
    }

    /// Whether clients should hide this field's value until revealed.
    #[must_use]
    pub const fn is_concealed(self) -> bool {
        matches!(
            self,
            Self::Password
                | Self::TotpSecret
                | Self::CardNumber
                | Self::CardSecurityCode
                | Self::CustomConcealed
                | Self::PasswordHistory
                | Self::PasskeyPrivateKey
                | Self::FieldHistory
        )
    }
}

/// One field of an item. The value is erased on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct Field {
    /// The field's kind.
    pub kind: FieldKind,
    /// An optional label, usually empty.
    pub label: String,
    /// The field's value.
    pub value: Zeroizing<String>,
}

impl Field {
    /// Creates a field with no label.
    #[must_use]
    pub fn new(kind: FieldKind, value: &str) -> Self {
        Self {
            kind,
            label: String::new(),
            value: Zeroizing::new(value.to_owned()),
        }
    }

    /// Creates a field with a label.
    #[must_use]
    pub fn labelled(kind: FieldKind, label: &str, value: &str) -> Self {
        Self {
            kind,
            label: label.to_owned(),
            value: Zeroizing::new(value.to_owned()),
        }
    }
}

impl core::fmt::Debug for Field {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Field")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .field("value", &"<redacted>")
            .finish()
    }
}

/// A decrypted vault item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The item's type.
    pub item_type: ItemType,
    /// Creation time, Unix milliseconds.
    pub created_ms: u64,
    /// Last modification time, Unix milliseconds.
    pub modified_ms: u64,
    /// Fields in display order.
    pub fields: Vec<Field>,
}

impl Item {
    /// Encodes the content (spec section 6.3), without padding.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ItemTooLarge`] if a limit is exceeded.
    pub fn encode(&self) -> Result<Zeroizing<Vec<u8>>> {
        if self.fields.len() > MAX_FIELDS {
            return Err(Error::ItemTooLarge);
        }
        let mut out = Zeroizing::new(Vec::with_capacity(PADDING_BUCKETS[0]));
        out.push(self.schema());
        out.push(self.item_type.code());
        out.extend_from_slice(&self.created_ms.to_be_bytes());
        out.extend_from_slice(&self.modified_ms.to_be_bytes());
        let count = u16::try_from(self.fields.len()).map_err(|_| Error::ItemTooLarge)?;
        out.extend_from_slice(&count.to_be_bytes());
        for field in &self.fields {
            if field.label.len() > MAX_LABEL_BYTES || field.value.len() > MAX_VALUE_BYTES {
                return Err(Error::ItemTooLarge);
            }
            let label_len = u16::try_from(field.label.len()).map_err(|_| Error::ItemTooLarge)?;
            let value_len = u32::try_from(field.value.len()).map_err(|_| Error::ItemTooLarge)?;
            out.push(field.kind.code());
            out.extend_from_slice(&label_len.to_be_bytes());
            out.extend_from_slice(field.label.as_bytes());
            out.extend_from_slice(&value_len.to_be_bytes());
            out.extend_from_slice(field.value.as_bytes());
        }
        Ok(out)
    }

    /// The schema version this item needs: the oldest that has all its
    /// field kinds, so older apps can still read items that don't use
    /// anything newer.
    #[must_use]
    pub fn schema(&self) -> u8 {
        self.fields
            .iter()
            .map(|f| f.kind.schema())
            .max()
            .unwrap_or(1)
    }

    /// Parses content produced by [`Item::encode`]. Strict: unknown codes,
    /// over-limit lengths, invalid UTF-8 and trailing bytes are rejected.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader(bytes);
        let version = r.u8()?;
        if version > SCHEMA_VERSION {
            // Authentic (it decrypted), just newer: callers keep it as it
            // is instead of treating the whole vault as unreadable.
            return Err(Error::NewerItemFormat);
        }
        if version == 0 {
            return Err(Error::MalformedMessage);
        }
        let item_type = ItemType::from_code(r.u8()?).ok_or(Error::MalformedMessage)?;
        let created_ms = r.u64()?;
        let modified_ms = r.u64()?;
        let count = usize::from(r.u16()?);
        if count > MAX_FIELDS {
            return Err(Error::MalformedMessage);
        }
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let kind = FieldKind::from_code(r.u8()?)
                // A kind newer than the item's own schema is damage.
                .filter(|k| k.schema() <= version)
                .ok_or(Error::MalformedMessage)?;
            let label_len = usize::from(r.u16()?);
            if label_len > MAX_LABEL_BYTES {
                return Err(Error::MalformedMessage);
            }
            let label = core::str::from_utf8(r.take(label_len)?)
                .map_err(|_| Error::MalformedMessage)?
                .to_owned();
            let value_len = usize::try_from(r.u32()?).map_err(|_| Error::MalformedMessage)?;
            if value_len > MAX_VALUE_BYTES {
                return Err(Error::MalformedMessage);
            }
            let value =
                core::str::from_utf8(r.take(value_len)?).map_err(|_| Error::MalformedMessage)?;
            fields.push(Field {
                kind,
                label,
                value: Zeroizing::new(value.to_owned()),
            });
        }
        if !r.0.is_empty() {
            return Err(Error::MalformedMessage);
        }
        Ok(Self {
            item_type,
            created_ms,
            modified_ms,
            fields,
        })
    }
}

/// Whether `text` is a real calendar date written `YYYY-MM-DD`, between
/// the years 1970 and 9999.
#[must_use]
pub fn is_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let number = |part: &str, len: usize| -> Option<u32> {
        (part.len() == len && part.bytes().all(|c| c.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    let (Some(year), Some(month), Some(day)) = (number(y, 4), number(m, 2), number(d, 2)) else {
        return false;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year >= 1970 && (1..=days).contains(&day)
}

/// Most old passwords kept per login.
pub const MAX_PASSWORD_HISTORY: usize = 10;

/// Most earlier values of other fields kept per item.
pub const MAX_FIELD_HISTORY: usize = 30;

/// Most bytes those earlier values may take together, so a history never
/// crowds out the item itself.
pub const MAX_FIELD_HISTORY_BYTES: usize = 8192;

/// What a field of an item held before it was changed or removed.
#[derive(Clone, PartialEq, Eq)]
pub struct OldValue {
    /// When it was replaced, Unix milliseconds.
    pub at_ms: u64,
    /// The field, as it was.
    pub field: Field,
}

/// Longest tag, in bytes.
pub const MAX_TAG_BYTES: usize = 64;

/// How long an item stays in the trash before it is deleted for good.
pub const TRASH_KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The everyday details of an item kept in its fields (schema 2): the
/// trash, favourites, tags, archive and password history. Shared by every
/// app so they all read and change them the same way.
impl Item {
    fn first_value(&self, kind: FieldKind) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.kind == kind)
            .map(|f| f.value.as_str())
    }

    fn remove_kind(&mut self, kind: FieldKind) {
        self.fields.retain(|f| f.kind != kind);
    }

    fn set_time(&mut self, kind: FieldKind, at_ms: Option<u64>) {
        self.remove_kind(kind);
        if let Some(at) = at_ms {
            self.fields.push(Field::new(kind, &at.to_string()));
        }
    }

    /// When the item was moved to the trash, if it is there.
    #[must_use]
    pub fn trashed_ms(&self) -> Option<u64> {
        self.first_value(FieldKind::Trashed)
            .and_then(|v| v.parse().ok())
    }

    /// Moves the item to the trash (`Some(now)`) or out of it (`None`).
    pub fn set_trashed(&mut self, at_ms: Option<u64>) {
        self.set_time(FieldKind::Trashed, at_ms);
    }

    /// Whether the item has been in the trash long enough to be deleted
    /// for good, at `now_ms`.
    #[must_use]
    pub fn trash_expired(&self, now_ms: u64) -> bool {
        self.trashed_ms()
            .is_some_and(|at| now_ms.saturating_sub(at) >= TRASH_KEEP_MS)
    }

    /// When the item was archived, if it is.
    #[must_use]
    pub fn archived_ms(&self) -> Option<u64> {
        self.first_value(FieldKind::Archived)
            .and_then(|v| v.parse().ok())
    }

    /// Archives the item (`Some(now)`) or brings it back (`None`).
    pub fn set_archived(&mut self, at_ms: Option<u64>) {
        self.set_time(FieldKind::Archived, at_ms);
    }

    /// Whether the item is listed and offered for autofill: not in the
    /// trash and not archived.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.trashed_ms().is_none() && self.archived_ms().is_none()
    }

    /// When the password should be changed by, as `YYYY-MM-DD`, if set.
    /// A value that isn't a real date is ignored.
    #[must_use]
    pub fn expires(&self) -> Option<&str> {
        self.first_value(FieldKind::Expires).filter(|d| is_date(d))
    }

    /// Sets when the password should be changed by (`YYYY-MM-DD`), or
    /// clears it. Returns `false`, changing nothing, for anything that
    /// isn't a real date.
    pub fn set_expires(&mut self, date: Option<&str>) -> bool {
        if date.is_some_and(|d| !is_date(d)) {
            return false;
        }
        self.remove_kind(FieldKind::Expires);
        if let Some(date) = date {
            self.fields.push(Field::new(FieldKind::Expires, date));
        }
        true
    }

    /// Whether the item is a favourite.
    #[must_use]
    pub fn is_favorite(&self) -> bool {
        self.fields.iter().any(|f| f.kind == FieldKind::Favorite)
    }

    /// Marks the item as a favourite, or not.
    pub fn set_favorite(&mut self, favorite: bool) {
        self.remove_kind(FieldKind::Favorite);
        if favorite {
            self.fields.push(Field::new(FieldKind::Favorite, "1"));
        }
    }

    /// The item's tags, in order.
    #[must_use]
    pub fn tags(&self) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|f| f.kind == FieldKind::Tag)
            .map(|f| f.value.as_str())
            .collect()
    }

    /// Replaces the item's tags. Each is trimmed and shortened to
    /// [`MAX_TAG_BYTES`]; empty and repeated ones (ignoring case) are
    /// dropped.
    pub fn set_tags<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) {
        self.remove_kind(FieldKind::Tag);
        let mut seen: Vec<String> = Vec::new();
        for tag in tags {
            let mut tag = tag.trim();
            while tag.len() > MAX_TAG_BYTES {
                let mut end = MAX_TAG_BYTES;
                while !tag.is_char_boundary(end) {
                    end = end.saturating_sub(1);
                }
                tag = tag.get(..end).unwrap_or_default().trim_end();
            }
            let folded = tag.to_lowercase();
            if tag.is_empty() || seen.contains(&folded) {
                continue;
            }
            seen.push(folded);
            self.fields.push(Field::new(FieldKind::Tag, tag));
        }
    }

    /// Old passwords, newest first, with when each was replaced.
    #[must_use]
    pub fn password_history(&self) -> Vec<(u64, &str)> {
        let mut out: Vec<(u64, &str)> = self
            .fields
            .iter()
            .filter(|f| f.kind == FieldKind::PasswordHistory)
            .map(|f| (f.label.parse().unwrap_or(0), f.value.as_str()))
            .collect();
        out.sort_by_key(|entry| core::cmp::Reverse(entry.0));
        out
    }

    /// Records that this login's password is about to change from what it
    /// is now, at `now_ms`: the old one is kept in its history (the
    /// newest [`MAX_PASSWORD_HISTORY`] are). Call it on the item before
    /// the change, with the new password; nothing is kept if the password
    /// didn't change or was empty.
    pub fn remember_password(&mut self, new_password: &str, now_ms: u64) {
        let Some(old) = self
            .first_value(FieldKind::Password)
            .filter(|old| !old.is_empty() && *old != new_password)
            .map(str::to_owned)
        else {
            return;
        };
        let old = Zeroizing::new(old);
        self.fields.push(Field::labelled(
            FieldKind::PasswordHistory,
            &now_ms.to_string(),
            &old,
        ));
        let mut times: Vec<u64> = self.password_history().iter().map(|(t, _)| *t).collect();
        if times.len() > MAX_PASSWORD_HISTORY {
            times.truncate(MAX_PASSWORD_HISTORY);
            let oldest_kept = times.last().copied().unwrap_or(0);
            let mut kept = 0_usize;
            self.fields.retain(|f| {
                if f.kind != FieldKind::PasswordHistory {
                    return true;
                }
                let at: u64 = f.label.parse().unwrap_or(0);
                let keep = at >= oldest_kept && kept < MAX_PASSWORD_HISTORY;
                if keep {
                    kept = kept.saturating_add(1);
                }
                keep
            });
        }
    }

    /// Clears the password history.
    pub fn clear_password_history(&mut self) {
        self.remove_kind(FieldKind::PasswordHistory);
    }

    /// Records what this item's fields hold that `new` fields no longer
    /// will, at `now_ms`. Call it on the item before the change. A value
    /// that only moved or got another label isn't a change. The login's
    /// password is left to [`Item::remember_password`] if `new` has one.
    pub fn remember_fields(&mut self, new: &[Field], now_ms: u64) {
        let has_password = new
            .iter()
            .any(|f| f.kind == FieldKind::Password && !f.value.is_empty());
        let mut password_seen = false;
        let mut old: Vec<Field> = Vec::new();
        for f in &self.fields {
            // Only what a person types: the app's own details aren't.
            if f.kind.schema() != 1 || f.value.is_empty() {
                continue;
            }
            if f.kind == FieldKind::Password && !password_seen {
                password_seen = true;
                if has_password {
                    continue;
                }
            }
            if new.iter().any(|n| n.kind == f.kind && n.value == f.value) {
                continue;
            }
            let label = f.label.replace(['\n', '\r'], " ");
            let value = Zeroizing::new(format!("{label}\n{}", f.value.as_str()));
            old.push(Field {
                kind: FieldKind::FieldHistory,
                label: format!("{now_ms} {}", f.kind.code()),
                value,
            });
        }
        if old.is_empty() {
            return;
        }
        self.fields.extend(old);
        self.trim_field_history();
    }

    /// Keeps the newest [`MAX_FIELD_HISTORY`] earlier values, within
    /// [`MAX_FIELD_HISTORY_BYTES`].
    fn trim_field_history(&mut self) {
        let mut all: Vec<Field> = Vec::new();
        self.fields.retain(|f| {
            let history = f.kind == FieldKind::FieldHistory;
            if history {
                all.push(f.clone());
            }
            !history
        });
        all.sort_by_key(|f| core::cmp::Reverse(old_value(f).map_or(0, |o| o.at_ms)));
        let mut room = MAX_FIELD_HISTORY_BYTES;
        let mut kept = 0_usize;
        for f in all {
            if kept < MAX_FIELD_HISTORY && f.value.len() <= room {
                room = room.saturating_sub(f.value.len());
                kept = kept.saturating_add(1);
                self.fields.push(f);
            }
        }
    }

    /// Drops the oldest earlier values until the item is small enough to
    /// save. They are never the reason it can't be.
    pub fn fit_history(&mut self) {
        let largest = PADDING_BUCKETS.last().copied().unwrap_or(0);
        // One byte is always padding (spec section 6.4).
        while !self.encode().is_ok_and(|c| c.len() < largest) {
            let oldest = self
                .fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.kind == FieldKind::FieldHistory)
                .min_by_key(|(_, f)| old_value(f).map_or(0, |o| o.at_ms))
                .map(|(i, _)| i);
            let Some(i) = oldest else { return };
            self.fields.remove(i);
        }
    }

    /// Every earlier value kept, passwords included, newest first.
    #[must_use]
    pub fn history(&self) -> Vec<OldValue> {
        let mut out: Vec<OldValue> = self.fields.iter().filter_map(old_value).collect();
        out.sort_by_key(|o| core::cmp::Reverse(o.at_ms));
        out
    }

    /// Puts the earlier value at `index` of [`Item::history`] back in its
    /// field, at `now_ms`. What the field holds now joins the history, so
    /// this can be undone the same way. Returns `false`, changing nothing,
    /// if there is no such value.
    pub fn restore_old(&mut self, index: usize, now_ms: u64) -> bool {
        let Some(old) = self.history().into_iter().nth(index) else {
            return false;
        };
        if let Some(i) = self
            .fields
            .iter()
            .position(|f| old_value(f).as_ref() == Some(&old))
        {
            self.fields.remove(i);
        }
        let mut new: Vec<Field> = self
            .fields
            .iter()
            .filter(|f| f.kind.schema() == 1)
            .cloned()
            .collect();
        // The same field if it is still there, else one of its kind that
        // the app shows alone (a login's username), else a field of its own.
        let single = !matches!(
            old.field.kind,
            FieldKind::CustomText | FieldKind::CustomConcealed | FieldKind::Url
        );
        let place = new
            .iter()
            .position(|f| f.kind == old.field.kind && f.label == old.field.label)
            .or_else(|| new.iter().position(|f| single && f.kind == old.field.kind));
        match place.and_then(|i| new.get_mut(i)) {
            Some(f) => f.value = old.field.value,
            None => new.push(old.field),
        }
        if let Some(password) = new.iter().find(|f| f.kind == FieldKind::Password) {
            self.remember_password(&password.value, now_ms);
        }
        self.remember_fields(&new, now_ms);
        self.fields.retain(|f| f.kind.schema() != 1);
        new.append(&mut self.fields);
        self.fields = new;
        self.fit_history();
        true
    }

    /// Forgets every earlier value, passwords included.
    pub fn clear_history(&mut self) {
        self.remove_kind(FieldKind::PasswordHistory);
        self.remove_kind(FieldKind::FieldHistory);
    }
}

/// The earlier value a history field holds, if `f` is one and well formed.
fn old_value(f: &Field) -> Option<OldValue> {
    match f.kind {
        FieldKind::PasswordHistory => Some(OldValue {
            at_ms: f.label.parse().unwrap_or(0),
            field: Field {
                kind: FieldKind::Password,
                label: String::new(),
                value: f.value.clone(),
            },
        }),
        FieldKind::FieldHistory => {
            let (at, code) = f.label.split_once(' ')?;
            let kind = FieldKind::from_code(code.parse().ok()?).filter(|k| k.schema() == 1)?;
            let (label, value) = f.value.split_once('\n')?;
            Some(OldValue {
                at_ms: at.parse().ok()?,
                field: Field::labelled(kind, label, value),
            })
        }
        _ => None,
    }
}

/// Reads big-endian values from a byte slice without panicking.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(Error::MalformedMessage);
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?
            .try_into()
            .map_err(|_| Error::MalformedMessage)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(u8::from_be_bytes(self.array()?))
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.array()?))
    }
}

/// Pads content to the smallest bucket (spec section 6.3).
pub(crate) fn pad(content: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let needed = content.len().checked_add(1).ok_or(Error::ItemTooLarge)?;
    let bucket = PADDING_BUCKETS
        .iter()
        .copied()
        .find(|&b| b >= needed)
        .ok_or(Error::ItemTooLarge)?;
    let mut out = Zeroizing::new(Vec::with_capacity(bucket));
    out.extend_from_slice(content);
    out.push(0x80);
    out.resize(bucket, 0);
    Ok(out)
}

/// Removes padding added by [`pad`].
pub(crate) fn unpad(padded: &[u8]) -> Result<&[u8]> {
    if !PADDING_BUCKETS.contains(&padded.len()) {
        return Err(Error::MalformedMessage);
    }
    let end = padded
        .iter()
        .rposition(|&b| b != 0)
        .ok_or(Error::MalformedMessage)?;
    let (content, marker) = padded.split_at(end);
    if marker.first() != Some(&0x80) {
        return Err(Error::MalformedMessage);
    }
    Ok(content)
}

fn aad(label: &[u8], vault_id: &VaultId, item_id: &ItemId, revision: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(label.len().saturating_add(HEADER_LEN));
    out.extend_from_slice(label);
    out.extend_from_slice(&FORMAT_VERSION.to_be_bytes());
    out.extend_from_slice(vault_id.as_bytes());
    out.extend_from_slice(item_id.as_bytes());
    out.extend_from_slice(&revision.to_be_bytes());
    out
}

/// Encrypts an item revision into an envelope (spec section 6.4).
///
/// # Errors
///
/// Returns [`Error::ItemTooLarge`] if the item exceeds the limits,
/// [`Error::RandomUnavailable`], or [`Error::Encryption`].
pub fn seal_item(
    item: &Item,
    vault_key: &SymmetricKey,
    vault_id: &VaultId,
    item_id: &ItemId,
    revision: u64,
) -> Result<Vec<u8>> {
    let item_key = SymmetricKey::from_bytes(random::bytes()?);
    let nonces: [[u8; NONCE_LEN]; 2] = [random::bytes()?, random::bytes()?];
    seal_item_deterministic(
        item, vault_key, vault_id, item_id, revision, &item_key, &nonces,
    )
}

#[doc(hidden)]
/// Deterministic sealing for test vectors only. A key and nonce pair must
/// never be reused: real code uses [`seal_item`].
///
/// # Errors
///
/// As [`seal_item`].
pub fn seal_item_deterministic(
    item: &Item,
    vault_key: &SymmetricKey,
    vault_id: &VaultId,
    item_id: &ItemId,
    revision: u64,
    item_key: &SymmetricKey,
    nonces: &[[u8; NONCE_LEN]; 2],
) -> Result<Vec<u8>> {
    let [key_nonce, content_nonce] = nonces;
    let padded = pad(&item.encode()?)?;

    let wrapped_key = aead::seal_with_nonce(
        vault_key,
        key_nonce,
        item_key.as_bytes(),
        &aad(LABEL_ITEM_KEY, vault_id, item_id, revision),
    )?;
    let sealed = aead::seal_with_nonce(
        item_key,
        content_nonce,
        &padded,
        &aad(LABEL_ITEM, vault_id, item_id, revision),
    )?;

    let mut out = Vec::with_capacity(
        HEADER_LEN
            .saturating_add(wrapped_key.len())
            .saturating_add(sealed.len()),
    );
    out.extend_from_slice(&FORMAT_VERSION.to_be_bytes());
    out.extend_from_slice(vault_id.as_bytes());
    out.extend_from_slice(item_id.as_bytes());
    out.extend_from_slice(&revision.to_be_bytes());
    out.extend_from_slice(&wrapped_key);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// A decrypted item revision.
#[derive(Debug)]
pub struct OpenedItem {
    /// The item's ID.
    pub item_id: ItemId,
    /// The revision number, to be checked against the revision log.
    pub revision: u64,
    /// The decrypted item.
    pub item: Item,
}

/// Decrypts an envelope (spec section 6.5).
///
/// `vault_id` is the vault the client is reading. Pass `expected_item` when a
/// specific item was requested. The returned revision must still be checked
/// against the signed revision log before the item is shown or used.
///
/// # Errors
///
/// Returns [`Error::MalformedMessage`] for a bad length, version or
/// encoding, [`Error::WrongItem`] if the vault or item ID does not match, or
/// [`Error::Decryption`] if the key is wrong or the envelope was modified.
pub fn open_item(
    envelope: &[u8],
    vault_key: &SymmetricKey,
    vault_id: &VaultId,
    expected_item: Option<&ItemId>,
) -> Result<OpenedItem> {
    if envelope.len() < MIN_ENVELOPE_LEN || envelope.len() > MAX_ENVELOPE_LEN {
        return Err(Error::MalformedMessage);
    }
    let mut r = Reader(envelope);
    if r.u16()? != FORMAT_VERSION {
        return Err(Error::MalformedMessage);
    }
    let envelope_vault = VaultId(r.array()?);
    let item_id = ItemId(r.array()?);
    let revision = r.u64()?;
    if envelope_vault != *vault_id || expected_item.is_some_and(|id| *id != item_id) {
        return Err(Error::WrongItem);
    }
    let wrapped_key = r.take(WRAPPED_KEY_LEN)?;
    let sealed = r.0;
    let content_len = sealed
        .len()
        .checked_sub(NONCE_LEN.saturating_add(TAG_LEN))
        .ok_or(Error::MalformedMessage)?;
    if !PADDING_BUCKETS.contains(&content_len) {
        return Err(Error::MalformedMessage);
    }

    let mut key_bytes = aead::open(
        vault_key,
        wrapped_key,
        &aad(LABEL_ITEM_KEY, vault_id, &item_id, revision),
    )?;
    let key_array: [u8; KEY_LEN] = key_bytes
        .as_slice()
        .try_into()
        .map_err(|_| Error::Decryption)?;
    key_bytes.zeroize();
    let item_key = SymmetricKey::from_bytes(key_array);

    let padded = aead::open(
        &item_key,
        sealed,
        &aad(LABEL_ITEM, vault_id, &item_id, revision),
    )?;
    let item = Item::decode(unpad(&padded)?)?;
    Ok(OpenedItem {
        item_id,
        revision,
        item,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Item {
        Item {
            item_type: ItemType::Login,
            created_ms: 1_762_000_000_000,
            modified_ms: 1_762_000_500_000,
            fields: vec![
                Field::new(FieldKind::Title, "Example"),
                Field::labelled(FieldKind::Username, "Work email", "alice@example.com"),
                Field::new(FieldKind::Password, "correct horse battery staple"),
                Field::new(FieldKind::Url, "https://example.com/login"),
            ],
        }
    }

    fn keys() -> (SymmetricKey, VaultId, ItemId) {
        (
            SymmetricKey::from_bytes([1; KEY_LEN]),
            VaultId::from_bytes([2; ID_LEN]),
            ItemId::from_bytes([3; ID_LEN]),
        )
    }

    #[test]
    fn encode_decode_round_trip() {
        let item = sample();
        let encoded = item.encode().unwrap();
        assert_eq!(Item::decode(&encoded).unwrap(), item);
    }

    #[test]
    fn decode_rejects_bad_content() {
        let encoded = item_bytes();
        // Trailing byte.
        let mut extra = encoded.clone();
        extra.push(0);
        assert!(Item::decode(&extra).is_err());
        // Truncation at every length.
        for len in 0..encoded.len() {
            assert!(Item::decode(&encoded[..len]).is_err(), "len {len}");
        }
        // Unknown schema, type and field kind.
        for (pos, value) in [(0, 0), (1, 99), (20, 99)] {
            let mut bad = encoded.clone();
            bad[pos] = value;
            assert!(Item::decode(&bad).is_err(), "pos {pos}");
        }
    }

    #[test]
    fn a_newer_schema_is_told_apart_from_damage() {
        let mut newer = item_bytes();
        newer[0] = SCHEMA_VERSION + 1;
        assert!(matches!(Item::decode(&newer), Err(Error::NewerItemFormat)));
        let mut older = item_bytes();
        older[0] = 0;
        assert!(matches!(Item::decode(&older), Err(Error::MalformedMessage)));
    }

    #[test]
    fn schema_1_items_stay_schema_1() {
        let item = sample();
        assert_eq!(item.schema(), 1);
        assert_eq!(item.encode().unwrap()[0], 1);
        let mut fav = sample();
        fav.set_favorite(true);
        assert_eq!(fav.schema(), 2);
        let bytes = fav.encode().unwrap();
        assert_eq!(bytes[0], 2);
        assert_eq!(Item::decode(&bytes).unwrap(), fav);
    }

    #[test]
    fn a_schema_2_kind_in_a_schema_1_item_is_damage() {
        let mut fav = sample();
        fav.set_favorite(true);
        let mut bytes = fav.encode().unwrap().to_vec();
        bytes[0] = 1;
        assert!(matches!(Item::decode(&bytes), Err(Error::MalformedMessage)));
    }

    #[test]
    fn trash_favourites_tags_and_archive() {
        let mut item = sample();
        assert!(item.is_active() && !item.is_favorite() && item.tags().is_empty());
        item.set_trashed(Some(1_000));
        assert_eq!(item.trashed_ms(), Some(1_000));
        assert!(!item.is_active());
        assert!(!item.trash_expired(1_000 + TRASH_KEEP_MS - 1));
        assert!(item.trash_expired(1_000 + TRASH_KEEP_MS));
        item.set_trashed(None);
        assert!(item.is_active());
        item.set_archived(Some(5));
        assert!(!item.is_active());
        item.set_archived(None);
        item.set_favorite(true);
        item.set_favorite(true);
        assert_eq!(
            item.fields
                .iter()
                .filter(|f| f.kind == FieldKind::Favorite)
                .count(),
            1
        );
        let long = "x".repeat(100);
        item.set_tags(["  Work ", "work", "", "Bank", long.as_str()]);
        assert_eq!(
            item.tags(),
            vec!["Work", "Bank", &"x".repeat(MAX_TAG_BYTES)]
        );
        let decoded = Item::decode(&item.encode().unwrap()).unwrap();
        assert_eq!(decoded.tags(), item.tags());
    }

    #[test]
    fn expiry_dates_must_be_real() {
        for good in ["2026-12-31", "2028-02-29", "2000-02-29", "1970-01-01"] {
            assert!(is_date(good), "{good}");
        }
        for bad in [
            "2027-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "26-12-31",
            "2026/12/31",
            "2026-1-01",
            "１９７０-01-01",
            "1969-12-31",
            "",
        ] {
            assert!(!is_date(bad), "{bad}");
        }
        let mut item = sample();
        assert_eq!(item.expires(), None);
        assert!(item.set_expires(Some("2027-01-15")));
        assert_eq!(item.expires(), Some("2027-01-15"));
        assert_eq!(item.schema(), 2);
        assert!(!item.set_expires(Some("tomorrow")));
        assert_eq!(item.expires(), Some("2027-01-15"));
        assert!(item.set_expires(None));
        assert_eq!(item.expires(), None);
        assert_eq!(item.schema(), 1);
    }

    fn typed(values: &[(FieldKind, &str, &str)]) -> Vec<Field> {
        values
            .iter()
            .map(|(k, l, v)| Field::labelled(*k, l, v))
            .collect()
    }

    #[test]
    fn field_history_records_what_changed_and_puts_it_back() {
        let mut item = Item {
            item_type: ItemType::Login,
            created_ms: 1,
            modified_ms: 1,
            fields: Vec::new(),
        };
        item.fields = typed(&[
            (FieldKind::Title, "", "Bank"),
            (FieldKind::Username, "", "old@example.com"),
            (FieldKind::Password, "", "first"),
            (FieldKind::CustomText, "Branch", "Pune"),
        ]);
        assert_eq!(item.schema(), 1);
        // The username changes, the custom field goes, and the title stays.
        let new = typed(&[
            (FieldKind::Title, "", "Bank"),
            (FieldKind::Username, "", "new@example.com"),
            (FieldKind::Password, "", "second"),
        ]);
        let mut before = item.clone();
        before.remember_password("second", 5);
        before.remember_fields(&new, 5);
        before.fields.retain(|f| f.kind.schema() != 1);
        item.fields = new;
        item.fields.append(&mut before.fields);
        assert_eq!(item.schema(), 3);
        let kinds = |i: &Item| {
            i.history()
                .iter()
                .map(|o| (o.field.kind, o.field.value.to_string()))
                .collect::<Vec<_>>()
        };
        let all = kinds(&item);
        assert_eq!(all.len(), 3);
        assert!(all.contains(&(FieldKind::Username, "old@example.com".into())));
        assert!(all.contains(&(FieldKind::CustomText, "Pune".into())));
        assert!(all.contains(&(FieldKind::Password, "first".into())));
        assert_eq!(Item::decode(&item.encode().unwrap()).unwrap(), item);

        let at = |i: &Item, kind| i.history().iter().position(|o| o.field.kind == kind);
        let username = at(&item, FieldKind::Username).unwrap();
        assert!(item.restore_old(username, 9));
        assert_eq!(
            item.first_value(FieldKind::Username),
            Some("old@example.com")
        );
        // What it replaced can be put back in turn, and nothing is doubled.
        assert_eq!(kinds(&item).len(), 3);
        assert_eq!(item.history()[0].field.value.as_str(), "new@example.com");
        let custom = at(&item, FieldKind::CustomText).unwrap();
        assert!(item.restore_old(custom, 10));
        let back = item
            .fields
            .iter()
            .find(|f| f.kind == FieldKind::CustomText)
            .unwrap();
        assert_eq!(
            (back.label.as_str(), back.value.as_str()),
            ("Branch", "Pune")
        );
        let password = at(&item, FieldKind::Password).unwrap();
        assert!(item.restore_old(password, 11));
        assert_eq!(item.first_value(FieldKind::Password), Some("first"));
        assert_eq!(item.password_history(), vec![(11, "second")]);
        assert!(!item.restore_old(99, 12));
        item.clear_history();
        assert!(item.history().is_empty());
        assert_eq!(item.schema(), 1);
    }

    #[test]
    fn field_history_is_bounded_and_never_stops_a_save() {
        let mut item = Item {
            item_type: ItemType::Login,
            created_ms: 1,
            modified_ms: 1,
            fields: Vec::new(),
        };
        for n in 0..50_u64 {
            item.fields.retain(|f| f.kind != FieldKind::Notes);
            item.fields
                .push(Field::new(FieldKind::Notes, &format!("note {n}")));
            item.remember_fields(&[], 100 + n);
        }
        assert_eq!(item.history().len(), MAX_FIELD_HISTORY);
        assert_eq!(item.history()[0].at_ms, 149);
        // Two of the largest values leave no room for the whole history.
        let mut full = item.clone();
        full.fields.push(Field::new(
            FieldKind::CustomText,
            &"x".repeat(MAX_VALUE_BYTES),
        ));
        full.fields
            .push(Field::new(FieldKind::CustomText, &"y".repeat(15_900)));
        full.fit_history();
        assert!(full.encode().unwrap().len() < 32_768);
        assert!(full.history().len() < MAX_FIELD_HISTORY);
        // Damaged history fields are skipped, not fatal.
        item.fields
            .push(Field::new(FieldKind::FieldHistory, "junk"));
        assert_eq!(item.history().len(), MAX_FIELD_HISTORY);
    }

    #[test]
    fn password_history_keeps_the_newest_ten() {
        let mut item = sample();
        let first = item.first_value(FieldKind::Password).unwrap().to_owned();
        item.remember_password(&first, 1);
        assert!(item.password_history().is_empty(), "unchanged");
        for i in 0..12_u64 {
            let next = format!("pw-{i}");
            item.remember_password(&next, 100 + i);
            for f in &mut item.fields {
                if f.kind == FieldKind::Password {
                    f.value = Zeroizing::new(next.clone());
                }
            }
        }
        let history = item.password_history();
        assert_eq!(history.len(), MAX_PASSWORD_HISTORY);
        assert_eq!(history[0], (111, "pw-10"));
        assert_eq!(history[9].0, 102);
        assert!(FieldKind::PasswordHistory.is_concealed());
        item.clear_password_history();
        assert!(item.password_history().is_empty());
    }

    fn item_bytes() -> Vec<u8> {
        sample().encode().unwrap().to_vec()
    }

    #[test]
    fn decode_rejects_invalid_utf8() {
        let item = Item {
            fields: vec![Field::new(FieldKind::Notes, "ab")],
            ..sample()
        };
        let mut encoded = item.encode().unwrap().to_vec();
        let last = encoded.len() - 1;
        encoded[last] = 0xFF;
        assert!(Item::decode(&encoded).is_err());
    }

    #[test]
    fn limits_are_enforced() {
        let too_many = Item {
            fields: vec![Field::new(FieldKind::Notes, ""); MAX_FIELDS + 1],
            ..sample()
        };
        assert_eq!(too_many.encode().unwrap_err(), Error::ItemTooLarge);
        let long_value = Item {
            fields: vec![Field::new(
                FieldKind::Notes,
                &"a".repeat(MAX_VALUE_BYTES + 1),
            )],
            ..sample()
        };
        assert_eq!(long_value.encode().unwrap_err(), Error::ItemTooLarge);
        let long_label = Item {
            fields: vec![Field::labelled(
                FieldKind::Notes,
                &"a".repeat(MAX_LABEL_BYTES + 1),
                "",
            )],
            ..sample()
        };
        assert_eq!(long_label.encode().unwrap_err(), Error::ItemTooLarge);
    }

    #[test]
    fn padding_uses_buckets() {
        assert_eq!(pad(&[]).unwrap().len(), 256);
        assert_eq!(pad(&[1; 255]).unwrap().len(), 256);
        assert_eq!(pad(&[1; 256]).unwrap().len(), 512);
        assert_eq!(pad(&[1; 32_767]).unwrap().len(), 32_768);
        assert_eq!(pad(&[1; 32_768]).unwrap_err(), Error::ItemTooLarge);
        for content in [&[][..], &[0, 0, 0][..], &[0x80, 0][..], &[5; 300][..]] {
            assert_eq!(unpad(&pad(content).unwrap()).unwrap(), content);
        }
    }

    #[test]
    fn unpad_rejects_bad_padding() {
        assert!(unpad(&[0; 256]).is_err());
        let mut no_marker = vec![0; 256];
        no_marker[10] = 0x7F;
        assert!(unpad(&no_marker).is_err());
        assert!(unpad(&[0x80; 300]).is_err());
    }

    #[test]
    fn seal_open_round_trip() {
        let (vk, vault, id) = keys();
        let envelope = seal_item(&sample(), &vk, &vault, &id, 7).unwrap();
        assert_eq!(envelope.len(), MIN_ENVELOPE_LEN);
        let opened = open_item(&envelope, &vk, &vault, Some(&id)).unwrap();
        assert_eq!(opened.item_id, id);
        assert_eq!(opened.revision, 7);
        assert_eq!(opened.item, sample());
    }

    #[test]
    fn every_revision_uses_fresh_keys() {
        let (vk, vault, id) = keys();
        let a = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();
        let b = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn rejects_wrong_vault_item_or_key() {
        let (vk, vault, id) = keys();
        let envelope = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();
        let other_vault = VaultId::from_bytes([9; ID_LEN]);
        let other_item = ItemId::from_bytes([9; ID_LEN]);
        assert_eq!(
            open_item(&envelope, &vk, &other_vault, None).unwrap_err(),
            Error::WrongItem
        );
        assert_eq!(
            open_item(&envelope, &vk, &vault, Some(&other_item)).unwrap_err(),
            Error::WrongItem
        );
        let other_key = SymmetricKey::from_bytes([8; KEY_LEN]);
        assert_eq!(
            open_item(&envelope, &other_key, &vault, None).unwrap_err(),
            Error::Decryption
        );
    }

    #[test]
    fn server_cannot_relabel_or_move_envelopes() {
        let (vk, vault, id) = keys();
        let envelope = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();

        // Claim a newer revision.
        let mut newer = envelope.clone();
        newer[41] = 2;
        assert_eq!(
            open_item(&newer, &vk, &vault, None).unwrap_err(),
            Error::Decryption
        );

        // Move the ciphertext to another item ID.
        let mut moved = envelope.clone();
        moved[18] ^= 1;
        assert_eq!(
            open_item(&moved, &vk, &vault, None).unwrap_err(),
            Error::Decryption
        );

        // Splice another item's content under this item's wrapped key.
        let other = seal_item(&sample(), &vk, &vault, &ItemId::from_bytes([4; ID_LEN]), 1).unwrap();
        let mut spliced = envelope[..HEADER_LEN + WRAPPED_KEY_LEN].to_vec();
        spliced.extend_from_slice(&other[HEADER_LEN + WRAPPED_KEY_LEN..]);
        assert_eq!(
            open_item(&spliced, &vk, &vault, None).unwrap_err(),
            Error::Decryption
        );
    }

    #[test]
    fn any_bit_flip_is_detected() {
        let (vk, vault, id) = keys();
        let envelope = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();
        for pos in (0..envelope.len()).step_by(7) {
            let mut bad = envelope.clone();
            bad[pos] ^= 0x40;
            assert!(open_item(&bad, &vk, &vault, None).is_err(), "pos {pos}");
        }
    }

    #[test]
    fn rejects_bad_lengths() {
        let (vk, vault, _) = keys();
        assert!(open_item(&[], &vk, &vault, None).is_err());
        assert!(open_item(&vec![0; MIN_ENVELOPE_LEN - 1], &vk, &vault, None).is_err());
        assert!(open_item(&vec![0; MAX_ENVELOPE_LEN + 1], &vk, &vault, None).is_err());
        let (vk, vault, id) = keys();
        let mut envelope = seal_item(&sample(), &vk, &vault, &id, 1).unwrap();
        envelope.push(0);
        assert_eq!(
            open_item(&envelope, &vk, &vault, None).unwrap_err(),
            Error::MalformedMessage
        );
    }

    #[test]
    fn largest_item_fits() {
        let (vk, vault, id) = keys();
        // Two maximum-size values plus headers fill the largest bucket.
        let big = Item {
            fields: vec![
                Field::new(FieldKind::Notes, &"a".repeat(MAX_VALUE_BYTES)),
                Field::new(FieldKind::Notes, &"b".repeat(MAX_VALUE_BYTES - 100)),
            ],
            ..sample()
        };
        let envelope = seal_item(&big, &vk, &vault, &id, 1).unwrap();
        assert_eq!(envelope.len(), MAX_ENVELOPE_LEN);
        assert_eq!(open_item(&envelope, &vk, &vault, None).unwrap().item, big);
    }

    #[test]
    fn debug_hides_values() {
        let shown = format!("{:?}", Field::new(FieldKind::Password, "hunter2"));
        assert!(!shown.contains("hunter2"));
    }
}
