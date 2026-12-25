//! Items as the window sees them. Concealed values (passwords, card
//! numbers and the like) are never sent with an item: the window asks for
//! one with `reveal_field` when the user clicks the eye, or has it copied
//! straight to the clipboard from Rust.

use serde::{Deserialize, Serialize};
use vault_core::{Field, FieldKind, Item, ItemId, ItemType};
use zeroize::Zeroizing;

use crate::error::AppError;

/// Item types by name.
const TYPES: [(&str, ItemType); 5] = [
    ("login", ItemType::Login),
    ("note", ItemType::SecureNote),
    ("card", ItemType::Card),
    ("identity", ItemType::Identity),
    ("api", ItemType::ApiCredential),
];

/// Field kinds by name, and whether each is concealed.
const KINDS: [(&str, FieldKind, bool); 12] = [
    ("title", FieldKind::Title, false),
    ("username", FieldKind::Username, false),
    ("password", FieldKind::Password, true),
    ("url", FieldKind::Url, false),
    ("notes", FieldKind::Notes, false),
    ("totp", FieldKind::TotpSecret, true),
    ("cardholder", FieldKind::CardholderName, false),
    ("card_number", FieldKind::CardNumber, true),
    ("card_expiry", FieldKind::CardExpiry, false),
    ("card_code", FieldKind::CardSecurityCode, true),
    ("text", FieldKind::CustomText, false),
    ("concealed", FieldKind::CustomConcealed, true),
];

fn type_name(t: ItemType) -> &'static str {
    TYPES
        .iter()
        .find(|(_, v)| *v == t)
        .map_or("login", |(n, _)| n)
}

fn kind_info(k: FieldKind) -> (&'static str, bool) {
    KINDS
        .iter()
        .find(|(_, v, _)| *v == k)
        .map_or(("text", false), |(n, _, c)| (n, *c))
}

/// Whether a field kind is edited in the item form and shown in its field
/// list. The rest are details kept by the app itself (favourite, tags,
/// trash, archive, password history, attachments, passkeys): shown
/// elsewhere, and carried over when the item is edited.
fn in_form(kind: FieldKind) -> bool {
    KINDS.iter().any(|(_, k, _)| *k == kind)
}

fn first(item: &Item, kind: FieldKind) -> Option<&str> {
    item.fields
        .iter()
        .find(|f| f.kind == kind && !f.value.is_empty())
        .map(|f| f.value.as_str())
}

/// An item in the list: no secrets.
#[derive(Debug, Clone, Serialize)]
pub struct ItemSummary {
    /// The item ID, base64url.
    pub id: String,
    /// The item type.
    #[serde(rename = "type")]
    pub item_type: &'static str,
    /// The title.
    pub title: String,
    /// A second line: username, website or type.
    pub subtitle: String,
    /// Last change, Unix milliseconds.
    pub modified_ms: u64,
    /// It has a one-time code secret.
    pub has_code: bool,
    /// How many files are attached.
    pub attachments: usize,
    /// The website's host name, such as "gmail.com", if it has one.
    pub site: Option<String>,
    /// The name of the site's logo, if there's one ([`crate::logos`]).
    pub logo: Option<&'static str>,
    /// A change made offline and not yet sent: "new", "edited" or
    /// "conflict".
    pub pending: Option<&'static str>,
    /// A favourite.
    pub favorite: bool,
    /// Its tags.
    pub tags: Vec<String>,
    /// When the password should be changed by, `YYYY-MM-DD`.
    pub expires: Option<String>,
    /// The last day it's good for, `YYYY-MM-DD`: a card's last month's end,
    /// or the date above.
    pub due: Option<String>,
    /// When it was moved to the trash, if it's there.
    pub trashed_ms: Option<u64>,
    /// When it was archived, if it is.
    pub archived_ms: Option<u64>,
}

/// One field of an item, as shown.
#[derive(Debug, Clone, Serialize)]
pub struct FieldView {
    /// The field kind.
    pub kind: &'static str,
    /// The field's label, if it has its own.
    pub label: String,
    /// The value, or `None` while concealed.
    pub value: Option<String>,
    /// Whether the value is concealed.
    pub concealed: bool,
}

/// What a field held before it was changed or removed, as shown.
#[derive(Debug, Clone, Serialize)]
pub struct OldValueView {
    /// When it was replaced, Unix milliseconds.
    pub at_ms: u64,
    /// The field, as it was.
    #[serde(flatten)]
    pub field: FieldView,
}

/// An item, as shown.
#[derive(Debug, Clone, Serialize)]
pub struct ItemView {
    /// The item ID.
    pub id: String,
    /// The item type.
    #[serde(rename = "type")]
    pub item_type: &'static str,
    /// The title.
    pub title: String,
    /// The name of the site's logo, if there's one ([`crate::logos`]).
    pub logo: Option<&'static str>,
    /// Fields in order, the title excluded.
    pub fields: Vec<FieldView>,
    /// Creation time, Unix milliseconds.
    pub created_ms: u64,
    /// Last change, Unix milliseconds.
    pub modified_ms: u64,
    /// A favourite.
    pub favorite: bool,
    /// Its tags.
    pub tags: Vec<String>,
    /// When the password should be changed by, `YYYY-MM-DD`.
    pub expires: Option<String>,
    /// When it was moved to the trash, if it's there.
    pub trashed_ms: Option<u64>,
    /// When it was archived, if it is.
    pub archived_ms: Option<u64>,
    /// What its fields held before, newest first. Concealed ones are
    /// revealed one at a time.
    pub history: Vec<OldValueView>,
    /// Attached files: their names and sizes, never their keys.
    pub attachments: Vec<AttachmentView>,
    /// The login's passkey, if it has one: its site and account, never its
    /// key, which can't be shown or copied.
    pub passkey: Option<PasskeyView>,
}

/// A login's passkey as the item page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct PasskeyView {
    /// The site it signs in to, such as `github.com`.
    pub site: String,
    /// The account name it was made for.
    pub user_name: String,
    /// The name the site shows for the account.
    pub display_name: String,
}

/// The passkey a login holds, for its page.
fn passkey_view(item: &Item) -> Option<PasskeyView> {
    first(item, FieldKind::PasskeyCredentialId)?;
    Some(PasskeyView {
        site: first(item, FieldKind::PasskeyRpId)?.to_owned(),
        user_name: first(item, FieldKind::PasskeyUserName)
            .unwrap_or("")
            .to_owned(),
        display_name: first(item, FieldKind::PasskeyUserDisplayName)
            .unwrap_or("")
            .to_owned(),
    })
}

/// Removes a login's passkey, keeping everything else.
pub fn remove_passkey(item: &mut Item) -> Result<(), AppError> {
    let before = item.fields.len();
    item.fields.retain(|f| {
        !matches!(
            f.kind,
            FieldKind::PasskeyRpId
                | FieldKind::PasskeyCredentialId
                | FieldKind::PasskeyUserHandle
                | FieldKind::PasskeyUserName
                | FieldKind::PasskeyUserDisplayName
                | FieldKind::PasskeyPrivateKey
                | FieldKind::PasskeyAlgorithm
        )
    });
    if item.fields.len() == before {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// A field as typed into the edit form.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldInput {
    /// The field kind.
    pub kind: String,
    /// The field's label.
    #[serde(default)]
    pub label: String,
    /// The value.
    pub value: Zeroizing<String>,
}

/// An item as typed into the edit form.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    /// The item type.
    #[serde(rename = "type")]
    pub item_type: String,
    /// The title.
    pub title: String,
    /// The other fields.
    pub fields: Vec<FieldInput>,
    /// Its tags; left as they were when not given.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// When the password should be changed by, `YYYY-MM-DD`, or empty for
    /// never; left as it was when not given.
    #[serde(default)]
    pub expires: Option<String>,
}

/// The list entry for an item.
pub fn summary(id: &ItemId, item: &Item) -> ItemSummary {
    let subtitle = card_line(item)
        .or_else(|| first(item, FieldKind::Username).map(str::to_owned))
        .or_else(|| first(item, FieldKind::Url).map(str::to_owned))
        .or_else(|| first(item, FieldKind::CardholderName).map(str::to_owned))
        .unwrap_or_else(|| match item.item_type {
            ItemType::SecureNote => "Secure note".into(),
            ItemType::Card => "Card".into(),
            ItemType::Identity => "Identity".into(),
            ItemType::ApiCredential => "API credential".into(),
            _ => "Login".into(),
        });
    let site = website(item).as_deref().and_then(host);
    ItemSummary {
        id: wire::b64(id.as_bytes()),
        item_type: type_name(item.item_type),
        title: first(item, FieldKind::Title)
            .unwrap_or("Untitled")
            .to_owned(),
        subtitle,
        modified_ms: item.modified_ms,
        has_code: first(item, FieldKind::TotpSecret).is_some(),
        attachments: attachments(item).len(),
        logo: site.as_deref().and_then(crate::logos::for_host),
        site,
        pending: None,
        favorite: item.is_favorite(),
        tags: item.tags().into_iter().map(str::to_owned).collect(),
        expires: item.expires().map(str::to_owned),
        due: due(item),
        trashed_ms: item.trashed_ms(),
        archived_ms: item.archived_ms(),
    }
}

/// The last day an item is good for, `YYYY-MM-DD`. A card works to the end
/// of the month on it.
fn due(item: &Item) -> Option<String> {
    let on_card = first(item, FieldKind::CardExpiry).and_then(crate::autofill::expiry_parts);
    let Some((month, year)) = on_card else {
        return item.expires().map(str::to_owned);
    };
    (28..=31)
        .rev()
        .map(|day| format!("{year}-{month}-{day}"))
        .find(|date| vault_core::is_date(date))
}

/// The host name of a web link, without "www.", a port or sign-in details.
pub(crate) fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let name = authority.split(':').next().unwrap_or_default();
    let name = name.strip_prefix("www.").unwrap_or(name);
    (!name.is_empty()).then(|| name.to_ascii_lowercase())
}

/// A card's list line: the last four digits and the expiry, like the
/// card itself shows.
fn card_line(item: &Item) -> Option<String> {
    if item.item_type != ItemType::Card {
        return None;
    }
    let digits: Vec<char> = first(item, FieldKind::CardNumber)?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let last4: String = digits.iter().skip(digits.len().saturating_sub(4)).collect();
    if last4.is_empty() {
        return None;
    }
    Some(match first(item, FieldKind::CardExpiry) {
        Some(expiry) => format!("•••• {last4} · expires {expiry}"),
        None => format!("•••• {last4}"),
    })
}

/// The item's website as a link to open: http or https only, with
/// `https://` added when no scheme is given.
pub fn website(item: &Item) -> Option<String> {
    // The first address that's a website, not an app's.
    let text = item
        .fields
        .iter()
        .filter(|f| f.kind == FieldKind::Url)
        .map(|f| f.value.trim())
        .find(|v| !v.is_empty() && !v.to_ascii_lowercase().starts_with("androidapp:"))?;
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        Some(text.to_owned())
    } else if text.contains("://") || lower.starts_with("javascript:") || lower.starts_with("data:")
    {
        None
    } else {
        Some(format!("https://{text}"))
    }
}

/// A field as shown, its value left out if concealed.
fn field_view(f: &Field) -> FieldView {
    let (kind, concealed) = kind_info(f.kind);
    FieldView {
        kind,
        label: f.label.clone(),
        value: (!concealed).then(|| f.value.to_string()),
        concealed,
    }
}

/// The detail view of an item, concealed values left out.
pub fn view(id: &ItemId, item: &Item) -> ItemView {
    let mut title_seen = false;
    let fields = item
        .fields
        .iter()
        .filter(|f| {
            // The first title is the heading; any others are shown as fields.
            let heading = f.kind == FieldKind::Title && !title_seen;
            title_seen |= f.kind == FieldKind::Title;
            !heading && in_form(f.kind)
        })
        .map(field_view)
        .collect();
    ItemView {
        id: wire::b64(id.as_bytes()),
        item_type: type_name(item.item_type),
        title: first(item, FieldKind::Title)
            .unwrap_or("Untitled")
            .to_owned(),
        logo: website(item)
            .as_deref()
            .and_then(host)
            .as_deref()
            .and_then(crate::logos::for_host),
        fields,
        created_ms: item.created_ms,
        modified_ms: item.modified_ms,
        favorite: item.is_favorite(),
        tags: item.tags().into_iter().map(str::to_owned).collect(),
        expires: item.expires().map(str::to_owned),
        trashed_ms: item.trashed_ms(),
        archived_ms: item.archived_ms(),
        history: item
            .history()
            .iter()
            .map(|old| OldValueView {
                at_ms: old.at_ms,
                field: field_view(&old.field),
            })
            .collect(),
        attachments: attachments(item)
            .into_iter()
            .map(|a| AttachmentView {
                name: a.name,
                size: a.size,
            })
            .collect(),
        passkey: passkey_view(item),
    }
}

/// The field at `index` in [`view`]'s order.
///
/// # Errors
///
/// An attached file, as listed in the item pane (spec section 6.11).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AttachmentView {
    /// The file's name.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
}

/// An attachment field's value: what the file is and how to open it.
#[derive(Debug, Clone, serde::Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    /// The file's ID on the server, base64url.
    pub id: String,
    /// The file's name.
    pub name: String,
    /// Its size in bytes, before encryption.
    pub size: u64,
    /// Its key, base64url. Never leaves the app's Rust side.
    pub key: Zeroizing<String>,
}

impl Attachment {
    /// The file's ID and key, if they're well formed.
    #[must_use]
    pub fn parts(&self) -> Option<([u8; 16], Zeroizing<[u8; 32]>)> {
        Some((
            wire::unb64_array(&self.id)?,
            Zeroizing::new(wire::unb64_array(&self.key)?),
        ))
    }

    /// The size of the file once sealed, as stored on the server.
    #[must_use]
    pub const fn sealed_size(&self) -> u64 {
        self.size.saturating_add(40)
    }
}

/// The item's attached files, in order; malformed ones are left out.
#[must_use]
pub fn attachments(item: &Item) -> Vec<Attachment> {
    item.fields
        .iter()
        .filter(|f| f.kind == FieldKind::Attachment)
        .filter_map(|f| serde_json::from_str::<Attachment>(&f.value).ok())
        .filter(|a| a.parts().is_some())
        .collect()
}

/// Removes the `index`th attached file from the item, returning it.
///
/// # Errors
///
/// Returns [`AppError::NotFound`] if there's no such attachment.
pub fn remove_attachment(item: &mut Item, index: usize) -> Result<Attachment, AppError> {
    let position = item
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.kind == FieldKind::Attachment
                && serde_json::from_str::<Attachment>(&f.value)
                    .ok()
                    .is_some_and(|a| a.parts().is_some())
        })
        .map(|(i, _)| i)
        .nth(index)
        .ok_or(AppError::NotFound)?;
    let field = item.fields.remove(position);
    serde_json::from_str(&field.value).map_err(|_| AppError::NotFound)
}

/// Adds an attached file to the item.
///
/// # Errors
///
/// Returns [`AppError::InvalidItem`] if the item can't hold another field.
pub fn add_attachment(item: &mut Item, attachment: &Attachment) -> Result<(), AppError> {
    if item.fields.len() >= vault_core::MAX_FIELDS {
        return Err(AppError::InvalidItem);
    }
    let value =
        Zeroizing::new(serde_json::to_string(attachment).map_err(|_| AppError::InvalidItem)?);
    item.fields.push(Field::new(FieldKind::Attachment, &value));
    Ok(())
}

/// The contents of a share link: the item's title and the chosen fields
/// (numbered as in [`field_at`]), as JSON read by the website:
/// `{"v":1,"title":…,"fields":[{"label":…,"value":…,"hidden":…}]}`.
///
/// # Errors
///
/// Returns [`AppError::NotFound`] for a field that isn't there, and
/// [`AppError::InvalidItem`] for a one-time code secret.
pub fn link_payload(item: &Item, chosen: &[usize]) -> Result<Zeroizing<String>, AppError> {
    #[derive(serde::Serialize)]
    struct Shared<'a> {
        label: &'a str,
        value: &'a str,
        hidden: bool,
    }
    #[derive(serde::Serialize)]
    struct Payload<'a> {
        v: u8,
        title: &'a str,
        fields: Vec<Shared<'a>>,
    }
    let mut fields = Vec::with_capacity(chosen.len());
    let mut seen = std::collections::BTreeSet::new();
    for &index in chosen {
        if !seen.insert(index) {
            continue;
        }
        let field = field_at(item, index)?;
        // A one-time code secret would let them make codes for good.
        if field.kind == FieldKind::TotpSecret {
            return Err(AppError::InvalidItem);
        }
        fields.push(Shared {
            label: if field.label.is_empty() {
                shared_label(field.kind)
            } else {
                &field.label
            },
            value: &field.value,
            hidden: field.kind.is_concealed(),
        });
    }
    let title = item
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Title)
        .map_or("", |f| f.value.as_str());
    let payload = Payload {
        v: 1,
        title,
        fields,
    };
    serde_json::to_string(&payload)
        .map(Zeroizing::new)
        .map_err(|_| AppError::InvalidItem)
}

/// How a field without its own label is named on a share link.
const fn shared_label(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Username => "Username",
        FieldKind::Password => "Password",
        FieldKind::Url => "Website",
        FieldKind::Notes => "Notes",
        FieldKind::CardholderName => "Name on card",
        FieldKind::CardNumber => "Card number",
        FieldKind::CardExpiry => "Expiry",
        FieldKind::CardSecurityCode => "Security code",
        _ => "Field",
    }
}

/// Returns [`AppError::NotFound`] if there is no such field.
pub fn field_at(item: &Item, index: usize) -> Result<&Field, AppError> {
    let heading = item.fields.iter().position(|f| f.kind == FieldKind::Title);
    item.fields
        .iter()
        .enumerate()
        .filter(|(i, f)| Some(*i) != heading && in_form(f.kind))
        .map(|(_, f)| f)
        .nth(index)
        .ok_or(AppError::NotFound)
}

/// Builds an item from the edit form. Empty fields are dropped. When it
/// replaces `existing`, the details the form doesn't edit (favourite,
/// trash, archive, attachments, passkeys) are kept, tags are kept unless
/// the form gives new ones, and what changed goes into the history.
///
/// # Errors
///
/// Returns [`AppError::InvalidItem`] for an unknown type or field kind, a
/// missing title, or an expiry that isn't a date.
pub fn build(
    input: &ItemInput,
    existing: Option<&Item>,
    created_ms: u64,
    now_ms: u64,
) -> Result<Item, AppError> {
    let item_type = TYPES
        .iter()
        .find(|(n, _)| *n == input.item_type)
        .map(|(_, t)| *t)
        .ok_or(AppError::InvalidItem)?;
    let title = input.title.trim();
    if title.is_empty() {
        return Err(AppError::InvalidItem);
    }
    let mut fields = vec![Field::new(FieldKind::Title, title)];
    for f in &input.fields {
        let kind = KINDS
            .iter()
            .find(|(n, _, _)| *n == f.kind)
            .map(|(_, k, _)| *k)
            .ok_or(AppError::InvalidItem)?;
        if f.value.trim().is_empty() {
            continue;
        }
        if kind == FieldKind::TotpSecret {
            crate::totp::Totp::parse(&f.value)?;
        }
        fields.push(Field::labelled(kind, f.label.trim(), &f.value));
    }
    let mut item = Item {
        item_type,
        created_ms,
        modified_ms: now_ms,
        fields,
    };
    if let Some(old) = existing {
        let mut kept = old.clone();
        if let Some(new) = first(&item, FieldKind::Password) {
            kept.remember_password(new, now_ms);
        }
        kept.remember_fields(&item.fields, now_ms);
        item.fields.extend(
            kept.fields
                .into_iter()
                .filter(|f| !in_form(f.kind) && (f.kind != FieldKind::Tag || input.tags.is_none())),
        );
    }
    if let Some(tags) = &input.tags {
        item.set_tags(tags.iter().map(String::as_str));
    }
    if let Some(date) = &input.expires {
        let date = date.trim();
        if !item.set_expires((!date.is_empty()).then_some(date)) {
            return Err(AppError::InvalidItem);
        }
    }
    item.fit_history();
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Item {
        Item {
            item_type: ItemType::Login,
            created_ms: 1,
            modified_ms: 2,
            fields: vec![
                Field::new(FieldKind::Title, "Northwind Bank"),
                Field::new(FieldKind::Username, "alex.r@example.com"),
                Field::new(FieldKind::Password, "Xq7#vL0o-Wd2!kO1"),
                Field::new(FieldKind::Url, "https://northwind.example"),
            ],
        }
    }

    #[test]
    fn views_never_carry_concealed_values() {
        let id = ItemId::from_bytes([1; 16]);
        let v = view(&id, &login());
        assert_eq!(v.title, "Northwind Bank");
        assert_eq!(v.fields.len(), 3);
        let password = v.fields.iter().find(|f| f.kind == "password");
        assert!(password.is_some_and(|f| f.concealed && f.value.is_none()));
        let json = serde_json::to_string(&v).unwrap_or_default();
        assert!(!json.contains("Xq7#"));

        let s = summary(&id, &login());
        assert_eq!(s.subtitle, "alex.r@example.com");
    }

    #[test]
    fn a_card_is_good_to_the_end_of_its_month() {
        let card = |expiry: &str| Item {
            item_type: ItemType::Card,
            fields: vec![Field::new(FieldKind::CardExpiry, expiry)],
            ..login()
        };
        assert_eq!(due(&card("02/28")).as_deref(), Some("2028-02-29"));
        assert_eq!(due(&card("04/2027")).as_deref(), Some("2027-04-30"));
        assert_eq!(due(&card("soon")), None);
        let mut passport = login();
        assert_eq!(due(&passport), None);
        passport.set_expires(Some("2031-05-09"));
        assert_eq!(due(&passport).as_deref(), Some("2031-05-09"));
    }

    #[test]
    fn websites_open_only_as_web_links() {
        let with = |url: &str| Item {
            fields: vec![Field::new(FieldKind::Url, url)],
            ..login()
        };
        assert_eq!(
            website(&login()).as_deref(),
            Some("https://northwind.example")
        );
        assert_eq!(
            website(&with("github.com")).as_deref(),
            Some("https://github.com")
        );
        assert_eq!(
            website(&with("http://intranet.local")).as_deref(),
            Some("http://intranet.local")
        );
        assert_eq!(website(&with("javascript:alert(1)")), None);
        assert_eq!(website(&with("file:///etc/passwd")), None);
        assert_eq!(website(&with("intent://scan#Intent;end")), None);
        assert_eq!(website(&with("a b.com")), None);
        assert_eq!(
            host("https://www.Gmail.com/inbox?x=1").as_deref(),
            Some("gmail.com")
        );
        assert_eq!(
            host("https://me:pw@intranet.local:8443#a").as_deref(),
            Some("intranet.local")
        );
        assert_eq!(host("https://"), None);
    }

    #[test]
    fn cards_list_their_last_four_digits() {
        let card = Item {
            item_type: ItemType::Card,
            created_ms: 1,
            modified_ms: 2,
            fields: vec![
                Field::new(FieldKind::Title, "Visa debit"),
                Field::new(FieldKind::CardholderName, "Alex Rivera"),
                Field::new(FieldKind::CardNumber, "4242 4242 4242 4242"),
                Field::new(FieldKind::CardExpiry, "08/29"),
            ],
        };
        let s = summary(&ItemId::from_bytes([2; 16]), &card);
        assert_eq!(s.subtitle, "•••• 4242 · expires 08/29");
        assert!(!s.has_code);
    }

    #[test]
    fn field_indexes_match_the_view() -> Result<(), AppError> {
        let item = login();
        assert_eq!(field_at(&item, 1)?.value.as_str(), "Xq7#vL0o-Wd2!kO1");
        assert_eq!(field_at(&item, 3), Err(AppError::NotFound));
        Ok(())
    }

    #[test]
    fn building_from_the_form() -> Result<(), AppError> {
        let input = ItemInput {
            item_type: "login".into(),
            title: "  Mail ".into(),
            fields: vec![
                FieldInput {
                    kind: "username".into(),
                    label: String::new(),
                    value: Zeroizing::new("alex".into()),
                },
                FieldInput {
                    kind: "url".into(),
                    label: String::new(),
                    value: Zeroizing::new("  ".into()),
                },
            ],
            tags: None,
            expires: None,
        };
        let item = build(&input, None, 5, 9)?;
        assert_eq!(item.fields.len(), 2);
        assert_eq!(item.fields.first().map(|f| f.value.as_str()), Some("Mail"));
        assert_eq!(item.created_ms, 5);

        let bad = ItemInput {
            item_type: "spaceship".into(),
            title: "x".into(),
            fields: vec![],
            tags: None,
            expires: None,
        };
        assert_eq!(build(&bad, None, 0, 0).err(), Some(AppError::InvalidItem));
        Ok(())
    }

    #[test]
    fn share_links_hold_only_the_chosen_fields() -> Result<(), AppError> {
        let item = login();
        // Fields are numbered as in the pane: username 0, password 1, URL 2.
        let payload = link_payload(&item, &[0, 1, 1])?;
        assert_eq!(
            payload.as_str(),
            r#"{"v":1,"title":"Northwind Bank","fields":[{"label":"Username","value":"alex.r@example.com","hidden":false},{"label":"Password","value":"Xq7#vL0o-Wd2!kO1","hidden":true}]}"#
        );
        assert!(!link_payload(&item, &[2])?.contains("Xq7#"));
        assert_eq!(link_payload(&item, &[9]).err(), Some(AppError::NotFound));
        let mut with_code = login();
        with_code
            .fields
            .push(Field::new(FieldKind::TotpSecret, "JBSWY3DPEHPK3PXP"));
        assert_eq!(
            link_payload(&with_code, &[3]).err(),
            Some(AppError::InvalidItem)
        );
        Ok(())
    }

    #[test]
    fn editing_keeps_what_the_form_doesnt_show() -> Result<(), AppError> {
        let mut old = login();
        old.set_favorite(true);
        old.set_tags(["Bank"]);
        old.set_trashed(Some(3));
        old.fields
            .push(Field::new(FieldKind::PasskeyRpId, "northwind.example"));
        let input = ItemInput {
            item_type: "login".into(),
            title: "Northwind Bank".into(),
            fields: vec![FieldInput {
                kind: "password".into(),
                label: String::new(),
                value: Zeroizing::new("a-new-password".into()),
            }],
            tags: None,
            expires: None,
        };
        let item = build(&input, Some(&old), old.created_ms, 50)?;
        assert!(item.is_favorite());
        assert_eq!(item.tags(), vec!["Bank"]);
        assert_eq!(item.trashed_ms(), Some(3));
        assert!(item.fields.iter().any(|f| f.kind == FieldKind::PasskeyRpId));
        assert_eq!(item.password_history(), vec![(50, "Xq7#vL0o-Wd2!kO1")]);
        // The view and its field numbers leave the kept details out.
        let shown = view(&ItemId::from_bytes([1; 16]), &item);
        assert!(shown.fields.iter().all(|f| f.kind == "password"));
        let earlier = shown.history.iter().find(|o| o.field.kind == "password");
        assert!(earlier.is_some_and(|o| o.at_ms == 50 && o.field.value.is_none()));
        assert_eq!(field_at(&item, 0)?.value.as_str(), "a-new-password");
        assert_eq!(field_at(&item, 1), Err(AppError::NotFound));

        // New tags from the form replace the old ones.
        let retag = ItemInput {
            tags: Some(vec!["Work".into()]),
            expires: None,
            ..input
        };
        assert_eq!(build(&retag, Some(&old), 0, 60)?.tags(), vec!["Work"]);

        // An expiry is kept, set, cleared, and must be a date.
        old.set_expires(Some("2027-03-01"));
        let keep = build(&retag, Some(&old), 0, 70)?;
        assert_eq!(keep.expires(), Some("2027-03-01"));
        let mut redate = retag.clone();
        redate.expires = Some("2027-06-30".into());
        assert_eq!(
            build(&redate, Some(&old), 0, 80)?.expires(),
            Some("2027-06-30")
        );
        redate.expires = Some(String::new());
        assert_eq!(build(&redate, Some(&old), 0, 90)?.expires(), None);
        redate.expires = Some("next year".into());
        assert_eq!(
            build(&redate, Some(&old), 0, 90),
            Err(AppError::InvalidItem)
        );
        Ok(())
    }

    #[test]
    fn a_passkey_is_shown_without_its_key_and_can_be_removed() {
        let mut item = Item {
            item_type: ItemType::Login,
            created_ms: 0,
            modified_ms: 0,
            fields: vec![
                Field::new(FieldKind::Title, "GitHub"),
                Field::new(FieldKind::Password, "pw"),
                Field::new(FieldKind::PasskeyRpId, "github.com"),
                Field::new(FieldKind::PasskeyCredentialId, "AAAA"),
                Field::new(FieldKind::PasskeyUserName, "maya"),
                Field::new(FieldKind::PasskeyPrivateKey, "secret-key"),
                Field::new(FieldKind::PasskeyAlgorithm, "-7"),
            ],
        };
        let id = ItemId::from_bytes([1; 16]);
        let shown = view(&id, &item);
        let key = shown.passkey.expect("a passkey");
        assert_eq!(
            (key.site.as_str(), key.user_name.as_str()),
            ("github.com", "maya")
        );
        // The key is in no field shown, and nowhere in what the page gets.
        let page = serde_json::to_string(&view(&id, &item)).unwrap_or_default();
        assert!(!page.contains("secret-key"));
        remove_passkey(&mut item).expect("removed");
        assert!(view(&id, &item).passkey.is_none());
        assert_eq!(first(&item, FieldKind::Password), Some("pw"));
        assert!(
            item.fields
                .iter()
                .all(|f| f.kind != FieldKind::PasskeyPrivateKey)
        );
        assert_eq!(remove_passkey(&mut item), Err(AppError::NotFound));
    }
}
