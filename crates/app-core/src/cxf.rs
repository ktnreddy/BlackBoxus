//! Credential Exchange (FIDO Alliance CXF 1.0): moving logins, passkeys,
//! cards, addresses and notes to and from other password managers.
//!
//! [`read`] turns another app's export into items for the usual import
//! screen; [`write`] turns the vaults into one for another app. On Android
//! and Apple's systems the operating system carries the JSON between the
//! two apps, encrypted; it can also be a file. The format is the one at
//! <https://fidoalliance.org/specs/cx/cxf-v1.0-ps-20250814.html>.
//!
//! A CXF item can hold several credentials (a password, a passkey and a
//! one-time code for one site); they become one login. A card or address
//! in the same item becomes an item of its own.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use serde_json::{Map, Value, json};
use vault_core::{FieldKind, Item, ItemType};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::import::Parsed;
use crate::import_apps::{Collected, Draft};

/// Who we are in an export.
const EXPORTER_RP_ID: &str = "blackboxus.pages.dev";
const EXPORTER_NAME: &str = "BlackBoxus";

/// Whether `bytes` look like a CXF export: a JSON object with the
/// header's `exporterRpId` and `accounts`.
#[must_use]
pub fn is_cxf(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes.get(..bytes.len().min(4096)).unwrap_or(&[]));
    text.trim_start().starts_with('{')
        && text.contains("\"exporterRpId\"")
        && text.contains("\"accounts\"")
        || serde_json::from_slice::<Value>(bytes)
            .ok()
            .is_some_and(|v| {
                v.get("exporterRpId").is_some() && v.get("accounts").is_some_and(Value::is_array)
            })
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// An editable field's value (`{fieldType, value}`), or a plain string.
fn field<'a>(v: &'a Value, key: &str) -> &'a str {
    match v.get(key) {
        Some(Value::String(s)) => s,
        Some(f) => text(f, "value"),
        None => "",
    }
}

/// The algorithm of a PKCS#8 private key: ES256 or EdDSA.
fn algorithm(pkcs8: &[u8]) -> Option<i64> {
    use p256::pkcs8::DecodePrivateKey as _;
    if p256::ecdsa::SigningKey::from_pkcs8_der(pkcs8).is_ok() {
        Some(-7)
    } else if ed25519_dalek::SigningKey::from_pkcs8_der(pkcs8).is_ok() {
        Some(-8)
    } else {
        None
    }
}

/// A one-time code as BlackBoxus keeps it: the bare secret for the usual
/// settings, an `otpauth://` link otherwise.
fn totp_text(c: &Value) -> String {
    let secret = text(c, "secret").replace(' ', "");
    let period = c.get("period").and_then(Value::as_u64).unwrap_or(30);
    let digits = c.get("digits").and_then(Value::as_u64).unwrap_or(6);
    let algorithm = text(c, "algorithm").to_lowercase();
    let algorithm = if algorithm.is_empty() {
        "sha1".to_owned()
    } else {
        algorithm
    };
    if period == 30 && digits == 6 && algorithm == "sha1" {
        return secret;
    }
    let label = [text(c, "issuer"), text(c, "username")]
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.replace([':', '?', '&', '/', '#'], " "))
        .collect::<Vec<_>>()
        .join(":");
    format!(
        "otpauth://totp/{}?secret={secret}&period={period}&digits={digits}&algorithm={}",
        if label.is_empty() {
            "code".to_owned()
        } else {
            label.replace(' ', "%20")
        },
        algorithm.to_uppercase(),
    )
}

/// The issuer and account name in an `otpauth://` link's label.
fn totp_label(text: &str) -> (Option<String>, Option<String>) {
    let Some(rest) = text.strip_prefix("otpauth://totp/") else {
        return (None, None);
    };
    let label = rest.split('?').next().unwrap_or("").replace("%20", " ");
    let label = label.trim();
    if label.is_empty() || label == "code" {
        return (None, None);
    }
    match label.split_once(':') {
        Some((issuer, name)) => (
            Some(issuer.trim().to_owned()).filter(|s| !s.is_empty()),
            Some(name.trim().to_owned()).filter(|s| !s.is_empty()),
        ),
        None => (None, Some(label.to_owned())),
    }
}

/// `YYYY-MM` as BlackBoxus shows an expiry: `MM/YYYY`.
fn expiry_text(year_month: &str) -> String {
    match year_month.split_once('-') {
        Some((y, m)) if y.len() == 4 && !m.is_empty() => format!("{m:0>2}/{y}"),
        _ => year_month.to_owned(),
    }
}

/// The titles of the collections each item is in, by item ID.
fn collections(account: &Value, into: &mut std::collections::HashMap<String, Vec<String>>) {
    fn walk(c: &Value, into: &mut std::collections::HashMap<String, Vec<String>>, depth: usize) {
        if depth > 8 {
            return;
        }
        let title = text(c, "title");
        for linked in c
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = text(linked, "item");
            if !id.is_empty() && !title.is_empty() {
                into.entry(id.to_owned())
                    .or_default()
                    .push(title.to_owned());
            }
        }
        for sub in c
            .get("subCollections")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk(sub, into, depth.saturating_add(1));
        }
    }
    for c in account
        .get("collections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        walk(c, into, 0);
    }
}

/// Reads a CXF export into items for the import screen.
///
/// # Errors
///
/// Returns [`AppError::ImportUnreadable`] if it isn't one or holds
/// nothing, or [`AppError::ImportTooLarge`].
pub fn read(bytes: &[u8], now_ms: u64) -> Result<Parsed, AppError> {
    let root: Value = serde_json::from_slice(bytes).map_err(|_| AppError::ImportUnreadable)?;
    let accounts = root
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or(AppError::ImportUnreadable)?;
    let mut out = Collected::new("Credential Exchange", now_ms);
    for account in accounts {
        let mut folders = std::collections::HashMap::new();
        collections(account, &mut folders);
        for item in account
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for draft in item_drafts(item, folders.get(text(item, "id"))) {
                out.push(draft)?;
            }
        }
    }
    out.finish()
}

/// The items one CXF item becomes.
fn item_drafts(item: &Value, folders: Option<&Vec<String>>) -> Vec<Draft> {
    let seconds = |key: &str| {
        item.get(key)
            .and_then(Value::as_u64)
            .map(|s| s.saturating_mul(1000))
    };
    let new = |kind: ItemType| {
        let mut d = Draft::new(kind);
        d.title(text(item, "title"));
        d.favorite(
            item.get("favorite")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        d.times(seconds("creationAt"), seconds("modifiedAt"));
        for tag in item
            .get("tags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            d.tag(tag);
        }
        for folder in folders.into_iter().flatten() {
            d.tag(folder);
        }
        d
    };
    let credentials: Vec<&Value> = item
        .get("credentials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let has = |kind: &str| credentials.iter().any(|c| text(c, "type") == kind);
    let mut login =
        (has("basic-auth") || has("passkey") || has("totp")).then(|| new(ItemType::Login));
    let mut others: Vec<Draft> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut custom: Vec<(String, String, bool)> = Vec::new();

    if let Some(d) = login.as_mut() {
        let urls: Vec<&str> = item
            .get("scope")
            .and_then(|s| s.get("urls"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if let Some(first) = urls.first() {
            d.add(FieldKind::Url, first);
        }
        for more in urls.iter().skip(1) {
            custom.push(("Website".into(), (*more).to_owned(), false));
        }
    }
    for c in &credentials {
        match text(c, "type") {
            "basic-auth" => {
                if let Some(d) = login.as_mut() {
                    if !d.has(FieldKind::Username) {
                        d.add(FieldKind::Username, field(c, "username"));
                    }
                    if !d.has(FieldKind::Password) {
                        d.add(FieldKind::Password, field(c, "password"));
                    }
                }
            }
            "passkey" => {
                let Some(d) = login.as_mut() else { continue };
                let key = B64URL
                    .decode(text(c, "key").trim_end_matches('='))
                    .ok()
                    .map(Zeroizing::new);
                let (Some(key), false) = (key, d.has(FieldKind::PasskeyCredentialId)) else {
                    continue;
                };
                let Some(alg) = algorithm(&key) else { continue };
                let rp_id = text(c, "rpId");
                if rp_id.is_empty() || text(c, "credentialId").is_empty() {
                    continue;
                }
                if !d.has(FieldKind::Url) {
                    d.add(FieldKind::Url, &format!("https://{rp_id}"));
                }
                if !d.has(FieldKind::Username) {
                    d.add(FieldKind::Username, text(c, "username"));
                }
                d.add(FieldKind::PasskeyRpId, rp_id);
                d.add(
                    FieldKind::PasskeyCredentialId,
                    text(c, "credentialId").trim_end_matches('='),
                );
                d.add(
                    FieldKind::PasskeyUserHandle,
                    text(c, "userHandle").trim_end_matches('='),
                );
                d.add(FieldKind::PasskeyUserName, text(c, "username"));
                d.add(
                    FieldKind::PasskeyUserDisplayName,
                    text(c, "userDisplayName"),
                );
                d.add(FieldKind::PasskeyPrivateKey, &B64URL.encode(key.as_slice()));
                d.add(FieldKind::PasskeyAlgorithm, &alg.to_string());
            }
            "totp" => {
                if let Some(d) = login.as_mut().filter(|d| !d.has(FieldKind::TotpSecret)) {
                    d.add(FieldKind::TotpSecret, &totp_text(c));
                }
            }
            "credit-card" => {
                let mut d = new(ItemType::Card);
                d.add(FieldKind::CardholderName, field(c, "fullName"));
                d.add(FieldKind::CardNumber, &field(c, "number").replace(' ', ""));
                d.add(FieldKind::CardExpiry, &expiry_text(field(c, "expiryDate")));
                d.add(FieldKind::CardSecurityCode, field(c, "verificationNumber"));
                d.custom("PIN", field(c, "pin"), true);
                d.custom("Card type", field(c, "cardType"), false);
                d.custom("Valid from", &expiry_text(field(c, "validFrom")), false);
                others.push(d);
            }
            "address" => {
                let mut d = new(ItemType::Identity);
                let street = field(c, "streetAddress");
                let mut lines = street.lines();
                d.custom("Address", lines.next().unwrap_or(""), false);
                d.custom(
                    "Address line 2",
                    &lines.collect::<Vec<_>>().join(", "),
                    false,
                );
                d.custom("City", field(c, "city"), false);
                d.custom("State or region", field(c, "territory"), false);
                d.custom("Postal code", field(c, "postalCode"), false);
                d.custom("Country", field(c, "country"), false);
                d.custom("Phone", field(c, "tel"), false);
                others.push(d);
            }
            "note" => notes.push(field(c, "content").to_owned()),
            "custom-fields" => {
                for f in c
                    .get("fields")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let concealed = text(f, "fieldType") == "concealed-string";
                    custom.push((
                        text(f, "label").to_owned(),
                        text(f, "value").to_owned(),
                        concealed,
                    ));
                }
            }
            // Wi-Fi, SSH keys, documents and the rest: kept as text when
            // they have fields we can read, so nothing is silently lost.
            other => {
                if let Some(map) = c.as_object() {
                    for (key, value) in map.iter().filter(|(k, _)| k.as_str() != "type") {
                        let v = match value {
                            Value::String(s) => s.clone(),
                            Value::Object(_) => text(value, "value").to_owned(),
                            _ => continue,
                        };
                        let concealed = value.get("fieldType").and_then(Value::as_str)
                            == Some("concealed-string");
                        custom.push((format!("{other} {key}"), v, concealed));
                    }
                }
            }
        }
    }
    let mut drafts: Vec<Draft> = login.into_iter().chain(others).collect();
    if drafts.is_empty() && (!notes.is_empty() || !custom.is_empty()) {
        drafts.push(new(ItemType::SecureNote));
    }
    if let Some(first) = drafts.first_mut() {
        for (label, value, concealed) in &custom {
            first.custom(label, value, *concealed);
        }
        let joined = notes
            .iter()
            .map(|n| n.trim_end())
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        first.add(FieldKind::Notes, &joined);
    }
    drafts
}

fn editable(kind: &str, value: &str) -> Value {
    json!({ "fieldType": kind, "value": value })
}

fn random_id() -> Result<String, AppError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| AppError::Internal)?;
    Ok(B64URL.encode(bytes))
}

/// `MM/YY`, `MM/YYYY` and the like as CXF's `YYYY-MM`.
fn year_month(expiry: &str) -> Option<String> {
    crate::autofill::expiry_parts(expiry).map(|(m, y)| format!("{y}-{m}"))
}

/// Puts `key` in `map` as a string field unless `value` is empty.
fn put(map: &mut Map<String, Value>, key: &str, kind: &str, value: Option<&str>) {
    if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
        map.insert(key.into(), editable(kind, v));
    }
}

/// One BlackBoxus item as a CXF item, or `None` for what CXF can't hold.
fn item_json(item: &Item) -> Result<Option<Value>, AppError> {
    let get = |kind: FieldKind| crate::autofill::first(item, kind);
    let mut credentials = Vec::new();
    let mut scope = None;
    let mut coded_country = false;
    match item.item_type {
        ItemType::Login => {
            let mut basic = Map::new();
            basic.insert("type".into(), json!("basic-auth"));
            put(&mut basic, "username", "string", get(FieldKind::Username));
            put(
                &mut basic,
                "password",
                "concealed-string",
                get(FieldKind::Password),
            );
            if basic.len() > 1 {
                credentials.push(Value::Object(basic));
            }
            if let (Some(rp_id), Some(id), Some(key)) = (
                get(FieldKind::PasskeyRpId),
                get(FieldKind::PasskeyCredentialId),
                get(FieldKind::PasskeyPrivateKey),
            ) {
                credentials.push(json!({
                    "type": "passkey",
                    "credentialId": id,
                    "rpId": rp_id,
                    "username": get(FieldKind::PasskeyUserName).unwrap_or(""),
                    "userDisplayName": get(FieldKind::PasskeyUserDisplayName).unwrap_or(""),
                    "userHandle": get(FieldKind::PasskeyUserHandle).unwrap_or(""),
                    "key": key,
                }));
            }
            if let Some(text) = get(FieldKind::TotpSecret)
                && let Ok(totp) = crate::totp::Totp::parse(text)
            {
                let (secret, algorithm, digits, period) = totp.parts();
                let (issuer, name) = totp_label(text);
                let mut code = json!({
                    "type": "totp",
                    "secret": secret.as_str(),
                    "period": period,
                    "digits": digits,
                    "algorithm": algorithm,
                    "username": name.unwrap_or_else(|| get(FieldKind::Username).unwrap_or("").to_owned()),
                });
                if let (Some(issuer), Value::Object(map)) = (issuer, &mut code) {
                    map.insert("issuer".into(), json!(issuer));
                }
                credentials.push(code);
            }
            let urls: Vec<&str> = item
                .fields
                .iter()
                .filter(|f| f.kind == FieldKind::Url)
                .map(|f| f.value.as_str())
                .collect();
            if !urls.is_empty() {
                scope = Some(json!({ "urls": urls, "androidApps": [] }));
            }
        }
        ItemType::Card => {
            let mut card = Map::new();
            card.insert("type".into(), json!("credit-card"));
            put(
                &mut card,
                "number",
                "concealed-string",
                get(FieldKind::CardNumber),
            );
            put(
                &mut card,
                "fullName",
                "string",
                get(FieldKind::CardholderName),
            );
            put(
                &mut card,
                "verificationNumber",
                "concealed-string",
                get(FieldKind::CardSecurityCode),
            );
            if let Some(ym) = get(FieldKind::CardExpiry).and_then(year_month) {
                card.insert("expiryDate".into(), editable("year-month", &ym));
            }
            credentials.push(Value::Object(card));
        }
        ItemType::Identity => {
            let parts = crate::autofill::address_parts(item);
            let part = |p: &str| parts.get(p).and_then(Value::as_str);
            let mut address = Map::new();
            address.insert("type".into(), json!("address"));
            let street = [part("street"), part("line2")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n");
            put(&mut address, "streetAddress", "string", Some(&street));
            put(&mut address, "postalCode", "string", part("postal_code"));
            put(&mut address, "city", "string", part("city"));
            put(&mut address, "tel", "string", part("phone"));
            // Only real codes go in the coded fields; names stay as text.
            let country = part("country").unwrap_or("");
            coded_country = country.len() == 2 && country.chars().all(|c| c.is_ascii_alphabetic());
            if coded_country {
                put(
                    &mut address,
                    "country",
                    "country-code",
                    Some(&country.to_uppercase()),
                );
            }
            credentials.push(Value::Object(address));
        }
        ItemType::SecureNote | ItemType::ApiCredential => {}
        _ => return Ok(None),
    }
    // Everything else the item holds: notes, and named fields not used
    // above (an address's country name, say), so nothing is left behind.
    if let Some(notes) = get(FieldKind::Notes).filter(|n| !n.trim().is_empty()) {
        credentials.push(json!({ "type": "note", "content": editable("string", notes) }));
    }
    let custom: Vec<Value> = item
        .fields
        .iter()
        .filter(|f| {
            matches!(f.kind, FieldKind::CustomText | FieldKind::CustomConcealed)
                && !f.value.trim().is_empty()
        })
        .filter(|f| {
            // An address's parts already written above.
            item.item_type != ItemType::Identity
                || !(matches!(
                    f.label.trim().to_lowercase().as_str(),
                    "address" | "address line 2" | "city" | "postal code" | "phone"
                ) || coded_country && f.label.trim().eq_ignore_ascii_case("country"))
        })
        .map(|f| {
            let kind = if f.kind == FieldKind::CustomConcealed {
                "concealed-string"
            } else {
                "string"
            };
            json!({ "fieldType": kind, "value": f.value.as_str(), "label": f.label.as_str() })
        })
        .collect();
    if !custom.is_empty() {
        credentials.push(json!({ "type": "custom-fields", "fields": custom }));
    }
    if credentials.is_empty() {
        return Ok(None);
    }
    let mut out = json!({
        "id": random_id()?,
        "creationAt": item.created_ms / 1000,
        "modifiedAt": item.modified_ms / 1000,
        "title": crate::autofill::first(item, FieldKind::Title).unwrap_or("Untitled"),
        "favorite": item.is_favorite(),
        "credentials": credentials,
        "tags": item.tags(),
    });
    if let (Some(scope), Value::Object(map)) = (scope, &mut out) {
        map.insert("scope".into(), scope);
    }
    Ok(Some(out))
}

/// The items of the vaults, as a CXF export for `email`'s account. Items
/// in the trash are left out. Returns the JSON and how many items it holds.
///
/// # Errors
///
/// Returns [`AppError::Internal`] without randomness.
pub fn write(
    email: &str,
    items: &[Item],
    now_ms: u64,
) -> Result<(Zeroizing<String>, usize), AppError> {
    let mut out = Vec::new();
    for item in items.iter().filter(|i| i.is_active()) {
        if let Some(json) = item_json(item)? {
            out.push(json);
        }
    }
    let count = out.len();
    let header = json!({
        "version": { "major": 1, "minor": 0 },
        "exporterRpId": EXPORTER_RP_ID,
        "exporterDisplayName": EXPORTER_NAME,
        "timestamp": now_ms / 1000,
        "accounts": [{
            "id": random_id()?,
            "username": "",
            "email": email,
            "collections": [],
            "items": out,
        }],
    });
    let text = serde_json::to_string(&header).map_err(|_| AppError::Internal)?;
    Ok((Zeroizing::new(text), count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vault_core::Field;

    fn passkey_key() -> String {
        use p256::pkcs8::EncodePrivateKey as _;
        let key = p256::ecdsa::SigningKey::from_slice(&[7; 32]).expect("a key");
        B64URL.encode(key.to_pkcs8_der().expect("pkcs8").as_bytes())
    }

    fn sample() -> String {
        json!({
            "version": { "major": 1, "minor": 0 },
            "exporterRpId": "example.com",
            "exporterDisplayName": "Example Manager",
            "timestamp": 1_760_000_000,
            "accounts": [{
                "id": "YWNj", "username": "", "email": "maya@example.com",
                "collections": [{ "id": "Yw", "title": "Work", "items": [{ "item": "aTE" }] }],
                "items": [
                    {
                        "id": "aTE", "title": "GitHub", "favorite": true, "creationAt": 1_700_000_000,
                        "scope": { "urls": ["https://github.com/login"], "androidApps": [] },
                        "credentials": [
                            { "type": "basic-auth",
                              "username": { "fieldType": "string", "value": "maya" },
                              "password": { "fieldType": "concealed-string", "value": "quiet-harbor-7" } },
                            { "type": "passkey", "credentialId": "Y3JlZA", "rpId": "github.com",
                              "username": "maya", "userDisplayName": "Maya", "userHandle": "dXNlcg",
                              "key": passkey_key() },
                            { "type": "totp", "secret": "JBSWY3DPEHPK3PXP", "period": 30, "digits": 6, "algorithm": "sha1" },
                            { "type": "note", "content": { "fieldType": "string", "value": "Work account" } }
                        ]
                    },
                    {
                        "id": "aTI", "title": "Visa",
                        "credentials": [{ "type": "credit-card",
                            "number": { "fieldType": "concealed-string", "value": "4111 1111 1111 1111" },
                            "fullName": { "fieldType": "string", "value": "Maya Rao" },
                            "expiryDate": { "fieldType": "year-month", "value": "2029-03" },
                            "verificationNumber": { "fieldType": "concealed-string", "value": "123" } }]
                    },
                    {
                        "id": "aTM", "title": "Home",
                        "credentials": [{ "type": "address",
                            "streetAddress": { "fieldType": "string", "value": "12 Park Lane\nFlat 4" },
                            "city": { "fieldType": "string", "value": "Pune" },
                            "postalCode": { "fieldType": "string", "value": "411001" },
                            "country": { "fieldType": "country-code", "value": "IN" } }]
                    },
                    {
                        "id": "aTQ", "title": "Totp only",
                        "credentials": [{ "type": "totp", "secret": "JBSWY3DPEHPK3PXP", "period": 60,
                            "digits": 8, "algorithm": "sha256", "issuer": "Bank", "username": "maya" }]
                    }
                ]
            }]
        })
        .to_string()
    }

    #[test]
    fn an_export_from_another_app_is_read() -> Result<(), AppError> {
        let bytes = sample();
        assert!(is_cxf(bytes.as_bytes()));
        assert!(!is_cxf(b"name,url\n"));
        let parsed = read(bytes.as_bytes(), 1_800_000_000_000)?;
        let items = &parsed.items;
        assert_eq!(items.len(), 4);
        let login = items
            .iter()
            .find(|i| i.item_type == ItemType::Login && i.is_favorite())
            .ok_or(AppError::Internal)?;
        let get = |i: &Item, k| crate::autofill::first(i, k).unwrap_or("").to_owned();
        assert_eq!(get(login, FieldKind::Username), "maya");
        assert_eq!(get(login, FieldKind::Password), "quiet-harbor-7");
        assert_eq!(get(login, FieldKind::Url), "https://github.com/login");
        assert_eq!(get(login, FieldKind::TotpSecret), "JBSWY3DPEHPK3PXP");
        assert_eq!(get(login, FieldKind::PasskeyRpId), "github.com");
        assert_eq!(get(login, FieldKind::PasskeyAlgorithm), "-7");
        assert_eq!(get(login, FieldKind::Notes), "Work account");
        assert_eq!(login.tags(), vec!["Work"]);
        assert_eq!(login.created_ms, 1_700_000_000_000);
        let card = items
            .iter()
            .find(|i| i.item_type == ItemType::Card)
            .ok_or(AppError::Internal)?;
        assert_eq!(get(card, FieldKind::CardNumber), "4111111111111111");
        assert_eq!(get(card, FieldKind::CardExpiry), "03/2029");
        let home = items
            .iter()
            .find(|i| i.item_type == ItemType::Identity)
            .ok_or(AppError::Internal)?;
        let parts = crate::autofill::address_parts(home);
        assert_eq!(
            parts.get("street").and_then(Value::as_str),
            Some("12 Park Lane")
        );
        assert_eq!(parts.get("line2").and_then(Value::as_str), Some("Flat 4"));
        assert_eq!(parts.get("country").and_then(Value::as_str), Some("IN"));
        let bank = items
            .iter()
            .find(|i| get(i, FieldKind::Title) == "Totp only")
            .ok_or(AppError::Internal)?;
        assert!(get(bank, FieldKind::TotpSecret).starts_with("otpauth://totp/Bank:maya?"));
        assert!(crate::totp::Totp::parse(&get(bank, FieldKind::TotpSecret)).is_ok());
        Ok(())
    }

    #[test]
    fn what_we_write_reads_back_the_same() -> Result<(), AppError> {
        let parsed = read(sample().as_bytes(), 1_800_000_000_000)?;
        let mut items = parsed.items.clone();
        // An item in the trash isn't exported.
        let mut trashed = Item {
            item_type: ItemType::SecureNote,
            created_ms: 1,
            modified_ms: 1,
            fields: vec![
                Field::new(FieldKind::Title, "Gone"),
                Field::new(FieldKind::Notes, "x"),
            ],
        };
        trashed.set_trashed(Some(5));
        items.push(trashed);
        let (json, count) = write("maya@example.com", &items, 1_800_000_000_000)?;
        assert_eq!(count, 4);
        let back = read(json.as_bytes(), 1_800_000_000_000)?;
        let fields = |list: &[Item]| {
            let mut all: Vec<String> = list
                .iter()
                .flat_map(|i| {
                    i.fields
                        .iter()
                        .map(|f| format!("{:?}|{}|{}", f.kind, f.label, f.value.as_str()))
                })
                .collect();
            all.sort();
            all
        };
        assert_eq!(fields(&back.items), fields(&parsed.items));
        Ok(())
    }
}
