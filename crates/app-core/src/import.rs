//! Reads exports from other password managers: CSV files here, and the
//! richer native exports of Bitwarden, 1Password and KeePass through
//! [`crate::import_apps`] and [`crate::keepass`].
//!
//! The format is recognised from the header row, so files from Bitwarden,
//! 1Password, Chrome, Edge, Firefox, Safari, LastPass, KeePass, KeePassXC,
//! Dashlane, NordPass, Proton Pass and similar exports all work. Folders
//! and tags become tags, and Bitwarden's custom fields hidden fields. Every value is held in memory that is wiped when dropped,
//! and nothing from the file goes to the window except titles and counts.

use std::collections::BTreeSet;

use serde::Serialize;
use vault_core::{Field, FieldKind, Item, ItemType, MAX_LABEL_BYTES, MAX_VALUE_BYTES};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::import_apps::{cut, host};

/// Largest file accepted.
pub const MAX_FILE_BYTES: u64 = 128 << 20;
/// Most rows accepted.
const MAX_ROWS: usize = 10_000;

/// Header names for each field, lowercase, in order of preference.
const TITLE: &[&str] = &["title", "name"];
const USERNAME: &[&str] = &["username", "login_username", "login", "email", "username2"];
const PASSWORD: &[&str] = &["password", "login_password"];
const URL: &[&str] = &["url", "login_uri", "website", "uri", "web site", "hostname"];
const NOTES: &[&str] = &["notes", "note", "extra", "comments"];
const TOTP: &[&str] = &[
    "totp",
    "login_totp",
    "otpauth",
    "otpsecret",
    "otp",
    "one-time password",
];
const TYPE: &[&str] = &["type"];
const FOLDER: &[&str] = &[
    "folder",
    "grouping",
    "group",
    "category",
    "collection",
    "vault",
];
const TAGS: &[&str] = &["tags", "tag", "labels"];
/// Bitwarden's custom fields: one `name: value` per line.
const CUSTOM: &[&str] = &["fields"];

/// Folder names that mean "no folder".
const NO_FOLDER: &[&str] = &["(none)", "root", "none", "unfiled"];

/// Most custom fields kept from one row.
const MAX_CUSTOM: usize = 50;

/// What an import file holds, shown before anything is saved.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    /// The app the file most likely came from.
    pub source: &'static str,
    /// Logins found.
    pub logins: usize,
    /// Secure notes found.
    pub notes: usize,
    /// Cards, identities and other items found.
    pub others: usize,
    /// Rows left out because they were empty or unreadable.
    pub skipped: usize,
    /// Different folders and tags found, kept as tags.
    pub folders: usize,
    /// Custom fields found, kept as hidden fields.
    pub custom_fields: usize,
    /// The first few titles, so the user can check it is the right file.
    pub sample: Vec<String>,
}

/// A parsed file: the items and the preview.
pub struct Parsed {
    /// Items to import.
    pub items: Vec<Item>,
    /// What to show the user.
    pub preview: Preview,
}

impl core::fmt::Debug for Parsed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Parsed")
            .field("preview", &self.preview)
            .finish_non_exhaustive()
    }
}

fn find(headers: &[String], names: &[&str]) -> Option<usize> {
    names
        .iter()
        .find_map(|n| headers.iter().position(|h| h == n))
}

fn source(headers: &[String]) -> &'static str {
    let has = |h: &str| headers.iter().any(|x| x == h);
    if has("login_uri") && has("login_password") {
        "Bitwarden"
    } else if has("otpauth") && has("archived") {
        "1Password"
    } else if has("httprealm") || has("formactionorigin") {
        "Firefox"
    } else if has("grouping") && has("extra") {
        "LastPass"
    } else if has("group") && has("title") && has("last modified") {
        "KeePass or KeePassXC"
    } else if has("username2") || has("otpsecret") {
        "Dashlane"
    } else if has("vault") && has("createtime") {
        "Proton Pass"
    } else if has("name") && has("url") && has("note") && headers.len() <= 5 {
        "Chrome, Edge or Brave"
    } else if has("title") && has("otpauth") {
        "Safari"
    } else {
        "a CSV file"
    }
}

/// Reads Bitwarden's custom fields, one `name: value` per line.
fn custom_fields(text: &str) -> Vec<Field> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(": ").or_else(|| line.split_once(':'))?;
            let (name, value) = (name.trim(), value.trim());
            (!name.is_empty() && !value.is_empty()).then(|| {
                Field::labelled(
                    FieldKind::CustomConcealed,
                    cut(name, MAX_LABEL_BYTES),
                    cut(value, MAX_VALUE_BYTES),
                )
            })
        })
        .take(MAX_CUSTOM)
        .collect()
}

fn value(record: &csv::StringRecord, index: Option<usize>) -> Option<Zeroizing<String>> {
    // Values longer than an item allows are cut at a character boundary.
    let v = cut(record.get(index?)?.trim(), MAX_VALUE_BYTES);
    (!v.is_empty()).then(|| Zeroizing::new(v.to_owned()))
}

/// Parses a CSV export.
///
/// # Errors
///
/// Returns [`AppError::ImportUnreadable`] if it is not a CSV file with a
/// password or notes column, or [`AppError::ImportTooLarge`].
pub fn parse(bytes: &[u8], now_ms: u64) -> Result<Parsed, AppError> {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::None)
        .from_reader(text);
    let headers: Vec<String> = reader
        .headers()
        .map_err(|_| AppError::ImportUnreadable)?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let col = |names| find(&headers, names);
    let (title, username, password, url, notes, totp, kind) = (
        col(TITLE),
        col(USERNAME),
        col(PASSWORD),
        col(URL),
        col(NOTES),
        col(TOTP),
        col(TYPE),
    );
    let (folder, tags, custom) = (col(FOLDER), col(TAGS), col(CUSTOM));
    let mut folders = BTreeSet::new();
    let mut custom_count = 0_usize;
    if password.is_none() && notes.is_none() {
        return Err(AppError::ImportUnreadable);
    }

    let mut items = Vec::new();
    let mut skipped = 0_usize;
    let mut record = csv::StringRecord::new();
    loop {
        match reader.read_record(&mut record) {
            Ok(false) => break,
            Ok(true) => {}
            Err(_) => {
                skipped = skipped.saturating_add(1);
                continue;
            }
        }
        if items.len() >= MAX_ROWS {
            return Err(AppError::ImportTooLarge);
        }
        let get = |i| value(&record, i);
        let (pw, user, link, note, code) = (
            get(password),
            get(username),
            get(url),
            get(notes),
            get(totp),
        );
        let is_note = get(kind).is_some_and(|k| {
            matches!(
                k.to_lowercase().as_str(),
                "note" | "securenote" | "secure note" | "2"
            )
        }) || (pw.is_none() && user.is_none() && link.is_none() && note.is_some());
        let heading = get(title)
            .map(|t| t.to_string())
            .or_else(|| link.as_deref().and_then(|l| host(l)))
            .or_else(|| user.as_ref().map(|u| u.to_string()));
        let Some(heading) = heading else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        if pw.is_none() && note.is_none() && user.is_none() {
            skipped = skipped.saturating_add(1);
            continue;
        }
        let mut fields = vec![Field::new(FieldKind::Title, &heading)];
        for (kind, v) in [
            (FieldKind::Username, user),
            (FieldKind::Password, pw),
            (FieldKind::Url, link),
            (FieldKind::TotpSecret, code),
            (FieldKind::Notes, note),
        ] {
            if let Some(v) = v {
                fields.push(Field::new(kind, &v));
            }
        }
        let extra = get(custom).map(|c| custom_fields(&c)).unwrap_or_default();
        custom_count = custom_count.saturating_add(extra.len());
        fields.extend(extra);
        let mut item_tags: Vec<String> = Vec::new();
        if let Some(f) = get(folder).filter(|f| !NO_FOLDER.contains(&f.to_lowercase().as_str())) {
            item_tags.push(f.to_string());
        }
        if let Some(t) = get(tags) {
            item_tags.extend(t.split([',', ';']).map(|t| t.trim().to_owned()));
        }
        for tag in &item_tags {
            if !tag.is_empty() {
                folders.insert(tag.to_lowercase());
            }
        }
        let mut item = Item {
            item_type: if is_note {
                ItemType::SecureNote
            } else {
                ItemType::Login
            },
            created_ms: now_ms,
            modified_ms: now_ms,
            fields,
        };
        item.set_tags(item_tags.iter().map(String::as_str));
        items.push(item);
    }
    if items.is_empty() {
        return Err(AppError::ImportUnreadable);
    }
    Ok(parsed(
        source(&headers),
        items,
        skipped,
        folders.len(),
        custom_count,
    ))
}

/// `items` with the preview that describes them.
pub fn parsed(
    source: &'static str,
    items: Vec<Item>,
    skipped: usize,
    folders: usize,
    custom_fields: usize,
) -> Parsed {
    let count = |t: ItemType| items.iter().filter(|i| i.item_type == t).count();
    let (logins, notes) = (count(ItemType::Login), count(ItemType::SecureNote));
    let sample = items
        .iter()
        .take(5)
        .filter_map(|i| i.fields.first().map(|f| f.value.to_string()))
        .collect();
    Parsed {
        preview: Preview {
            source,
            logins,
            notes,
            others: items.len().saturating_sub(logins).saturating_sub(notes),
            skipped,
            folders,
            custom_fields,
            sample,
        },
        items,
    }
}

/// What kind of file an import is, from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A BlackBoxus export, opened with its export password.
    BlackBoxus,
    /// A KeePass database, opened with its master password.
    KeePass,
    /// Anything read without a password.
    Plain,
}

/// Says what kind of file `bytes` is.
#[must_use]
pub fn kind(bytes: &[u8]) -> Kind {
    if vault_core::export::is_export(bytes) {
        Kind::BlackBoxus
    } else if crate::keepass::is_kdbx(bytes) {
        Kind::KeePass
    } else {
        Kind::Plain
    }
}

/// Reads any file that needs no password: a KeePass XML export, a
/// Credential Exchange (CXF) export, a Bitwarden JSON export, a 1Password
/// `.1pux` file, or a CSV file.
///
/// # Errors
///
/// As for [`parse`], plus [`AppError::ImportPasswordProtected`].
pub fn parse_any(bytes: &[u8], now_ms: u64) -> Result<Parsed, AppError> {
    if crate::import_apps::is_zip(bytes) {
        crate::import_apps::one_password(bytes, now_ms)
    } else if crate::keepass::is_xml(bytes) {
        crate::keepass::from_xml(bytes, None, now_ms)
    } else if crate::cxf::is_cxf(bytes) {
        crate::cxf::read(bytes, now_ms)
    } else if crate::import_apps::is_bitwarden(bytes) {
        crate::import_apps::bitwarden(bytes, now_ms)
    } else {
        parse(bytes, now_ms)
    }
}

/// A fingerprint of an item's content: its type, title and fields, in any
/// order, ignoring when it was made. Equal fingerprints mean the same item.
fn content_key(item: &Item) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut fields: Vec<[u8; 32]> = item
        .fields
        .iter()
        .map(|f| {
            let mut h = Sha256::new();
            h.update(format!("{:?}", f.kind).as_bytes());
            h.update([0]);
            h.update((f.label.len() as u64).to_be_bytes());
            h.update(f.label.as_bytes());
            h.update(f.value.as_bytes());
            h.finalize().into()
        })
        .collect();
    fields.sort_unstable();
    let mut h = Sha256::new();
    h.update(format!("{:?}", item.item_type).as_bytes());
    for f in &fields {
        h.update(f);
    }
    h.finalize().into()
}

/// For each item in `new`, whether exactly the same item is already in
/// `existing`, or earlier in `new` itself. Importing the same file twice
/// then adds nothing the second time; an item that differs at all (a
/// changed password, say) is still imported.
pub fn already_there(new: &[Item], existing: &[Item]) -> Vec<bool> {
    let mut seen: std::collections::HashSet<[u8; 32]> = existing.iter().map(content_key).collect();
    new.iter()
        .map(|item| !seen.insert(content_key(item)))
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn items_already_in_the_vault_are_found() {
        let login = |title: &str, password: &str, at: u64| Item {
            item_type: ItemType::Login,
            created_ms: at,
            modified_ms: at,
            fields: vec![
                Field::new(FieldKind::Title, title),
                Field::new(FieldKind::Username, "sam"),
                Field::new(FieldKind::Password, password),
            ],
        };
        let mut reordered = login("Mail", "pw1", 9);
        reordered.fields.reverse();
        let existing = vec![login("Mail", "pw1", 1)];
        let new = vec![
            reordered,               // same content, other order and time
            login("Mail", "pw2", 2), // a changed password is imported
            login("Bank", "pw3", 3), // new
            login("Bank", "pw3", 4), // a repeat within the file
        ];
        assert_eq!(
            super::already_there(&new, &existing),
            vec![true, false, false, true]
        );
    }

    use super::*;

    fn field(item: &Item, kind: FieldKind) -> Option<&str> {
        item.fields
            .iter()
            .find(|f| f.kind == kind)
            .map(|f| f.value.as_str())
    }

    fn labelled<'a>(item: &'a Item, label: &str) -> Option<(&'a str, FieldKind)> {
        item.fields
            .iter()
            .find(|f| f.label == label)
            .map(|f| (f.value.as_str(), f.kind))
    }

    #[test]
    fn folders_tags_and_custom_fields() -> Result<(), AppError> {
        let csv = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                   Work,,login,VPN,,\"PIN: 4321\nRegion: eu-west\",0,https://vpn.example,alex,pw,\n\
                   ,,login,Mail,,,0,https://mail.example,alex,pw2,\n\
                   Work,,login,Wiki,,bad line,0,https://wiki.example,alex,pw3,\n";
        let p = parse(csv.as_bytes(), 7)?;
        assert_eq!((p.preview.folders, p.preview.custom_fields), (1, 2));
        let vpn = p.items.first().ok_or(AppError::Internal)?;
        assert_eq!(vpn.tags(), vec!["Work"]);
        assert_eq!(
            labelled(vpn, "PIN"),
            Some(("4321", FieldKind::CustomConcealed))
        );
        assert_eq!(
            labelled(vpn, "Region"),
            Some(("eu-west", FieldKind::CustomConcealed))
        );
        let mail = p.items.get(1).ok_or(AppError::Internal)?;
        assert!(mail.tags().is_empty());

        let lastpass = "url,username,password,totp,extra,name,grouping,fav\n\
                        https://a.example,u,p,,,A,(none),0\n\
                        https://b.example,u,p,,,B,Shopping,0\n";
        let p = parse(lastpass.as_bytes(), 1)?;
        assert_eq!(p.preview.folders, 1);
        let one = "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\n\
                   Mail,https://mail.example,alex,pw,,false,false,\"home, email\",\n";
        let p = parse(one.as_bytes(), 1)?;
        let mail = p.items.first().ok_or(AppError::Internal)?;
        assert_eq!(mail.tags(), vec!["home", "email"]);
        Ok(())
    }

    #[test]
    fn bitwarden() -> Result<(), AppError> {
        let csv = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                   ,,login,Northwind Bank,,,0,https://northwind.example,alex,\"pa,ss\"\"word\",\n\
                   ,,note,Wi-Fi,\"Network: Lantern\nKey: 1234\",,0,,,,\n";
        let p = parse(csv.as_bytes(), 7)?;
        assert_eq!(p.preview.source, "Bitwarden");
        assert_eq!((p.preview.logins, p.preview.notes), (1, 1));
        let bank = p.items.first().ok_or(AppError::Internal)?;
        assert_eq!(field(bank, FieldKind::Password), Some("pa,ss\"word"));
        assert_eq!(
            field(bank, FieldKind::Url),
            Some("https://northwind.example")
        );
        let wifi = p.items.get(1).ok_or(AppError::Internal)?;
        assert_eq!(wifi.item_type, ItemType::SecureNote);
        assert_eq!(
            field(wifi, FieldKind::Notes),
            Some("Network: Lantern\nKey: 1234")
        );
        Ok(())
    }

    #[test]
    fn chrome_with_a_byte_order_mark() -> Result<(), AppError> {
        let csv = "\u{feff}name,url,username,password,note\n\
                   ,https://www.mail.example/login,alex,secret,\n";
        let p = parse(csv.as_bytes(), 1)?;
        assert_eq!(p.preview.source, "Chrome, Edge or Brave");
        assert_eq!(p.preview.sample, ["mail.example"]);
        Ok(())
    }

    #[test]
    fn firefox_and_onepassword() -> Result<(), AppError> {
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
                       \"https://shop.example\",\"sam\",\"pw1\",,\"\",\"{1}\",\"1\",\"1\",\"1\"\n";
        assert_eq!(parse(firefox.as_bytes(), 1)?.preview.source, "Firefox");
        let one = "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\n\
                   Mail,https://mail.example,alex,pw,otpauth://totp/x?secret=ABC,false,false,,hi\n";
        let p = parse(one.as_bytes(), 1)?;
        assert_eq!(p.preview.source, "1Password");
        let mail = p.items.first().ok_or(AppError::Internal)?;
        assert_eq!(
            field(mail, FieldKind::TotpSecret),
            Some("otpauth://totp/x?secret=ABC")
        );
        Ok(())
    }

    #[test]
    fn rejects_other_files_and_skips_empty_rows() {
        assert_eq!(
            parse(b"a,b,c\n1,2,3\n", 1).err(),
            Some(AppError::ImportUnreadable)
        );
        assert_eq!(parse(b"", 1).err(), Some(AppError::ImportUnreadable));
        let p = parse(b"name,url,username,password\n,,,\nx,,,pw\n", 1);
        assert!(p.is_ok_and(|p| p.preview.skipped == 1 && p.items.len() == 1));
    }
}
