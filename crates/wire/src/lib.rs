//! The JSON messages of the server API (spec section 12), shared by the
//! server and the clients so both always agree on the wire format.
//!
//! Requests reject unknown fields; responses accept them, so a newer server
//! can add fields without breaking older clients.

use base64ct::{Base64UrlUnpadded, Encoding};
use serde::{Deserialize, Serialize};
use vault_core::KdfParams;

/// Encodes bytes as base64url without padding.
#[must_use]
pub fn b64(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

/// Decodes canonical base64url without padding, of at most `max_len` bytes.
/// Returns `None` for padding, other alphabets, non-zero trailing bits or
/// excess length.
#[must_use]
pub fn unb64(text: &str, max_len: usize) -> Option<Vec<u8>> {
    // Four characters carry three bytes; reject before decoding anything big.
    if text.len() > max_len.saturating_mul(4).div_ceil(3) {
        return None;
    }
    Base64UrlUnpadded::decode_vec(text)
        .ok()
        .filter(|b| b.len() <= max_len)
}

/// Decodes canonical base64url of exactly `N` bytes.
#[must_use]
pub fn unb64_array<const N: usize>(text: &str) -> Option<[u8; N]> {
    unb64(text, N)?.try_into().ok()
}

/// An error answer: `{"error": "<code>"}` (spec section 12.3).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorResponse {
    /// The error code.
    pub error: String,
}

/// Argon2id parameters as sent in JSON.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KdfJson {
    /// Memory in KiB.
    pub m: u32,
    /// Passes.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

impl From<KdfParams> for KdfJson {
    fn from(k: KdfParams) -> Self {
        Self {
            m: k.memory_kib,
            t: k.iterations,
            p: k.parallelism,
        }
    }
}

impl From<KdfJson> for KdfParams {
    fn from(k: KdfJson) -> Self {
        Self {
            memory_kib: k.m,
            iterations: k.t,
            parallelism: k.p,
        }
    }
}

/// `POST /v1/prelogin`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreloginRequest {
    /// Email address.
    pub email: String,
}

/// Answer to `POST /v1/prelogin`.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreloginResponse {
    /// Argon2id salt.
    pub salt: String,
    /// Argon2id parameters.
    pub kdf: KdfJson,
}

/// `POST /v1/register/check`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailCheckRequest {
    /// Email address.
    pub email: String,
}

/// Answer to `POST /v1/register/check`.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailCheckResponse {
    /// Whether an account can be made with the address.
    pub available: bool,
}

/// `POST /v1/register/start`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterStartRequest {
    /// Email address.
    pub email: String,
    /// OPAQUE registration request.
    pub request: String,
}

/// Answer to `POST /v1/register/start`.
#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterStartResponse {
    /// OPAQUE registration response.
    pub response: String,
}

/// `POST /v1/register/finish`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterFinishRequest {
    /// Email address.
    pub email: String,
    /// Argon2id salt.
    pub salt: String,
    /// Argon2id parameters.
    pub kdf: KdfJson,
    /// OPAQUE registration upload.
    pub upload: String,
    /// Signed public key bundle.
    pub signed_bundle: String,
    /// Key set wrapped with method 1.
    pub wrapped_key_set: String,
}

/// Answer to `POST /v1/register/finish`.
#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterFinishResponse {
    /// The new account's ID, lower-case hex.
    pub account_id: String,
}

/// `POST /v1/login/start`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginStartRequest {
    /// Email address.
    pub email: String,
    /// OPAQUE `KE1`.
    pub ke1: String,
}

/// Answer to `POST /v1/login/start`.
#[derive(Debug, Serialize, Deserialize)]
pub struct LoginStartResponse {
    /// ID to send back with `KE3`.
    pub login_id: String,
    /// OPAQUE `KE2`.
    pub ke2: String,
}

/// `POST /v1/login/finish`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginFinishRequest {
    /// From `login/start`.
    pub login_id: String,
    /// OPAQUE `KE3`.
    pub ke3: String,
    /// The signing-in device's own random ID, base64url, which it keeps
    /// between sign-ins, so the server can tell a device the account has
    /// used before from a new one. Absent from older apps, which count as
    /// new devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// One wrapped copy of the key set.
#[derive(Debug, Serialize, Deserialize)]
pub struct WrappedJson {
    /// Unlock method (spec section 5.4).
    pub method: u8,
    /// The wrapped key set.
    pub data: String,
}

/// Answer to `GET /v1/keyset`.
#[derive(Debug, Serialize, Deserialize)]
pub struct KeySetResponse {
    /// The account's ID. Clients may not know it yet on a new device; a
    /// wrong value only makes unwrapping fail, because the wrapped key set
    /// is bound to it (spec section 5.4).
    pub account_id: String,
    /// Current key set version.
    pub key_set_version: u32,
    /// Wrapped copies stored on the server.
    pub wrapped: Vec<WrappedJson>,
}

/// Answer to `GET /v1/accounts/{id}/keys`.
#[derive(Debug, Serialize, Deserialize)]
pub struct KeyLookupJson {
    /// Signed public key bundle.
    pub signed_bundle: String,
    /// Its log leaf.
    pub leaf: String,
    /// The leaf's index.
    pub leaf_index: u64,
    /// Inclusion proof.
    pub inclusion_proof: Vec<String>,
    /// Signed tree head.
    pub signed_tree_head: String,
    /// Consistency proof from `seen`.
    pub consistency_proof: Vec<String>,
    /// The account has asked to be deleted, or was (spec section 12.13).
    /// Its keys still verify what it signed, but nobody may share with it.
    /// Older servers leave it out.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub deleted: bool,
}

/// One leaf in the answer to `GET /v1/accounts/self/leaves`.
#[derive(Debug, Serialize, Deserialize)]
pub struct OwnLeafJson {
    /// The log leaf.
    pub leaf: String,
    /// Its index.
    pub leaf_index: u64,
    /// Inclusion proof.
    pub inclusion_proof: Vec<String>,
}

/// Answer to `GET /v1/accounts/self/leaves`.
#[derive(Debug, Serialize, Deserialize)]
pub struct OwnLeavesJson {
    /// Every leaf for this account, in log order.
    pub leaves: Vec<OwnLeafJson>,
    /// Signed tree head.
    pub signed_tree_head: String,
    /// Consistency proof from `seen`.
    pub consistency_proof: Vec<String>,
}

/// `PUT /v1/enrolment/{session_id}`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnrolmentPutRequest {
    /// The encrypted transfer.
    pub sealed: String,
}

/// Answer to `GET /v1/enrolment/{session_id}`.
#[derive(Debug, Serialize, Deserialize)]
pub struct EnrolmentGetResponse {
    /// The encrypted transfer.
    pub sealed: String,
}

/// One vault the account may read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VaultSummary {
    /// The vault ID.
    pub vault_id: String,
    /// Sequence number of its last log entry.
    pub head_seq: u64,
}

/// Answer to `GET /v1/vaults`.
#[derive(Debug, Serialize, Deserialize)]
pub struct VaultListResponse {
    /// Vaults the account may read.
    pub vaults: Vec<VaultSummary>,
}

/// `POST /v1/vaults/{vault_id}/log`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogAppendRequest {
    /// The signed log entry.
    pub entry: String,
    /// The item envelope, with a `PutItem` entry only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<String>,
}

/// Answer to `POST /v1/vaults/{vault_id}/log`.
#[derive(Debug, Serialize, Deserialize)]
pub struct LogAppendResponse {
    /// The entry's sequence number.
    pub seq: u64,
}

/// Answer to `GET /v1/vaults/{vault_id}/log?from={seq}`.
#[derive(Debug, Serialize, Deserialize)]
pub struct LogResponse {
    /// Signed entries, in order, starting at `from`.
    pub entries: Vec<String>,
    /// `true` if more entries follow; ask again from the next sequence.
    pub more: bool,
}

/// An item's current envelope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ItemJson {
    /// The item ID.
    pub item_id: String,
    /// Its current revision.
    pub revision: u64,
    /// The envelope, or `None` if the item was deleted.
    pub envelope: Option<String>,
    /// The log entry that set this revision.
    pub seq: u64,
}

/// Answer to `GET /v1/vaults/{vault_id}/items?after={seq}`.
#[derive(Debug, Serialize, Deserialize)]
pub struct ItemsResponse {
    /// Items changed by log entries after `after`, ordered by `seq`.
    pub items: Vec<ItemJson>,
    /// `true` if more items follow; ask again after the last `seq`.
    pub more: bool,
}

/// `PUT /v1/vaults/{vault_id}/keys`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultKeyPutRequest {
    /// The vault key wrapped by the member for themself.
    pub wrapped: String,
}

/// Answer to `GET /v1/vaults/{vault_id}/keys`.
#[derive(Debug, Serialize, Deserialize)]
pub struct VaultKeysResponse {
    /// This account's wrapped copies of the vault key, every version.
    pub keys: Vec<String>,
}

/// `POST /v1/shares`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharePostRequest {
    /// The signed vault share.
    pub share: String,
}

/// Answer to `GET /v1/shares`.
#[derive(Debug, Serialize, Deserialize)]
pub struct SharesResponse {
    /// Shares addressed to this account.
    pub shares: Vec<String>,
}

/// `PUT /v1/recovery`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryPutRequest {
    /// `SHA-256(auth_token)`.
    pub verifier: String,
    /// Key set wrapped with method 4.
    pub wrapped_key_set: String,
}

/// `POST /v1/recovery/start`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryStartRequest {
    /// Email address.
    pub email: String,
    /// The recovery token derived from the recovery key.
    pub auth_token: String,
}

/// Answer to `POST /v1/recovery/start`.
#[derive(Debug, Serialize, Deserialize)]
pub struct RecoveryStartResponse {
    /// The account's ID. A wrong value only makes unwrapping fail.
    pub account_id: String,
    /// Key set wrapped with method 4.
    pub wrapped_key_set: String,
}

/// `POST /v1/password`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordChangeRequest {
    /// OPAQUE registration upload for the new master password.
    pub upload: String,
    /// New Argon2id salt.
    pub salt: String,
    /// Argon2id parameters.
    pub kdf: KdfJson,
    /// Key set wrapped with method 1 under the new master password.
    pub wrapped_key_set: String,
}

/// `POST /v1/email`: moves the account to a new email address (spec
/// section 4.6), with a new password record for it. The master password
/// and Secret Key may stay the same.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailChangeRequest {
    /// The new email address.
    pub email: String,
    /// OPAQUE registration upload, made for the new address.
    pub upload: String,
    /// New Argon2id salt.
    pub salt: String,
    /// Argon2id parameters.
    pub kdf: KdfJson,
    /// Key set wrapped with method 1 under the new keys.
    pub wrapped_key_set: String,
}

/// `POST /v1/recovery/finish`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryFinishRequest {
    /// Email address.
    pub email: String,
    /// The recovery token derived from the recovery key.
    pub auth_token: String,
    /// OPAQUE registration upload for the new master password.
    pub upload: String,
    /// New Argon2id salt.
    pub salt: String,
    /// Argon2id parameters.
    pub kdf: KdfJson,
    /// Key set wrapped with method 1 under the new master password.
    pub wrapped_key_set: String,
}

/// `PUT /v1/emergency`
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmergencyPutRequest {
    /// The signed emergency grant (spec section 11.4).
    pub grant: String,
    /// Key set wrapped with method 5 under the grant's emergency key.
    pub wrapped_key_set: String,
}

/// One emergency grant's waiting-period state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmergencyGrantJson {
    /// The account that named a trusted contact.
    pub owner_id: String,
    /// The trusted contact.
    pub contact_id: String,
    /// Days between a request and the release.
    pub wait_days: u16,
    /// `idle`, `requested` or `released`.
    pub state: String,
    /// When access was requested (Unix milliseconds).
    pub requested_ms: Option<u64>,
    /// When the grant can be released (Unix milliseconds).
    pub release_at_ms: Option<u64>,
}

/// Answer to `GET /v1/emergency`.
#[derive(Debug, Serialize, Deserialize)]
pub struct EmergencyStatusResponse {
    /// The grant this account made, if any.
    pub granted: Option<EmergencyGrantJson>,
    /// Grants naming this account as the trusted contact.
    pub received: Vec<EmergencyGrantJson>,
}

/// Answer to `POST /v1/emergency/{owner_id}/request`.
#[derive(Debug, Serialize, Deserialize)]
pub struct EmergencyRequestResponse {
    /// When the grant can be released (Unix milliseconds).
    pub release_at_ms: u64,
}

/// Answer to `GET /v1/emergency/{owner_id}` once released.
#[derive(Debug, Serialize, Deserialize)]
pub struct EmergencyReleaseResponse {
    /// The signed emergency grant.
    pub grant: String,
    /// The owner's key set wrapped with method 5.
    pub wrapped_key_set: String,
    /// A read-only session for the owner's account, valid for a day.
    pub session_token: String,
}

/// Most reads in one `POST /v1/batch`.
pub const MAX_BATCH: usize = 64;

/// Body of `POST /v1/batch`: several reads answered in one round trip
/// (spec section 12.7).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BatchRequest {
    /// Paths with queries, each of a `GET` endpoint that may be batched.
    pub requests: Vec<String>,
}

/// One read's answer in a batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BatchAnswer {
    /// The HTTP status it would have had on its own, or 0 if the server
    /// didn't run it because the answer grew too large: send it again.
    pub status: u16,
    /// Its JSON body, as text.
    pub body: String,
    /// Seconds to wait, for `rate_limited`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after: Option<u64>,
}

/// Answer to `POST /v1/batch`, in the order of the requests.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BatchResponse {
    /// One answer per request.
    pub responses: Vec<BatchAnswer>,
}

/// One signed-in session of the account, in `GET /v1/sessions`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionJson {
    /// Identifies the session for `DELETE /v1/sessions/{id}`: base64url
    /// of the hash the server keeps of its token, never the token.
    pub id: String,
    /// What signed in, from its app's User-Agent: the platform and the
    /// app's version, such as `Android · BlackBoxus 0.3.0`. Empty if unknown.
    pub device: String,
    /// When it signed in.
    pub created_ms: u64,
    /// When it was last used, to within an hour.
    pub last_used_ms: u64,
    /// The session making this request.
    pub current: bool,
    /// A trusted contact's read-only session (spec section 11.5).
    pub read_only: bool,
}

/// `GET /v1/sign-ins`: the account's recent sign-ins from devices it
/// hadn't used before, for a notice on its other devices.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignInsResponse {
    /// Newest first; the asking session itself is left out.
    pub sign_ins: Vec<SignInJson>,
}

/// One sign-in from a new device, still signed in.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignInJson {
    /// The session, as in `GET /v1/sessions`, to sign it out.
    pub id: String,
    /// The platform and app version, such as `Windows · BlackBoxus 1.0.0`.
    pub device: String,
    /// When it signed in.
    pub created_ms: u64,
}

/// Answer to `GET /v1/sessions`, newest use first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionsResponse {
    /// The account's sessions.
    pub sessions: Vec<SessionJson>,
}

/// Answer to `DELETE /v1/sessions`: how many other sessions were ended.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionsEndedResponse {
    /// Sessions ended.
    pub ended: u64,
}

/// Body of `POST /v1/links`: a new share link (spec section 6.10).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LinkPostRequest {
    /// Its ID, 16 random bytes chosen by the client, base64url.
    pub id: String,
    /// Nonce and AES-256-GCM ciphertext, base64url.
    pub sealed: String,
    /// When it stops opening.
    pub expires_ms: u64,
    /// How many times it can be opened.
    pub max_views: u32,
}

/// Answer to `POST /v1/account/delete` (spec section 12.13).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountDeleteResponse {
    /// When the account will be deleted, unless it signs in before then.
    pub delete_after_ms: u64,
}

/// Answer to `POST /v1/login/finish`. Older servers answer `{}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoginFinishResponse {
    /// The account was going to be deleted, and this sign-in cancelled it.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub deletion_cancelled: bool,
    /// The session needs a two-step code (`POST /v1/login/two-step`)
    /// before it can do anything else (spec section 4.9).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub two_step: bool,
}

/// `POST /v1/login/two-step`: the code from the authenticator app or a
/// backup code, or a security key's answer; one of the two.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoStepCodeRequest {
    /// Six digits, or a ten-letter backup code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// What a security key answered to `POST /v1/login/two-step/key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyAnswer>,
}

/// A security key's answer for a sign-in; every value is base64url.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyAnswer {
    /// The key's credential ID.
    pub id: String,
    /// The client data it signed (Web Authentication's `clientDataJSON`).
    pub client_data: String,
    /// The authenticator data.
    pub auth_data: String,
    /// The signature, in DER.
    pub signature: String,
}

/// Answer to `POST /v1/login/two-step/key` and `POST /v1/two-step/keys/start`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KeyChallengeResponse {
    /// 32 random bytes for the key to answer, base64url. Empty when the
    /// account has no security key to sign in with.
    pub challenge: String,
    /// The credential IDs of the account's keys, base64url.
    pub keys: Vec<String>,
}

/// `POST /v1/two-step/keys`: adds a security key.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyAddRequest {
    /// The client data, base64url.
    pub client_data: String,
    /// The authenticator data with the new credential, base64url.
    pub auth_data: String,
}

/// A security key on the account.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SecurityKeyJson {
    /// The credential ID, base64url.
    pub id: String,
    /// When it was added.
    pub added_ms: u64,
}

/// Answer to `POST /v1/login/two-step`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TwoStepCodeResponse {
    /// As in [`LoginFinishResponse`].
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub deletion_cancelled: bool,
    /// Backup codes left, after one was used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_codes_left: Option<u32>,
}

/// `POST /v1/two-step`: turns two-step login on with an authenticator
/// secret the client made, once a code from it checks out.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoStepOnRequest {
    /// The secret, base64url (20 bytes).
    pub secret: String,
    /// A current code from the authenticator app.
    pub code: String,
}

/// Answer to `POST /v1/two-step` and `POST /v1/two-step/backup`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BackupCodesResponse {
    /// One-time backup codes, shown once.
    pub backup_codes: Vec<String>,
}

/// `GET /v1/two-step`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TwoStepStatusResponse {
    /// Whether two-step login is on.
    pub enabled: bool,
    /// Backup codes not yet used.
    pub backup_codes_left: u32,
    /// Security keys, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<SecurityKeyJson>,
}

/// `GET /v1/sign-ins/history`: recent sign-ins and failed attempts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignInHistoryResponse {
    /// Newest first.
    pub entries: Vec<SignInHistoryJson>,
}

/// One entry of the sign-in history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignInHistoryJson {
    /// When.
    pub at_ms: u64,
    /// Platform and app version.
    pub device: String,
    /// `signed_in`, `new_device`, `wrong_password` or `wrong_code`.
    pub outcome: String,
}

/// What a piece of feedback is about.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    /// Something doesn't work.
    Problem,
    /// A suggestion.
    Idea,
    /// Anything else.
    Other,
}

impl FeedbackKind {
    /// Its name as stored.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Problem => "problem",
            Self::Idea => "idea",
            Self::Other => "other",
        }
    }
}

/// Body of `POST /v1/feedback` (spec section 12.6).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FeedbackRequest {
    /// What it is about.
    pub kind: FeedbackKind,
    /// What the user wrote: 1 to [`MAX_FEEDBACK_CHARS`] characters.
    pub message: String,
}

/// Longest feedback message, in characters.
pub const MAX_FEEDBACK_CHARS: usize = 4000;

/// Answer to `POST /v1/links/{id}/open`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LinkOpenResponse {
    /// Nonce and ciphertext, base64url.
    pub sealed: String,
    /// When it stops opening.
    pub expires_ms: u64,
    /// Openings left after this one.
    pub views_left: u32,
}

/// One of the account's share links, in `GET /v1/links`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LinkJson {
    /// Its ID, base64url.
    pub id: String,
    /// When it was made.
    pub created_ms: u64,
    /// When it stops opening.
    pub expires_ms: u64,
    /// Times opened.
    pub views: u32,
    /// Openings allowed.
    pub max_views: u32,
}

/// Answer to `GET /v1/links`: the account's live links, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LinksResponse {
    /// The links.
    pub links: Vec<LinkJson>,
}

/// Bytes in each piece of an attached file, but the last (spec section
/// 6.11).
pub const FILE_PIECE_BYTES: usize = 256 * 1024;

/// Body of `POST /v1/vaults/{id}/files`: room for a new attached file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FilePostRequest {
    /// Its ID, 16 random bytes chosen by the client, base64url.
    pub file_id: String,
    /// Bytes of the sealed file.
    pub size: u64,
}

/// Body of `PUT /v1/vaults/{id}/files/{file}/{n}`, and the answer to
/// `GET` of the same: one piece of a sealed file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FilePiece {
    /// The piece, base64url.
    pub data: String,
}

/// How many pieces a sealed file of `size` bytes is stored in.
#[must_use]
pub const fn file_pieces(size: u64) -> u64 {
    size.div_ceil(FILE_PIECE_BYTES as u64)
}

/// Answer to `GET /v1/version`: the latest published version of the apps,
/// such as `0.3.0`, or `None` if it isn't known right now. Unlike other
/// answers, unknown fields are allowed, so a later server can say more
/// without breaking update checks in apps already installed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VersionResponse {
    /// `major.minor.patch`, digits only.
    pub latest: Option<String>,
}

/// Whether `text` is a version written `major.minor.patch`, digits only.
#[must_use]
pub fn version_parts(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut out = [0_u32; 3];
    for slot in &mut out {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 5 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

#[cfg(test)]
mod version_tests {
    use super::version_parts;

    #[test]
    fn versions_are_three_numbers() {
        assert_eq!(version_parts("0.3.0"), Some([0, 3, 0]));
        assert_eq!(version_parts("1.12.103"), Some([1, 12, 103]));
        for bad in [
            "0.3",
            "0.3.0.1",
            "v0.3.0",
            "0.3.0-beta",
            "0..1",
            "",
            "0.3.x",
            "999999.0.0",
        ] {
            assert_eq!(version_parts(bad), None, "{bad}");
        }
    }
}
