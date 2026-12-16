//! Passkeys: making them, keeping them in logins, and signing in with them
//! (docs/design/passkeys.md).
//!
//! A passkey is a key pair made for one site, its *relying party*, named
//! by its RP ID such as `github.com`. The private key is kept in the site's
//! login like its password, encrypted with the vault key, so it syncs and
//! shares like everything else and the server never sees it. To sign in,
//! the site sends a challenge and the private key signs it here; the key
//! itself never leaves this side.
//!
//! The system (Android's Credential Manager, iOS's AutoFill) says who is
//! asking: a web page by its origin, or an app by its package and signing
//! key. A passkey is only made or used for an RP ID that the asker may
//! speak for: a page on that site, or an app the site lists as its own
//! ([`crate::asset_links`]). Checking the person is present (fingerprint,
//! face or device PIN) is done by the app before it asks.
//!
//! Keys are ES256 (P-256) or EdDSA (Ed25519), the site's first choice of
//! the two. The signature counter is always 0, and the backed-up flags
//! are set, since a synced passkey can't keep a counter in step across
//! devices. Attestation is "none".

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vault_core::{Field, FieldKind, Item, ItemType};
use zeroize::Zeroizing;

use crate::autofill::first;
use crate::error::AppError;
use crate::state::AppState;

/// COSE algorithm numbers.
const ES256: i64 = -7;
const EDDSA: i64 = -8;

/// Authenticator data flags (WebAuthn §6.1).
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const BACKUP_ELIGIBLE: u8 = 0x08;
const BACKED_UP: u8 = 0x10;
const ATTESTED: u8 = 0x40;

/// Our authenticator's ID (AAGUID). All zeros: we don't name a make or
/// model, as with "none" attestation.
const AAGUID: [u8; 16] = [0; 16];

/// Who is asking, as the system reports it.
#[derive(Debug, Clone, Deserialize)]
pub struct Caller {
    /// A web page's origin (`https://github.com`), as a browser the system
    /// trusts reports it; or an app's (`android:apk-key-hash:…`).
    pub origin: String,
    /// An app's package name, when an app asks.
    #[serde(default)]
    pub package: Option<String>,
    /// The SHA-256 fingerprint of the app's signing certificate (hex).
    #[serde(default)]
    pub fingerprint: Option<String>,
}

// ----- Checking who may use which site's passkeys --------------------

/// A valid RP ID: a lowercase host name under a public suffix run by a
/// registry, never a bare suffix (`com`) or an address.
fn valid_rp_id(rp_id: &str) -> bool {
    crate::asset_links::fetchable(rp_id)
}

/// The host of an `https://` origin, without a port.
fn web_host(origin: &str) -> Option<&str> {
    let rest = origin.strip_prefix("https://")?;
    let host = rest.split(':').next()?;
    (!host.is_empty() && !host.contains('/')).then_some(host)
}

/// Whether a web page on `host` may use `rp_id`: the same name, or a name
/// under it (`accounts.github.com` for `github.com`), as WebAuthn allows.
fn host_may_use(host: &str, rp_id: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host == rp_id || host.ends_with(&format!(".{rp_id}"))
}

/// Whether `caller` may make or use passkeys for `rp_id`: a page on that
/// site, or an app the site lists as its own (which may mean fetching the
/// site's asset links file).
#[must_use]
pub fn caller_may_use(caller: &Caller, rp_id: &str) -> bool {
    if !valid_rp_id(rp_id) {
        return false;
    }
    if let Some(host) = web_host(&caller.origin) {
        return host_may_use(host, rp_id);
    }
    match (&caller.package, &caller.fingerprint) {
        (Some(package), Some(fingerprint))
            if caller.origin.starts_with("android:apk-key-hash:") =>
        {
            crate::asset_links::app_belongs_to(rp_id, package, fingerprint)
        }
        _ => false,
    }
}

// ----- A little CBOR (RFC 8949), only what WebAuthn needs ------------

fn cbor_head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xff => out.extend([m | 24, n as u8]),
        0x100..=0xffff => {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        }
        _ => {
            out.push(m | 27);
            out.extend(n.to_be_bytes());
        }
    }
}

fn cbor_int(out: &mut Vec<u8>, n: i64) {
    if n >= 0 {
        cbor_head(out, 0, n.unsigned_abs());
    } else {
        // -1 is 0, -2 is 1, and so on.
        cbor_head(out, 1, n.unsigned_abs().saturating_sub(1));
    }
}

fn cbor_bytes(out: &mut Vec<u8>, b: &[u8]) {
    cbor_head(out, 2, b.len() as u64);
    out.extend_from_slice(b);
}

fn cbor_text(out: &mut Vec<u8>, s: &str) {
    cbor_head(out, 3, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

// ----- Keys ----------------------------------------------------------

/// A new key pair.
struct NewKey {
    algorithm: i64,
    /// The private key, PKCS#8.
    private: Zeroizing<Vec<u8>>,
    /// The public key as COSE (in the attestation).
    cose: Vec<u8>,
    /// The public key as SubjectPublicKeyInfo (for the site's convenience).
    spki: Vec<u8>,
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, AppError> {
    let mut bytes = Zeroizing::new([0u8; N]);
    getrandom::fill(bytes.as_mut()).map_err(|_| AppError::Internal)?;
    Ok(bytes)
}

fn new_key(algorithm: i64) -> Result<NewKey, AppError> {
    use ed25519_dalek::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
    match algorithm {
        ES256 => {
            use p256::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
            // A random scalar; out of range is astronomically rare, but tried again.
            let key = loop {
                if let Ok(key) = p256::ecdsa::SigningKey::from_slice(random::<32>()?.as_ref()) {
                    break key;
                }
            };
            let public = key.verifying_key();
            let point = public.to_sec1_bytes();
            // Uncompressed: 0x04, then x and y.
            let (x, y) = (
                point.get(1..33).ok_or(AppError::Internal)?,
                point.get(33..65).ok_or(AppError::Internal)?,
            );
            let mut cose = Vec::new();
            cbor_head(&mut cose, 5, 5);
            cbor_int(&mut cose, 1); // kty
            cbor_int(&mut cose, 2); // EC2
            cbor_int(&mut cose, 3); // alg
            cbor_int(&mut cose, ES256);
            cbor_int(&mut cose, -1); // crv
            cbor_int(&mut cose, 1); // P-256
            cbor_int(&mut cose, -2);
            cbor_bytes(&mut cose, x);
            cbor_int(&mut cose, -3);
            cbor_bytes(&mut cose, y);
            Ok(NewKey {
                algorithm,
                private: Zeroizing::new(
                    key.to_pkcs8_der()
                        .map_err(|_| AppError::Internal)?
                        .as_bytes()
                        .to_vec(),
                ),
                cose,
                spki: public
                    .to_public_key_der()
                    .map_err(|_| AppError::Internal)?
                    .into_vec(),
            })
        }
        EDDSA => {
            let seed = random::<32>()?;
            let key = ed25519_dalek::SigningKey::from_bytes(&seed);
            let public = key.verifying_key();
            let mut cose = Vec::new();
            cbor_head(&mut cose, 5, 4);
            cbor_int(&mut cose, 1); // kty
            cbor_int(&mut cose, 1); // OKP
            cbor_int(&mut cose, 3); // alg
            cbor_int(&mut cose, EDDSA);
            cbor_int(&mut cose, -1); // crv
            cbor_int(&mut cose, 6); // Ed25519
            cbor_int(&mut cose, -2);
            cbor_bytes(&mut cose, public.as_bytes());
            Ok(NewKey {
                algorithm,
                private: Zeroizing::new(
                    key.to_pkcs8_der()
                        .map_err(|_| AppError::Internal)?
                        .as_bytes()
                        .to_vec(),
                ),
                cose,
                spki: public
                    .to_public_key_der()
                    .map_err(|_| AppError::Internal)?
                    .into_vec(),
            })
        }
        _ => Err(AppError::Internal),
    }
}

/// Signs `message` with a stored private key (PKCS#8): ES256 as a DER
/// ECDSA signature over its SHA-256, EdDSA as the plain 64 bytes.
fn sign(algorithm: i64, private: &[u8], message: &[u8]) -> Result<Vec<u8>, AppError> {
    match algorithm {
        ES256 => {
            use p256::ecdsa::signature::Signer as _;
            use p256::pkcs8::DecodePrivateKey as _;
            let key = p256::ecdsa::SigningKey::from_pkcs8_der(private)
                .map_err(|_| AppError::InvalidItem)?;
            let signature: p256::ecdsa::Signature = key.sign(message);
            Ok(signature.to_der().to_bytes().to_vec())
        }
        EDDSA => {
            use ed25519_dalek::Signer as _;
            use ed25519_dalek::pkcs8::DecodePrivateKey as _;
            let key = ed25519_dalek::SigningKey::from_pkcs8_der(private)
                .map_err(|_| AppError::InvalidItem)?;
            Ok(key.sign(message).to_bytes().to_vec())
        }
        _ => Err(AppError::InvalidItem),
    }
}

/// Authenticator data: the RP ID's hash, the flags, a zero counter, and
/// (when making a passkey) the new credential.
fn authenticator_data(rp_id: &str, credential: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    let mut flags = USER_PRESENT | USER_VERIFIED | BACKUP_ELIGIBLE | BACKED_UP;
    if credential.is_some() {
        flags |= ATTESTED;
    }
    data.push(flags);
    data.extend([0, 0, 0, 0]);
    if let Some((id, cose)) = credential {
        data.extend(AAGUID);
        data.extend((id.len() as u16).to_be_bytes());
        data.extend(id);
        data.extend(cose);
    }
    data
}

/// The attestation object, with "none" attestation.
fn attestation_object(auth_data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    cbor_head(&mut out, 5, 3);
    // Keys in CTAP2's canonical order: shorter first.
    cbor_text(&mut out, "fmt");
    cbor_text(&mut out, "none");
    cbor_text(&mut out, "attStmt");
    cbor_head(&mut out, 5, 0);
    cbor_text(&mut out, "authData");
    cbor_bytes(&mut out, auth_data);
    out
}

// ----- The site's requests -------------------------------------------

#[derive(Deserialize)]
struct Rp {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    display_name: String,
}

#[derive(Deserialize)]
struct Param {
    alg: i64,
}

#[derive(Deserialize)]
struct Described {
    id: String,
}

/// What a site sends to make a passkey (`PublicKeyCredentialCreationOptionsJSON`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateOptions {
    rp: Rp,
    user: User,
    challenge: String,
    #[serde(default)]
    pub_key_cred_params: Vec<Param>,
    #[serde(default)]
    exclude_credentials: Vec<Described>,
}

/// What a site sends to sign in (`PublicKeyCredentialRequestOptionsJSON`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetOptions {
    #[serde(default)]
    rp_id: Option<String>,
    challenge: String,
    #[serde(default)]
    allow_credentials: Vec<Described>,
}

/// The RP ID a request names, or the caller's own site when it names none.
fn rp_id_of(named: Option<&str>, caller: &Caller) -> Option<String> {
    let id = match named {
        Some(id) if !id.is_empty() => id.to_owned(),
        _ => web_host(&caller.origin)?.to_owned(),
    };
    Some(id.trim_end_matches('.').to_ascii_lowercase())
}

/// The site's first choice among the algorithms we have; ES256 when it
/// states none, as WebAuthn says.
fn choose_algorithm(params: &[Param]) -> Option<i64> {
    if params.is_empty() {
        return Some(ES256);
    }
    params
        .iter()
        .map(|p| p.alg)
        .find(|a| *a == ES256 || *a == EDDSA)
}

/// The client data: the system's hash of it when a browser made it, or
/// made here (for an app) and returned with its hash.
fn client_data(
    kind: &str,
    challenge: &str,
    caller: &Caller,
    hash: Option<&str>,
) -> Result<(String, Vec<u8>), AppError> {
    if let Some(hash) = hash {
        let hash = B64URL
            .decode(hash.trim_end_matches('='))
            .map_err(|_| AppError::InvalidItem)?;
        if hash.len() != 32 {
            return Err(AppError::InvalidItem);
        }
        // The browser has the real client data and puts it in the answer;
        // this stands in for it, as Android's provider guide describes.
        return Ok((B64URL.encode(b"{}"), hash));
    }
    let mut data = serde_json::Map::new();
    data.insert("type".into(), json!(kind));
    data.insert("challenge".into(), json!(challenge));
    data.insert("origin".into(), json!(caller.origin));
    data.insert("crossOrigin".into(), json!(false));
    if let Some(package) = &caller.package {
        data.insert("androidPackageName".into(), json!(package));
    }
    let text = Value::Object(data).to_string();
    Ok((
        B64URL.encode(text.as_bytes()),
        Sha256::digest(text.as_bytes()).to_vec(),
    ))
}

// ----- Logins that hold passkeys -------------------------------------

/// The passkey a login holds, if it holds one.
struct Held<'a> {
    rp_id: &'a str,
    credential_id: &'a str,
    user_handle: &'a str,
    user_name: &'a str,
    display_name: &'a str,
    private_key: &'a str,
    algorithm: i64,
}

fn held(item: &Item) -> Option<Held<'_>> {
    if item.item_type != ItemType::Login || !item.is_active() {
        return None;
    }
    Some(Held {
        rp_id: first(item, FieldKind::PasskeyRpId)?,
        credential_id: first(item, FieldKind::PasskeyCredentialId)?,
        user_handle: first(item, FieldKind::PasskeyUserHandle).unwrap_or(""),
        user_name: first(item, FieldKind::PasskeyUserName).unwrap_or(""),
        display_name: first(item, FieldKind::PasskeyUserDisplayName).unwrap_or(""),
        private_key: first(item, FieldKind::PasskeyPrivateKey)?,
        algorithm: first(item, FieldKind::PasskeyAlgorithm)
            .and_then(|a| a.parse().ok())
            .unwrap_or(ES256),
    })
}

/// The passkey a login holds, as the system's list of suggestions wants it
/// (iOS keeps one): the site, account name and IDs, never the key.
pub(crate) fn identity(item: &Item) -> Option<Value> {
    let p = held(item)?;
    Some(json!({
        "rp_id": p.rp_id,
        "user_name": p.user_name,
        "credential_id": p.credential_id.trim_end_matches('='),
        "user_handle": p.user_handle.trim_end_matches('='),
    }))
}

/// Credential IDs compared as bytes, whatever base64 padding they carry.
fn same_id(a: &str, b: &str) -> bool {
    a.trim_end_matches('=') == b.trim_end_matches('=')
}

/// Whether a login without a passkey can take this one: saved for the
/// site, with the same account name (or none).
fn can_take(item: &Item, rp_id: &str, user_name: &str) -> bool {
    item.item_type == ItemType::Login
        && item.is_active()
        && first(item, FieldKind::PasskeyCredentialId).is_none()
        && item
            .fields
            .iter()
            .filter(|f| f.kind == FieldKind::Url)
            .filter_map(|f| crate::items::host(&f.value))
            .any(|h| host_may_use(&h, rp_id))
        && first(item, FieldKind::Username).is_none_or(|u| u.eq_ignore_ascii_case(user_name))
}

/// The fields a passkey adds to a login.
fn passkey_fields(rp_id: &str, id: &str, user: &User, key: &NewKey) -> Vec<Field> {
    vec![
        Field::new(FieldKind::PasskeyRpId, rp_id),
        Field::new(FieldKind::PasskeyCredentialId, id),
        Field::new(FieldKind::PasskeyUserHandle, &user.id),
        Field::new(FieldKind::PasskeyUserName, &user.name),
        Field::new(FieldKind::PasskeyUserDisplayName, &user.display_name),
        Field::new(
            FieldKind::PasskeyPrivateKey,
            B64URL.encode(key.private.as_slice()).as_str(),
        ),
        Field::new(FieldKind::PasskeyAlgorithm, &key.algorithm.to_string()),
    ]
}

/// A new login for a passkey, titled after the site.
fn new_login(
    rp_id: &str,
    rp_name: Option<&str>,
    user: &User,
    mut passkey: Vec<Field>,
    now: u64,
) -> Item {
    let title = rp_name
        .filter(|n| !n.trim().is_empty())
        .map_or(rp_id, str::trim);
    let mut fields = vec![Field::new(FieldKind::Title, title)];
    if !user.name.is_empty() {
        fields.push(Field::new(FieldKind::Username, &user.name));
    }
    fields.push(Field::new(FieldKind::Url, &format!("https://{rp_id}")));
    fields.append(&mut passkey);
    Item {
        item_type: ItemType::Login,
        created_ms: now,
        modified_ms: now,
        fields,
    }
}

fn vault_id(id: &str) -> Option<vault_core::VaultId> {
    wire::unb64_array(id).map(vault_core::VaultId::from_bytes)
}

fn item_id(id: &str) -> Option<vault_core::ItemId> {
    wire::unb64_array(id).map(vault_core::ItemId::from_bytes)
}

fn failed(e: AppError) -> Value {
    match e {
        AppError::Locked => json!({ "error": "locked" }),
        AppError::ReadOnly => json!({ "error": "read_only" }),
        e => json!({ "error": "failed", "message": e.to_string() }),
    }
}

// ----- The questions -------------------------------------------------

/// The passkeys the caller may use for a sign-in request (JSON), for the
/// system's list: which vault and login, and the account name. No key.
pub fn list(state: &AppState, request: &str, caller: &Caller) -> Value {
    let Ok(options) = serde_json::from_str::<GetOptions>(request) else {
        return json!({ "error": "invalid" });
    };
    let Some(rp_id) = rp_id_of(options.rp_id.as_deref(), caller) else {
        return json!({ "error": "invalid" });
    };
    if !caller_may_use(caller, &rp_id) {
        return json!({ "error": "no_match" });
    }
    let found = state.read_session(|s| {
        let mut passkeys = Vec::new();
        for vault in s.vaults.summaries(&s.unlocked) {
            let Some(id) = vault_id(&vault.id) else {
                continue;
            };
            for (item, login) in s.vaults.items(&id).unwrap_or_default() {
                let Some(p) = held(&login) else { continue };
                if p.rp_id != rp_id
                    || (!options.allow_credentials.is_empty()
                        && !options
                            .allow_credentials
                            .iter()
                            .any(|c| same_id(&c.id, p.credential_id)))
                {
                    continue;
                }
                passkeys.push(json!({
                    "vault": vault.id,
                    "vault_name": vault.name,
                    "item": wire::b64(item.as_bytes()),
                    "title": first(&login, FieldKind::Title).unwrap_or(&rp_id),
                    "user_name": p.user_name,
                    "display_name": p.display_name,
                    "logo": crate::logos::for_host(&rp_id),
                }));
            }
        }
        Ok(json!({ "rp_id": rp_id, "passkeys": passkeys }))
    });
    found.unwrap_or_else(failed)
}

/// Makes a passkey for a site's request (JSON), saves it (into the
/// site's login for the same account when there is one, otherwise a new
/// login in `vault`, or the first vault this account owns), and returns
/// the answer for the site (`RegistrationResponseJSON`).
pub fn create(
    state: &AppState,
    request: &str,
    caller: &Caller,
    client_data_hash: Option<&str>,
    vault: Option<&str>,
) -> Value {
    make(
        state,
        request,
        caller,
        client_data_hash,
        Target::Chosen(vault),
    )
}

/// Where a new passkey goes.
#[derive(Clone, Copy)]
enum Target<'a> {
    /// The site's login in this vault (or the first one owned), or a new one.
    Chosen(Option<&'a str>),
    /// This login only (a passkey upgrade).
    Login(vault_core::VaultId, vault_core::ItemId),
}

/// The login whose password was last filled.
#[derive(Debug, Clone, Copy)]
pub struct RecentFill {
    /// Its vault.
    pub vault: vault_core::VaultId,
    /// The login.
    pub item: vault_core::ItemId,
    /// When it was filled.
    pub at_ms: u64,
}

/// How long after a password is filled the site may add a passkey to that
/// login by itself.
pub const UPGRADE_WINDOW_MS: u64 = 5 * 60 * 1000;

/// A site's silent request to add a passkey (conditional create): made
/// only for the login whose password this app filled in the last few
/// minutes, for the same site and account, when it has no passkey yet,
/// and only when the person hasn't turned this off. Nothing is shown, so
/// any doubt is a "no".
pub fn upgrade(
    state: &AppState,
    request: &str,
    caller: &Caller,
    client_data_hash: Option<&str>,
    check: bool,
) -> Value {
    if !state.storage.settings().passkey_upgrades {
        return json!({ "error": "off" });
    }
    let recent = state.recent_fill.lock().ok().and_then(|r| *r);
    let Some(recent) =
        recent.filter(|r| crate::state::now_ms().saturating_sub(r.at_ms) <= UPGRADE_WINDOW_MS)
    else {
        return json!({ "error": "not_recent" });
    };
    let Ok(options) = serde_json::from_str::<CreateOptions>(request) else {
        return json!({ "error": "invalid" });
    };
    let Some(rp_id) = rp_id_of(options.rp.id.as_deref(), caller) else {
        return json!({ "error": "invalid" });
    };
    if !caller_may_use(caller, &rp_id) {
        return json!({ "error": "no_match" });
    }
    let fits = state.read_session(|s| {
        Ok(s.vaults
            .item(&recent.vault, &recent.item)
            .is_ok_and(|item| {
                can_take(&item, &rp_id, &options.user.name)
                    && first(&item, FieldKind::Username)
                        .is_some_and(|u| u.eq_ignore_ascii_case(&options.user.name))
            }))
    });
    match fits {
        Ok(true) => {}
        Ok(false) => return json!({ "error": "no_match" }),
        Err(_) => return json!({ "error": "locked" }),
    }
    if check {
        return json!({ "ok": true });
    }
    let answer = make(
        state,
        request,
        caller,
        client_data_hash,
        Target::Login(recent.vault, recent.item),
    );
    if answer.get("error").is_none()
        && let Ok(mut r) = state.recent_fill.lock()
    {
        // One passkey per fill.
        *r = None;
    }
    answer
}

fn make(
    state: &AppState,
    request: &str,
    caller: &Caller,
    client_data_hash: Option<&str>,
    target: Target<'_>,
) -> Value {
    let Ok(options) = serde_json::from_str::<CreateOptions>(request) else {
        return json!({ "error": "invalid" });
    };
    let Some(rp_id) = rp_id_of(options.rp.id.as_deref(), caller) else {
        return json!({ "error": "invalid" });
    };
    if !caller_may_use(caller, &rp_id) {
        return json!({ "error": "no_match" });
    }
    if options.user.id.is_empty() || options.user.id.len() > 128 || options.user.name.len() > 512 {
        return json!({ "error": "invalid" });
    }
    let Some(algorithm) = choose_algorithm(&options.pub_key_cred_params) else {
        return json!({ "error": "unsupported" });
    };
    let made = (|| -> Result<Value, AppError> {
        // With "none" attestation nothing is signed when making a passkey,
        // so the hash is only checked here, not used.
        let (client_json, _hash) = client_data(
            "webauthn.create",
            &options.challenge,
            caller,
            client_data_hash,
        )?;
        let key = new_key(algorithm)?;
        let raw_id = random::<16>()?;
        let id = B64URL.encode(raw_id.as_ref());
        let auth_data = authenticator_data(&rp_id, Some((raw_id.as_ref(), &key.cose)));
        let now = crate::state::now_ms();
        let offline = state.is_offline();
        let vault_name = state.with_session(|s| {
            let summaries = s.vaults.summaries(&s.unlocked);
            // The site already has a passkey from us for one of these
            // accounts: the site asked not to make another.
            for v in &summaries {
                let Some(vid) = vault_id(&v.id) else { continue };
                for (_, item) in s.vaults.items(&vid).unwrap_or_default() {
                    if let Some(p) = held(&item)
                        && p.rp_id == rp_id
                        && options
                            .exclude_credentials
                            .iter()
                            .any(|c| same_id(&c.id, p.credential_id))
                    {
                        return Err(AppError::AlreadyMember);
                    }
                }
            }
            let fields = passkey_fields(&rp_id, &id, &options.user, &key);
            let (chosen, vid, existing) = match target {
                Target::Chosen(vault) => {
                    let chosen = match vault {
                        Some(v) => summaries.iter().find(|s| s.id == v && s.writable),
                        None => summaries.iter().find(|s| s.owner && s.writable),
                    }
                    .ok_or(AppError::ReadOnly)?;
                    let vid = vault_id(&chosen.id).ok_or(AppError::NotFound)?;
                    let existing = s
                        .vaults
                        .items(&vid)
                        .unwrap_or_default()
                        .into_iter()
                        .find(|(_, item)| can_take(item, &rp_id, &options.user.name));
                    (chosen, vid, existing)
                }
                Target::Login(vid, item_id) => {
                    let chosen = summaries
                        .iter()
                        .find(|s| vault_id(&s.id) == Some(vid) && s.writable)
                        .ok_or(AppError::ReadOnly)?;
                    let item = s.vaults.item(&vid, &item_id)?;
                    if !can_take(&item, &rp_id, &options.user.name) {
                        return Err(AppError::NotFound);
                    }
                    (chosen, vid, Some((item_id, item)))
                }
            };
            let (target, item) = match existing {
                Some((item_id, mut item)) => {
                    item.fields.extend(fields);
                    item.modified_ms = now;
                    (Some(item_id), item)
                }
                None => (
                    None,
                    new_login(
                        &rp_id,
                        options.rp.name.as_deref(),
                        &options.user,
                        fields,
                        now,
                    ),
                ),
            };
            if offline {
                s.vaults.put_offline(&s.unlocked, vid, target, &item)?;
            } else if let Err(e) = s
                .vaults
                .put(&state.transport, &s.unlocked, vid, target, &item)
            {
                // Offline now: kept, and synced later; the site still gets its passkey.
                if matches!(e, AppError::Offline) {
                    s.vaults.put_offline(&s.unlocked, vid, target, &item)?;
                } else {
                    return Err(e);
                }
            }
            Ok(chosen.name.clone())
        })?;
        let response = json!({
            "id": id,
            "rawId": id,
            "type": "public-key",
            "authenticatorAttachment": "platform",
            "response": {
                "clientDataJSON": client_json,
                "attestationObject": B64URL.encode(attestation_object(&auth_data)),
                "authenticatorData": B64URL.encode(&auth_data),
                "transports": ["internal", "hybrid"],
                "publicKey": B64URL.encode(&key.spki),
                "publicKeyAlgorithm": key.algorithm,
            },
            "clientExtensionResults": { "credProps": { "rk": true } },
        });
        Ok(json!({ "response": response.to_string(), "vault_name": vault_name }))
    })();
    made.unwrap_or_else(|e| match e {
        AppError::AlreadyMember => json!({ "error": "exists" }),
        e => failed(e),
    })
}

/// Signs a site's sign-in request (JSON) with the passkey in one login,
/// and returns the answer for the site (`AuthenticationResponseJSON`).
pub fn get(
    state: &AppState,
    request: &str,
    caller: &Caller,
    client_data_hash: Option<&str>,
    vault: &str,
    item: &str,
) -> Value {
    let Ok(options) = serde_json::from_str::<GetOptions>(request) else {
        return json!({ "error": "invalid" });
    };
    let Some(rp_id) = rp_id_of(options.rp_id.as_deref(), caller) else {
        return json!({ "error": "invalid" });
    };
    // Checked again here: the list's word is not enough.
    if !caller_may_use(caller, &rp_id) {
        return json!({ "error": "no_match" });
    }
    let (Some(vid), Some(iid)) = (vault_id(vault), item_id(item)) else {
        return json!({ "error": "not_found" });
    };
    let signed = state.read_session(|s| {
        let login = s.vaults.item(&vid, &iid)?;
        let p = held(&login).ok_or(AppError::NotFound)?;
        if p.rp_id != rp_id
            || (!options.allow_credentials.is_empty()
                && !options
                    .allow_credentials
                    .iter()
                    .any(|c| same_id(&c.id, p.credential_id)))
        {
            return Err(AppError::NotFound);
        }
        let (client_json, hash) =
            client_data("webauthn.get", &options.challenge, caller, client_data_hash)?;
        let auth_data = authenticator_data(&rp_id, None);
        let mut message = auth_data.clone();
        message.extend(&hash);
        let private = Zeroizing::new(
            B64URL
                .decode(p.private_key.trim_end_matches('='))
                .map_err(|_| AppError::InvalidItem)?,
        );
        let signature = sign(p.algorithm, &private, &message)?;
        let id = p.credential_id.trim_end_matches('=');
        let response = json!({
            "id": id,
            "rawId": id,
            "type": "public-key",
            "authenticatorAttachment": "platform",
            "response": {
                "clientDataJSON": client_json,
                "authenticatorData": B64URL.encode(&auth_data),
                "signature": B64URL.encode(signature),
                "userHandle": p.user_handle.trim_end_matches('='),
            },
            "clientExtensionResults": {},
        });
        Ok(json!({ "response": response.to_string() }))
    });
    signed.unwrap_or_else(|e| match e {
        AppError::NotFound => json!({ "error": "not_found" }),
        e => failed(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(origin: &str) -> Caller {
        Caller {
            origin: origin.into(),
            package: None,
            fingerprint: None,
        }
    }

    #[test]
    fn pages_use_only_their_own_sites_passkeys() {
        assert!(caller_may_use(&web("https://github.com"), "github.com"));
        assert!(caller_may_use(
            &web("https://accounts.github.com"),
            "github.com"
        ));
        assert!(caller_may_use(
            &web("https://github.com:8443"),
            "github.com"
        ));
        // Another site, a look-alike, plain http, or a bare suffix.
        assert!(!caller_may_use(
            &web("https://github.com.evil.net"),
            "github.com"
        ));
        assert!(!caller_may_use(
            &web("https://evilgithub.com"),
            "github.com"
        ));
        assert!(!caller_may_use(&web("http://github.com"), "github.com"));
        assert!(!caller_may_use(&web("https://example.com"), "com"));
        // A page can't speak for a parent's sibling.
        assert!(!caller_may_use(
            &web("https://a.example.com"),
            "b.example.com"
        ));
        // An app without its package and signing key gets nothing.
        assert!(!caller_may_use(
            &web("android:apk-key-hash:abc"),
            "github.com"
        ));
    }

    #[test]
    fn rp_ids_come_from_the_request_or_the_page() {
        assert_eq!(
            rp_id_of(Some("GitHub.com."), &web("https://github.com")).as_deref(),
            Some("github.com")
        );
        assert_eq!(
            rp_id_of(None, &web("https://login.example.com")).as_deref(),
            Some("login.example.com")
        );
        assert_eq!(rp_id_of(None, &web("android:apk-key-hash:abc")), None);
    }

    #[test]
    fn the_sites_first_choice_we_have() {
        let p = |a: &[i64]| a.iter().map(|&alg| Param { alg }).collect::<Vec<_>>();
        assert_eq!(choose_algorithm(&p(&[-8, -7])), Some(EDDSA));
        assert_eq!(choose_algorithm(&p(&[-257, -7])), Some(ES256));
        assert_eq!(choose_algorithm(&p(&[-257])), None);
        assert_eq!(choose_algorithm(&[]), Some(ES256));
    }

    #[test]
    fn cbor_matches_the_standard() {
        // RFC 8949 appendix A.
        let mut out = Vec::new();
        cbor_int(&mut out, 0);
        cbor_int(&mut out, 23);
        cbor_int(&mut out, 24);
        cbor_int(&mut out, 1000);
        cbor_int(&mut out, -1);
        cbor_int(&mut out, -100);
        cbor_int(&mut out, 1_000_000);
        assert_eq!(
            out,
            [
                0x00, 0x17, 0x18, 0x18, 0x19, 0x03, 0xe8, 0x20, 0x38, 0x63, 0x1a, 0x00, 0x0f, 0x42,
                0x40
            ]
        );
        let mut text = Vec::new();
        cbor_text(&mut text, "IETF");
        assert_eq!(text, [0x64, 0x49, 0x45, 0x54, 0x46]);
        let mut bytes = Vec::new();
        cbor_bytes(&mut bytes, &[1, 2, 3, 4]);
        assert_eq!(bytes, [0x44, 1, 2, 3, 4]);
    }

    #[test]
    fn authenticator_data_is_laid_out_as_webauthn_says() {
        let plain = authenticator_data("example.com", None);
        assert_eq!(plain.len(), 37);
        assert_eq!(&plain[..32], Sha256::digest(b"example.com").as_slice());
        assert_eq!(
            plain[32],
            USER_PRESENT | USER_VERIFIED | BACKUP_ELIGIBLE | BACKED_UP
        );
        assert_eq!(&plain[33..37], &[0, 0, 0, 0]);
        let made = authenticator_data("example.com", Some((&[9; 16], &[0xa0])));
        assert_eq!(made[32] & ATTESTED, ATTESTED);
        assert_eq!(&made[53..55], &[0, 16]);
        assert_eq!(&made[55..71], &[9; 16]);
        assert_eq!(made[71], 0xa0);
    }

    #[test]
    fn attestation_object_is_canonical_cbor() {
        let obj = attestation_object(&[1, 2]);
        // {"fmt": "none", "attStmt": {}, "authData": h'0102'}
        let mut want = vec![0xa3, 0x63];
        want.extend(b"fmt");
        want.push(0x64);
        want.extend(b"none");
        want.push(0x67);
        want.extend(b"attStmt");
        want.push(0xa0);
        want.push(0x68);
        want.extend(b"authData");
        want.extend([0x42, 1, 2]);
        assert_eq!(obj, want);
    }

    #[test]
    fn signatures_verify_with_the_public_key() {
        let message = b"authenticator data and client data hash";
        // ES256: the site checks the DER signature with the public key it was given.
        let key = new_key(ES256).expect("a key");
        let signature = sign(ES256, &key.private, message).expect("signed");
        use p256::ecdsa::signature::Verifier as _;
        use p256::pkcs8::DecodePublicKey as _;
        let public = p256::ecdsa::VerifyingKey::from_public_key_der(&key.spki).expect("SPKI");
        let parsed = p256::ecdsa::Signature::from_der(&signature).expect("DER");
        assert!(public.verify(message, &parsed).is_ok());
        assert!(public.verify(b"something else", &parsed).is_err());
        // The COSE key holds the same point.
        assert_eq!(&key.cose[..7], &[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01]);
        // EdDSA.
        let key = new_key(EDDSA).expect("a key");
        let signature = sign(EDDSA, &key.private, message).expect("signed");
        let public = ed25519_dalek::VerifyingKey::from_public_key_der(&key.spki).expect("SPKI");
        let parsed = ed25519_dalek::Signature::from_slice(&signature).expect("64 bytes");
        assert!(public.verify(message, &parsed).is_ok());
        assert_eq!(&key.cose[..7], &[0xa4, 0x01, 0x01, 0x03, 0x27, 0x20, 0x06]);
    }

    #[test]
    fn client_data_is_made_for_apps() {
        let app = Caller {
            origin: "android:apk-key-hash:abc".into(),
            package: Some("com.example".into()),
            fingerprint: None,
        };
        let (encoded, hash) =
            client_data("webauthn.get", "Y2hhbGxlbmdl", &app, None).expect("made");
        let text = B64URL.decode(encoded).expect("base64url");
        assert_eq!(Sha256::digest(&text).as_slice(), hash.as_slice());
        let data: Value = serde_json::from_slice(&text).expect("JSON");
        assert_eq!(data["type"], "webauthn.get");
        assert_eq!(data["challenge"], "Y2hhbGxlbmdl");
        assert_eq!(data["origin"], "android:apk-key-hash:abc");
        assert_eq!(data["androidPackageName"], "com.example");
        // A browser's own hash is used as it is.
        let given = B64URL.encode([7u8; 32]);
        let (_, hash) = client_data("webauthn.get", "x", &app, Some(&given)).expect("used");
        assert_eq!(hash, vec![7u8; 32]);
        assert!(client_data("webauthn.get", "x", &app, Some("c2hvcnQ")).is_err());
    }

    #[test]
    fn a_passkey_joins_the_sites_login_for_the_same_account() {
        let login = |url: &str, user: Option<&str>| {
            let mut fields = vec![
                Field::new(FieldKind::Title, "GitHub"),
                Field::new(FieldKind::Url, url),
            ];
            if let Some(u) = user {
                fields.push(Field::new(FieldKind::Username, u));
            }
            Item {
                item_type: ItemType::Login,
                created_ms: 0,
                modified_ms: 0,
                fields,
            }
        };
        assert!(can_take(
            &login("https://github.com/login", Some("maya")),
            "github.com",
            "Maya"
        ));
        assert!(can_take(
            &login("https://github.com", None),
            "github.com",
            "maya"
        ));
        assert!(!can_take(
            &login("https://github.com", Some("sam")),
            "github.com",
            "maya"
        ));
        assert!(!can_take(
            &login("https://gitlab.com", Some("maya")),
            "github.com",
            "maya"
        ));
        // A login holds one passkey; another makes a new login.
        let mut full = login("https://github.com", Some("maya"));
        full.fields
            .push(Field::new(FieldKind::PasskeyCredentialId, "abc"));
        assert!(!can_take(&full, "github.com", "maya"));
    }

    #[test]
    fn the_suggestion_list_gets_ids_but_never_the_key() {
        let mut item = Item {
            item_type: ItemType::Login,
            created_ms: 0,
            modified_ms: 0,
            fields: vec![Field::new(FieldKind::Title, "GitHub")],
        };
        assert!(identity(&item).is_none());
        item.fields.extend([
            Field::new(FieldKind::PasskeyRpId, "github.com"),
            Field::new(FieldKind::PasskeyCredentialId, "Y3JlZA=="),
            Field::new(FieldKind::PasskeyUserHandle, "dXNlcg"),
            Field::new(FieldKind::PasskeyUserName, "maya"),
            Field::new(FieldKind::PasskeyPrivateKey, "c2VjcmV0"),
        ]);
        let shown = identity(&item).unwrap_or_default();
        assert_eq!(shown["rp_id"], "github.com");
        assert_eq!(shown["credential_id"], "Y3JlZA");
        assert_eq!(shown["user_handle"], "dXNlcg");
        assert_eq!(shown["user_name"], "maya");
        assert!(!shown.to_string().contains("c2VjcmV0"));
    }
}
