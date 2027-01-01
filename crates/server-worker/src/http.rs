//! The HTTP side of the server API (spec section 12) that does not depend on
//! Cloudflare: routing, JSON bodies, base64url and hex encoding, errors,
//! headers and rate limit keys. Everything here is tested natively.

use std::net::{IpAddr, Ipv6Addr};

use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use vault_core::{AccountId, VaultId};
pub use wire::*;

/// Largest request body, in bytes (spec section 12.2).
pub const MAX_BODY_BYTES: usize = server_core::api::MAX_REQUEST_BYTES;

/// Headers sent with every response (spec section 12.2).
pub const SECURITY_HEADERS: &[(&str, &str)] = &[
    ("Strict-Transport-Security", "max-age=63072000"),
    ("Cache-Control", "no-store"),
    ("X-Content-Type-Options", "nosniff"),
    (
        "Content-Security-Policy",
        "default-src 'none'; frame-ancestors 'none'",
    ),
    ("Referrer-Policy", "no-referrer"),
    ("Content-Type", "application/json"),
];

/// A request the server knows how to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `POST /v1/prelogin`
    Prelogin,
    /// `POST /v1/register/check`
    EmailCheck,
    /// `POST /v1/register/start`
    RegisterStart,
    /// `POST /v1/register/finish`
    RegisterFinish,
    /// `POST /v1/login/start`
    LoginStart,
    /// `POST /v1/login/finish`
    LoginFinish,
    /// `POST /v1/logout`
    Logout,
    /// `GET /v1/keyset`
    KeySet,
    /// `GET /v1/accounts/{id}/keys`
    AccountKeys(AccountId),
    /// `PUT /v1/enrolment/{session_id}`
    EnrolmentPut([u8; 16]),
    /// `GET /v1/enrolment/{session_id}`
    EnrolmentGet([u8; 16]),
    /// `GET /v1/vaults`
    Vaults,
    /// `POST /v1/vaults/{vault_id}/log`
    LogAppend(VaultId),
    /// `GET /v1/vaults/{vault_id}/log`
    LogRead(VaultId),
    /// `GET /v1/vaults/{vault_id}/items`
    Items(VaultId),
    /// `PUT /v1/vaults/{vault_id}/keys`
    VaultKeyPut(VaultId),
    /// `GET /v1/vaults/{vault_id}/keys`
    VaultKeys(VaultId),
    /// `POST /v1/shares`
    SharePost,
    /// `GET /v1/shares`
    Shares,
    /// `PUT /v1/recovery`
    RecoveryPut,
    /// `DELETE /v1/recovery`
    RecoveryDelete,
    /// `POST /v1/recovery/start`
    RecoveryStart,
    /// `POST /v1/recovery/finish`
    RecoveryFinish,
    /// `POST /v1/password`
    Password,
    /// `POST /v1/email`
    Email,
    /// `POST /v1/login/two-step`
    TwoStepCode,
    /// `GET /v1/two-step`
    TwoStepStatus,
    /// `POST /v1/two-step`
    TwoStepOn,
    /// `DELETE /v1/two-step`
    TwoStepOff,
    /// `POST /v1/two-step/backup`
    TwoStepBackup,
    /// `POST /v1/login/two-step/key`: a challenge for this sign-in.
    KeyAsk,
    /// `POST /v1/two-step/keys/start`: a challenge for adding a key.
    KeyStart,
    /// `POST /v1/two-step/keys`: fresh session.
    KeyAdd,
    /// `DELETE /v1/two-step/keys/{hash}`, by the SHA-256 of its credential
    /// ID: fresh session.
    KeyRemove([u8; 32]),
    /// `GET /v1/sign-ins/history`
    SignInHistory,
    /// `GET /v1/accounts/self/leaves`
    OwnLeaves,
    /// `PUT /v1/emergency`
    EmergencyPut,
    /// `DELETE /v1/emergency`
    EmergencyDelete,
    /// `GET /v1/emergency`
    EmergencyStatus,
    /// `POST /v1/emergency/{owner_id}/request`
    EmergencyRequest(AccountId),
    /// `POST /v1/emergency/{contact_id}/deny`
    EmergencyDeny(AccountId),
    /// `GET /v1/emergency/{owner_id}`
    EmergencyRelease(AccountId),
    /// `POST /v1/batch`
    Batch,
    /// `GET /v1/sessions`
    Sessions,
    /// `DELETE /v1/sessions`: every session but this one.
    SessionsEndOthers,
    /// `POST /v1/lock`: locks the account's other devices.
    LockOthers,
    /// `GET /v1/sign-ins`: recent sign-ins from new devices.
    SignIns,
    /// `DELETE /v1/sessions/{id}`, by the hash of its token.
    SessionEnd([u8; 32]),
    /// `POST /v1/links`
    LinkCreate,
    /// `GET /v1/links`
    Links,
    /// `DELETE /v1/links/{id}`
    LinkDelete([u8; 16]),
    /// `POST /v1/links/{id}/open`: no session; anyone with the link.
    LinkOpen([u8; 16]),
    /// `GET /v1/version`: no session.
    Version,
    /// `POST /v1/feedback`.
    Feedback,
    /// `POST /v1/account/delete`: fresh session.
    AccountDelete,
    /// `POST /v1/vaults/{id}/files`
    FileCreate(VaultId),
    /// `PUT /v1/vaults/{id}/files/{file}/{n}`
    FilePiecePut(VaultId, [u8; 16], u64),
    /// `GET /v1/vaults/{id}/files/{file}/{n}`
    FilePieceGet(VaultId, [u8; 16], u64),
    /// `DELETE /v1/vaults/{id}/files/{file}`
    FileDelete(VaultId, [u8; 16]),
    /// `DELETE /v1/vaults/{id}`: fresh session, by its only member.
    VaultDelete(VaultId),
    /// An endpoint of spec section 12 that this version does not serve yet.
    NotImplemented,
}

/// Endpoints of spec section 12 that this version does not serve yet.
const PLANNED: &[(&str, &str)] = &[
    ("PUT", "/v1/keyset/wrapped"),
    ("DELETE", "/v1/keyset/wrapped"),
];

/// Finds the route for a method and path.
///
/// # Errors
///
/// Returns [`ApiError::NotFound`] for anything else, including IDs that are
/// not canonical base64url of the right length.
pub fn route(method: &str, path: &str) -> Result<Route, ApiError> {
    let fixed = match (method, path) {
        ("POST", "/v1/prelogin") => Some(Route::Prelogin),
        ("POST", "/v1/register/check") => Some(Route::EmailCheck),
        ("POST", "/v1/register/start") => Some(Route::RegisterStart),
        ("POST", "/v1/register/finish") => Some(Route::RegisterFinish),
        ("POST", "/v1/login/start") => Some(Route::LoginStart),
        ("POST", "/v1/login/finish") => Some(Route::LoginFinish),
        ("POST", "/v1/logout") => Some(Route::Logout),
        ("GET", "/v1/keyset") => Some(Route::KeySet),
        ("GET", "/v1/vaults") => Some(Route::Vaults),
        ("POST", "/v1/shares") => Some(Route::SharePost),
        ("GET", "/v1/shares") => Some(Route::Shares),
        ("PUT", "/v1/recovery") => Some(Route::RecoveryPut),
        ("DELETE", "/v1/recovery") => Some(Route::RecoveryDelete),
        ("POST", "/v1/recovery/start") => Some(Route::RecoveryStart),
        ("POST", "/v1/recovery/finish") => Some(Route::RecoveryFinish),
        ("POST", "/v1/password") => Some(Route::Password),
        ("POST", "/v1/email") => Some(Route::Email),
        ("POST", "/v1/login/two-step") => Some(Route::TwoStepCode),
        ("GET", "/v1/two-step") => Some(Route::TwoStepStatus),
        ("POST", "/v1/two-step") => Some(Route::TwoStepOn),
        ("DELETE", "/v1/two-step") => Some(Route::TwoStepOff),
        ("POST", "/v1/two-step/backup") => Some(Route::TwoStepBackup),
        ("POST", "/v1/login/two-step/key") => Some(Route::KeyAsk),
        ("POST", "/v1/two-step/keys/start") => Some(Route::KeyStart),
        ("POST", "/v1/two-step/keys") => Some(Route::KeyAdd),
        ("GET", "/v1/sign-ins/history") => Some(Route::SignInHistory),
        ("GET", "/v1/accounts/self/leaves") => Some(Route::OwnLeaves),
        ("PUT", "/v1/emergency") => Some(Route::EmergencyPut),
        ("DELETE", "/v1/emergency") => Some(Route::EmergencyDelete),
        ("GET", "/v1/emergency") => Some(Route::EmergencyStatus),
        ("POST", "/v1/batch") => Some(Route::Batch),
        ("GET", "/v1/sessions") => Some(Route::Sessions),
        ("POST", "/v1/lock") => Some(Route::LockOthers),
        ("GET", "/v1/sign-ins") => Some(Route::SignIns),
        ("DELETE", "/v1/sessions") => Some(Route::SessionsEndOthers),
        ("POST", "/v1/links") => Some(Route::LinkCreate),
        ("GET", "/v1/version") => Some(Route::Version),
        ("POST", "/v1/feedback") => Some(Route::Feedback),
        ("POST", "/v1/account/delete") => Some(Route::AccountDelete),
        ("GET", "/v1/links") => Some(Route::Links),
        _ => None,
    };
    if let Some(r) = fixed {
        return Ok(r);
    }
    if PLANNED.contains(&(method, path)) {
        return Ok(Route::NotImplemented);
    }
    let parts: Vec<&str> = path.split('/').collect();
    match (method, parts.as_slice()) {
        ("GET", ["", "v1", "accounts", id, "keys"]) => {
            Ok(Route::AccountKeys(AccountId::from_bytes(path_id(id)?)))
        }
        ("PUT", ["", "v1", "enrolment", id]) => Ok(Route::EnrolmentPut(path_id(id)?)),
        ("GET", ["", "v1", "enrolment", id]) => Ok(Route::EnrolmentGet(path_id(id)?)),
        ("POST", ["", "v1", "vaults", id, "log"]) => Ok(Route::LogAppend(vault(id)?)),
        ("GET", ["", "v1", "vaults", id, "log"]) => Ok(Route::LogRead(vault(id)?)),
        ("GET", ["", "v1", "vaults", id, "items"]) => Ok(Route::Items(vault(id)?)),
        ("POST", ["", "v1", "vaults", id, "files"]) => Ok(Route::FileCreate(vault(id)?)),
        ("PUT", ["", "v1", "vaults", id, "files", file, n]) => {
            Ok(Route::FilePiecePut(vault(id)?, path_id(file)?, piece(n)?))
        }
        ("GET", ["", "v1", "vaults", id, "files", file, n]) => {
            Ok(Route::FilePieceGet(vault(id)?, path_id(file)?, piece(n)?))
        }
        ("DELETE", ["", "v1", "vaults", id, "files", file]) => {
            Ok(Route::FileDelete(vault(id)?, path_id(file)?))
        }
        ("DELETE", ["", "v1", "vaults", id]) => Ok(Route::VaultDelete(vault(id)?)),
        ("PUT", ["", "v1", "vaults", id, "keys"]) => Ok(Route::VaultKeyPut(vault(id)?)),
        ("GET", ["", "v1", "vaults", id, "keys"]) => Ok(Route::VaultKeys(vault(id)?)),
        ("POST", ["", "v1", "emergency", id, "request"]) => {
            Ok(Route::EmergencyRequest(AccountId::from_bytes(path_id(id)?)))
        }
        ("POST", ["", "v1", "emergency", id, "deny"]) => {
            Ok(Route::EmergencyDeny(AccountId::from_bytes(path_id(id)?)))
        }
        ("DELETE", ["", "v1", "links", id]) => Ok(Route::LinkDelete(
            wire::unb64_array(id).ok_or(ApiError::NotFound)?,
        )),
        ("POST", ["", "v1", "links", id, "open"]) => Ok(Route::LinkOpen(
            wire::unb64_array(id).ok_or(ApiError::NotFound)?,
        )),
        ("DELETE", ["", "v1", "two-step", "keys", id]) => Ok(Route::KeyRemove(
            wire::unb64_array(id).ok_or(ApiError::NotFound)?,
        )),
        ("DELETE", ["", "v1", "sessions", id]) => Ok(Route::SessionEnd(
            wire::unb64_array(id).ok_or(ApiError::NotFound)?,
        )),
        ("GET", ["", "v1", "emergency", id]) => {
            Ok(Route::EmergencyRelease(AccountId::from_bytes(path_id(id)?)))
        }
        _ => Err(ApiError::NotFound),
    }
}

impl Route {
    /// Whether a `POST /v1/batch` may include it: reads with a session that
    /// change nothing (spec section 12.7). Not enrolment downloads, which
    /// delete what they read, nor releases, which start a session.
    #[must_use]
    pub const fn batchable(&self) -> bool {
        matches!(
            self,
            Self::KeySet
                | Self::AccountKeys(_)
                | Self::OwnLeaves
                | Self::Vaults
                | Self::LogRead(_)
                | Self::Items(_)
                | Self::VaultKeys(_)
                | Self::Shares
                | Self::EmergencyStatus
                | Self::Sessions
                | Self::SignIns
                | Self::FilePieceGet(..)
        )
    }
}

/// Most characters kept of a device label.
const MAX_DEVICE_CHARS: usize = 64;

/// A device label from a BlackBoxus app's User-Agent: its platform and
/// version, such as `Android · BlackBoxus 0.3.0`. Anything else gives an
/// empty label, so nothing a client sends is stored beyond that shape.
#[must_use]
pub fn device_label(user_agent: Option<&str>) -> String {
    let Some(agent) = user_agent.map(str::trim) else {
        return String::new();
    };
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ' '))
            .take(24)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    // "BlackBoxus/0.3.0 (Android)", from 0.3 on.
    if let Some(rest) = agent.strip_prefix("BlackBoxus/") {
        let (version, platform) = match rest.split_once(" (") {
            Some((v, p)) => (v, p.trim_end_matches(')')),
            None => (rest, ""),
        };
        let (version, platform) = (clean(version), clean(platform));
        let label = if platform.is_empty() {
            format!("BlackBoxus {version}")
        } else {
            format!("{platform} · BlackBoxus {version}")
        };
        return label.chars().take(MAX_DEVICE_CHARS).collect();
    }
    // "BlackBoxus-Desktop/0.2.1", from earlier versions on every platform.
    if let Some(version) = agent.strip_prefix("BlackBoxus-Desktop/") {
        return format!("BlackBoxus {}", clean(version));
    }
    String::new()
}

/// An error answer (spec section 12.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// From the request handlers.
    Core(server_core::Error),
    /// Too many requests; retry after this many seconds.
    RateLimited(u64),
    /// No such endpoint.
    NotFound,
    /// Specified but not served by this version.
    NotImplemented,
    /// Storage failed.
    Storage,
    /// The session still needs its two-step code (spec section 4.9).
    TwoStepRequired,
    /// A wrong two-step code.
    WrongCode,
}

impl From<server_core::Error> for ApiError {
    fn from(e: server_core::Error) -> Self {
        Self::Core(e)
    }
}

impl ApiError {
    /// HTTP status code.
    #[must_use]
    pub const fn status(&self) -> u16 {
        use server_core::Error as E;
        match self {
            Self::Core(E::Authentication) => 401,
            Self::Core(E::NotAllowed | E::TooEarly) | Self::TwoStepRequired | Self::WrongCode => {
                403
            }
            Self::Core(E::Conflict) => 409,
            Self::Core(E::InvalidConfiguration) | Self::Storage => 500,
            Self::RateLimited(_) => 429,
            Self::NotFound => 404,
            Self::NotImplemented => 501,
            // Malformed requests, and any variant added later.
            Self::Core(_) => 400,
        }
    }

    /// The `error` code in the response body.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        use server_core::Error as E;
        match self {
            Self::Core(E::Authentication) => "unauthenticated",
            Self::Core(E::NotAllowed) => "not_allowed",
            Self::Core(E::TooEarly) => "too_early",
            Self::TwoStepRequired => "two_step_required",
            Self::WrongCode => "wrong_code",
            Self::Core(E::Conflict) => "conflict",
            Self::Core(E::InvalidConfiguration) | Self::Storage => "server_error",
            Self::RateLimited(_) => "rate_limited",
            Self::NotFound => "not_found",
            Self::NotImplemented => "not_implemented",
            Self::Core(_) => "malformed",
        }
    }

    /// The JSON response body.
    #[must_use]
    pub fn body(&self) -> String {
        format!("{{\"error\":\"{}\"}}", self.code())
    }
}

const MALFORMED: ApiError = ApiError::Core(server_core::Error::MalformedMessage);

/// Parses a JSON request body, rejecting unknown fields and oversized bodies.
///
/// # Errors
///
/// Returns a `malformed` error.
pub fn parse_json<T: DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(MALFORMED);
    }
    serde_json::from_slice(body).map_err(|_| MALFORMED)
}

/// Decodes canonical base64url without padding, rejecting anything longer
/// than `max_len` bytes.
///
/// # Errors
///
/// Returns a `malformed` error for padding, other alphabets, non-zero
/// trailing bits or excess length.
pub fn unb64(text: &str, max_len: usize) -> Result<Vec<u8>, ApiError> {
    wire::unb64(text, max_len).ok_or(MALFORMED)
}

/// Decodes canonical base64url of exactly `N` bytes.
///
/// # Errors
///
/// Returns a `malformed` error.
pub fn unb64_array<const N: usize>(text: &str) -> Result<[u8; N], ApiError> {
    wire::unb64_array(text).ok_or(MALFORMED)
}

/// Converts a key lookup answer to its JSON form.
#[must_use]
pub fn lookup_json(r: server_core::api::KeyLookupResponse, deleted: bool) -> KeyLookupJson {
    KeyLookupJson {
        signed_bundle: b64(&r.signed_bundle),
        leaf: b64(&r.leaf),
        leaf_index: r.leaf_index,
        inclusion_proof: r.inclusion_proof.iter().map(|h| b64(h)).collect(),
        signed_tree_head: b64(&r.signed_tree_head),
        consistency_proof: r.consistency_proof.iter().map(|h| b64(h)).collect(),
        deleted,
    }
}

/// The JSON form of an own-leaves answer.
#[must_use]
pub fn own_leaves_json(r: server_core::api::OwnLeavesResponse) -> wire::OwnLeavesJson {
    wire::OwnLeavesJson {
        leaves: r
            .leaves
            .iter()
            .map(|l| wire::OwnLeafJson {
                leaf: b64(&l.leaf),
                leaf_index: l.leaf_index,
                inclusion_proof: l.inclusion_proof.iter().map(|h| b64(h)).collect(),
            })
            .collect(),
        signed_tree_head: b64(&r.signed_tree_head),
        consistency_proof: r.consistency_proof.iter().map(|h| b64(h)).collect(),
    }
}

/// Lower-case hex.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(
        String::with_capacity(bytes.len().saturating_mul(2)),
        |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        },
    )
}

/// Parses a 16-byte ID in a path (canonical base64url, 22 characters).
///
/// # Errors
///
/// Returns [`ApiError::NotFound`].
pub fn path_id(text: &str) -> Result<[u8; 16], ApiError> {
    unb64_array(text).map_err(|_| ApiError::NotFound)
}

/// A piece number in a path: digits only, no leading zeros.
fn piece(text: &str) -> Result<u64, ApiError> {
    if text.is_empty() || text.len() > 3 || (text.len() > 1 && text.starts_with('0')) {
        return Err(ApiError::NotFound);
    }
    text.parse().map_err(|_| ApiError::NotFound)
}

fn vault(text: &str) -> Result<VaultId, ApiError> {
    path_id(text).map(VaultId::from_bytes)
}

/// Extracts the session token from an `Authorization: Bearer` header.
///
/// # Errors
///
/// Returns `unauthenticated` if the header is missing or malformed.
pub fn bearer_token(header: Option<&str>) -> Result<Vec<u8>, ApiError> {
    let unauthenticated = ApiError::Core(server_core::Error::Authentication);
    let value = header.ok_or(unauthenticated)?;
    let token = value.strip_prefix("Bearer ").ok_or(unauthenticated)?;
    unb64(token, vault_core::login::SESSION_TOKEN_LEN).map_err(|_| unauthenticated)
}

/// Parses the optional `seen` query parameter of a key lookup.
///
/// # Errors
///
/// Returns a `malformed` error for anything but a single decimal number.
pub fn parse_seen(query: Option<&str>) -> Result<Option<u64>, ApiError> {
    parse_number(query, "seen")
}

/// Parses an optional query of the form `{name}={decimal}`, and nothing else.
///
/// # Errors
///
/// Returns a `malformed` error for anything but a single decimal number.
pub fn parse_number(query: Option<&str>, name: &str) -> Result<Option<u64>, ApiError> {
    let Some(q) = query.filter(|q| !q.is_empty()) else {
        return Ok(None);
    };
    let value = q
        .strip_prefix(name)
        .and_then(|v| v.strip_prefix('='))
        .ok_or(MALFORMED)?;
    if value.is_empty() || value.len() > 19 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(MALFORMED);
    }
    value.parse().map(Some).map_err(|_| MALFORMED)
}

/// A rate limit (spec section 12.5): at most `max` requests per window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    /// Short name, part of the storage key.
    pub name: &'static str,
    /// Requests allowed per window.
    pub max: u32,
    /// Window length in milliseconds.
    pub window_ms: u64,
}

const MINUTES_15: u64 = 15 * 60_000;

/// What the per-IP limits count `CF-Connecting-IP` as: an IPv4 address
/// itself, and an IPv6 address by its first 64 bits. One connection gets a
/// whole /64, so counting full addresses would let it start afresh with
/// each of 2^64 of them.
#[must_use]
pub fn client_network(ip: &str) -> String {
    match ip.trim().parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V4(v4)) => v4.to_string(),
        Ok(IpAddr::V6(v6)) => {
            let network = Ipv6Addr::from_bits(v6.to_bits() & (u128::MAX << 64));
            format!("{network}/64")
        }
        Err(_) => ip.to_owned(),
    }
}

/// `login/start`, per email address: ten sign-ins in 15 minutes. (Every
/// unlock with the master password is a sign-in.)
pub const LOGIN_PER_ADDRESS: Limit = Limit {
    name: "login-addr",
    max: 10,
    window_ms: MINUTES_15,
};
/// `prelogin`, per email address, counted apart from sign-ins so each
/// sign-in counts once against [`LOGIN_PER_ADDRESS`].
pub const PRELOGIN_PER_ADDRESS: Limit = Limit {
    name: "prelogin-addr",
    max: 10,
    window_ms: MINUTES_15,
};
/// `prelogin`, `login/start` and registration, per client IP address.
pub const LOGIN_PER_IP: Limit = Limit {
    name: "login-ip",
    max: 100,
    window_ms: MINUTES_15,
};
/// `register/check`, per client IP address: enough for someone signing
/// up, far too few to go through a list of addresses (spec 12.15).
pub const EMAIL_CHECK_PER_IP: Limit = Limit {
    name: "email-check-ip",
    max: 10,
    window_ms: 4 * MINUTES_15,
};
/// `register/check` from everyone together, so many addresses together
/// can't go through a list either; sign-up still works without it.
pub const EMAIL_CHECK_ALL: Limit = Limit {
    name: "email-check-all",
    max: 2000,
    window_ms: 96 * MINUTES_15,
};
/// Failed `login/finish`, per email address; reaching it locks the address.
pub const LOGIN_FAILURES: Limit = Limit {
    name: "login-fail",
    max: 5,
    window_ms: MINUTES_15,
};
/// Wrong two-step codes, per account, across all its sign-ins.
pub const TWO_STEP_FAILURES: Limit = Limit {
    name: "two-step-fail",
    max: 10,
    window_ms: MINUTES_15,
};
/// Enrolment downloads, per client IP address.
/// `links/{id}/open`, per IP address.
pub const LINK_OPEN_PER_IP: Limit = Limit {
    name: "link-ip",
    max: 60,
    window_ms: MINUTES_15,
};
/// Largest sealed attached file: 5 MiB, its nonce and tag (spec 6.11).
pub const MAX_FILE_SEALED: u64 = (5 << 20) + 40;
/// Attached files' total size per account, counted against the uploader.
pub const MAX_FILES_PER_ACCOUNT: u64 = 50 << 20;
/// Live share links an account may have at once.
pub const MAX_LINKS: u64 = 100;
/// Longest a share link may last: 30 days.
pub const MAX_LINK_MS: u64 = 30 * 86_400_000;
/// Most openings a share link may allow.
pub const MAX_LINK_VIEWS: u32 = 100;
/// Largest sealed share link: 32 KiB of payload, its nonce and tag.
pub const MAX_LINK_SEALED: usize = 32 * 1024 + 28;
/// The website, the only page allowed to open share links from a browser.
pub const LINK_ORIGIN: &str = "https://blackboxus.pages.dev";
/// `enrolment/{id}` downloads, per IP address. A new device asks every
/// few seconds while its code is shown (up to five minutes), so this
/// allows one code's worth of asking and a second try. The ID is 128
/// random bits, so the limit is against load, not guessing.
pub const ENROLMENT_PER_IP: Limit = Limit {
    name: "enrol-ip",
    max: 240,
    window_ms: MINUTES_15,
};
/// `recovery/start` and `recovery/finish` together, per email address.
pub const RECOVERY_PER_ADDRESS: Limit = Limit {
    name: "recovery-addr",
    max: 5,
    window_ms: 4 * MINUTES_15,
};
/// `feedback`, per IP address.
pub const FEEDBACK_PER_IP: Limit = Limit {
    name: "feedback-ip",
    max: 5,
    window_ms: 4 * MINUTES_15,
};
/// `feedback` from everyone together, so it can't fill the database.
pub const FEEDBACK_ALL: Limit = Limit {
    name: "feedback-all",
    max: 500,
    window_ms: 96 * MINUTES_15,
};
/// How long after asking an account is deleted: 7 days (spec 12.13).
pub const DELETION_DELAY_MS: u64 = 7 * 86_400_000;

/// How long feedback is kept: 180 days.
pub const FEEDBACK_KEEP_MS: u64 = 180 * 86_400_000;

/// A feedback message as stored: trimmed, 1 to
/// [`wire::MAX_FEEDBACK_CHARS`] characters, with no control characters
/// other than line breaks and tabs. `None` if it isn't acceptable.
#[must_use]
pub fn feedback_message(message: &str) -> Option<String> {
    let message = message.trim().replace("\r\n", "\n");
    let length = message.chars().count();
    let clean = message
        .chars()
        .all(|c| !c.is_control() || c == '\n' || c == '\t');
    (clean && (1..=wire::MAX_FEEDBACK_CHARS).contains(&length)).then_some(message)
}

/// Everything else, per session.
pub const PER_SESSION: Limit = Limit {
    name: "session",
    max: 600,
    window_ms: MINUTES_15,
};

impl Limit {
    /// Storage key for this limit and subject. The subject (an email
    /// address, IP address or session hash) is stored only as a hash.
    #[must_use]
    pub fn key(&self, subject: &[u8]) -> String {
        let digest = Sha256::new()
            .chain_update(self.name.as_bytes())
            .chain_update([0])
            .chain_update(subject)
            .finalize();
        format!(
            "{}:{}",
            self.name,
            hex(digest.get(..16).unwrap_or_default())
        )
    }

    /// Seconds until a window that started at `window_start_ms` ends.
    #[must_use]
    pub const fn retry_after(&self, window_start_ms: u64, now_ms: u64) -> u64 {
        window_start_ms
            .saturating_add(self.window_ms)
            .saturating_sub(now_ms)
            .div_ceil(1000)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]

    use super::*;

    #[test]
    fn ip_limits_count_an_ipv6_network_once() {
        assert_eq!(client_network("203.0.113.7"), "203.0.113.7");
        assert_eq!(client_network("::ffff:203.0.113.7"), "203.0.113.7");
        assert_eq!(client_network("2001:db8:1:2::1"), "2001:db8:1:2::/64");
        assert_eq!(
            client_network("2001:db8:1:2:aaaa:bbbb:cccc:dddd"),
            client_network("2001:db8:1:2::1")
        );
        assert_ne!(
            client_network("2001:db8:1:3::1"),
            client_network("2001:db8:1:2::1")
        );
        assert_eq!(client_network(""), "");
    }

    #[test]
    fn feedback_messages_are_checked() {
        assert_eq!(
            feedback_message("  It froze.\r\nTwice. "),
            Some("It froze.\nTwice.".into())
        );
        assert_eq!(feedback_message("   "), None);
        assert_eq!(feedback_message("bell\u{7}"), None);
        assert_eq!(
            feedback_message(&"é".repeat(wire::MAX_FEEDBACK_CHARS)).map(|m| m.chars().count()),
            Some(wire::MAX_FEEDBACK_CHARS)
        );
        assert_eq!(
            feedback_message(&"x".repeat(wire::MAX_FEEDBACK_CHARS + 1)),
            None
        );
        let ok: wire::FeedbackRequest =
            serde_json::from_str(r#"{"kind":"idea","message":"m"}"#).unwrap();
        assert_eq!(ok.kind, wire::FeedbackKind::Idea);
        assert!(
            serde_json::from_str::<wire::FeedbackRequest>(r#"{"kind":"spam","message":"m"}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<wire::FeedbackRequest>(
                r#"{"kind":"idea","message":"m","email":"x"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn routes() {
        let bytes: [u8; 16] = core::array::from_fn(|i| u8::try_from(i).unwrap());
        let id = b64(&bytes);
        assert_eq!(route("POST", "/v1/prelogin"), Ok(Route::Prelogin));
        assert_eq!(route("POST", "/v1/login/finish"), Ok(Route::LoginFinish));
        assert_eq!(route("GET", "/v1/keyset"), Ok(Route::KeySet));
        assert_eq!(
            route("GET", &format!("/v1/accounts/{id}/keys")),
            Ok(Route::AccountKeys(AccountId::from_bytes(bytes)))
        );
        assert_eq!(
            route("PUT", &format!("/v1/enrolment/{id}")),
            Ok(Route::EnrolmentPut(bytes))
        );
        assert_eq!(
            route("GET", &format!("/v1/enrolment/{id}")),
            Ok(Route::EnrolmentGet(bytes))
        );
        assert_eq!(route("POST", "/v1/shares"), Ok(Route::SharePost));
        assert_eq!(route("GET", "/v1/vaults"), Ok(Route::Vaults));
        assert_eq!(
            route("POST", &format!("/v1/vaults/{id}/log")),
            Ok(Route::LogAppend(VaultId::from_bytes(bytes)))
        );
        assert_eq!(
            route("GET", &format!("/v1/vaults/{id}/items")),
            Ok(Route::Items(VaultId::from_bytes(bytes)))
        );
        assert_eq!(
            route("PUT", "/v1/keyset/wrapped"),
            Ok(Route::NotImplemented)
        );
        assert_eq!(route("PUT", "/v1/recovery"), Ok(Route::RecoveryPut));
        assert_eq!(route("DELETE", "/v1/recovery"), Ok(Route::RecoveryDelete));
        assert_eq!(
            route("POST", "/v1/recovery/finish"),
            Ok(Route::RecoveryFinish)
        );
        assert_eq!(route("POST", "/v1/password"), Ok(Route::Password));
        assert_eq!(route("POST", "/v1/email"), Ok(Route::Email));
        assert_eq!(route("POST", "/v1/login/two-step"), Ok(Route::TwoStepCode));
        assert_eq!(route("DELETE", "/v1/two-step"), Ok(Route::TwoStepOff));
        assert_eq!(route("POST", "/v1/login/two-step/key"), Ok(Route::KeyAsk));
        assert_eq!(
            route("DELETE", &format!("/v1/two-step/keys/{}", b64(&[5; 32]))),
            Ok(Route::KeyRemove([5; 32]))
        );
        assert!(route("DELETE", "/v1/two-step/keys/abc").is_err());
        assert_eq!(
            route("GET", "/v1/sign-ins/history"),
            Ok(Route::SignInHistory)
        );
        let owner = AccountId::from_bytes([1; 16]);
        let owner_text = wire::b64(owner.as_bytes());
        assert_eq!(route("PUT", "/v1/emergency"), Ok(Route::EmergencyPut));
        assert_eq!(route("GET", "/v1/emergency"), Ok(Route::EmergencyStatus));
        assert_eq!(route("POST", "/v1/batch"), Ok(Route::Batch));
        assert_eq!(route("GET", "/v1/sessions"), Ok(Route::Sessions));
        assert_eq!(route("POST", "/v1/lock"), Ok(Route::LockOthers));
        assert!(!Route::LockOthers.batchable());
        assert_eq!(route("GET", "/v1/sign-ins"), Ok(Route::SignIns));
        assert_eq!(
            route("DELETE", "/v1/sessions"),
            Ok(Route::SessionsEndOthers)
        );
        assert_eq!(route("POST", "/v1/links"), Ok(Route::LinkCreate));
        assert_eq!(route("GET", "/v1/version"), Ok(Route::Version));
        assert_eq!(route("POST", "/v1/feedback"), Ok(Route::Feedback));
        assert_eq!(
            route("POST", "/v1/account/delete"),
            Ok(Route::AccountDelete)
        );
        assert_eq!(route("GET", "/v1/links"), Ok(Route::Links));
        let link = "AAECAwQFBgcICQoLDA0ODw";
        assert_eq!(
            route("POST", &format!("/v1/links/{link}/open")),
            Ok(Route::LinkOpen(core::array::from_fn(|i| i as u8)))
        );
        assert_eq!(
            route("DELETE", &format!("/v1/links/{link}")),
            Ok(Route::LinkDelete(core::array::from_fn(|i| i as u8)))
        );
        let file = "AAECAwQFBgcICQoLDA0ODw";
        let vault_id = VaultId::from_bytes(core::array::from_fn(|i| i as u8));
        let file_id: [u8; 16] = core::array::from_fn(|i| i as u8);
        assert_eq!(
            route("POST", &format!("/v1/vaults/{file}/files")),
            Ok(Route::FileCreate(vault_id))
        );
        assert_eq!(
            route("PUT", &format!("/v1/vaults/{file}/files/{file}/20")),
            Ok(Route::FilePiecePut(vault_id, file_id, 20))
        );
        assert_eq!(
            route("GET", &format!("/v1/vaults/{file}/files/{file}/0")),
            Ok(Route::FilePieceGet(vault_id, file_id, 0))
        );
        assert_eq!(
            route("DELETE", &format!("/v1/vaults/{file}/files/{file}")),
            Ok(Route::FileDelete(vault_id, file_id))
        );
        assert_eq!(
            route("DELETE", &format!("/v1/vaults/{file}")),
            Ok(Route::VaultDelete(vault_id))
        );
        assert_eq!(route("DELETE", "/v1/vaults/x"), Err(ApiError::NotFound));
        for bad in ["01", "-1", "1000", "x", ""] {
            assert_eq!(
                route("GET", &format!("/v1/vaults/{file}/files/{file}/{bad}")),
                Err(ApiError::NotFound),
                "{bad}"
            );
        }
        // Opening is a POST, so link previews and caches never use it up.
        assert_eq!(
            route("GET", &format!("/v1/links/{link}/open")),
            Err(ApiError::NotFound)
        );
        let hash = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        assert_eq!(
            route("DELETE", &format!("/v1/sessions/{hash}")),
            Ok(Route::SessionEnd(core::array::from_fn(|i| i as u8)))
        );
        assert_eq!(
            route("DELETE", "/v1/sessions/AAEC"),
            Err(ApiError::NotFound)
        );
        assert_eq!(
            route("POST", &format!("/v1/emergency/{owner_text}/request")),
            Ok(Route::EmergencyRequest(owner))
        );
        assert_eq!(
            route("POST", &format!("/v1/emergency/{owner_text}/deny")),
            Ok(Route::EmergencyDeny(owner))
        );
        assert_eq!(
            route("GET", &format!("/v1/emergency/{owner_text}")),
            Ok(Route::EmergencyRelease(owner))
        );
        assert_eq!(
            route("GET", "/v1/emergency/not-an-id"),
            Err(ApiError::NotFound)
        );
        assert_eq!(
            route("GET", "/v1/accounts/self/leaves"),
            Ok(Route::OwnLeaves)
        );
        for (m, p) in [
            ("GET", "/v1/prelogin"),
            ("POST", "/v1/prelogin/"),
            ("POST", "/v2/prelogin"),
            ("GET", "/"),
            ("GET", "/v1/accounts/AAECAwQFBgcICQoLDA0ODw==/keys"),
            ("GET", "/v1/accounts/AAECAwQFBgcICQoLDA0ODx/keys"),
            ("GET", "/v1/accounts/AAEC/keys"),
            ("GET", "/v1/enrolment/AAECAwQFBgcICQoLDA0ODwAA"),
            ("DELETE", "/v1/enrolment/AAECAwQFBgcICQoLDA0ODw"),
        ] {
            assert_eq!(route(m, p), Err(ApiError::NotFound), "{m} {p}");
        }
    }

    #[test]
    fn device_labels_keep_only_platform_and_version() {
        assert_eq!(
            device_label(Some("BlackBoxus/0.3.0 (Android)")),
            "Android · BlackBoxus 0.3.0"
        );
        assert_eq!(
            device_label(Some("BlackBoxus/0.3.0 (Windows)")),
            "Windows · BlackBoxus 0.3.0"
        );
        assert_eq!(
            device_label(Some("BlackBoxus-Desktop/0.2.1")),
            "BlackBoxus 0.2.1"
        );
        assert_eq!(device_label(Some("Mozilla/5.0 (X11; Linux)")), "");
        assert_eq!(device_label(None), "");
        // Nothing else a client writes is kept.
        assert_eq!(
            device_label(Some(
                "BlackBoxus/1<script> (Alex's <b>phone</b> with a very long name indeed)"
            )),
            "Alexs bphoneb with a ver · BlackBoxus 1script"
        );
    }

    #[test]
    fn only_plain_reads_are_batched() {
        let id = "AAECAwQFBgcICQoLDA0ODw";
        for (method, path) in [
            ("GET", "/v1/vaults".to_string()),
            ("GET", "/v1/shares".to_string()),
            ("GET", "/v1/keyset".to_string()),
            ("GET", "/v1/emergency".to_string()),
            ("GET", "/v1/accounts/self/leaves".to_string()),
            ("GET", format!("/v1/accounts/{id}/keys")),
            ("GET", format!("/v1/vaults/{id}/log")),
            ("GET", format!("/v1/vaults/{id}/items")),
            ("GET", format!("/v1/vaults/{id}/keys")),
        ] {
            assert!(route(method, &path).unwrap().batchable(), "{path}");
        }
        for (method, path) in [
            ("GET", format!("/v1/enrolment/{id}")),
            ("GET", format!("/v1/emergency/{id}")),
            ("POST", "/v1/batch".to_string()),
            ("POST", "/v1/logout".to_string()),
            ("POST", format!("/v1/vaults/{id}/log")),
            ("PUT", format!("/v1/vaults/{id}/keys")),
            ("POST", "/v1/prelogin".to_string()),
        ] {
            assert!(!route(method, &path).unwrap().batchable(), "{path}");
        }
    }

    #[test]
    fn errors_map_to_spec_codes() {
        use server_core::Error as E;
        let cases = [
            (ApiError::Core(E::MalformedMessage), 400, "malformed"),
            (ApiError::Core(E::Authentication), 401, "unauthenticated"),
            (ApiError::Core(E::NotAllowed), 403, "not_allowed"),
            (ApiError::Core(E::TooEarly), 403, "too_early"),
            (ApiError::Core(E::Conflict), 409, "conflict"),
            (ApiError::RateLimited(5), 429, "rate_limited"),
            (ApiError::NotFound, 404, "not_found"),
            (ApiError::NotImplemented, 501, "not_implemented"),
            (ApiError::Storage, 500, "server_error"),
        ];
        for (e, status, code) in cases {
            assert_eq!((e.status(), e.code()), (status, code));
            assert_eq!(e.body(), format!("{{\"error\":\"{code}\"}}"));
        }
    }

    #[test]
    fn base64url_is_strict() {
        assert_eq!(b64(b"\xfb\xff"), "-_8");
        assert_eq!(unb64("-_8", 10).unwrap(), b"\xfb\xff");
        assert!(unb64("-_8=", 10).is_err(), "padding");
        assert!(unb64("+/8", 10).is_err(), "standard alphabet");
        assert!(unb64("-_9", 10).is_err(), "non-zero trailing bits");
        assert!(unb64("AAAA", 2).is_err(), "too long");
        assert!(unb64(&"A".repeat(10_000), 16).is_err());
        assert_eq!(unb64_array::<2>("-_8").unwrap(), [0xfb, 0xff]);
        assert!(unb64_array::<3>("-_8").is_err());
    }

    #[test]
    fn hex_is_lower_case() {
        assert_eq!(hex(&[0x0f, 0xa0]), "0fa0");
    }

    #[test]
    fn bearer_tokens() {
        let token = [7_u8; 32];
        let header = format!("Bearer {}", b64(&token));
        assert_eq!(bearer_token(Some(&header)).unwrap(), token);
        let unauthenticated = Err(ApiError::Core(server_core::Error::Authentication));
        assert_eq!(bearer_token(None), unauthenticated);
        assert_eq!(bearer_token(Some(&b64(&token))), unauthenticated);
        assert_eq!(bearer_token(Some("Bearer !!!")), unauthenticated);
        assert_eq!(
            bearer_token(Some(&format!("Bearer {}", b64(&[7; 33])))),
            unauthenticated
        );
    }

    #[test]
    fn seen_parameter() {
        assert_eq!(parse_seen(None), Ok(None));
        assert_eq!(parse_seen(Some("")), Ok(None));
        assert_eq!(parse_seen(Some("seen=42")), Ok(Some(42)));
        for bad in [
            "seen=",
            "seen=-1",
            "seen=1e3",
            "x=1",
            "seen=1&x=2",
            "seen=99999999999999999999",
        ] {
            assert!(parse_seen(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn json_bodies_are_strict() {
        let ok: PreloginRequest = parse_json(br#"{"email":"a@b.c"}"#).unwrap();
        assert_eq!(ok.email, "a@b.c");
        assert!(parse_json::<PreloginRequest>(br#"{"email":"a@b.c","x":1}"#).is_err());
        assert!(parse_json::<PreloginRequest>(br"{}").is_err());
        assert!(parse_json::<PreloginRequest>(b"not json").is_err());
        assert!(parse_json::<PreloginRequest>(&vec![b' '; MAX_BODY_BYTES + 1]).is_err());
        assert!(parse_json::<RegisterFinishRequest>(
            br#"{"email":"","salt":"","kdf":{"m":1,"t":1,"p":1,"q":1},"upload":"","signed_bundle":"","wrapped_key_set":""}"#
        )
        .is_err());
    }

    #[test]
    fn rate_limit_keys_hide_the_subject() {
        let key = LOGIN_PER_ADDRESS.key(b"alice@example.com");
        assert!(key.starts_with("login-addr:"));
        assert_eq!(key.len(), "login-addr:".len() + 32);
        assert!(!key.contains("alice"));
        assert_ne!(key, LOGIN_FAILURES.key(b"alice@example.com"));
        assert_eq!(LOGIN_PER_ADDRESS.retry_after(0, 1), 900);
        assert_eq!(LOGIN_PER_ADDRESS.retry_after(0, 900_000), 0);
    }
}
