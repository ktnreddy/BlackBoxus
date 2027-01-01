//! Request handling and storage on Cloudflare Workers and D1.
//!
//! Every check is made by `server-core`; this module loads records, calls
//! the handlers and stores what they return. Binary values are stored in D1
//! as base64url text, and times as Unix milliseconds.

use std::cell::OnceCell;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use server_core::Error as CoreError;
use server_core::api::{
    AccountRecord, Api, EnrolmentTransfer, LOGIN_ID_LEN, MAX_ENROLMENT_BYTES, NewAccount,
    PendingLogin, SESSION_IDLE_MS, SESSION_MAX_MS, Session, accept_enrolment, emergency_session,
    require_fresh_session, session_token_hash, take_enrolment,
};
use server_core::log::MAX_ENTRY_BYTES;
use server_core::login::OpaqueServer;
use server_core::prelogin::FakeSaltKey;
use server_core::recovery::{
    GrantState, NewPassword, RecoveryRecord, StoredGrant, accept_emergency, accept_recovery_key,
    change_password, recovery_finish, recovery_start,
};
use server_core::security_key;
use server_core::transparency::KtLog;
use server_core::vaults::{
    ItemWrite, MAX_ITEMS_PAGE, MAX_LOG_PAGE, VaultRules, accept_append, accept_owner_key,
    accept_share, check_signature, touched_item,
};
use vault_core::log::Checkpoint;
use vault_core::recovery::EMERGENCY_GRANT_LEN;
use vault_core::{
    AccountId, AccountSalt, ClientIdentity, IdentitySecretKey, KdfParams, MAX_ENVELOPE_LEN,
    OWNER_WRAPPED_VAULT_KEY_LEN, SIGNED_PUBLIC_BUNDLE_LEN, ServerIdentity, ShareInfo,
    VAULT_SHARE_LEN, VaultId, WRAPPED_KEY_SET_LEN,
};
use worker::wasm_bindgen::JsValue;
use worker::{
    Context, D1Database, D1PreparedStatement, Date, Env, Headers, Method, Request, RequestInit,
    Response, ScheduleContext, ScheduledEvent, event,
};
use zeroize::Zeroizing;

use crate::http::{
    self, ApiError, EmailCheckRequest, EmailCheckResponse, EnrolmentGetResponse,
    EnrolmentPutRequest, KeySetResponse, Limit, LoginFinishRequest, LoginStartRequest,
    LoginStartResponse, PreloginRequest, PreloginResponse, RegisterFinishRequest,
    RegisterFinishResponse, RegisterStartRequest, RegisterStartResponse, Route, WrappedJson, b64,
    unb64, unb64_array,
};
use wire::{
    BatchAnswer, BatchRequest, BatchResponse, EmergencyGrantJson, EmergencyPutRequest,
    EmergencyReleaseResponse, EmergencyRequestResponse, EmergencyStatusResponse, FilePiece,
    FilePostRequest, ItemJson, ItemsResponse, LinkJson, LinkOpenResponse, LinkPostRequest,
    LinksResponse, LogAppendRequest, LogAppendResponse, LogResponse, PasswordChangeRequest,
    RecoveryFinishRequest, RecoveryPutRequest, RecoveryStartRequest, RecoveryStartResponse,
    SessionJson, SessionsEndedResponse, SessionsResponse, SharePostRequest, SharesResponse,
    VaultKeyPutRequest, VaultKeysResponse, VaultListResponse, VaultSummary, VersionResponse,
};

/// Largest OPAQUE message or state accepted from a client or storage.
const MAX_OPAQUE_BYTES: usize = 1024;

/// Largest stored key transparency tree (D1 rows are limited to 2 MB).
const MAX_TREE_TEXT: usize = 2_000_000;

/// Largest stored vault rules (about 18,000 members).
const MAX_RULES_BYTES: usize = 1_000_000;

/// Sessions are written back at most this often when used.
const SESSION_TOUCH_MS: u64 = 3_600_000;

/// Answer text in one batch after which the remaining reads aren't run;
/// the client sends those again on their own (spec section 12.7).
const MAX_BATCH_TEXT: usize = 2 << 20;

const MALFORMED: ApiError = ApiError::Core(CoreError::MalformedMessage);
const UNAUTHENTICATED: ApiError = ApiError::Core(CoreError::Authentication);

type Answer = Result<String, ApiError>;

thread_local! {
    static API: OnceCell<&'static Api> = const { OnceCell::new() };
}

/// The server's secrets, loaded once per isolate.
fn api(env: &Env) -> Result<&'static Api, ApiError> {
    if let Some(api) = API.with(|c| c.get().copied()) {
        return Ok(api);
    }
    let config = ApiError::Core(CoreError::InvalidConfiguration);
    let secret = |name: &str| -> Result<Zeroizing<Vec<u8>>, ApiError> {
        let text = env.secret(name).map_err(|_| config)?.to_string();
        Ok(Zeroizing::new(unb64(&text, 4096).map_err(|_| config)?))
    };
    let origin = env.var("SERVER_ORIGIN").map_err(|_| config)?.to_string();
    let api = Api::new(
        OpaqueServer::from_bytes(&secret("OPAQUE_SETUP")?).map_err(|_| config)?,
        FakeSaltKey::from_bytes(&secret("FAKE_SALT_KEY")?).map_err(|_| config)?,
        IdentitySecretKey::from_seed_bytes(&secret("LOG_SIGNING_KEY")?).map_err(|_| config)?,
        ServerIdentity::new(&origin).map_err(|_| config)?,
    );
    let api: &'static Api = Box::leak(Box::new(api));
    API.with(|c| {
        let _ = c.set(api);
    });
    Ok(api)
}

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, _ctx: Context) -> worker::Result<Response> {
    let now = Date::now().as_millis();
    // Update files, passed through from the latest GitHub release so the
    // apps never contact GitHub themselves. Their signature is checked by
    // the apps, so nothing here needs trusting.
    if req.method() == Method::Get
        && let Some(name) = req.path().strip_prefix("/v1/update/").map(str::to_owned)
    {
        return update_file(&name).await;
    }
    let outcome = if req.path() == "/v1/notifications" {
        match notifications(&req, &env, now).await {
            Ok(upgraded) => return Ok(upgraded),
            Err(e) => Err(e),
        }
    } else {
        handle(&mut req, &env, now).await
    };
    let (status, body, retry) = parts(outcome);
    let mut builder = Response::builder().with_status(status);
    for (k, v) in http::SECURITY_HEADERS {
        builder = builder.with_header(k, v)?;
    }
    if let Some(s) = retry {
        builder = builder.with_header("Retry-After", &s.to_string())?;
    }
    // Share links are opened by the website, in the recipient's browser.
    if req.path().starts_with("/v1/links/") && req.path().ends_with("/open") {
        builder = builder.with_header("Access-Control-Allow-Origin", http::LINK_ORIGIN)?;
        builder = builder.with_header("Vary", "Origin")?;
    }
    Ok(builder.fixed(body.into_bytes()))
}

/// An answer's status, body and `Retry-After` seconds.
fn parts(outcome: Answer) -> (u16, String, Option<u64>) {
    match outcome {
        Ok(body) => (200, body, None),
        Err(e) => {
            let retry = match e {
                ApiError::RateLimited(s) => Some(s),
                _ => None,
            };
            (e.status(), e.body(), retry)
        }
    }
}

#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    let now = Date::now().as_millis();
    if let Ok(db) = env.d1("DB") {
        // Best effort: anything missed is retried the next day.
        let _ = cleanup(&db, now).await;
        let _ = delete_due_accounts(&db, now).await;
    }
}

/// Deletes expired logins, transfers, sessions, share links and rate limit
/// windows.
async fn cleanup(db: &D1Database, now: u64) -> Result<(), ApiError> {
    let statements = vec![
        stmt(db, "DELETE FROM logins WHERE expires_ms <= ?1", &[num(now)])?,
        stmt(
            db,
            "DELETE FROM enrolments WHERE expires_ms <= ?1",
            &[num(now)],
        )?,
        stmt(
            db,
            "DELETE FROM sessions WHERE last_used_ms <= ?1 OR created_ms <= ?2",
            &[
                num(now.saturating_sub(SESSION_IDLE_MS)),
                num(now.saturating_sub(SESSION_MAX_MS)),
            ],
        )?,
        stmt(db, "DELETE FROM links WHERE expires_ms <= ?1", &[num(now)])?,
        stmt(
            db,
            "DELETE FROM key_challenges WHERE at_ms <= ?1",
            &[num(now.saturating_sub(security_key::CHALLENGE_MS))],
        )?,
        // Attached files whose upload didn't finish within a day.
        stmt(
            db,
            "DELETE FROM file_pieces WHERE EXISTS (SELECT 1 FROM files f \
             WHERE f.vault_id = file_pieces.vault_id AND f.file_id = file_pieces.file_id \
             AND f.stored < f.pieces AND f.created_ms <= ?1)",
            &[num(now.saturating_sub(86_400_000))],
        )?,
        stmt(
            db,
            "DELETE FROM files WHERE stored < pieces AND created_ms <= ?1",
            &[num(now.saturating_sub(86_400_000))],
        )?,
        stmt(
            db,
            "DELETE FROM limits WHERE window_start_ms <= ?1",
            &[num(now.saturating_sub(86_400_000))],
        )?,
        stmt(
            db,
            "DELETE FROM feedback WHERE created_ms <= ?1",
            &[num(now.saturating_sub(http::FEEDBACK_KEEP_MS))],
        )?,
    ];
    db.batch(statements).await.map(|_| ()).map_err(storage)
}

/// `GET /v1/notifications` (spec section 12.12): an authenticated WebSocket
/// upgrade, handed to the account's Durable Object.
async fn notifications(req: &Request, env: &Env, now: u64) -> Result<Response, ApiError> {
    let upgrade = req
        .headers()
        .get("Upgrade")
        .ok()
        .flatten()
        .unwrap_or_default();
    if req.method() != worker::Method::Get || !upgrade.eq_ignore_ascii_case("websocket") {
        return Err(ApiError::NotFound);
    }
    let api = api(env)?;
    let db = env.d1("DB").map_err(storage)?;
    let session = authenticate(req, &db, api, now).await?;
    crate::notify::connect(
        env,
        &session.account_id,
        &crate::notify::session_tag(&session.token_hash),
        session.read_only,
    )
    .await
    .map_err(storage)
}

/// Tells the devices of every member of a vault that it changed.
async fn notify_vault(env: &Env, db: &D1Database, vault_id: &VaultId) {
    #[derive(Deserialize)]
    struct Member {
        account_id: String,
    }
    let Ok(rows) = all::<Member>(
        db,
        "SELECT account_id FROM vault_access WHERE vault_id = ?1 LIMIT 1000",
        &[text(&b64(vault_id.as_bytes()))],
    )
    .await
    else {
        return;
    };
    let members: Vec<AccountId> = rows
        .iter()
        .filter_map(|r| unb64_array(&r.account_id).ok().map(AccountId::from_bytes))
        .collect();
    let message = format!(r#"{{"t":"vault","id":"{}"}}"#, b64(vault_id.as_bytes()));
    crate::notify::send(env, &members, &message).await;
}

async fn handle(req: &mut Request, env: &Env, now: u64) -> Answer {
    let route = http::route(req.method().as_ref(), &req.path())?;
    if route == Route::NotImplemented {
        return Err(ApiError::NotImplemented);
    }
    let api = api(env)?;
    let db = env.d1("DB").map_err(storage)?;
    let ip = client_ip(req);
    match route {
        Route::Prelogin => prelogin(req, &db, api, &ip, now).await,
        Route::EmailCheck => email_check(req, &db, &ip, now).await,
        Route::RegisterStart => register_start(req, &db, api, &ip, now).await,
        Route::RegisterFinish => register_finish(req, &db, api, &ip, now).await,
        Route::LoginStart => login_start(req, &db, api, &ip, now).await,
        Route::LoginFinish => login_finish(req, &db, api, env, now).await,
        Route::Logout => {
            let session = authenticate(req, &db, api, now).await?;
            exec(
                &db,
                "DELETE FROM sessions WHERE token_hash = ?1",
                &[text(&b64(&session.token_hash))],
            )
            .await?;
            let tag = crate::notify::session_tag(&session.token_hash);
            crate::notify::close(env, &session.account_id, crate::notify::Close::Only(&tag)).await;
            Ok("{}".into())
        }
        Route::KeySet => key_set(req, &db, api, now).await,
        Route::AccountKeys(id) => account_keys(req, &db, api, &id, now).await,
        Route::EnrolmentPut(id) => enrolment_put(req, &db, api, &id, now).await,
        Route::EnrolmentGet(id) => enrolment_get(&db, &id, &ip, now).await,
        Route::Vaults => vaults(req, &db, api, now).await,
        Route::LogAppend(v) => {
            let answer = log_append(req, &db, api, &v, now).await?;
            notify_vault(env, &db, &v).await;
            Ok(answer)
        }
        Route::LogRead(v) => log_read(req, &db, api, &v, now).await,
        Route::Items(v) => items(req, &db, api, &v, now).await,
        Route::VaultKeyPut(v) => vault_key_put(req, &db, api, &v, now).await,
        Route::VaultKeys(v) => vault_keys(req, &db, api, &v, now).await,
        Route::SharePost => share_post(req, &db, api, env, now).await,
        Route::Shares => shares(req, &db, api, now).await,
        Route::RecoveryPut => recovery_put(req, &db, api, now).await,
        Route::RecoveryDelete => {
            let session = authenticate(req, &db, api, now).await?;
            require_fresh_session(&session, now)?;
            exec(
                &db,
                "DELETE FROM recovery WHERE account_id = ?1",
                &[text(&b64(session.account_id.as_bytes()))],
            )
            .await?;
            Ok("{}".into())
        }
        Route::RecoveryStart => recovery_start_handler(req, &db, &ip, now).await,
        Route::RecoveryFinish => recovery_finish_handler(req, &db, env, &ip, now).await,
        Route::Password => password_change(req, &db, api, env, now).await,
        Route::Email => email_change(req, &db, api, env, now).await,
        Route::TwoStepCode => two_step_code(req, &db, api, now).await,
        Route::TwoStepStatus => two_step_status(req, &db, api, now).await,
        Route::TwoStepOn => two_step_on(req, &db, api, now).await,
        Route::TwoStepOff => two_step_off(req, &db, api, now).await,
        Route::TwoStepBackup => two_step_backup(req, &db, api, now).await,
        Route::KeyAsk => key_ask(req, &db, api, now).await,
        Route::KeyStart => key_start(req, &db, api, now).await,
        Route::KeyAdd => key_add(req, &db, api, now).await,
        Route::KeyRemove(id) => key_remove(req, &db, api, id, now).await,
        Route::SignInHistory => sign_in_history(req, &db, api, now).await,
        Route::OwnLeaves => own_leaves(req, &db, api, now).await,
        Route::EmergencyPut => {
            let (answer, owner) = emergency_put(req, &db, api, now).await?;
            crate::notify::close(env, &owner, crate::notify::Close::ReadOnly).await;
            Ok(answer)
        }
        Route::EmergencyDelete => {
            let session = authenticate(req, &db, api, now).await?;
            let me = text(&b64(session.account_id.as_bytes()));
            let statements = vec![
                stmt(
                    &db,
                    "DELETE FROM emergency WHERE owner_id = ?1",
                    core::slice::from_ref(&me),
                )?,
                stmt(
                    &db,
                    "DELETE FROM sessions WHERE account_id = ?1 AND read_only = 1",
                    core::slice::from_ref(&me),
                )?,
            ];
            db.batch(statements).await.map_err(storage)?;
            crate::notify::close(env, &session.account_id, crate::notify::Close::ReadOnly).await;
            Ok("{}".into())
        }
        Route::EmergencyStatus => emergency_status(req, &db, api, now).await,
        Route::EmergencyRequest(owner) => {
            let answer = emergency_request(req, &db, api, &owner, now).await?;
            crate::notify::send(env, &[owner], r#"{"t":"emergency"}"#).await;
            Ok(answer)
        }
        Route::EmergencyDeny(contact) => {
            let answer = emergency_deny(req, &db, api, &contact, now).await?;
            crate::notify::send(env, &[contact], r#"{"t":"emergency"}"#).await;
            Ok(answer)
        }
        Route::EmergencyRelease(owner) => emergency_release(req, &db, api, &owner, now).await,
        Route::Batch => batch(req, env, &db, api, now).await,
        Route::Sessions => sessions(req, &db, api, now).await,
        Route::SignIns => sign_ins(req, &db, api, now).await,
        Route::SessionsEndOthers => end_other_sessions(req, &db, api, env, now).await,
        Route::LockOthers => lock_others(req, &db, api, env, now).await,
        Route::SessionEnd(hash) => end_session(req, &db, api, env, &hash, now).await,
        Route::LinkCreate => link_create(req, &db, api, now).await,
        Route::Links => links(req, &db, api, now).await,
        Route::LinkDelete(id) => link_delete(req, &db, api, &id, now).await,
        Route::LinkOpen(id) => link_open(req, &db, &id, now).await,
        Route::Version => version(&db, now).await,
        Route::Feedback => feedback(req, &db, &ip, now).await,
        Route::AccountDelete => account_delete(req, &db, api, env, now).await,
        Route::FileCreate(v) => file_create(req, &db, api, &v, now).await,
        Route::FilePiecePut(v, f, n) => file_piece_put(req, &db, api, &v, &f, n, now).await,
        Route::FilePieceGet(v, f, n) => file_piece_get(req, &db, api, &v, &f, n, now).await,
        Route::FileDelete(v, f) => file_delete(req, &db, api, &v, &f, now).await,
        Route::VaultDelete(v) => vault_delete(req, &db, api, &v, now).await,
        Route::NotImplemented => Err(ApiError::NotImplemented),
    }
}

// ---------------------------------------------------------------------------
// Endpoints

async fn prelogin(req: &mut Request, db: &D1Database, api: &Api, ip: &str, now: u64) -> Answer {
    let r: PreloginRequest = body(req).await?;
    let identity = identity(&r.email)?;
    limit(db, &http::LOGIN_PER_IP, ip.as_bytes(), now).await?;
    // Its own count, so each sign-in counts once against the address.
    limit(db, &http::PRELOGIN_PER_ADDRESS, identity.as_bytes(), now).await?;
    let account = account_by_email(db, &identity).await?;
    let (salt, kdf) = api.prelogin(&identity, account.as_ref())?;
    json(&PreloginResponse {
        salt: b64(salt.as_bytes()),
        kdf: kdf.into(),
    })
}

/// `POST /v1/register/check` (spec section 12.15): whether an account can
/// be made with an address, so sign-up can say so before the password is
/// chosen. This tells whoever asks whether the address has an account,
/// which is why it is limited per IP address and for everyone together.
async fn email_check(req: &mut Request, db: &D1Database, ip: &str, now: u64) -> Answer {
    let r: EmailCheckRequest = body(req).await?;
    let identity = identity(&r.email)?;
    limit(db, &http::EMAIL_CHECK_PER_IP, ip.as_bytes(), now).await?;
    limit(db, &http::EMAIL_CHECK_ALL, b"all", now).await?;
    let taken = account_by_email(db, &identity).await?.is_some();
    json(&EmailCheckResponse { available: !taken })
}

async fn register_start(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    ip: &str,
    now: u64,
) -> Answer {
    let r: RegisterStartRequest = body(req).await?;
    let identity = identity(&r.email)?;
    limit(db, &http::LOGIN_PER_IP, ip.as_bytes(), now).await?;
    let response = api.registration_response(&identity, &unb64(&r.request, MAX_OPAQUE_BYTES)?)?;
    json(&RegisterStartResponse {
        response: b64(&response),
    })
}

async fn register_finish(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    ip: &str,
    now: u64,
) -> Answer {
    let r: RegisterFinishRequest = body(req).await?;
    limit(db, &http::LOGIN_PER_IP, ip.as_bytes(), now).await?;
    let upload = unb64(&r.upload, MAX_OPAQUE_BYTES)?;
    let bundle = unb64(&r.signed_bundle, SIGNED_PUBLIC_BUNDLE_LEN)?;
    let wrapped = unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?;
    let (record, leaf) = api.create_account(
        &NewAccount {
            email: &r.email,
            salt: AccountSalt::from_bytes(unb64_array(&r.salt)?),
            kdf: KdfParams::from(r.kdf),
            registration_upload: &upload,
            signed_bundle: &bundle,
            wrapped_key_set: &wrapped,
        },
        now,
    )?;

    // Append to the key transparency log in the same transaction. The leaf
    // index is a primary key, so a concurrent append makes this fail with a
    // conflict instead of forking the log; the client retries.
    let state = kt_state(db).await?;
    let mut log = KtLog::from_stored(state.size, &unb64(&state.tree, MAX_TREE_TEXT)?)?;
    let old_size = log.size();
    let index = log.append(&leaf)?;
    let account_id = b64(record.account_id.as_bytes());
    let statements = vec![
        stmt(
            db,
            "INSERT INTO accounts (account_id, email, salt, kdf_m, kdf_t, kdf_p, opaque_record, \
             signed_bundle, key_set_version, wrapped_key_set, created_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            &[
                text(&account_id),
                text(record.identity.as_str()),
                text(&b64(record.salt.as_bytes())),
                num(u64::from(record.kdf.memory_kib)),
                num(u64::from(record.kdf.iterations)),
                num(u64::from(record.kdf.parallelism)),
                text(&b64(&record.opaque_record)),
                text(&b64(&record.signed_bundle)),
                num(u64::from(record.key_set_version)),
                text(&b64(&record.wrapped_key_set)),
                num(now),
            ],
        )?,
        stmt(
            db,
            "INSERT INTO kt_leaves (leaf_index, account_id, leaf) VALUES (?1, ?2, ?3)",
            &[num(index), text(&account_id), text(&b64(&leaf))],
        )?,
        stmt(
            db,
            "UPDATE kt_state SET size = ?1, tree = ?2 WHERE id = 1 AND size = ?3",
            &[num(log.size()), text(&b64(&log.to_stored())), num(old_size)],
        )?,
    ];
    let results = db.batch(statements).await.map_err(storage)?;
    // If the log moved on without a clash on the leaf index, something is
    // badly wrong; report a conflict rather than claim success.
    let updated = results
        .last()
        .and_then(|r| r.meta().ok().flatten())
        .and_then(|m| m.changes);
    if updated != Some(1) {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    json(&RegisterFinishResponse { account_id })
}

async fn login_start(req: &mut Request, db: &D1Database, api: &Api, ip: &str, now: u64) -> Answer {
    let r: LoginStartRequest = body(req).await?;
    let identity = identity(&r.email)?;
    limit(db, &http::LOGIN_PER_IP, ip.as_bytes(), now).await?;
    limit(db, &http::LOGIN_PER_ADDRESS, identity.as_bytes(), now).await?;
    check_not_locked(db, &identity, now).await?;
    let account = account_by_email(db, &identity).await?;
    let ke1 = unb64(&r.ke1, MAX_OPAQUE_BYTES)?;
    let (pending, ke2) = api.start_login(&identity, account.as_ref(), &ke1, now)?;
    let login_id = b64(&pending.login_id);
    exec(
        db,
        "INSERT INTO logins (login_id, email, account_id, state, expires_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        &[
            text(&login_id),
            text(identity.as_str()),
            pending
                .account_id
                .map_or(JsValue::NULL, |id| text(&b64(id.as_bytes()))),
            text(&b64(&pending.state)),
            num(pending.expires_ms),
        ],
    )
    .await?;
    json(&LoginStartResponse {
        login_id,
        ke2: b64(&ke2),
    })
}

#[derive(Deserialize)]
struct LoginRow {
    email: String,
    account_id: Option<String>,
    state: String,
    expires_ms: u64,
}

async fn login_finish(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    now: u64,
) -> Answer {
    let r: LoginFinishRequest = body(req).await?;
    let login_id: [u8; LOGIN_ID_LEN] = unb64_array(&r.login_id)?;
    let ke3 = unb64(&r.ke3, MAX_OPAQUE_BYTES)?;
    // Deleted before checking, so each login can be tried only once.
    let row: LoginRow = first(
        db,
        "DELETE FROM logins WHERE login_id = ?1 RETURNING email, account_id, state, expires_ms",
        &[text(&b64(&login_id))],
    )
    .await?
    .ok_or(UNAUTHENTICATED)?;
    let identity = identity(&row.email)?;
    check_not_locked(db, &identity, now).await?;
    let pending = PendingLogin {
        login_id,
        identity: identity.clone(),
        account_id: row
            .account_id
            .as_deref()
            .map(|id| unb64_array(id).map(AccountId::from_bytes))
            .transpose()?,
        state: Zeroizing::new(unb64(&row.state, MAX_OPAQUE_BYTES)?),
        expires_ms: row.expires_ms,
    };
    match api.finish_login(pending, &ke3, now) {
        Ok(session) => {
            let account = b64(session.account_id.as_bytes());
            let hash = device_hash(r.device.as_deref());
            let label =
                http::device_label(req.headers().get("User-Agent").ok().flatten().as_deref());
            // Checked before the device is remembered below.
            let two_step = needs_two_step(db, &account, hash.as_deref(), now).await?;
            let new_device = new_device(db, &account, hash.as_deref(), now).await?;
            exec(
                db,
                "INSERT INTO sessions (token_hash, account_id, created_ms, last_used_ms, device, \
                 new_device, two_step_pending, device_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                &[
                    text(&b64(&session.token_hash)),
                    text(&account),
                    num(session.created_ms),
                    num(session.last_used_ms),
                    text(&label),
                    num(u64::from(new_device)),
                    num(u64::from(two_step)),
                    hash.as_deref().map_or(JsValue::NULL, text),
                ],
            )
            .await?;
            log_sign_in(db, &account, &label, u8::from(new_device), now).await;
            if new_device {
                // The account's other devices show a notice (spec 12.7),
                // even while this one still needs its code.
                crate::notify::send(env, &[session.account_id], r#"{"t":"sign_in"}"#).await;
            }
            // Signing in cancels a deletion the account asked for (12.13),
            // once it's fully signed in.
            let cancelled = if two_step {
                false
            } else {
                cancel_deletion(db, &account).await?
            };
            json(&wire::LoginFinishResponse {
                deletion_cancelled: cancelled,
                two_step,
            })
        }
        Err(CoreError::Authentication) => {
            // Count the failure; reaching the limit locks the address.
            let _ = limit(db, &http::LOGIN_FAILURES, identity.as_bytes(), now).await;
            if let Some(id) = row.account_id.as_deref() {
                let label =
                    http::device_label(req.headers().get("User-Agent").ok().flatten().as_deref());
                log_sign_in(db, id, &label, 2, now).await;
            }
            Err(UNAUTHENTICATED)
        }
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
struct TwoStepRow {
    two_step: Option<String>,
    two_step_last: Option<u64>,
}

async fn two_step_row(db: &D1Database, account: &str) -> Result<TwoStepRow, ApiError> {
    first(
        db,
        "SELECT two_step, two_step_last FROM accounts WHERE account_id = ?1",
        &[text(account)],
    )
    .await?
    .ok_or(ApiError::Storage)
}

async fn backup_left(db: &D1Database, account: &str) -> Result<u32, ApiError> {
    #[derive(Deserialize)]
    struct Left {
        n: u32,
    }
    let left: Option<Left> = first(
        db,
        "SELECT COUNT(*) AS n FROM two_step_backup WHERE account_id = ?1",
        &[text(account)],
    )
    .await?;
    Ok(left.map_or(0, |l| l.n))
}

/// `POST /v1/login/two-step`: the code for a sign-in that asked for one.
/// Five wrong codes end the sign-in, and ten in 15 minutes stop the
/// account taking codes until then, so they can't be guessed across many
/// sign-ins either.
async fn two_step_code(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    #[derive(Deserialize)]
    struct Pending {
        two_step_pending: u8,
        device_hash: Option<String>,
        device: String,
    }
    let session = authenticate(req, db, api, now).await?;
    let r: wire::TwoStepCodeRequest = body(req).await?;
    let token = b64(&session.token_hash);
    let account = b64(session.account_id.as_bytes());
    let row: Pending = first(
        db,
        "SELECT two_step_pending, device_hash, device FROM sessions WHERE token_hash = ?1",
        &[text(&token)],
    )
    .await?
    .ok_or(UNAUTHENTICATED)?;
    if row.two_step_pending == 0 {
        return json(&wire::TwoStepCodeResponse::default());
    }
    let tries = http::Limit {
        name: "two-step",
        max: server_core::two_step::MAX_TRIES,
        window_ms: TWO_STEP_WAIT_MS,
    };
    // Counted before the code is looked at, and given back if it was right,
    // so many sent at once can't all be tried.
    limit(
        db,
        &http::TWO_STEP_FAILURES,
        session.account_id.as_bytes(),
        now,
    )
    .await?;
    if limit(db, &tries, &session.token_hash, now).await.is_err() {
        exec(
            db,
            "DELETE FROM sessions WHERE token_hash = ?1",
            &[text(&token)],
        )
        .await?;
        return Err(UNAUTHENTICATED);
    }
    let state = two_step_row(db, &account).await?;
    let secret = state
        .two_step
        .as_deref()
        .map(unb64_array::<{ server_core::two_step::SECRET_LEN }>)
        .transpose()?;
    let mut backup_used = false;
    let code = Zeroizing::new(r.code.unwrap_or_default());
    let accepted = if secret.is_none() {
        // Two-step login was turned off meanwhile.
        true
    } else if let Some(answer) = &r.key {
        key_answered(db, &account, &token, answer, now).await?
    } else if server_core::two_step::is_backup_code(&code) {
        // Deleted as it's used, so it works once.
        let used: Option<CountOnly> = first(
            db,
            "DELETE FROM two_step_backup WHERE account_id = ?1 AND code_hash = ?2 RETURNING 1 AS n",
            &[
                text(&account),
                text(&server_core::two_step::backup_hash(&code)),
            ],
        )
        .await?;
        backup_used = used.is_some();
        backup_used
    } else if let Some(secret) = secret {
        match server_core::two_step::check_code(&secret, &code, now / 1000, state.two_step_last) {
            Some(step) => {
                // Only if no other sign-in used it a moment ago.
                let used: Option<CountOnly> = first(
                    db,
                    "UPDATE accounts SET two_step_last = ?2 WHERE account_id = ?1 \
                     AND (two_step_last IS NULL OR two_step_last < ?2) RETURNING 1 AS n",
                    &[text(&account), num(step)],
                )
                .await?;
                used.is_some()
            }
            None => false,
        }
    } else {
        false
    };
    if !accepted {
        log_sign_in(db, &account, &row.device, 3, now).await;
        return Err(ApiError::WrongCode);
    }
    exec(
        db,
        "UPDATE limits SET count = count - 1 WHERE key = ?1 AND count > 0",
        &[text(
            &http::TWO_STEP_FAILURES.key(session.account_id.as_bytes()),
        )],
    )
    .await?;
    exec(
        db,
        "UPDATE sessions SET two_step_pending = 0 WHERE token_hash = ?1",
        &[text(&token)],
    )
    .await?;
    // This device is trusted for two-step login for 30 days.
    if let Some(hash) = row.device_hash.as_deref() {
        exec(
            db,
            "UPDATE known_devices SET two_step_ms = ?3 WHERE account_id = ?1 AND device_hash = ?2",
            &[text(&account), text(hash), num(now)],
        )
        .await?;
    }
    let deletion_cancelled = cancel_deletion(db, &account).await?;
    json(&wire::TwoStepCodeResponse {
        deletion_cancelled,
        backup_codes_left: if backup_used {
            Some(backup_left(db, &account).await?)
        } else {
            None
        },
    })
}

/// `GET /v1/two-step`.
async fn two_step_status(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let account = b64(session.account_id.as_bytes());
    let state = two_step_row(db, &account).await?;
    json(&wire::TwoStepStatusResponse {
        enabled: state.two_step.is_some(),
        backup_codes_left: backup_left(db, &account).await?,
        keys: security_keys(db, &account)
            .await?
            .into_iter()
            .map(|k| wire::SecurityKeyJson {
                id: k.key_id,
                added_ms: k.added_ms,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct KeyRow {
    key_id: String,
    public_key: String,
    uses: u32,
    added_ms: u64,
}

/// The account's security keys, oldest first.
async fn security_keys(db: &D1Database, account: &str) -> Result<Vec<KeyRow>, ApiError> {
    all(
        db,
        "SELECT key_id, public_key, uses, added_ms FROM security_keys WHERE account_id = ?1 \
         ORDER BY added_ms, key_id",
        &[text(account)],
    )
    .await
}

/// Makes a challenge for a security key: for the sign-in `token`, or for
/// adding a key (`""`). It replaces any the same one was waiting on.
async fn new_challenge(
    db: &D1Database,
    account: &str,
    token: &str,
    now: u64,
) -> Result<String, ApiError> {
    let mut bytes = [0_u8; 32];
    getrandom_04::fill(&mut bytes).map_err(|_| ApiError::Storage)?;
    let challenge = b64(&bytes);
    db.batch(vec![
        stmt(
            db,
            "DELETE FROM key_challenges WHERE account_id = ?1 AND (token_hash = ?2 OR at_ms < ?3)",
            &[
                text(account),
                text(token),
                num(now.saturating_sub(security_key::CHALLENGE_MS)),
            ],
        )?,
        stmt(
            db,
            "INSERT INTO key_challenges (challenge, account_id, token_hash, at_ms) \
             VALUES (?1, ?2, ?3, ?4)",
            &[text(&challenge), text(account), text(token), num(now)],
        )?,
    ])
    .await
    .map_err(storage)?;
    Ok(challenge)
}

/// Whether `client_data` answers a challenge made for this. The challenge
/// is deleted as it's read, so each works once.
async fn challenge_answered(
    db: &D1Database,
    account: &str,
    token: &str,
    client_data: &[u8],
    kind: &str,
    now: u64,
) -> Result<bool, ApiError> {
    let Some(challenge) = security_key::challenge_of(client_data, kind) else {
        return Ok(false);
    };
    let found: Option<CountOnly> = first(
        db,
        "DELETE FROM key_challenges WHERE challenge = ?1 AND account_id = ?2 AND token_hash = ?3 \
         AND at_ms > ?4 RETURNING 1 AS n",
        &[
            text(&challenge),
            text(account),
            text(token),
            num(now.saturating_sub(security_key::CHALLENGE_MS)),
        ],
    )
    .await?;
    Ok(found.is_some())
}

/// `POST /v1/login/two-step/key`: a challenge for a sign-in that waits for
/// its second step. No challenge when the account has no security key.
async fn key_ask(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let account = b64(session.account_id.as_bytes());
    let keys: Vec<String> = security_keys(db, &account)
        .await?
        .into_iter()
        .map(|k| k.key_id)
        .collect();
    let challenge = if keys.is_empty() {
        String::new()
    } else {
        new_challenge(db, &account, &b64(&session.token_hash), now).await?
    };
    json(&wire::KeyChallengeResponse { challenge, keys })
}

/// Checks a security key's answer for the sign-in `token`.
async fn key_answered(
    db: &D1Database,
    account: &str,
    token: &str,
    answer: &wire::KeyAnswer,
    now: u64,
) -> Result<bool, ApiError> {
    let client_data = http::unb64(&answer.client_data, 1024)?;
    let auth_data = http::unb64(&answer.auth_data, 1024)?;
    let signature = http::unb64(&answer.signature, 80)?;
    if !challenge_answered(db, account, token, &client_data, "webauthn.get", now).await? {
        return Ok(false);
    }
    let Some(key) = security_keys(db, account)
        .await?
        .into_iter()
        .find(|k| k.key_id == answer.id)
    else {
        return Ok(false);
    };
    let public_key = unb64_array::<65>(&key.public_key)?;
    let Some(uses) =
        security_key::check(&public_key, key.uses, &client_data, &auth_data, &signature)
    else {
        return Ok(false);
    };
    // Unchanged since it was read, so its count can't be used twice.
    let counted: Option<CountOnly> = first(
        db,
        "UPDATE security_keys SET uses = ?3 WHERE account_id = ?1 AND key_id = ?2 \
         AND uses = ?4 RETURNING 1 AS n",
        &[
            text(account),
            text(&key.key_id),
            num(u64::from(uses)),
            num(u64::from(key.uses)),
        ],
    )
    .await?;
    Ok(counted.is_some())
}

/// `POST /v1/two-step/keys/start`: a challenge for adding a security key,
/// with the keys already added, which must not be added again.
async fn key_start(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let account = b64(session.account_id.as_bytes());
    // A key comes on top of the authenticator app and the backup codes,
    // which still work where a key can't be used.
    if two_step_row(db, &account).await?.two_step.is_none() {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    let keys: Vec<String> = security_keys(db, &account)
        .await?
        .into_iter()
        .map(|k| k.key_id)
        .collect();
    if keys.len() >= security_key::MAX_KEYS as usize {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    let challenge = new_challenge(db, &account, "", now).await?;
    json(&wire::KeyChallengeResponse { challenge, keys })
}

/// `POST /v1/two-step/keys`: adds a security key. Needs a fresh session.
async fn key_add(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: wire::KeyAddRequest = body(req).await?;
    let client_data = http::unb64(&r.client_data, 1024)?;
    let auth_data = http::unb64(&r.auth_data, 2048)?;
    let account = b64(session.account_id.as_bytes());
    if !challenge_answered(db, &account, "", &client_data, "webauthn.create", now).await? {
        return Err(ApiError::WrongCode);
    }
    let key = security_key::new_key(&auth_data).ok_or(ApiError::WrongCode)?;
    // Counted as it's added, so adding several at once can't pass the limit.
    let added: Option<CountOnly> = first(
        db,
        "INSERT INTO security_keys (account_id, key_id, public_key, uses, added_ms) \
         SELECT ?1, ?2, ?3, ?4, ?5 \
         WHERE (SELECT COUNT(*) FROM security_keys WHERE account_id = ?1) < ?6 \
         AND EXISTS (SELECT 1 FROM accounts WHERE account_id = ?1 AND two_step IS NOT NULL) \
         ON CONFLICT DO NOTHING RETURNING 1 AS n",
        &[
            text(&account),
            text(&b64(&key.id)),
            text(&b64(&key.public_key)),
            num(u64::from(key.uses)),
            num(now),
            num(u64::from(security_key::MAX_KEYS)),
        ],
    )
    .await?;
    if added.is_none() {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    Ok("{}".into())
}

/// `DELETE /v1/two-step/keys/{hash}`: needs a fresh session.
async fn key_remove(req: &Request, db: &D1Database, api: &Api, hash: [u8; 32], now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let account = b64(session.account_id.as_bytes());
    for key in security_keys(db, &account).await? {
        let id = http::unb64(&key.key_id, security_key::MAX_ID_LEN)?;
        if <sha2::Sha256 as sha2::Digest>::digest(id).as_slice() == hash {
            exec(
                db,
                "DELETE FROM security_keys WHERE account_id = ?1 AND key_id = ?2",
                &[text(&account), text(&key.key_id)],
            )
            .await?;
        }
    }
    Ok("{}".into())
}

/// New backup codes for the account, replacing any left.
async fn replace_backup_codes(db: &D1Database, account: &str) -> Result<Vec<String>, ApiError> {
    let codes = server_core::two_step::new_backup_codes();
    let mut statements = vec![stmt(
        db,
        "DELETE FROM two_step_backup WHERE account_id = ?1",
        &[text(account)],
    )?];
    for (_, hash) in &codes {
        statements.push(stmt(
            db,
            "INSERT INTO two_step_backup (account_id, code_hash) VALUES (?1, ?2)",
            &[text(account), text(hash)],
        )?);
    }
    db.batch(statements).await.map_err(storage)?;
    Ok(codes.into_iter().map(|(shown, _)| shown).collect())
}

/// `POST /v1/two-step`: turns two-step login on, once a code from the new
/// secret checks out. Needs a fresh session, like changing the password.
async fn two_step_on(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: wire::TwoStepOnRequest = body(req).await?;
    let secret = unb64_array::<{ server_core::two_step::SECRET_LEN }>(&r.secret)?;
    let step = server_core::two_step::check_code(&secret, &r.code, now / 1000, None)
        .ok_or(ApiError::WrongCode)?;
    let account = b64(session.account_id.as_bytes());
    exec(
        db,
        "UPDATE accounts SET two_step = ?2, two_step_last = ?3 WHERE account_id = ?1",
        &[text(&account), text(&b64(&secret)), num(step)],
    )
    .await?;
    // The device turning it on has just passed it.
    let device: Option<DeviceHashRow> = first(
        db,
        "SELECT device_hash FROM sessions WHERE token_hash = ?1",
        &[text(&b64(&session.token_hash))],
    )
    .await?;
    if let Some(hash) = device.and_then(|d| d.device_hash) {
        exec(
            db,
            "UPDATE known_devices SET two_step_ms = ?3 WHERE account_id = ?1 AND device_hash = ?2",
            &[text(&account), text(&hash), num(now)],
        )
        .await?;
    }
    json(&wire::BackupCodesResponse {
        backup_codes: replace_backup_codes(db, &account).await?,
    })
}

#[derive(Deserialize)]
struct DeviceHashRow {
    device_hash: Option<String>,
}

/// `DELETE /v1/two-step`: turns it off. Needs a fresh session.
async fn two_step_off(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let account = b64(session.account_id.as_bytes());
    db.batch(vec![
        stmt(
            db,
            "UPDATE accounts SET two_step = NULL, two_step_last = NULL WHERE account_id = ?1",
            &[text(&account)],
        )?,
        stmt(
            db,
            "DELETE FROM two_step_backup WHERE account_id = ?1",
            &[text(&account)],
        )?,
        stmt(
            db,
            "DELETE FROM security_keys WHERE account_id = ?1",
            &[text(&account)],
        )?,
        stmt(
            db,
            "DELETE FROM key_challenges WHERE account_id = ?1",
            &[text(&account)],
        )?,
    ])
    .await
    .map_err(storage)?;
    Ok("{}".into())
}

/// `POST /v1/two-step/backup`: new backup codes. Needs a fresh session.
async fn two_step_backup(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let account = b64(session.account_id.as_bytes());
    if two_step_row(db, &account).await?.two_step.is_none() {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    json(&wire::BackupCodesResponse {
        backup_codes: replace_backup_codes(db, &account).await?,
    })
}

/// `GET /v1/sign-ins/history`: the account's recent sign-ins and failed
/// attempts, newest first.
async fn sign_in_history(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    #[derive(Deserialize)]
    struct Row {
        at_ms: u64,
        device: String,
        outcome: u8,
    }
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<Row> = all(
        db,
        "SELECT at_ms, device, outcome FROM sign_in_log WHERE account_id = ?1 \
         ORDER BY at_ms DESC, id DESC LIMIT 100",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    json(&wire::SignInHistoryResponse {
        entries: rows
            .into_iter()
            .map(|r| wire::SignInHistoryJson {
                at_ms: r.at_ms,
                device: r.device,
                outcome: match r.outcome {
                    0 => "signed_in",
                    1 => "new_device",
                    2 => "wrong_password",
                    _ => "wrong_code",
                }
                .into(),
            })
            .collect(),
    })
}

/// Cancels a deletion the account asked for (12.13); whether there was one.
async fn cancel_deletion(db: &D1Database, account: &str) -> Result<bool, ApiError> {
    let cancelled: Option<CountOnly> = first(
        db,
        "UPDATE accounts SET deleting_ms = NULL \
         WHERE account_id = ?1 AND deleting_ms > 0 RETURNING 1 AS n",
        &[text(account)],
    )
    .await?;
    Ok(cancelled.is_some())
}

/// What's stored for a device's ID (`known_devices`): its SHA-256, or
/// `None` for a missing or malformed ID.
fn device_hash(device: Option<&str>) -> Option<String> {
    let id = unb64_array::<16>(device?).ok()?;
    Some(b64(&<sha2::Sha256 as sha2::Digest>::digest(id)))
}

/// Notes a sign-in or a failed attempt in the account's history (12.7).
/// Best effort: never a reason to fail the sign-in.
async fn log_sign_in(db: &D1Database, account: &str, device: &str, outcome: u8, now: u64) {
    let _ = exec(
        db,
        "INSERT INTO sign_in_log (account_id, at_ms, device, outcome) VALUES (?1, ?2, ?3, ?4)",
        &[
            text(account),
            num(now),
            text(device),
            num(u64::from(outcome)),
        ],
    )
    .await;
    let _ = exec(
        db,
        "DELETE FROM sign_in_log WHERE account_id = ?1 AND (at_ms < ?2 OR id NOT IN \
         (SELECT id FROM sign_in_log WHERE account_id = ?1 ORDER BY at_ms DESC LIMIT 100))",
        &[text(account), num(now.saturating_sub(90 * 86_400_000))],
    )
    .await;
}

/// Whether the account asks for a two-step code at this sign-in: it has
/// two-step login on, and this device hasn't passed it in 30 days.
async fn needs_two_step(
    db: &D1Database,
    account: &str,
    device_hash: Option<&str>,
    now: u64,
) -> Result<bool, ApiError> {
    #[derive(Deserialize)]
    struct On {
        two_step: Option<String>,
    }
    let on: Option<On> = first(
        db,
        "SELECT two_step FROM accounts WHERE account_id = ?1",
        &[text(account)],
    )
    .await?;
    if on.and_then(|o| o.two_step).is_none() {
        return Ok(false);
    }
    let Some(hash) = device_hash else {
        return Ok(true);
    };
    let passed: Option<CountOnly> = first(
        db,
        "SELECT 1 AS n FROM known_devices WHERE account_id = ?1 AND device_hash = ?2 AND two_step_ms > ?3",
        &[text(account), text(hash), num(now.saturating_sub(server_core::two_step::REMEMBER_MS))],
    )
    .await?;
    Ok(passed.is_none())
}

/// Most devices remembered per account; the oldest are forgotten first.
const MAX_KNOWN_DEVICES: u64 = 50;

/// Whether a sign-in comes from a device the account hasn't used before,
/// remembering it if so. A device names itself with a random ID it keeps
/// ([`LoginFinishRequest::device`]); only a hash of it is stored. The
/// account's first device isn't counted as new.
///
/// Nor is a sign-in without an ID: apps before 1.0 send none, and each
/// unlock is a sign-in, so counting them would set off a notice at every
/// unlock on a device not yet updated. That also means a modified app
/// could leave its ID out to stay quiet; once 0.3 is no longer supported,
/// a sign-in without one should count as new.
async fn new_device(
    db: &D1Database,
    account: &str,
    hash: Option<&str>,
    now: u64,
) -> Result<bool, ApiError> {
    #[derive(Deserialize)]
    struct Known {
        n: u64,
    }
    let known: Option<Known> = first(
        db,
        "SELECT COUNT(*) AS n FROM known_devices WHERE account_id = ?1",
        &[text(account)],
    )
    .await?;
    let known = known.map_or(0, |k| k.n);
    let Some(hash) = hash else {
        return Ok(false);
    };
    let added: Option<CountOnly> = first(
        db,
        "INSERT INTO known_devices (account_id, device_hash, first_ms) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING 1 AS n",
        &[text(account), text(hash), num(now)],
    )
    .await?;
    if added.is_some() && known >= MAX_KNOWN_DEVICES {
        exec(
            db,
            "DELETE FROM known_devices WHERE account_id = ?1 AND device_hash IN \
             (SELECT device_hash FROM known_devices WHERE account_id = ?1 \
              ORDER BY first_ms LIMIT ?2)",
            &[
                text(account),
                num(known.saturating_add(1).saturating_sub(MAX_KNOWN_DEVICES)),
            ],
        )
        .await?;
    }
    Ok(added.is_some() && known > 0)
}

/// Sign-ins from new devices shown for this long.
const SIGN_IN_NOTICE_MS: u64 = 30 * 86_400_000;

/// `GET /v1/sign-ins`: the account's sessions signed in from new devices
/// in the last 30 days and still signed in, other than this one.
async fn sign_ins(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    #[derive(Deserialize)]
    struct Row {
        token_hash: String,
        device: String,
        created_ms: u64,
    }
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<Row> = all(
        db,
        "SELECT token_hash, device, created_ms FROM sessions WHERE account_id = ?1 \
         AND new_device = 1 AND read_only = 0 AND token_hash != ?2 AND created_ms > ?3 \
         ORDER BY created_ms DESC LIMIT 20",
        &[
            text(&b64(session.account_id.as_bytes())),
            text(&b64(&session.token_hash)),
            num(now.saturating_sub(SIGN_IN_NOTICE_MS)),
        ],
    )
    .await?;
    json(&wire::SignInsResponse {
        sign_ins: rows
            .into_iter()
            .map(|r| wire::SignInJson {
                id: r.token_hash,
                device: r.device,
                created_ms: r.created_ms,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct KeySetRow {
    key_set_version: u32,
    wrapped_key_set: String,
}

async fn key_set(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let row: KeySetRow = first(
        db,
        "SELECT key_set_version, wrapped_key_set FROM accounts WHERE account_id = ?1",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?
    .ok_or(ApiError::Storage)?;
    let mut wrapped = vec![WrappedJson {
        method: 1,
        data: row.wrapped_key_set,
    }];
    if let Some(recovery) = recovery_by_account(db, &session.account_id).await? {
        wrapped.push(WrappedJson {
            method: 4,
            data: b64(&recovery.wrapped_key_set),
        });
    }
    json(&KeySetResponse {
        account_id: b64(session.account_id.as_bytes()),
        key_set_version: row.key_set_version,
        wrapped,
    })
}

// ---------------------------------------------------------------------------
// Recovery

#[derive(Deserialize)]
struct RecoveryRow {
    verifier: String,
    wrapped_key_set: String,
}

async fn recovery_by_account(
    db: &D1Database,
    account: &AccountId,
) -> Result<Option<RecoveryRecord>, ApiError> {
    let row: Option<RecoveryRow> = first(
        db,
        "SELECT verifier, wrapped_key_set FROM recovery WHERE account_id = ?1",
        &[text(&b64(account.as_bytes()))],
    )
    .await?;
    row.map(|r| {
        Ok(RecoveryRecord {
            verifier: unb64_array(&r.verifier)?,
            wrapped_key_set: unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?,
        })
    })
    .transpose()
}

async fn recovery_put(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: RecoveryPutRequest = body(req).await?;
    let account = account_by_id(db, &session.account_id)
        .await?
        .ok_or(ApiError::Storage)?;
    let record = accept_recovery_key(
        &account,
        &unb64(&r.verifier, 32)?,
        &unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?,
    )?;
    exec(
        db,
        "INSERT INTO recovery (account_id, verifier, wrapped_key_set) VALUES (?1, ?2, ?3) \
         ON CONFLICT (account_id) DO UPDATE SET verifier = excluded.verifier, \
         wrapped_key_set = excluded.wrapped_key_set",
        &[
            text(&b64(session.account_id.as_bytes())),
            text(&b64(&record.verifier)),
            text(&b64(&record.wrapped_key_set)),
        ],
    )
    .await?;
    Ok("{}".into())
}

/// The account and recovery key for an address, applying the per-address
/// recovery limit whether or not it exists.
async fn recovery_for(
    db: &D1Database,
    email: &str,
    ip: &str,
    now: u64,
) -> Result<Option<(AccountRecord, RecoveryRecord)>, ApiError> {
    let identity = identity(email)?;
    limit(db, &http::LOGIN_PER_IP, ip.as_bytes(), now).await?;
    limit(db, &http::RECOVERY_PER_ADDRESS, identity.as_bytes(), now).await?;
    let Some(account) = account_by_email(db, &identity).await? else {
        return Ok(None);
    };
    Ok(recovery_by_account(db, &account.account_id)
        .await?
        .map(|r| (account, r)))
}

async fn recovery_start_handler(req: &mut Request, db: &D1Database, ip: &str, now: u64) -> Answer {
    let r: RecoveryStartRequest = body(req).await?;
    let found = recovery_for(db, &r.email, ip, now).await?;
    let (account_id, wrapped) = recovery_start(
        found.as_ref().map(|(a, r)| (a, r)),
        &unb64(&r.auth_token, 32)?,
    )?;
    json(&RecoveryStartResponse {
        account_id: b64(account_id.as_bytes()),
        wrapped_key_set: b64(&wrapped),
    })
}

async fn recovery_finish_handler(
    req: &mut Request,
    db: &D1Database,
    env: &Env,
    ip: &str,
    now: u64,
) -> Answer {
    let r: RecoveryFinishRequest = body(req).await?;
    let found = recovery_for(db, &r.email, ip, now).await?;
    let upload = unb64(&r.upload, MAX_OPAQUE_BYTES)?;
    let wrapped = unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?;
    let record = recovery_finish(
        found.as_ref().map(|(a, r)| (a, r)),
        &unb64(&r.auth_token, 32)?,
        &NewPassword {
            registration_upload: &upload,
            salt: AccountSalt::from_bytes(unb64_array(&r.salt)?),
            kdf: KdfParams::from(r.kdf),
            wrapped_key_set: &wrapped,
        },
    )?;
    let account_id = text(&b64(record.account_id.as_bytes()));
    // The new password replaces the old one and every session ends, in one
    // transaction. Pending logins for the old password are dropped too.
    let statements = vec![
        update_password(db, &record)?,
        stmt(
            db,
            "DELETE FROM sessions WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        stmt(
            db,
            "DELETE FROM logins WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        // Someone who forgot their password has often locked their address
        // with failed attempts; the new password should work right away.
        stmt(
            db,
            "DELETE FROM limits WHERE key = ?1",
            &[text(&http::LOGIN_FAILURES.key(record.identity.as_bytes()))],
        )?,
        // The recovery key stands in for the second step: someone
        // recovering has often lost the phone with the authenticator too.
        // Two-step login is turned off, and can be turned on again.
        stmt(
            db,
            "UPDATE accounts SET two_step = NULL, two_step_last = NULL WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        stmt(
            db,
            "DELETE FROM two_step_backup WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        stmt(
            db,
            "DELETE FROM security_keys WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        stmt(
            db,
            "DELETE FROM key_challenges WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
    ];
    db.batch(statements).await.map_err(storage)?;
    crate::notify::close(env, &record.account_id, crate::notify::Close::All).await;
    Ok("{}".into())
}

/// Stores an account's new master password (salt, KDF parameters, OPAQUE
/// record and wrapped key set).
fn update_password(
    db: &D1Database,
    record: &AccountRecord,
) -> Result<D1PreparedStatement, ApiError> {
    stmt(
        db,
        "UPDATE accounts SET salt = ?2, kdf_m = ?3, kdf_t = ?4, kdf_p = ?5, \
         opaque_record = ?6, wrapped_key_set = ?7 WHERE account_id = ?1",
        &[
            text(&b64(record.account_id.as_bytes())),
            text(&b64(record.salt.as_bytes())),
            num(u64::from(record.kdf.memory_kib)),
            num(u64::from(record.kdf.iterations)),
            num(u64::from(record.kdf.parallelism)),
            text(&b64(&record.opaque_record)),
            text(&b64(&record.wrapped_key_set)),
        ],
    )
}

async fn password_change(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: PasswordChangeRequest = body(req).await?;
    let account = account_by_id(db, &session.account_id)
        .await?
        .ok_or(ApiError::Storage)?;
    let upload = unb64(&r.upload, MAX_OPAQUE_BYTES)?;
    let wrapped = unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?;
    let record = change_password(
        &account,
        &NewPassword {
            registration_upload: &upload,
            salt: AccountSalt::from_bytes(unb64_array(&r.salt)?),
            kdf: KdfParams::from(r.kdf),
            wrapped_key_set: &wrapped,
        },
    )?;
    let account_id = text(&b64(record.account_id.as_bytes()));
    // The new password replaces the old one and every other session ends,
    // in one transaction, so a stolen session token stops working too.
    let statements = vec![
        update_password(db, &record)?,
        stmt(
            db,
            "DELETE FROM sessions WHERE account_id = ?1 AND token_hash != ?2",
            &[account_id.clone(), text(&b64(&session.token_hash))],
        )?,
        stmt(
            db,
            "DELETE FROM logins WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
    ];
    db.batch(statements).await.map_err(storage)?;
    let tag = crate::notify::session_tag(&session.token_hash);
    crate::notify::close(env, &session.account_id, crate::notify::Close::AllBut(&tag)).await;
    Ok("{}".into())
}

/// `POST /v1/email`: the account moves to a new email address, with a new
/// password record made for it (spec section 4.8). Like a password change
/// it needs a fresh session and ends every other session. The recovery key
/// is removed: its token is bound to the old address (spec 11.2), and only
/// the user holds the key to make a new one.
async fn email_change(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: wire::EmailChangeRequest = body(req).await?;
    let email = identity(&r.email)?;
    let account = account_by_id(db, &session.account_id)
        .await?
        .ok_or(ApiError::Storage)?;
    let upload = unb64(&r.upload, MAX_OPAQUE_BYTES)?;
    let wrapped = unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?;
    let record = change_password(
        &account,
        &NewPassword {
            registration_upload: &upload,
            salt: AccountSalt::from_bytes(unb64_array(&r.salt)?),
            kdf: KdfParams::from(r.kdf),
            wrapped_key_set: &wrapped,
        },
    )?;
    if account_by_email(db, &email).await?.is_some() {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    let account_id = text(&b64(record.account_id.as_bytes()));
    let statements = vec![
        update_password(db, &record)?,
        stmt(
            db,
            "UPDATE accounts SET email = ?2 WHERE account_id = ?1",
            &[account_id.clone(), text(email.as_str())],
        )?,
        stmt(
            db,
            "DELETE FROM recovery WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
        stmt(
            db,
            "DELETE FROM sessions WHERE account_id = ?1 AND token_hash != ?2",
            &[account_id.clone(), text(&b64(&session.token_hash))],
        )?,
        stmt(
            db,
            "DELETE FROM logins WHERE account_id = ?1",
            core::slice::from_ref(&account_id),
        )?,
    ];
    // The address is unique: if another account took it a moment ago, the
    // whole change fails and nothing is changed.
    db.batch(statements)
        .await
        .map_err(|_| ApiError::Core(CoreError::Conflict))?;
    let tag = crate::notify::session_tag(&session.token_hash);
    crate::notify::close(env, &session.account_id, crate::notify::Close::AllBut(&tag)).await;
    Ok("{}".into())
}

#[derive(Deserialize)]
struct EmergencyRow {
    owner_id: String,
    contact_id: String,
    grant_data: String,
    wrapped_key_set: String,
    state: u8,
    requested_ms: Option<u64>,
}

impl EmergencyRow {
    fn grant(&self) -> Result<StoredGrant, ApiError> {
        Ok(StoredGrant::restore(
            unb64(&self.grant_data, EMERGENCY_GRANT_LEN)?,
            GrantState::from_stored(self.state, self.requested_ms)?,
        )?)
    }

    fn json(&self) -> Result<EmergencyGrantJson, ApiError> {
        let grant = self.grant()?;
        let (state, requested_ms) = match grant.state() {
            GrantState::Idle => ("idle", None),
            GrantState::Requested { at_ms } => ("requested", Some(at_ms)),
            GrantState::Released => ("released", None),
        };
        Ok(EmergencyGrantJson {
            owner_id: self.owner_id.clone(),
            contact_id: self.contact_id.clone(),
            wait_days: grant.header().wait_days,
            state: state.into(),
            requested_ms,
            release_at_ms: grant.release_at_ms(),
        })
    }
}

const EMERGENCY_COLUMNS: &str =
    "owner_id, contact_id, grant_data, wrapped_key_set, state, requested_ms";

async fn emergency_of(
    db: &D1Database,
    owner: &AccountId,
) -> Result<Option<EmergencyRow>, ApiError> {
    first(
        db,
        // A grant can't be requested or released while its owner waits to
        // be deleted (12.13).
        &format!(
            "SELECT {EMERGENCY_COLUMNS} FROM emergency WHERE owner_id = ?1 AND NOT EXISTS \
             (SELECT 1 FROM accounts WHERE account_id = ?1 AND deleting_ms IS NOT NULL)"
        ),
        &[text(&b64(owner.as_bytes()))],
    )
    .await
}

async fn emergency_put(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    now: u64,
) -> Result<(String, AccountId), ApiError> {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let r: EmergencyPutRequest = body(req).await?;
    let account = account_by_id(db, &session.account_id)
        .await?
        .ok_or(ApiError::Storage)?;
    let wrapped = unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?;
    let stored = accept_emergency(&account, unb64(&r.grant, EMERGENCY_GRANT_LEN)?, &wrapped)?;
    let me = text(&b64(session.account_id.as_bytes()));
    // A new grant replaces the old one, and ends any emergency session the
    // old contact was given.
    let statements = vec![
        stmt(
            db,
            "INSERT INTO emergency (owner_id, contact_id, grant_data, wrapped_key_set, state, \
             requested_ms) VALUES (?1, ?2, ?3, ?4, 0, NULL) ON CONFLICT (owner_id) DO UPDATE \
             SET contact_id = excluded.contact_id, grant_data = excluded.grant_data, \
             wrapped_key_set = excluded.wrapped_key_set, state = 0, requested_ms = NULL",
            &[
                me.clone(),
                text(&b64(stored.header().contact.as_bytes())),
                text(&b64(stored.bytes())),
                text(&b64(&wrapped)),
            ],
        )?,
        stmt(
            db,
            "DELETE FROM sessions WHERE account_id = ?1 AND read_only = 1",
            core::slice::from_ref(&me),
        )?,
    ];
    db.batch(statements).await.map_err(storage)?;
    Ok(("{}".into(), session.account_id))
}

async fn emergency_status(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let granted = emergency_of(db, &session.account_id)
        .await?
        .map(|r| r.json())
        .transpose()?;
    let rows: Vec<EmergencyRow> = all(
        db,
        &format!("SELECT {EMERGENCY_COLUMNS} FROM emergency WHERE contact_id = ?1 LIMIT 100"),
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    let received = rows
        .iter()
        .map(EmergencyRow::json)
        .collect::<Result<_, _>>()?;
    json(&EmergencyStatusResponse { granted, received })
}

async fn emergency_request(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    owner: &AccountId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let row = emergency_of(db, owner)
        .await?
        .ok_or(ApiError::Core(CoreError::NotAllowed))?;
    let mut grant = row.grant()?;
    grant.request(&session.account_id, now)?;
    // The grant that was checked, not one the owner replaced it with.
    let asked: Option<CountOnly> = first(
        db,
        "UPDATE emergency SET state = 1, requested_ms = ?2 \
         WHERE owner_id = ?1 AND state = 0 AND grant_data = ?3 RETURNING 1 AS n",
        &[
            text(&b64(owner.as_bytes())),
            num(now),
            text(&row.grant_data),
        ],
    )
    .await?;
    if asked.is_none() {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    json(&EmergencyRequestResponse {
        release_at_ms: grant.release_at_ms().ok_or(ApiError::Storage)?,
    })
}

async fn emergency_deny(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    contact: &AccountId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let row = emergency_of(db, &session.account_id)
        .await?
        .ok_or(ApiError::Core(CoreError::NotAllowed))?;
    let mut grant = row.grant()?;
    if grant.header().contact != *contact {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    grant.deny(&session.account_id)?;
    exec(
        db,
        "UPDATE emergency SET state = 0, requested_ms = NULL WHERE owner_id = ?1 AND state = 1",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    Ok("{}".into())
}

async fn emergency_release(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    owner: &AccountId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let row = emergency_of(db, owner)
        .await?
        .ok_or(ApiError::Core(CoreError::NotAllowed))?;
    let mut grant = row.grant()?;
    let grant_bytes = grant.release(&session.account_id, now)?.to_vec();
    let (token, emergency) = emergency_session(owner, now)?;
    let token = Zeroizing::new(token);
    let owner_text = text(&b64(owner.as_bytes()));
    // Only while the grant is as it was checked: an owner who turned the
    // request down or chose someone else a moment ago gave no access.
    let grant_text = text(&row.grant_data);
    let statements = vec![
        stmt(
            db,
            "UPDATE emergency SET state = 2 \
             WHERE owner_id = ?1 AND grant_data = ?2 AND state != 0",
            &[owner_text.clone(), grant_text.clone()],
        )?,
        stmt(
            db,
            "INSERT INTO sessions (token_hash, account_id, created_ms, last_used_ms, read_only) \
             SELECT ?1, ?2, ?3, ?4, 1 WHERE EXISTS (SELECT 1 FROM emergency \
             WHERE owner_id = ?2 AND grant_data = ?5 AND state = 2)",
            &[
                text(&b64(&emergency.token_hash)),
                owner_text.clone(),
                num(emergency.created_ms),
                num(emergency.last_used_ms),
                grant_text,
            ],
        )?,
    ];
    let results = db.batch(statements).await.map_err(storage)?;
    let given = results
        .last()
        .and_then(|r| r.meta().ok().flatten())
        .and_then(|m| m.changes);
    if given != Some(1) {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    json(&EmergencyReleaseResponse {
        grant: b64(&grant_bytes),
        wrapped_key_set: row.wrapped_key_set,
        session_token: b64(token.as_slice()),
    })
}

#[derive(Deserialize)]
struct LeafRow {
    leaf_index: u64,
    leaf: String,
}

async fn account_keys(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    id: &AccountId,
    now: u64,
) -> Answer {
    authenticate(req, db, api, now).await?;
    let seen = http::parse_seen(req.url().map_err(|_| MALFORMED)?.query())?;
    // Only the public bundle: a deleted account keeps it and nothing else
    // that would read as an account. It still answers, as its keys verify
    // what it signed in vaults it was in; the flag stops anyone sharing
    // with it (12.13).
    #[derive(Deserialize)]
    struct BundleRow {
        signed_bundle: String,
        deleting_ms: Option<f64>,
    }
    let row: BundleRow = first(
        db,
        "SELECT signed_bundle, deleting_ms FROM accounts WHERE account_id = ?1",
        &[text(&b64(id.as_bytes()))],
    )
    .await?
    .ok_or(ApiError::NotFound)?;
    let deleted = row.deleting_ms.is_some();
    let bundle = unb64(&row.signed_bundle, SIGNED_PUBLIC_BUNDLE_LEN)?;
    let leaf: LeafRow = first(
        db,
        "SELECT leaf_index, leaf FROM kt_leaves WHERE account_id = ?1 \
         ORDER BY leaf_index DESC LIMIT 1",
        &[text(&b64(id.as_bytes()))],
    )
    .await?
    .ok_or(ApiError::Storage)?;
    let (log, head) = current_tree(db, api, now).await?;
    let leaf_bytes = unb64(&leaf.leaf, vault_core::transparency::LEAF_LEN)?;
    let response =
        Api::key_lookup_with_head(&log, &bundle, &leaf_bytes, leaf.leaf_index, seen, head)?;
    json(&http::lookup_json(response, deleted))
}

/// The key log and its current signed tree head. Tree heads are signed
/// lazily, by the first lookup after the log grows, which keeps
/// registration well inside the CPU budget.
async fn current_tree(db: &D1Database, api: &Api, now: u64) -> Result<(KtLog, Vec<u8>), ApiError> {
    let state = kt_state(db).await?;
    let log = KtLog::from_stored(state.size, &unb64(&state.tree, MAX_TREE_TEXT)?)?;
    let head = match state.sth {
        Some(sth) if state.sth_size == Some(state.size) => {
            unb64(&sth, vault_core::transparency::SIGNED_TREE_HEAD_LEN)?
        }
        _ => {
            let sth = api.sign_tree_head(&log, now)?;
            exec(
                db,
                "UPDATE kt_state SET sth = ?1, sth_size = ?2 WHERE id = 1 AND size = ?2",
                &[text(&b64(&sth)), num(state.size)],
            )
            .await?;
            sth
        }
    };
    Ok((log, head))
}

async fn own_leaves(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let seen = http::parse_seen(req.url().map_err(|_| MALFORMED)?.query())?;
    let rows: Vec<LeafRow> = all(
        db,
        "SELECT leaf_index, leaf FROM kt_leaves WHERE account_id = ?1 \
         ORDER BY leaf_index LIMIT 1001",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    let leaves = rows
        .iter()
        .map(|r| {
            Ok((
                r.leaf_index,
                unb64(&r.leaf, vault_core::transparency::LEAF_LEN)?,
            ))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let (log, head) = current_tree(db, api, now).await?;
    let response = Api::own_leaves(&log, &leaves, seen, head)?;
    json(&http::own_leaves_json(response))
}

async fn enrolment_put(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    id: &[u8; 16],
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let r: EnrolmentPutRequest = body(req).await?;
    let transfer = accept_enrolment(&unb64(&r.sealed, MAX_ENROLMENT_BYTES)?, now)?;
    // One transfer per code: approving the same code again is refused.
    let stored: Option<CountOnly> = first(
        db,
        "INSERT INTO enrolments (session_id, account_id, sealed, expires_ms) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT DO NOTHING RETURNING 1 AS n",
        &[
            text(&b64(id)),
            text(&b64(session.account_id.as_bytes())),
            text(&b64(&transfer.sealed)),
            num(transfer.expires_ms),
        ],
    )
    .await?;
    if stored.is_none() {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    Ok("{}".into())
}

#[derive(Deserialize)]
struct EnrolmentRow {
    sealed: String,
    expires_ms: u64,
}

async fn enrolment_get(db: &D1Database, id: &[u8; 16], ip: &str, now: u64) -> Answer {
    limit(db, &http::ENROLMENT_PER_IP, ip.as_bytes(), now).await?;
    // Deleted before answering, so a transfer can be downloaded only once.
    let row: Option<EnrolmentRow> = first(
        db,
        "DELETE FROM enrolments WHERE session_id = ?1 RETURNING sealed, expires_ms",
        &[text(&b64(id))],
    )
    .await?;
    let transfer = row
        .map(|r| {
            Ok::<_, ApiError>(EnrolmentTransfer {
                sealed: unb64(&r.sealed, MAX_ENROLMENT_BYTES)?,
                expires_ms: r.expires_ms,
            })
        })
        .transpose()?;
    let sealed = take_enrolment(transfer, now)?;
    json(&EnrolmentGetResponse {
        sealed: b64(&sealed),
    })
}

// ---------------------------------------------------------------------------
// Vaults

async fn may_read(db: &D1Database, vault: &str, account: &str) -> Result<bool, ApiError> {
    #[derive(Deserialize)]
    struct One {
        #[allow(dead_code, reason = "presence is what matters")]
        one: u32,
    }
    let row: Option<One> = first(
        db,
        "SELECT 1 AS one FROM vault_access WHERE vault_id = ?1 AND account_id = ?2",
        &[text(vault), text(account)],
    )
    .await?;
    Ok(row.is_some())
}

async fn require_read(db: &D1Database, vault: &str, account: &str) -> Result<(), ApiError> {
    if may_read(db, vault, account).await? {
        Ok(())
    } else {
        Err(ApiError::Core(CoreError::NotAllowed))
    }
}

#[derive(Deserialize)]
struct VaultRow {
    vault_id: String,
    head_seq: u64,
}

async fn vaults(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<VaultRow> = all(
        db,
        "SELECT a.vault_id AS vault_id, MAX(l.seq) AS head_seq FROM vault_access a \
         JOIN vault_log l ON l.vault_id = a.vault_id WHERE a.account_id = ?1 GROUP BY a.vault_id",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    json(&VaultListResponse {
        vaults: rows
            .into_iter()
            .map(|r| VaultSummary {
                vault_id: r.vault_id,
                head_seq: r.head_seq,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct HeadRow {
    seq: u64,
    hash: String,
}

#[derive(Deserialize)]
struct RulesRow {
    rules: String,
}

#[derive(Deserialize)]
struct EntryRow {
    entry: String,
}

/// A vault's rules, current at its log's head, or `None` if the vault does
/// not exist. The second value is `true` if they were rebuilt from the log
/// because the stored copy was missing or behind, in which case read access
/// should be brought in line with them.
async fn load_rules(
    db: &D1Database,
    vault_id: &VaultId,
) -> Result<(Option<VaultRules>, bool), ApiError> {
    let vault = b64(vault_id.as_bytes());
    let head: Option<HeadRow> = first(
        db,
        "SELECT seq, hash FROM vault_log WHERE vault_id = ?1 ORDER BY seq DESC LIMIT 1",
        &[text(&vault)],
    )
    .await?;
    let Some(head) = head else {
        return Ok((None, false));
    };
    let head = Checkpoint {
        seq: head.seq,
        hash: unb64_array(&head.hash)?,
    };
    let stored: Option<RulesRow> = first(
        db,
        "SELECT rules FROM vault_rules WHERE vault_id = ?1",
        &[text(&vault)],
    )
    .await?;
    if let Some(row) = stored
        && let Ok(rules) = VaultRules::decode(vault_id, &unb64(&row.rules, MAX_RULES_BYTES)?)
        && *rules.head() == head
    {
        return Ok((Some(rules), false));
    }
    let rows: Vec<EntryRow> = all(
        db,
        "SELECT entry FROM vault_log WHERE vault_id = ?1 ORDER BY seq",
        &[text(&vault)],
    )
    .await?;
    let entries = rows
        .iter()
        .map(|r| unb64(&r.entry, MAX_ENTRY_BYTES))
        .collect::<Result<Vec<_>, _>>()?;
    let rules = VaultRules::rebuild(vault_id, &entries).map_err(|_| ApiError::Storage)?;
    Ok((Some(rules), true))
}

async fn log_append(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let r: LogAppendRequest = body(req).await?;
    let entry = unb64(&r.entry, MAX_ENTRY_BYTES)?;
    let envelope = r
        .envelope
        .as_deref()
        .map(|e| unb64(e, MAX_ENVELOPE_LEN))
        .transpose()?;
    let vault = b64(vault_id.as_bytes());
    let account = b64(session.account_id.as_bytes());
    let (rules, rebuilt) = load_rules(db, vault_id).await?;
    // An item change is checked against the item's stored revision.
    let rules = match (rules, touched_item(&entry)?) {
        (Some(r), Some(item_id)) => {
            #[derive(Deserialize)]
            struct StoredItem {
                revision: u64,
                deleted: u8,
            }
            let stored: Option<StoredItem> = first(
                db,
                "SELECT revision, envelope IS NULL AS deleted FROM vault_items \
                 WHERE vault_id = ?1 AND item_id = ?2",
                &[text(&vault), text(&b64(item_id.as_bytes()))],
            )
            .await?;
            Some(match stored {
                Some(i) => r.with_item(item_id, i.revision, i.deleted != 0),
                None => r,
            })
        }
        (rules, _) => rules,
    };
    #[derive(Deserialize)]
    struct Bundle {
        signed_bundle: String,
    }
    let author: Bundle = first(
        db,
        "SELECT signed_bundle FROM accounts WHERE account_id = ?1",
        &[text(&account)],
    )
    .await?
    .ok_or(ApiError::Storage)?;
    let bundle = unb64(&author.signed_bundle, SIGNED_PUBLIC_BUNDLE_LEN)?;
    check_signature(rules.as_ref(), &entry, &bundle)?;
    let accepted = accept_append(
        vault_id,
        rules,
        &session.account_id,
        &entry,
        envelope.as_deref(),
    )?;
    let seq = accepted.checkpoint.seq;
    let mut statements = vec![
        stmt(
            db,
            "INSERT INTO vault_log (vault_id, seq, entry, hash) VALUES (?1, ?2, ?3, ?4)",
            &[
                text(&vault),
                num(seq),
                text(&b64(&entry)),
                text(&b64(&accepted.checkpoint.hash)),
            ],
        )?,
        stmt(
            db,
            "INSERT INTO vault_rules (vault_id, rules) VALUES (?1, ?2) \
             ON CONFLICT (vault_id) DO UPDATE SET rules = excluded.rules",
            &[text(&vault), text(&b64(&accepted.rules.encode()))],
        )?,
    ];
    if accepted.creates_vault {
        statements.push(stmt(
            db,
            "INSERT INTO vault_access (vault_id, account_id) VALUES (?1, ?2)",
            &[text(&vault), text(&account)],
        )?);
    }
    if rebuilt {
        // Access granted before the server kept rules: only members keep it.
        statements.push(stmt(
            db,
            "DELETE FROM vault_access WHERE vault_id = ?1",
            &[text(&vault)],
        )?);
        for member in accepted.rules.members() {
            statements.push(stmt(
                db,
                "INSERT OR IGNORE INTO vault_access (vault_id, account_id) VALUES (?1, ?2)",
                &[text(&vault), text(&b64(member.as_bytes()))],
            )?);
        }
    }
    if let Some(added) = accepted.added {
        statements.push(stmt(
            db,
            "INSERT OR IGNORE INTO vault_access (vault_id, account_id) VALUES (?1, ?2)",
            &[text(&vault), text(&b64(added.as_bytes()))],
        )?);
    }
    if let Some(removed) = accepted.removed {
        let removed = b64(removed.as_bytes());
        for sql in [
            "DELETE FROM vault_access WHERE vault_id = ?1 AND account_id = ?2",
            "DELETE FROM vault_keys WHERE vault_id = ?1 AND account_id = ?2",
            "DELETE FROM shares WHERE vault_id = ?1 AND recipient = ?2",
        ] {
            statements.push(stmt(db, sql, &[text(&vault), text(&removed)])?);
        }
    }
    let upsert = "INSERT INTO vault_items (vault_id, item_id, revision, envelope, seq) \
                  VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (vault_id, item_id) DO UPDATE SET \
                  revision = excluded.revision, envelope = excluded.envelope, seq = excluded.seq";
    match &accepted.item {
        Some(ItemWrite::Put {
            item_id,
            revision,
            envelope,
        }) => statements.push(stmt(
            db,
            upsert,
            &[
                text(&vault),
                text(&b64(item_id.as_bytes())),
                num(*revision),
                text(&b64(envelope)),
                num(seq),
            ],
        )?),
        Some(ItemWrite::Delete { item_id, revision }) => statements.push(stmt(
            db,
            upsert,
            &[
                text(&vault),
                text(&b64(item_id.as_bytes())),
                num(*revision),
                JsValue::NULL,
                num(seq),
            ],
        )?),
        None => {}
    }
    db.batch(statements).await.map_err(storage)?;
    json(&LogAppendResponse { seq })
}

async fn log_read(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let from = http::parse_number(req.url().map_err(|_| MALFORMED)?.query(), "from")?.unwrap_or(0);
    let vault = b64(vault_id.as_bytes());
    require_read(db, &vault, &b64(session.account_id.as_bytes())).await?;
    let mut rows: Vec<EntryRow> = all(
        db,
        "SELECT entry FROM vault_log WHERE vault_id = ?1 AND seq >= ?2 ORDER BY seq LIMIT ?3",
        &[text(&vault), num(from), num(page_plus_one(MAX_LOG_PAGE))],
    )
    .await?;
    let more = rows.len() > MAX_LOG_PAGE;
    rows.truncate(MAX_LOG_PAGE);
    json(&LogResponse {
        entries: rows.into_iter().map(|r| r.entry).collect(),
        more,
    })
}

#[derive(Deserialize)]
struct ItemRow {
    item_id: String,
    revision: u64,
    envelope: Option<String>,
    seq: u64,
}

async fn items(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let after = http::parse_number(req.url().map_err(|_| MALFORMED)?.query(), "after")?;
    let vault = b64(vault_id.as_bytes());
    require_read(db, &vault, &b64(session.account_id.as_bytes())).await?;
    // Without `after`, everything; `-1` is below every sequence number.
    let after = after.map_or(JsValue::from_f64(-1.0), num);
    let mut rows: Vec<ItemRow> = all(
        db,
        "SELECT item_id, revision, envelope, seq FROM vault_items \
         WHERE vault_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
        &[text(&vault), after, num(page_plus_one(MAX_ITEMS_PAGE))],
    )
    .await?;
    let more = rows.len() > MAX_ITEMS_PAGE;
    rows.truncate(MAX_ITEMS_PAGE);
    json(&ItemsResponse {
        items: rows
            .into_iter()
            .map(|r| ItemJson {
                item_id: r.item_id,
                revision: r.revision,
                envelope: r.envelope,
                seq: r.seq,
            })
            .collect(),
        more,
    })
}

async fn vault_key_put(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let r: VaultKeyPutRequest = body(req).await?;
    let wrapped = unb64(&r.wrapped, OWNER_WRAPPED_VAULT_KEY_LEN)?;
    let vault = b64(vault_id.as_bytes());
    let account = b64(session.account_id.as_bytes());
    let is_member = load_rules(db, vault_id)
        .await?
        .0
        .is_some_and(|r| r.role(&session.account_id).is_some());
    let version = accept_owner_key(vault_id, is_member, &wrapped)?;
    exec(
        db,
        "INSERT INTO vault_keys (vault_id, account_id, version, wrapped) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (vault_id, account_id, version) DO UPDATE SET wrapped = excluded.wrapped",
        &[
            text(&vault),
            text(&account),
            num(u64::from(version)),
            text(&b64(&wrapped)),
        ],
    )
    .await?;
    Ok("{}".into())
}

#[derive(Deserialize)]
struct WrappedRow {
    wrapped: String,
}

async fn vault_keys(
    req: &Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<WrappedRow> = all(
        db,
        "SELECT wrapped FROM vault_keys WHERE vault_id = ?1 AND account_id = ?2 ORDER BY version",
        &[
            text(&b64(vault_id.as_bytes())),
            text(&b64(session.account_id.as_bytes())),
        ],
    )
    .await?;
    json(&VaultKeysResponse {
        keys: rows.into_iter().map(|r| r.wrapped).collect(),
    })
}

async fn share_post(req: &mut Request, db: &D1Database, api: &Api, env: &Env, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let r: SharePostRequest = body(req).await?;
    let share = unb64(&r.share, VAULT_SHARE_LEN)?;
    let account = b64(session.account_id.as_bytes());
    let vault_of = ShareInfo::inspect(&share).map_err(|_| MALFORMED)?.vault_id;
    let vault = b64(vault_of.as_bytes());
    let (rules, _) = load_rules(db, &vault_of).await?;
    let info = accept_share(&share, &session.account_id, rules.as_ref())?;
    if deletion_pending(db, &info.recipient).await? {
        return Err(ApiError::NotFound);
    }
    let recipient = b64(info.recipient.as_bytes());
    let statements = vec![stmt(
        db,
        "INSERT INTO shares (recipient, vault_id, version, sender, share, created_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (recipient, vault_id, version, sender) \
             DO UPDATE SET share = excluded.share, created_ms = excluded.created_ms",
        &[
            text(&recipient),
            text(&vault),
            num(u64::from(info.vault_key_version)),
            text(&account),
            text(&b64(&share)),
            num(now),
        ],
    )?];
    db.batch(statements).await.map_err(storage)?;
    crate::notify::send(env, &[info.recipient], r#"{"t":"shares"}"#).await;
    Ok("{}".into())
}

#[derive(Deserialize)]
struct ShareRow {
    share: String,
}

async fn shares(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<ShareRow> = all(
        db,
        "SELECT share FROM shares WHERE recipient = ?1 ORDER BY created_ms LIMIT 500",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    json(&SharesResponse {
        shares: rows.into_iter().map(|r| r.share).collect(),
    })
}

/// `POST /v1/batch`: runs several reads, each exactly as if sent on its
/// own with the same session, and answers them together, so a sync takes
/// one round trip instead of one per vault (spec section 12.7). Each read
/// is authenticated and counted against the rate limit like any request.
async fn batch(req: &mut Request, env: &Env, db: &D1Database, api: &Api, now: u64) -> Answer {
    // A request without a valid session runs nothing.
    authenticate(req, db, api, now).await?;
    let asked: BatchRequest = body(req).await?;
    if asked.requests.is_empty() || asked.requests.len() > wire::MAX_BATCH {
        return Err(MALFORMED);
    }
    let base = req.url().map_err(|_| MALFORMED)?;
    let authorization = req
        .headers()
        .get("Authorization")
        .ok()
        .flatten()
        .ok_or(UNAUTHENTICATED)?;
    let mut text = 0_usize;
    let mut responses = Vec::with_capacity(asked.requests.len());
    for path in &asked.requests {
        if text >= MAX_BATCH_TEXT {
            responses.push(BatchAnswer {
                status: 0,
                body: String::new(),
                retry_after: None,
            });
            continue;
        }
        let outcome = match batched(&base, path, &authorization) {
            Ok(mut one) => Box::pin(handle(&mut one, env, now)).await,
            Err(e) => Err(e),
        };
        let (status, body, retry_after) = parts(outcome);
        text = text.saturating_add(body.len());
        responses.push(BatchAnswer {
            status,
            body,
            retry_after,
        });
    }
    json(&BatchResponse { responses })
}

/// One read of a batch, as a request of its own to the same server.
fn batched(base: &worker::Url, path: &str, authorization: &str) -> Result<Request, ApiError> {
    // A path, never a URL: "//host" would name another server.
    if !path.starts_with("/v1/") || path.contains('#') {
        return Err(MALFORMED);
    }
    let url = base.join(path).map_err(|_| MALFORMED)?;
    if url.origin() != base.origin() || !http::route("GET", url.path())?.batchable() {
        return Err(MALFORMED);
    }
    let headers = Headers::new();
    headers
        .set("Authorization", authorization)
        .map_err(|_| MALFORMED)?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    Request::new_with_init(url.as_str(), &init).map_err(|_| MALFORMED)
}

#[derive(Deserialize)]
struct DeviceRow {
    token_hash: String,
    device: String,
    created_ms: u64,
    last_used_ms: u64,
    read_only: u8,
}

/// `GET /v1/sessions`: the account's signed-in sessions.
async fn sessions(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let current = b64(&session.token_hash);
    let rows: Vec<DeviceRow> = all(
        db,
        "SELECT token_hash, device, created_ms, last_used_ms, read_only FROM sessions \
         WHERE account_id = ?1 ORDER BY last_used_ms DESC LIMIT 200",
        &[text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    json(&SessionsResponse {
        sessions: rows
            .into_iter()
            .map(|r| SessionJson {
                current: r.token_hash == current,
                id: r.token_hash,
                device: r.device,
                created_ms: r.created_ms,
                last_used_ms: r.last_used_ms,
                read_only: r.read_only != 0,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct EndedRow {
    #[allow(dead_code, reason = "only counted")]
    token_hash: String,
}

/// `DELETE /v1/sessions/{id}`: signs out one of the account's sessions.
async fn end_session(
    req: &Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    hash: &[u8; 32],
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let ended: Vec<EndedRow> = all(
        db,
        "DELETE FROM sessions WHERE token_hash = ?1 AND account_id = ?2 RETURNING token_hash",
        &[text(&b64(hash)), text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    if ended.is_empty() {
        return Err(ApiError::NotFound);
    }
    let tag = crate::notify::session_tag(hash);
    crate::notify::close(env, &session.account_id, crate::notify::Close::Only(&tag)).await;
    Ok("{}".into())
}

/// `DELETE /v1/sessions`: signs out every session of the account but this
/// one, including a trusted contact's read-only session.
async fn end_other_sessions(
    req: &Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let tag = crate::notify::session_tag(&session.token_hash);
    let ended: Vec<EndedRow> = all(
        db,
        "DELETE FROM sessions WHERE account_id = ?1 AND token_hash != ?2 RETURNING token_hash",
        &[text(&b64(session.account_id.as_bytes())), text(&tag)],
    )
    .await?;
    crate::notify::close(env, &session.account_id, crate::notify::Close::AllBut(&tag)).await;
    json(&SessionsEndedResponse {
        ended: u64::try_from(ended.len()).unwrap_or(u64::MAX),
    })
}

/// `POST /v1/lock`: asks the account's other devices to lock (spec section
/// 12.12). A trusted contact's read-only session can't.
async fn lock_others(req: &Request, db: &D1Database, api: &Api, env: &Env, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    if session.read_only {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    crate::notify::lock_others(
        env,
        &session.account_id,
        &crate::notify::session_tag(&session.token_hash),
    )
    .await
    .map_err(storage)?;
    Ok("{}".into())
}

#[derive(Deserialize)]
struct CountOnly {
    n: u64,
}

/// `POST /v1/links`: stores a new share link, sealed by the client.
async fn link_create(req: &mut Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let link: LinkPostRequest = body(req).await?;
    let id: [u8; 16] = wire::unb64_array(&link.id).ok_or(MALFORMED)?;
    let sealed = wire::unb64(&link.sealed, http::MAX_LINK_SEALED).ok_or(MALFORMED)?;
    // A nonce and a tag at least.
    if sealed.len() < 28
        || link.expires_ms <= now
        || link.expires_ms > now.saturating_add(http::MAX_LINK_MS)
        || !(1..=http::MAX_LINK_VIEWS).contains(&link.max_views)
    {
        return Err(MALFORMED);
    }
    let account = b64(session.account_id.as_bytes());
    let live: Option<CountOnly> = first(
        db,
        "SELECT COUNT(*) AS n FROM links WHERE account_id = ?1 AND expires_ms > ?2",
        &[text(&account), num(now)],
    )
    .await?;
    if live.map_or(0, |c| c.n) >= http::MAX_LINKS {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    let added: Vec<CountOnly> = all(
        db,
        "INSERT INTO links (id, account_id, sealed, created_ms, expires_ms, max_views) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (id) DO NOTHING RETURNING 1 AS n",
        &[
            text(&b64(&id)),
            text(&account),
            text(&b64(&sealed)),
            num(now),
            num(link.expires_ms),
            num(u64::from(link.max_views)),
        ],
    )
    .await?;
    if added.is_empty() {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    Ok("{}".into())
}

#[derive(Deserialize)]
struct LinkRow {
    id: String,
    created_ms: u64,
    expires_ms: u64,
    views: u32,
    max_views: u32,
}

/// `GET /v1/links`: the account's live share links, without their contents.
async fn links(req: &Request, db: &D1Database, api: &Api, now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let rows: Vec<LinkRow> = all(
        db,
        "SELECT id, created_ms, expires_ms, views, max_views FROM links \
         WHERE account_id = ?1 AND expires_ms > ?2 AND views < max_views \
         ORDER BY created_ms DESC LIMIT 200",
        &[text(&b64(session.account_id.as_bytes())), num(now)],
    )
    .await?;
    json(&LinksResponse {
        links: rows
            .into_iter()
            .map(|r| LinkJson {
                id: r.id,
                created_ms: r.created_ms,
                expires_ms: r.expires_ms,
                views: r.views,
                max_views: r.max_views,
            })
            .collect(),
    })
}

/// `DELETE /v1/links/{id}`: stops one of the account's links working.
async fn link_delete(req: &Request, db: &D1Database, api: &Api, id: &[u8; 16], now: u64) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let gone: Vec<CountOnly> = all(
        db,
        "DELETE FROM links WHERE id = ?1 AND account_id = ?2 RETURNING 1 AS n",
        &[text(&b64(id)), text(&b64(session.account_id.as_bytes()))],
    )
    .await?;
    if gone.is_empty() {
        return Err(ApiError::NotFound);
    }
    Ok("{}".into())
}

#[derive(Deserialize)]
struct OpenedRow {
    sealed: String,
    expires_ms: u64,
    views_left: u32,
}

/// `POST /v1/links/{id}/open`: anyone with the link. Counts one view, and
/// deletes the link once its views are used up. Expired and used-up links
/// answer `not_found`, like ones that never existed.
async fn link_open(req: &Request, db: &D1Database, id: &[u8; 16], now: u64) -> Answer {
    let ip = client_ip(req);
    limit(db, &http::LINK_OPEN_PER_IP, ip.as_bytes(), now).await?;
    let opened: Option<OpenedRow> = first(
        db,
        "UPDATE links SET views = views + 1 \
         WHERE id = ?1 AND expires_ms > ?2 AND views < max_views \
         RETURNING sealed, expires_ms, max_views - views AS views_left",
        &[text(&b64(id)), num(now)],
    )
    .await?;
    let opened = opened.ok_or(ApiError::NotFound)?;
    if opened.views_left == 0 {
        exec(db, "DELETE FROM links WHERE id = ?1", &[text(&b64(id))]).await?;
    }
    json(&LinkOpenResponse {
        sealed: opened.sealed,
        expires_ms: opened.expires_ms,
        views_left: opened.views_left,
    })
}

/// Whether an account has asked to be deleted and hasn't signed in since.
async fn deletion_pending(db: &D1Database, id: &AccountId) -> Result<bool, ApiError> {
    let row: Option<CountOnly> = first(
        db,
        "SELECT 1 AS n FROM accounts WHERE account_id = ?1 AND deleting_ms IS NOT NULL",
        &[text(&b64(id.as_bytes()))],
    )
    .await?;
    Ok(row.is_some())
}

/// `POST /v1/account/delete` (spec section 12.13): the account will be
/// deleted in 7 days unless it signs in before then. Needs a fresh
/// session, and no vault shared with anyone else: the client leaves those
/// first, with entries it signs, and an owner hands them over.
async fn account_delete(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    env: &Env,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let me = b64(session.account_id.as_bytes());
    let shared: Option<CountOnly> = first(
        db,
        "SELECT COUNT(*) AS n FROM vault_access a WHERE a.account_id = ?1 AND EXISTS \
         (SELECT 1 FROM vault_access b WHERE b.vault_id = a.vault_id AND b.account_id <> ?1)",
        core::slice::from_ref(&text(&me)),
    )
    .await?;
    if shared.map_or(0, |c| c.n) > 0 {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    let after = now.saturating_add(http::DELETION_DELAY_MS);
    let statements = vec![
        stmt(
            db,
            "UPDATE accounts SET deleting_ms = ?2 WHERE account_id = ?1",
            &[text(&me), num(after)],
        )?,
        // Every device is signed out, this one too.
        stmt(
            db,
            "DELETE FROM sessions WHERE account_id = ?1",
            core::slice::from_ref(&text(&me)),
        )?,
        stmt(
            db,
            "DELETE FROM enrolments WHERE account_id = ?1",
            core::slice::from_ref(&text(&me)),
        )?,
        stmt(
            db,
            "DELETE FROM known_devices WHERE account_id = ?1",
            core::slice::from_ref(&text(&me)),
        )?,
        // Backup codes and security keys stay until the account goes:
        // signing in to keep it may need them.
        stmt(
            db,
            "DELETE FROM key_challenges WHERE account_id = ?1",
            core::slice::from_ref(&text(&me)),
        )?,
        stmt(
            db,
            "DELETE FROM sign_in_log WHERE account_id = ?1",
            core::slice::from_ref(&text(&me)),
        )?,
    ];
    db.batch(statements).await.map_err(storage)?;
    let tag = crate::notify::session_tag(&session.token_hash);
    crate::notify::close(env, &session.account_id, crate::notify::Close::AllBut(&tag)).await;
    crate::notify::close(env, &session.account_id, crate::notify::Close::Only(&tag)).await;
    json(&wire::AccountDeleteResponse {
        delete_after_ms: after,
    })
}

/// Deletes the accounts whose time has come (spec section 12.13), with
/// everything that is theirs alone: their vaults no one else is in, and
/// their sessions, logins, recovery and emergency records, links and
/// shares. What stays is public and tied only to the random account ID:
/// its key log leaves (the log is append-only) and its signed public key
/// bundle, which members of vaults it was once in still need to verify
/// what it signed there. The email address and everything that could
/// unlock or sign in to the account go; `deleting_ms` becomes -1.
async fn delete_due_accounts(db: &D1Database, now: u64) -> Result<(), ApiError> {
    const DUE: &str = "SELECT account_id FROM accounts WHERE deleting_ms > 0 AND deleting_ms <= ?1";
    // Vaults only due accounts have access to.
    let doomed = format!(
        "SELECT vault_id FROM vault_access WHERE account_id IN ({DUE}) EXCEPT \
         SELECT vault_id FROM vault_access WHERE account_id NOT IN ({DUE})"
    );
    let at = [num(now)];
    let statements = vec![
        stmt(
            db,
            &format!("DELETE FROM file_pieces WHERE vault_id IN ({doomed})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM files WHERE vault_id IN ({doomed})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM vault_items WHERE vault_id IN ({doomed})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM vault_log WHERE vault_id IN ({doomed})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM vault_rules WHERE vault_id IN ({doomed})"),
            &at,
        )?,
        stmt(
            db,
            &format!(
                "DELETE FROM vault_keys WHERE vault_id IN ({doomed}) OR account_id IN ({DUE})"
            ),
            &at,
        )?,
        stmt(
            db,
            &format!(
                "DELETE FROM shares WHERE vault_id IN ({doomed}) \
                 OR recipient IN ({DUE}) OR sender IN ({DUE})"
            ),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM vault_access WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM sessions WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM logins WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM enrolments WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM known_devices WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM two_step_backup WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM security_keys WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM key_challenges WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM sign_in_log WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM recovery WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM emergency WHERE owner_id IN ({DUE}) OR contact_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            &format!("DELETE FROM links WHERE account_id IN ({DUE})"),
            &at,
        )?,
        stmt(
            db,
            "UPDATE accounts SET email = 'deleted:' || account_id, salt = '', \
             opaque_record = '', wrapped_key_set = '', kdf_m = 0, kdf_t = 0, kdf_p = 0, \
             two_step = NULL, two_step_last = NULL, \
             deleting_ms = -1 WHERE deleting_ms > 0 AND deleting_ms <= ?1",
            &at,
        )?,
    ];
    db.batch(statements).await.map(|_| ()).map_err(storage)
}

/// `POST /v1/feedback` (spec section 12.6): stores what a user wrote, with
/// only the app's platform and version. Nothing links it to an account,
/// session or IP address.
async fn feedback(req: &mut Request, db: &D1Database, ip: &str, now: u64) -> Answer {
    limit(db, &http::FEEDBACK_PER_IP, ip.as_bytes(), now).await?;
    limit(db, &http::FEEDBACK_ALL, b"all", now).await?;
    let sent: wire::FeedbackRequest = body(req).await?;
    let message = http::feedback_message(&sent.message).ok_or(MALFORMED)?;
    let device = http::device_label(req.headers().get("User-Agent").ok().flatten().as_deref());
    exec(
        db,
        "INSERT INTO feedback (created_ms, kind, device, message) VALUES (?1, ?2, ?3, ?4)",
        &[
            num(now),
            text(sent.kind.as_str()),
            text(&device),
            text(&message),
        ],
    )
    .await?;
    Ok("{}".into())
}

/// The files the apps may fetch through `/v1/update/`.
const UPDATE_FILES: &[&str] = &[
    "latest.json",
    "latest.json.sig",
    "BlackBoxus-android.apk",
    "BlackBoxus-windows-x64-setup.exe",
    "BlackBoxus-linux-x86_64.AppImage",
];

/// `GET /v1/update/{name}`: one file of the latest release, streamed from
/// GitHub. Anything not in [`UPDATE_FILES`] is not found.
async fn update_file(name: &str) -> worker::Result<Response> {
    let not_found = || {
        let (status, body, _) = parts(Err(ApiError::NotFound));
        Ok(Response::builder()
            .with_status(status)
            .fixed(body.into_bytes()))
    };
    if !UPDATE_FILES.contains(&name) {
        return not_found();
    }
    let headers = Headers::new();
    headers.set("User-Agent", "BlackBoxus-server")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let request = Request::new_with_init(
        &format!("https://github.com/ktnreddy/BlackBoxus/releases/latest/download/{name}"),
        &init,
    )?;
    let mut upstream = worker::Fetch::Request(request).send().await?;
    if upstream.status_code() != 200 {
        return not_found();
    }
    let mut builder = Response::builder()
        .with_status(200)
        .with_header("Content-Type", "application/octet-stream")?
        .with_header("Cache-Control", "no-store")?;
    for (k, v) in http::SECURITY_HEADERS {
        builder = builder.with_header(k, v)?;
    }
    if let Some(length) = upstream.headers().get("Content-Length")? {
        builder = builder.with_header("Content-Length", &length)?;
    }
    match upstream.stream() {
        Ok(body) => Ok(builder.from_stream(body)?),
        Err(_) => not_found(),
    }
}

/// How long the latest version is kept before GitHub is asked again.
const VERSION_KEEP_MS: u64 = 3_600_000;
/// How soon to try GitHub again after it couldn't be reached.
const VERSION_RETRY_MS: u64 = 600_000;

#[derive(Deserialize)]
struct KeptRow {
    value: String,
    updated_ms: u64,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The latest published release's version, from GitHub: never a draft or
/// a pre-release.
async fn latest_release() -> Option<String> {
    let headers = Headers::new();
    headers.set("User-Agent", "BlackBoxus-server").ok()?;
    headers.set("Accept", "application/vnd.github+json").ok()?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let request = Request::new_with_init(
        "https://api.github.com/repos/ktnreddy/BlackBoxus/releases/latest",
        &init,
    )
    .ok()?;
    let mut response = worker::Fetch::Request(request).send().await.ok()?;
    if response.status_code() != 200 {
        return None;
    }
    let release: GitHubRelease = response.json().await.ok()?;
    let version = release.tag_name.strip_prefix('v')?;
    (!release.draft && !release.prerelease && wire::version_parts(version).is_some())
        .then(|| version.to_owned())
}

/// `GET /v1/version`: the latest published version of the apps, so they
/// can say an update is available without asking GitHub themselves. GitHub
/// is asked at most once an hour; if it can't be reached, the last answer
/// is given.
async fn version(db: &D1Database, now: u64) -> Answer {
    let kept: Option<KeptRow> = first(
        db,
        "SELECT value, updated_ms FROM kept WHERE key = 'latest_version'",
        &[],
    )
    .await?;
    // An empty value means GitHub couldn't be asked and nothing is known yet.
    let known = |k: &KeptRow| (!k.value.is_empty()).then(|| k.value.clone());
    if let Some(k) = &kept
        && now.saturating_sub(k.updated_ms) < VERSION_KEEP_MS
    {
        return json(&VersionResponse { latest: known(k) });
    }
    // A failed lookup keeps the last answer and tries again in 10 minutes,
    // so a GitHub outage doesn't send every request on to GitHub.
    let (value, updated_ms) = match latest_release().await {
        Some(v) => (v, now),
        None => (
            kept.as_ref().map(|k| k.value.clone()).unwrap_or_default(),
            now.saturating_sub(VERSION_KEEP_MS - VERSION_RETRY_MS),
        ),
    };
    exec(
        db,
        "INSERT INTO kept (key, value, updated_ms) VALUES ('latest_version', ?1, ?2) \
         ON CONFLICT (key) DO UPDATE SET value = ?1, updated_ms = ?2",
        &[text(&value), num(updated_ms)],
    )
    .await?;
    json(&VersionResponse {
        latest: (!value.is_empty()).then_some(value),
    })
}

/// Whether `account` may change items in the vault: its owner or an
/// editor, by the vault's signed log.
async fn require_write(
    db: &D1Database,
    vault_id: &VaultId,
    account: &AccountId,
) -> Result<(), ApiError> {
    let role = load_rules(db, vault_id)
        .await?
        .0
        .and_then(|r| r.role(account));
    match role {
        Some(vault_core::log::Role::Owner | vault_core::log::Role::Editor) => Ok(()),
        _ => Err(ApiError::Core(CoreError::NotAllowed)),
    }
}

#[derive(Deserialize)]
struct FileRow {
    account_id: String,
    size: u64,
    pieces: u64,
    stored: u64,
}

#[derive(Deserialize)]
struct UsageRow {
    used: Option<u64>,
}

/// `POST /v1/vaults/{id}/files`: makes room for a file an editor attaches.
async fn file_create(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_write(db, vault_id, &session.account_id).await?;
    let file: FilePostRequest = body(req).await?;
    let file_id: [u8; 16] = wire::unb64_array(&file.file_id).ok_or(MALFORMED)?;
    // At least a nonce and a tag.
    if file.size < 40 || file.size > http::MAX_FILE_SEALED {
        return Err(MALFORMED);
    }
    let account = b64(session.account_id.as_bytes());
    let usage: Option<UsageRow> = first(
        db,
        "SELECT SUM(size) AS used FROM files WHERE account_id = ?1",
        &[text(&account)],
    )
    .await?;
    let used = usage.and_then(|u| u.used).unwrap_or(0);
    if used.saturating_add(file.size) > http::MAX_FILES_PER_ACCOUNT {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    let added: Vec<CountOnly> = all(
        db,
        "INSERT INTO files (vault_id, file_id, account_id, size, pieces, created_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO NOTHING RETURNING 1 AS n",
        &[
            text(&b64(vault_id.as_bytes())),
            text(&b64(&file_id)),
            text(&account),
            num(file.size),
            num(wire::file_pieces(file.size)),
            num(now),
        ],
    )
    .await?;
    if added.is_empty() {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    Ok("{}".into())
}

async fn file_row(
    db: &D1Database,
    vault_id: &VaultId,
    file_id: &[u8; 16],
) -> Result<FileRow, ApiError> {
    let row: Option<FileRow> = first(
        db,
        "SELECT account_id, size, pieces, stored FROM files WHERE vault_id = ?1 AND file_id = ?2",
        &[text(&b64(vault_id.as_bytes())), text(&b64(file_id))],
    )
    .await?;
    row.ok_or(ApiError::NotFound)
}

/// `PUT /v1/vaults/{id}/files/{file}/{n}`: one piece, from its uploader.
async fn file_piece_put(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    file_id: &[u8; 16],
    n: u64,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_write(db, vault_id, &session.account_id).await?;
    let file = file_row(db, vault_id, file_id).await?;
    if file.account_id != b64(session.account_id.as_bytes()) || n >= file.pieces {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    let piece: FilePiece = body(req).await?;
    let data = wire::unb64(&piece.data, wire::FILE_PIECE_BYTES).ok_or(MALFORMED)?;
    let full = wire::FILE_PIECE_BYTES as u64;
    let expected = if n.saturating_add(1) < file.pieces {
        full
    } else {
        file.size.saturating_sub(n.saturating_mul(full))
    };
    if u64::try_from(data.len()).unwrap_or(u64::MAX) != expected {
        return Err(MALFORMED);
    }
    let vault = b64(vault_id.as_bytes());
    let id = b64(file_id);
    let added: Vec<CountOnly> = all(
        db,
        "INSERT INTO file_pieces (vault_id, file_id, n, data) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT DO NOTHING RETURNING 1 AS n",
        &[text(&vault), text(&id), num(n), text(&b64(&data))],
    )
    .await?;
    if !added.is_empty() {
        exec(
            db,
            "UPDATE files SET stored = stored + 1 WHERE vault_id = ?1 AND file_id = ?2",
            &[text(&vault), text(&id)],
        )
        .await?;
    }
    Ok("{}".into())
}

#[derive(Deserialize)]
struct PieceRow {
    data: String,
}

/// `GET /v1/vaults/{id}/files/{file}/{n}`: one piece of a whole file, for
/// any member.
async fn file_piece_get(
    req: &mut Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    file_id: &[u8; 16],
    n: u64,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    let vault = b64(vault_id.as_bytes());
    require_read(db, &vault, &b64(session.account_id.as_bytes())).await?;
    let file = file_row(db, vault_id, file_id).await?;
    if file.stored < file.pieces || n >= file.pieces {
        return Err(ApiError::NotFound);
    }
    let piece: Option<PieceRow> = first(
        db,
        "SELECT data FROM file_pieces WHERE vault_id = ?1 AND file_id = ?2 AND n = ?3",
        &[text(&vault), text(&b64(file_id)), num(n)],
    )
    .await?;
    json(&FilePiece {
        data: piece.ok_or(ApiError::NotFound)?.data,
    })
}

/// `DELETE /v1/vaults/{id}/files/{file}`: by an owner or editor, when the
/// item holding it is deleted or the attachment removed.
async fn file_delete(
    req: &Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    file_id: &[u8; 16],
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_write(db, vault_id, &session.account_id).await?;
    let args = [text(&b64(vault_id.as_bytes())), text(&b64(file_id))];
    let statements = vec![
        stmt(
            db,
            "DELETE FROM file_pieces WHERE vault_id = ?1 AND file_id = ?2",
            &args,
        )?,
        stmt(
            db,
            "DELETE FROM files WHERE vault_id = ?1 AND file_id = ?2",
            &args,
        )?,
    ];
    db.batch(statements).await.map_err(storage)?;
    Ok("{}".into())
}

/// `DELETE /v1/vaults/{id}` (spec section 12.14): deletes a vault, with
/// its items, files, log and keys, for good. Only an owner who is its
/// last member may, from a session less than five minutes old, so a stolen
/// session token can't, and no one loses what's shared with them without
/// first being removed from it.
async fn vault_delete(
    req: &Request,
    db: &D1Database,
    api: &Api,
    vault_id: &VaultId,
    now: u64,
) -> Answer {
    let session = authenticate(req, db, api, now).await?;
    require_fresh_session(&session, now)?;
    let role = load_rules(db, vault_id)
        .await?
        .0
        .and_then(|r| r.role(&session.account_id));
    if role != Some(vault_core::log::Role::Owner) {
        return Err(ApiError::Core(CoreError::NotAllowed));
    }
    let vault = b64(vault_id.as_bytes());
    let me = b64(session.account_id.as_bytes());
    let others: Option<CountOnly> = first(
        db,
        "SELECT COUNT(*) AS n FROM vault_access WHERE vault_id = ?1 AND account_id <> ?2",
        &[text(&vault), text(&me)],
    )
    .await?;
    if others.map_or(0, |c| c.n) > 0 {
        return Err(ApiError::Core(CoreError::Conflict));
    }
    let mut statements = Vec::new();
    for table in [
        "file_pieces",
        "files",
        "vault_items",
        "vault_log",
        "vault_rules",
        "vault_keys",
        "shares",
        "vault_access",
    ] {
        statements.push(stmt(
            db,
            &format!("DELETE FROM {table} WHERE vault_id = ?1"),
            core::slice::from_ref(&text(&vault)),
        )?);
    }
    db.batch(statements).await.map_err(storage)?;
    Ok("{}".into())
}

fn page_plus_one(page: usize) -> u64 {
    u64::try_from(page).unwrap_or(u64::MAX).saturating_add(1)
}

// ---------------------------------------------------------------------------
// Sessions and rate limits

#[derive(Deserialize)]
struct SessionRow {
    account_id: String,
    created_ms: u64,
    last_used_ms: u64,
    read_only: u8,
    #[serde(default)]
    two_step_pending: u8,
}

/// How long a sign-in may wait for its two-step code.
const TWO_STEP_WAIT_MS: u64 = 10 * 60_000;

/// Checks the bearer token and applies the per-session rate limit.
async fn authenticate(
    req: &Request,
    db: &D1Database,
    api: &Api,
    now: u64,
) -> Result<Session, ApiError> {
    let header = req.headers().get("Authorization").ok().flatten();
    let token = Zeroizing::new(http::bearer_token(header.as_deref())?);
    let hash = session_token_hash(&token)?;
    let key = b64(&hash);
    let row: Option<SessionRow> = first(
        db,
        "SELECT account_id, created_ms, last_used_ms, read_only, two_step_pending FROM sessions \
         WHERE token_hash = ?1",
        &[text(&key)],
    )
    .await?;
    let pending = row.as_ref().is_some_and(|r| r.two_step_pending != 0);
    let stored = row
        .map(|r| {
            Ok::<_, ApiError>(Session {
                token_hash: hash,
                account_id: AccountId::from_bytes(unb64_array(&r.account_id)?),
                created_ms: r.created_ms,
                last_used_ms: r.last_used_ms,
                read_only: r.read_only != 0,
            })
        })
        .transpose()?;
    let session = match api.authenticate(&token, stored.as_ref(), now) {
        Ok(s) => s,
        Err(e) => {
            if stored.is_some() {
                // Expired: remove it now rather than wait for the cleanup.
                let _ = exec(
                    db,
                    "DELETE FROM sessions WHERE token_hash = ?1",
                    &[text(&key)],
                )
                .await;
            }
            return Err(e.into());
        }
    };
    // A sign-in still waiting for its two-step code can only send it, or
    // sign out, and only for a few minutes.
    if pending {
        let path = req.path();
        if now.saturating_sub(session.created_ms) > TWO_STEP_WAIT_MS {
            let _ = exec(
                db,
                "DELETE FROM sessions WHERE token_hash = ?1",
                &[text(&key)],
            )
            .await;
            return Err(UNAUTHENTICATED);
        }
        if !matches!(
            path.as_str(),
            "/v1/login/two-step" | "/v1/login/two-step/key" | "/v1/logout"
        ) {
            return Err(ApiError::TwoStepRequired);
        }
    }
    // An emergency session can only read the owner's vaults and keys.
    if session.read_only {
        let path = req.path();
        // Not who else signs in and where, or what the owner shares.
        let private = [
            "/v1/emergency",
            "/v1/sessions",
            "/v1/sign-ins",
            "/v1/two-step",
            "/v1/links",
        ];
        let reading =
            req.method() == worker::Method::Get && !private.iter().any(|p| path.starts_with(p));
        // A batch runs only reads, each checked again on its own.
        if !reading && path != "/v1/logout" && path != "/v1/batch" {
            return Err(ApiError::Core(CoreError::NotAllowed));
        }
    }
    limit(db, &http::PER_SESSION, &hash, now).await?;
    if stored.is_some_and(|s| now.saturating_sub(s.last_used_ms) >= SESSION_TOUCH_MS) {
        exec(
            db,
            "UPDATE sessions SET last_used_ms = ?1 WHERE token_hash = ?2",
            &[num(now), text(&key)],
        )
        .await?;
    }
    Ok(session)
}

#[derive(Deserialize)]
struct LimitRow {
    count: u32,
    window_start_ms: u64,
}

/// Who the per-IP limits count this request against.
fn client_ip(req: &Request) -> String {
    let ip = req.headers().get("CF-Connecting-IP").ok().flatten();
    http::client_network(&ip.unwrap_or_default())
}

/// Counts one request against `limit`, failing once it is exceeded.
async fn limit(db: &D1Database, limit: &Limit, subject: &[u8], now: u64) -> Result<(), ApiError> {
    let row: LimitRow = first(
        db,
        "INSERT INTO limits (key, window_start_ms, count) VALUES (?1, ?2, 1) \
         ON CONFLICT (key) DO UPDATE SET \
           count = CASE WHEN window_start_ms <= ?3 THEN 1 ELSE count + 1 END, \
           window_start_ms = CASE WHEN window_start_ms <= ?3 THEN ?2 ELSE window_start_ms END \
         RETURNING count, window_start_ms",
        &[
            text(&limit.key(subject)),
            num(now),
            num(now.saturating_sub(limit.window_ms)),
        ],
    )
    .await?
    .ok_or(ApiError::Storage)?;
    if row.count > limit.max {
        return Err(ApiError::RateLimited(
            limit.retry_after(row.window_start_ms, now),
        ));
    }
    Ok(())
}

/// Fails while an address is locked after too many failed logins.
async fn check_not_locked(
    db: &D1Database,
    identity: &ClientIdentity,
    now: u64,
) -> Result<(), ApiError> {
    check_under(db, &http::LOGIN_FAILURES, identity.as_bytes(), now).await
}

/// Whether `subject` is still under `failures` (counted by [`limit`] on
/// each failure), without counting this request.
async fn check_under(
    db: &D1Database,
    failures: &http::Limit,
    subject: &[u8],
    now: u64,
) -> Result<(), ApiError> {
    let row: Option<LimitRow> = first(
        db,
        "SELECT count, window_start_ms FROM limits WHERE key = ?1",
        &[text(&failures.key(subject))],
    )
    .await?;
    match row {
        Some(r)
            if r.count >= failures.max
                && now < r.window_start_ms.saturating_add(failures.window_ms) =>
        {
            Err(ApiError::RateLimited(
                failures.retry_after(r.window_start_ms, now),
            ))
        }
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Accounts and the key log

#[derive(Deserialize)]
struct AccountRow {
    account_id: String,
    email: String,
    salt: String,
    kdf_m: u32,
    kdf_t: u32,
    kdf_p: u32,
    opaque_record: String,
    signed_bundle: String,
    key_set_version: u32,
    wrapped_key_set: String,
}

impl TryFrom<AccountRow> for AccountRecord {
    type Error = ApiError;

    fn try_from(r: AccountRow) -> Result<Self, ApiError> {
        Ok(Self {
            account_id: AccountId::from_bytes(unb64_array(&r.account_id)?),
            identity: identity(&r.email)?,
            salt: AccountSalt::from_bytes(unb64_array(&r.salt)?),
            kdf: KdfParams {
                memory_kib: r.kdf_m,
                iterations: r.kdf_t,
                parallelism: r.kdf_p,
            },
            opaque_record: unb64(&r.opaque_record, MAX_OPAQUE_BYTES)?,
            signed_bundle: unb64(&r.signed_bundle, SIGNED_PUBLIC_BUNDLE_LEN)?,
            key_set_version: r.key_set_version,
            wrapped_key_set: unb64(&r.wrapped_key_set, WRAPPED_KEY_SET_LEN)?,
        })
    }
}

const ACCOUNT_COLUMNS: &str = "account_id, email, salt, kdf_m, kdf_t, kdf_p, opaque_record, \
                               signed_bundle, key_set_version, wrapped_key_set";

async fn account_by_email(
    db: &D1Database,
    identity: &ClientIdentity,
) -> Result<Option<AccountRecord>, ApiError> {
    let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE email = ?1");
    let row: Option<AccountRow> = first(db, &sql, &[text(identity.as_str())]).await?;
    row.map(AccountRecord::try_from).transpose()
}

async fn account_by_id(db: &D1Database, id: &AccountId) -> Result<Option<AccountRecord>, ApiError> {
    let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE account_id = ?1");
    let row: Option<AccountRow> = first(db, &sql, &[text(&b64(id.as_bytes()))]).await?;
    row.map(AccountRecord::try_from).transpose()
}

#[derive(Deserialize)]
struct KtStateRow {
    size: u64,
    tree: String,
    sth: Option<String>,
    sth_size: Option<u64>,
}

async fn kt_state(db: &D1Database) -> Result<KtStateRow, ApiError> {
    first(
        db,
        "SELECT size, tree, sth, sth_size FROM kt_state WHERE id = 1",
        &[],
    )
    .await?
    .ok_or(ApiError::Storage)
}

// ---------------------------------------------------------------------------
// Helpers

fn identity(email: &str) -> Result<ClientIdentity, ApiError> {
    ClientIdentity::new(email).map_err(|_| MALFORMED)
}

async fn body<T: DeserializeOwned>(req: &mut Request) -> Result<T, ApiError> {
    let declared = req
        .headers()
        .get("Content-Length")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|n| n > http::MAX_BODY_BYTES) {
        return Err(MALFORMED);
    }
    let bytes = req.bytes().await.map_err(|_| MALFORMED)?;
    http::parse_json(&bytes)
}

fn json<T: serde::Serialize>(value: &T) -> Answer {
    serde_json::to_string(value).map_err(|_| ApiError::Storage)
}

fn text(s: &str) -> JsValue {
    JsValue::from_str(s)
}

/// Times and sizes stay far below 2^53, so they are exact as JS numbers.
#[allow(clippy::cast_precision_loss, reason = "values stay below 2^53")]
fn num(n: u64) -> JsValue {
    JsValue::from_f64(n as f64)
}

fn storage(e: worker::Error) -> ApiError {
    let message = e.to_string();
    if message.contains("constraint") || message.contains("CONSTRAINT") {
        ApiError::Core(CoreError::Conflict)
    } else {
        ApiError::Storage
    }
}

fn stmt(db: &D1Database, sql: &str, args: &[JsValue]) -> Result<D1PreparedStatement, ApiError> {
    db.prepare(sql).bind(args).map_err(storage)
}

async fn exec(db: &D1Database, sql: &str, args: &[JsValue]) -> Result<(), ApiError> {
    stmt(db, sql, args)?
        .run()
        .await
        .map(|_| ())
        .map_err(storage)
}

async fn all<T: DeserializeOwned>(
    db: &D1Database,
    sql: &str,
    args: &[JsValue],
) -> Result<Vec<T>, ApiError> {
    stmt(db, sql, args)?
        .all()
        .await
        .map_err(storage)?
        .results()
        .map_err(|_| ApiError::Storage)
}

async fn first<T: DeserializeOwned>(
    db: &D1Database,
    sql: &str,
    args: &[JsValue],
) -> Result<Option<T>, ApiError> {
    stmt(db, sql, args)?.first(None).await.map_err(storage)
}
