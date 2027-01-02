//! The bridge to the browser extension (spec section 14).
//!
//! The browser starts this app's own executable as its native messaging
//! host ([`host`]), which relays messages over a local socket to the
//! running app. The app answers only extensions the user paired, only while
//! unlocked, and only with logins that match the page. The extension never
//! holds keys or a copy of the vault.

pub mod host;
pub use app_core::matching;
pub mod protocol;
mod register;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use vault_core::{FieldKind, ItemType};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::state::AppState;
use app_core::autofill::Ask;
use protocol::{Direction, Incoming, Outgoing, Request};

pub use register::{register, unregister};

/// The name extensions connect to (spec section 14.2).
pub const HOST_NAME: &str = "com.blackboxus.desktop";

/// How long the app waits for the user to approve a pairing.
const PAIRING_TIMEOUT: Duration = Duration::from_secs(120);

/// Most logins listed for one page.
const MAX_LOGINS: usize = 50;

/// How long a save offer is kept for the user to answer.
const OFFER_LIFETIME: Duration = Duration::from_secs(300);

/// Most save offers kept at once; the oldest goes first.
const MAX_OFFERS: usize = 8;

/// Longest username or password the extension may offer to save.
const MAX_SECRET_CHARS: usize = 4096;

/// The local socket the host relays to: a named pipe on Windows, open only
/// to the signed-in Windows user, or a file in the user's runtime directory
/// elsewhere.
pub fn socket_name() -> String {
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("BLACKBOXUS_BROWSER_SOCKET") {
        return name;
    }
    #[cfg(windows)]
    {
        // Per user, so one user cannot squat on another's name.
        let user: String = std::env::var("USERNAME")
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        format!("blackboxus-browser-{user}")
    }
    #[cfg(not(windows))]
    {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        dir.join("blackboxus-browser.sock")
            .to_string_lossy()
            .into_owned()
    }
}

/// A paired browser, as stored.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPairing {
    id: String,
    browser: String,
    created_ms: u64,
    key: Zeroizing<String>,
}

/// A paired browser, as listed in Settings.
#[derive(Debug, Clone, Serialize)]
pub struct PairingView {
    /// Pairing ID, base64url.
    pub id: String,
    /// The browser's name.
    pub browser: String,
    /// When it was paired, Unix milliseconds.
    pub created_ms: u64,
}

/// A pairing waiting for the user, shown in the window.
#[derive(Debug, Clone, Serialize)]
pub struct PairingRequest {
    /// The browser's name.
    pub browser: String,
    /// The code the extension shows too.
    pub code: String,
}

struct Pending {
    request: PairingRequest,
    answer: mpsc::Sender<bool>,
}

/// A login submitted on a page, waiting for the user to save it or not
/// (spec section 14.7). Held in memory only.
struct Offer {
    /// Random ID the extension refers to it by.
    id: String,
    /// The pairing that offered it: only the same browser can accept it.
    pairing: String,
    /// The page's origin, saved as the login's website.
    origin: String,
    username: String,
    password: Zeroizing<String>,
    made: Instant,
}

/// The bridge's state, managed by Tauri next to [`AppState`].
#[derive(Default)]
pub struct Bridge {
    enabled: AtomicBool,
    listening: AtomicBool,
    pending: Mutex<Option<Pending>>,
    offers: Mutex<Vec<Offer>>,
    /// Serialises changes to the stored pairings.
    store: Mutex<()>,
}

impl Bridge {
    fn pending(&self) -> MutexGuard<'_, Option<Pending>> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Drops the logins waiting to be saved. They were typed while one
    /// account was in use, and mustn't end up in another's vault.
    pub(crate) fn forget_offers(&self) {
        self.offers().clear();
    }

    /// The save offers still waiting, with expired ones dropped.
    fn offers(&self) -> MutexGuard<'_, Vec<Offer>> {
        let mut offers = self
            .offers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        offers.retain(|o| o.made.elapsed() < OFFER_LIFETIME);
        offers
    }

    /// Turns the bridge on or off. Turning it on registers the host with
    /// the browsers and starts listening; turning it off unregisters it and
    /// forgets every paired browser.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if registering or forgetting fails.
    pub fn set_enabled(&self, app: &AppHandle, enabled: bool) -> Result<(), AppError> {
        if enabled {
            register(app)?;
            self.enabled.store(true, Ordering::SeqCst);
            self.listen(app);
        } else {
            self.enabled.store(false, Ordering::SeqCst);
            unregister(app)?;
            self.forget_all()?;
            if let Some(p) = self.pending().take() {
                let _ = p.answer.send(false);
            }
        }
        Ok(())
    }

    /// Whether the bridge is on.
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    fn listen(&self, app: &AppHandle) {
        if self.listening.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            if listener::run(&app).is_err() {
                // Another copy of the app owns the socket, or it could not
                // be made; try again the next time the bridge is turned on.
                app.state::<Self>().listening.store(false, Ordering::SeqCst);
            }
        });
    }

    /// The pairing waiting for the user, if any.
    pub fn pending_request(&self) -> Option<PairingRequest> {
        self.pending().as_ref().map(|p| p.request.clone())
    }

    /// The user's answer to the waiting pairing.
    pub fn answer(&self, allow: bool) {
        if let Some(p) = self.pending().take() {
            let _ = p.answer.send(allow);
        }
    }

    fn load(&self) -> Vec<StoredPairing> {
        crate::storage::load_browser_pairings()
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    fn save(&self, pairings: &[StoredPairing]) -> Result<(), AppError> {
        let json = Zeroizing::new(serde_json::to_string(pairings).map_err(|_| AppError::Storage)?);
        crate::storage::save_browser_pairings(&json)
    }

    /// The paired browsers.
    pub fn pairings(&self) -> Vec<PairingView> {
        self.load()
            .into_iter()
            .map(|p| PairingView {
                id: p.id,
                browser: p.browser,
                created_ms: p.created_ms,
            })
            .collect()
    }

    /// Forgets one paired browser.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if the change cannot be saved.
    pub fn forget(&self, id: &str) -> Result<(), AppError> {
        let _guard = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut all = self.load();
        all.retain(|p| p.id != id);
        self.save(&all)
    }

    /// Forgets every paired browser.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Storage`] if the change cannot be saved.
    pub fn forget_all(&self) -> Result<(), AppError> {
        let _guard = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::storage::delete_browser_pairings()
    }

    fn key_for(&self, id: &str) -> Option<Zeroizing<[u8; 32]>> {
        let stored = self.load().into_iter().find(|p| p.id == id)?;
        let bytes = Zeroizing::new(wire::unb64(&stored.key, 32)?);
        let mut key = Zeroizing::new([0_u8; 32]);
        key.copy_from_slice(bytes.get(..32)?);
        Some(key)
    }

    fn remember(&self, id: &str, browser: &str, key: &[u8; 32]) -> Result<(), AppError> {
        let _guard = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut all = self.load();
        all.retain(|p| p.id != id);
        all.push(StoredPairing {
            id: id.to_owned(),
            browser: browser.to_owned(),
            created_ms: crate::state::now_ms(),
            key: Zeroizing::new(wire::b64(key)),
        });
        self.save(&all)
    }
}

mod listener {
    use std::io::{BufReader, Write};

    use interprocess::local_socket::prelude::*;
    use interprocess::local_socket::{ListenerOptions, Stream};
    use tauri::{AppHandle, Manager};

    use super::protocol::{MAX_MESSAGE_BYTES, MAX_REPLY_BYTES, read_frame, write_frame};
    use super::{Bridge, socket_name};

    /// Accepts connections from the host until the app exits.
    pub(super) fn run(app: &AppHandle) -> std::io::Result<()> {
        let listener = create()?;
        for conn in listener.incoming().filter_map(Result::ok) {
            let app = app.clone();
            std::thread::spawn(move || serve(&app, conn));
        }
        Ok(())
    }

    #[cfg(windows)]
    fn create() -> std::io::Result<LocalSocketListener> {
        use interprocess::local_socket::GenericNamespaced;
        use interprocess::os::windows::local_socket::ListenerOptionsExt;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        // Only the pipe's owner (this Windows user) and the system may
        // open it. Remote clients are refused by the pipe itself.
        let sddl = widestring::U16CString::from_str("D:P(A;;GA;;;OW)(A;;GA;;;SY)")
            .map_err(|_| std::io::ErrorKind::InvalidInput)?;
        ListenerOptions::new()
            .name(socket_name().to_ns_name::<GenericNamespaced>()?)
            .security_descriptor(SecurityDescriptor::deserialize(&sddl)?)
            .create_sync()
    }

    #[cfg(not(windows))]
    fn create() -> std::io::Result<LocalSocketListener> {
        use interprocess::local_socket::GenericFilePath;
        use std::os::unix::fs::PermissionsExt;
        let path = socket_name();
        let listener = ListenerOptions::new()
            .name(path.as_str().to_fs_name::<GenericFilePath>()?)
            .try_overwrite(true)
            .create_sync()?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    type LocalSocketListener = interprocess::local_socket::Listener;

    fn serve(app: &AppHandle, conn: Stream) {
        let mut reader = BufReader::new(&conn);
        let mut writer = &conn;
        let bridge = app.state::<Bridge>();
        while let Ok(Some(frame)) = read_frame(&mut reader, MAX_MESSAGE_BYTES) {
            let mut send = |message: &super::Outgoing| {
                serde_json::to_vec(message)
                    .ok()
                    .is_some_and(|bytes| write_frame(&mut writer, &bytes, MAX_REPLY_BYTES).is_ok())
            };
            if !super::handle(app, &bridge, &frame, &mut send) {
                break;
            }
        }
        let _ = writer.flush();
    }
}

/// Handles one message, sending the answers with `send`. Returns `false`
/// to close the connection.
fn handle(
    app: &AppHandle,
    bridge: &Bridge,
    frame: &[u8],
    send: &mut dyn FnMut(&Outgoing) -> bool,
) -> bool {
    if !bridge.enabled() {
        send(&Outgoing::Error { code: "disabled" });
        return false;
    }
    let Ok(message) = serde_json::from_slice::<Incoming>(frame) else {
        send(&Outgoing::Error { code: "malformed" });
        return false;
    };
    match message {
        Incoming::Pair { id, key, browser } => pair(app, bridge, &id, &key, &browser, send),
        Incoming::Req { id, n, c } => {
            let reply = request(app, bridge, &id, &n, &c);
            send(&reply)
        }
    }
}

fn pair(
    app: &AppHandle,
    bridge: &Bridge,
    id: &str,
    key: &str,
    browser: &str,
    send: &mut dyn FnMut(&Outgoing) -> bool,
) -> bool {
    let browser: String = browser
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    let (Some(id_bytes), Some(key_bytes)) = (wire::unb64(id, 16), wire::unb64(key, 65)) else {
        send(&Outgoing::Error { code: "malformed" });
        return false;
    };
    let Ok(pairing) = protocol::pair(&id_bytes, &key_bytes) else {
        send(&Outgoing::Error { code: "malformed" });
        return false;
    };
    let (answer, decision) = mpsc::channel();
    {
        let mut pending = bridge.pending();
        if pending.is_some() {
            drop(pending);
            send(&Outgoing::Error { code: "busy" });
            return false;
        }
        *pending = Some(Pending {
            request: PairingRequest {
                browser: browser.clone(),
                code: pairing.code.clone(),
            },
            answer,
        });
    }
    if !send(&Outgoing::Pair {
        key: wire::b64(&pairing.app_key),
    }) {
        bridge.pending().take();
        return false;
    }
    // Ask the user in the window, bringing it forward.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit("browser-pairing", bridge.pending_request());
    let allowed = decision.recv_timeout(PAIRING_TIMEOUT).unwrap_or(false);
    bridge.pending().take();
    let _ = app.emit("browser-pairing", None::<PairingRequest>);
    if allowed && bridge.remember(id, &browser, &pairing.key).is_ok() {
        send(&Outgoing::Paired)
    } else {
        send(&Outgoing::Error { code: "denied" });
        false
    }
}

fn request(app: &AppHandle, bridge: &Bridge, id: &str, n: &str, c: &str) -> Outgoing {
    let Some(key) = bridge.key_for(id) else {
        return Outgoing::Error { code: "unpaired" };
    };
    let Some(id_bytes) = wire::unb64(id, 16) else {
        return Outgoing::Error { code: "malformed" };
    };
    let (Some(nonce), Some(sealed)) = (
        wire::unb64(n, 12),
        wire::unb64(c, protocol::MAX_MESSAGE_BYTES),
    ) else {
        return Outgoing::Error { code: "malformed" };
    };
    let Ok(plain) = protocol::open(&key, &id_bytes, Direction::Request, &nonce, &sealed) else {
        return Outgoing::Error { code: "unpaired" };
    };
    let answer = match serde_json::from_slice::<Request>(&plain) {
        Ok(r) => answer(&app.state::<AppState>(), bridge, id, &r),
        Err(_) => json!({ "error": "malformed" }),
    };
    if answer.get("saved").and_then(serde_json::Value::as_bool) == Some(true) {
        // The window shows the new or changed login.
        let _ = app.emit("browser-saved", ());
    }
    let Ok(bytes) = serde_json::to_vec(&answer).map(Zeroizing::new) else {
        return Outgoing::Error { code: "malformed" };
    };
    match protocol::seal(&key, &id_bytes, Direction::Response, &bytes) {
        Ok((n, c)) => Outgoing::Res {
            n: wire::b64(&n),
            c: wire::b64(&c),
        },
        Err(_) => Outgoing::Error { code: "malformed" },
    }
}

fn first(item: &vault_core::Item, kind: FieldKind) -> Option<&str> {
    item.fields
        .iter()
        .find(|f| f.kind == kind && !f.value.is_empty())
        .map(|f| f.value.as_str())
}

/// Answers a request with what the vaults hold. Nothing is answered while
/// locked. `pairing` is the ID of the browser asking.
fn answer(
    state: &AppState,
    bridge: &Bridge,
    pairing: &str,
    request: &Request,
) -> serde_json::Value {
    let status = state.status();
    if status.locked || status.account.is_none() {
        // Nothing submitted before locking outlives it.
        bridge.offers().clear();
    }
    match request {
        Request::Status => json!({
            "unlocked": status.account.is_some() && !status.locked,
            "account": status.account.is_some(),
        }),
        Request::Logins { url } => state
            .read_session(|s| {
                let mut logins = Vec::new();
                for vault in s.vaults.summaries(&s.unlocked) {
                    let Some(id) =
                        wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes)
                    else {
                        continue;
                    };
                    for (item_id, item) in s.vaults.items(&id).unwrap_or_default() {
                        if !login_matches(&item, url) {
                            continue;
                        }
                        logins.push(json!({
                            "vault": vault.id,
                            "vault_name": vault.name,
                            "item": wire::b64(item_id.as_bytes()),
                            "title": first(&item, FieldKind::Title).unwrap_or(""),
                            "username": first(&item, FieldKind::Username).unwrap_or(""),
                        }));
                    }
                }
                logins.sort_by_cached_key(|l| l["title"].as_str().unwrap_or("").to_lowercase());
                logins.truncate(MAX_LOGINS);
                // Nothing saved for this page: say if it looks like a site
                // that has logins, which is how fake sign-in pages work.
                let lookalike = if logins.is_empty() {
                    look_alike(s, url)
                } else {
                    None
                };
                Ok(json!({ "logins": logins, "lookalike": lookalike }))
            })
            .unwrap_or_else(|_| json!({ "error": "locked" })),
        Request::Fill {
            url,
            vault,
            item,
            top,
        } => {
            // A frame is filled only inside a page of its own site.
            if top
                .as_deref()
                .is_some_and(|top| !matching::same_site(url, top))
            {
                return json!({ "error": "no_match" });
            }
            let (Some(vault), Some(item_id)) = (
                wire::unb64_array(vault).map(vault_core::VaultId::from_bytes),
                wire::unb64_array(item).map(vault_core::ItemId::from_bytes),
            ) else {
                return json!({ "error": "not_found" });
            };
            let Some(origin) = matching::fillable_origin(url) else {
                return json!({ "error": "no_match" });
            };
            state
                .read_session(|s| {
                    let Ok(found) = s.vaults.item(&vault, &item_id) else {
                        return Ok(json!({ "error": "not_found" }));
                    };
                    // Checked again here: the extension's word is not enough.
                    if !login_matches(&found, url) {
                        return Ok(json!({ "error": "no_match" }));
                    }
                    if let Ok(mut recent) = state.recent_fill.lock() {
                        *recent = Some(app_core::passkey::RecentFill {
                            vault,
                            item: item_id,
                            at_ms: crate::state::now_ms(),
                        });
                    }
                    let totp = first(&found, FieldKind::TotpSecret)
                        .and_then(|secret| crate::totp::Totp::parse(secret).ok())
                        .and_then(|t| t.code_at(crate::state::now_ms() / 1000).ok())
                        .map(|c| c.code.to_string());
                    Ok(json!({
                        "origin": origin,
                        "username": first(&found, FieldKind::Username).unwrap_or(""),
                        "password": first(&found, FieldKind::Password).unwrap_or(""),
                        "totp": totp,
                    }))
                })
                .unwrap_or_else(|_| json!({ "error": "locked" }))
        }
        Request::NewPassword { url, field } => {
            // Only while open, so the login it is for can be saved after.
            if status.locked || status.account.is_none() {
                return json!({ "error": "locked" });
            }
            let Some(origin) = matching::fillable_origin(url) else {
                return json!({ "error": "no_match" });
            };
            app_core::generator::for_site(url, field).map_or_else(
                |_| json!({ "error": "failed" }),
                |made| json!({ "origin": origin, "password": made.password.as_str() }),
            )
        }
        Request::CopyCode { url, vault, item } => copy_code(state, url, vault, item),
        Request::Cards => app_core::autofill::answer(state, &Ask::Cards),
        Request::Addresses => app_core::autofill::answer(state, &Ask::Addresses),
        Request::FillCard {
            url,
            frames,
            agreed,
            vault,
            item,
        } => {
            // A card number goes only to a secure page and secure frames.
            if core::iter::once(url)
                .chain(frames)
                .any(|u| !u.starts_with("https://") || matching::fillable_origin(u).is_none())
            {
                return json!({ "error": "insecure" });
            }
            let others = other_sites(url, frames, agreed);
            if !others.is_empty() {
                return json!({ "error": "other_sites", "sites": others });
            }
            app_core::autofill::answer(
                state,
                &Ask::FillCard {
                    vault: vault.clone(),
                    item: item.clone(),
                },
            )
        }
        Request::FillAddress {
            url,
            frames,
            agreed,
            vault,
            item,
        } => {
            let others = other_sites(url, frames, agreed);
            if !others.is_empty() {
                return json!({ "error": "other_sites", "sites": others });
            }
            app_core::autofill::answer(
                state,
                &Ask::FillAddress {
                    vault: vault.clone(),
                    item: item.clone(),
                },
            )
        }
        Request::PasskeyList { origin, request } => match caller(origin) {
            Some(caller) => app_core::autofill::answer(
                state,
                &Ask::PasskeyList {
                    request: request.clone(),
                    caller,
                },
            ),
            None => json!({ "error": "insecure" }),
        },
        Request::PasskeyVaults { origin, username } => match caller(origin) {
            Some(_) => vaults_for(state, origin, username),
            None => json!({ "error": "insecure" }),
        },
        Request::PasskeyCreate {
            origin,
            request,
            vault,
        } => match caller(origin) {
            Some(caller) => app_core::autofill::answer(
                state,
                &Ask::PasskeyCreate {
                    request: request.clone(),
                    caller,
                    client_data_hash: None,
                    vault: vault.clone(),
                },
            ),
            None => json!({ "error": "insecure" }),
        },
        // The app's own word on what was filled, and that the login has no
        // passkey yet; the extension's isn't enough.
        Request::PasskeyUpgrade { origin, request } => match caller(origin) {
            Some(caller) => app_core::autofill::answer(
                state,
                &Ask::PasskeyUpgrade {
                    request: request.clone(),
                    caller,
                    client_data_hash: None,
                    check: false,
                },
            ),
            None => json!({ "error": "insecure" }),
        },
        Request::PasskeyGet {
            origin,
            request,
            vault,
            item,
        } => match caller(origin) {
            Some(caller) => app_core::autofill::answer(
                state,
                &Ask::PasskeyGet {
                    request: request.clone(),
                    caller,
                    client_data_hash: None,
                    vault: vault.clone(),
                    item: item.clone(),
                },
            ),
            None => json!({ "error": "insecure" }),
        },
        Request::OfferSave {
            url,
            username,
            password,
        } => offer_save(state, bridge, pairing, url, username, &password.0),
        Request::Save { offer, vault } => {
            answer_offer(state, bridge, pairing, offer, Some(vault.as_deref()))
        }
        Request::Discard { offer } => answer_offer(state, bridge, pairing, offer, None),
    }
}

/// The origins among `frames` that are not the site of the page `url` and
/// that the user has not agreed to. A shop's card form is often a payment
/// company's frame, but so could an advert's be: nothing is handed over
/// until the user has seen whose they are.
fn other_sites(url: &str, frames: &[String], agreed: &[String]) -> Vec<String> {
    let mut others: Vec<String> = frames
        .iter()
        .filter(|frame| !matching::same_site(frame, url))
        .map(|frame| matching::fillable_origin(frame).unwrap_or_else(|| "null".into()))
        .filter(|origin| origin == "null" || !agreed.contains(origin))
        .collect();
    others.sort();
    others.dedup();
    others
}

/// The saved site `page` pretends to be, if any (spec 14.5).
fn look_alike(s: &app_core::state::Session, page: &str) -> Option<String> {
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

/// The page asking for a passkey, from the origin the extension read off
/// the browser's own record of the frame (never from the page). Secure
/// pages only, with a plain host name: no path, user or query.
fn caller(origin: &str) -> Option<app_core::passkey::Caller> {
    let host = origin.strip_prefix("https://")?;
    let plain = !host.is_empty()
        && host.len() <= 260
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
    plain.then(|| app_core::passkey::Caller {
        origin: origin.to_ascii_lowercase(),
        package: None,
        fingerprint: None,
    })
}

/// Copies a login's current one-time code, if it is saved for `url`.
fn copy_code(state: &AppState, url: &str, vault: &str, item: &str) -> serde_json::Value {
    let (Some(vault), Some(item_id)) = (
        wire::unb64_array(vault).map(vault_core::VaultId::from_bytes),
        wire::unb64_array(item).map(vault_core::ItemId::from_bytes),
    ) else {
        return json!({ "error": "not_found" });
    };
    let code = state.read_session(|s| {
        let Ok(found) = s.vaults.item(&vault, &item_id) else {
            return Ok(Err("no_match"));
        };
        // Checked here too: the extension's word is not enough.
        if !login_matches(&found, url) {
            return Ok(Err("no_match"));
        }
        Ok(first(&found, FieldKind::TotpSecret)
            .and_then(|secret| crate::totp::Totp::parse(secret).ok())
            .and_then(|t| t.code_at(crate::state::now_ms() / 1000).ok())
            .map(|c| Zeroizing::new(c.code.to_string()))
            .ok_or("no_code"))
    });
    match code {
        Ok(Ok(code)) => match app_core::api::copy_text(state, code) {
            Ok(()) => json!({ "copied": true }),
            Err(_) => json!({ "error": "failed" }),
        },
        Ok(Err(why)) => json!({ "error": why }),
        Err(_) => json!({ "error": "locked" }),
    }
}

/// Keeps a submitted login as an offer, unless it is already saved.
fn offer_save(
    state: &AppState,
    bridge: &Bridge,
    pairing: &str,
    url: &str,
    username: &str,
    password: &str,
) -> serde_json::Value {
    if password.is_empty()
        || password.chars().count() > MAX_SECRET_CHARS
        || username.chars().count() > MAX_SECRET_CHARS
    {
        return json!({ "error": "invalid" });
    }
    let Some(origin) = matching::fillable_origin(url) else {
        return json!({ "error": "no_match" });
    };
    let username = username.trim();
    let update = match app_core::autofill::saved_login(state, username, password, &origin) {
        Ok(app_core::autofill::Saved::Same) => return json!({ "offer": null }),
        Ok(app_core::autofill::Saved::Nothing) => false,
        Ok(app_core::autofill::Saved::Different(_)) => true,
        Err(AppError::Locked) => return json!({ "error": "locked" }),
        Err(_) => return json!({ "error": "failed" }),
    };
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return json!({ "error": "failed" });
    }
    let id = wire::b64(&bytes);
    let mut offers = bridge.offers();
    // A new submission from the same page and username replaces the last.
    offers.retain(|o| !(o.pairing == pairing && o.origin == origin && o.username == username));
    if offers.len() >= MAX_OFFERS {
        offers.remove(0);
    }
    offers.push(Offer {
        id: id.clone(),
        pairing: pairing.to_owned(),
        origin: origin.clone(),
        username: username.to_owned(),
        password: Zeroizing::new(password.to_owned()),
        made: Instant::now(),
    });
    // An update goes where the login is; for a new one, where it could go.
    let to = if update {
        json!({})
    } else {
        vaults_for(state, &origin, username)
    };
    json!({
        "offer": id,
        "update": update,
        "site": site_name(&origin),
        "username": username,
        "vaults": to.get("vaults"),
        "chosen": to.get("chosen"),
    })
}

/// A site's name for a new login's title: its host without `www.`.
fn site_name(origin: &str) -> String {
    let host = url::Url::parse(origin)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(&host).to_owned()
}

/// The vaults to choose from for something new on `origin`.
fn vaults_for(state: &AppState, origin: &str, username: &str) -> serde_json::Value {
    app_core::autofill::answer(
        state,
        &Ask::SaveTo {
            title: String::new(),
            username: username.to_owned(),
            page: Some(origin.to_owned()),
            app: None,
        },
    )
}

/// Saves an offer the same browser made, in the vault chosen if there is
/// one, or forgets it if `keep` is `None`.
fn answer_offer(
    state: &AppState,
    bridge: &Bridge,
    pairing: &str,
    offer: &str,
    keep: Option<Option<&str>>,
) -> serde_json::Value {
    let taken = {
        let mut offers = bridge.offers();
        let found = offers
            .iter()
            .position(|o| o.id == offer && o.pairing == pairing);
        found.map(|i| offers.remove(i))
    };
    let Some(offer) = taken else {
        return json!({ "error": "expired" });
    };
    let Some(vault) = keep else {
        return json!({ "discarded": true });
    };
    app_core::autofill::save(
        state,
        &site_name(&offer.origin),
        &offer.username,
        &offer.password,
        Some(&offer.origin),
        None,
        vault,
    )
}

/// Whether a login has an address that matches the page.
fn login_matches(item: &vault_core::Item, page: &str) -> bool {
    item.item_type == ItemType::Login
        && item.is_active()
        && item
            .fields
            .iter()
            .filter(|f| f.kind == FieldKind::Url)
            .any(|f| matching::matches(&f.value, page))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Https, ORIGIN};
    use crate::storage::{AccountRecord, Storage};

    #[test]
    fn new_logins_are_named_after_the_site() {
        assert_eq!(site_name("https://www.example.com"), "example.com");
        assert_eq!(
            site_name("https://accounts.example.com:8443"),
            "accounts.example.com"
        );
        assert_eq!(site_name("not a url"), "");
    }

    /// Device unlock isn't used here; any implementation will do.
    #[cfg(windows)]
    fn hello_keys() -> Box<dyn crate::hello::HelloKeys> {
        crate::hello::provider()
    }
    #[cfg(not(windows))]
    fn hello_keys() -> Box<dyn crate::hello::HelloKeys> {
        Box::new(app_core::hello::FakeHello::default())
    }

    fn ask(state: &AppState, bridge: &Bridge, pairing: &str, json: &str) -> serde_json::Value {
        let request: Request = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"));
        answer(state, bridge, pairing, &request)
    }

    /// Every way a save offer can go, against a running server, with real
    /// encrypted vaults: offered, saved, offered again as an update that
    /// keeps the old password, declined, expired and refused to another
    /// browser.
    #[test]
    #[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
    fn save_offers_against_the_server() -> Result<(), AppError> {
        let nonce = crate::state::now_ms();
        let email = format!("offers-{nonce}@example.com");
        let dir = std::env::temp_dir().join(format!("blackboxus-offers-{nonce}"));
        let transport = Https::new();
        let server = vault_core::ServerIdentity::new(ORIGIN)?;
        let (unlocked, _, _, _) = app_core::flows::create_account(
            &transport,
            &server,
            &email,
            "correct horse battery staple 42",
        )?;
        let identity = vault_core::ClientIdentity::new(&email)?;
        let record = AccountRecord::new(&identity, unlocked.session.account_id(), ORIGIN);
        let state = AppState::new(
            Storage::new(dir.clone()),
            transport,
            crate::device_unlock::DeviceUnlock::new(dir.join("hello"), hello_keys()),
        );
        state.set_account(record, unlocked)?;
        state.with_session(|s| s.vaults.sync(&state.transport, &s.unlocked))?;
        let bridge = Bridge::default();
        let logins = |url: &str| {
            ask(
                &state,
                &bridge,
                "p1",
                &format!(r#"{{"op":"logins","url":"{url}"}}"#),
            )
        };

        // A login submitted on a page: offered, not saved yet.
        let offer = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://www.example.com/login?next=/x","username":" alex ","password":"first-pw"}"#,
        );
        assert_eq!(offer["update"], false, "{offer}");
        assert_eq!(offer["site"], "example.com");
        assert_eq!(offer["username"], "alex");
        let id = offer["offer"].as_str().unwrap_or_default().to_owned();
        assert_eq!(
            logins("https://example.com")["logins"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );

        // Another browser can't accept it.
        let other = ask(
            &state,
            &bridge,
            "p2",
            &format!(r#"{{"op":"save","offer":"{id}"}}"#),
        );
        assert_eq!(other["error"], "expired");

        // Saved: a login for the site, with only the origin as its address.
        let saved = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"save","offer":"{id}"}}"#),
        );
        assert_eq!(saved["saved"], true, "{saved}");
        assert_eq!(saved["updated"], false);
        let listed = logins("https://example.com/");
        let login = &listed["logins"][0];
        assert_eq!(login["title"], "example.com");
        assert_eq!(login["username"], "alex");
        let filled = ask(
            &state,
            &bridge,
            "p1",
            &format!(
                r#"{{"op":"fill","url":"https://example.com/","vault":"{}","item":"{}"}}"#,
                login["vault"].as_str().unwrap_or_default(),
                login["item"].as_str().unwrap_or_default()
            ),
        );
        assert_eq!(filled["password"], "first-pw");
        let fill_in = |url: &str, top: &str| {
            ask(
                &state,
                &bridge,
                "p1",
                &format!(
                    r#"{{"op":"fill","url":"{url}","top":"{top}","vault":"{}","item":"{}"}}"#,
                    login["vault"].as_str().unwrap_or_default(),
                    login["item"].as_str().unwrap_or_default()
                ),
            )
        };
        // A sign-in frame of the same site is filled; the same frame put
        // in another site's page is not.
        assert_eq!(
            fill_in(
                "https://login.example.com/frame",
                "https://www.example.com/"
            )["password"],
            "first-pw"
        );
        assert_eq!(
            fill_in(
                "https://login.example.com/frame",
                "https://evil.example.net/"
            )["error"],
            "no_match"
        );
        // No code saved, so none is copied; and not for another site.
        let copy = |url: &str| {
            ask(
                &state,
                &bridge,
                "p1",
                &format!(
                    r#"{{"op":"copy_code","url":"{url}","vault":"{}","item":"{}"}}"#,
                    login["vault"].as_str().unwrap_or_default(),
                    login["item"].as_str().unwrap_or_default()
                ),
            )
        };
        assert_eq!(copy("https://example.com/")["error"], "no_code");
        assert_eq!(copy("https://example.org/")["error"], "no_match");
        // A page that looks like the saved site is named as such.
        assert_eq!(logins("https://examp1e.com/")["lookalike"], "example.com");
        assert_eq!(
            logins("https://example.com/")["lookalike"],
            serde_json::Value::Null
        );
        // No cards or addresses saved yet; a card is never filled into an
        // http page, whatever the item.
        // A new password fits the page's field, for the page's own origin.
        let made = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"new_password","url":"https://example.com/join?x=1","field":{"rules":null,"min":null,"max":12}}"#,
        );
        assert_eq!(made["origin"], "https://example.com");
        assert_eq!(made["password"].as_str().map(str::len), Some(12));
        let none = ask(&state, &bridge, "p1", r#"{"op":"cards"}"#);
        assert_eq!(none["cards"].as_array().map(Vec::len), Some(0), "{none}");
        let none = ask(&state, &bridge, "p1", r#"{"op":"addresses"}"#);
        assert_eq!(
            none["addresses"].as_array().map(Vec::len),
            Some(0),
            "{none}"
        );
        let card_on = |url: &str| {
            ask(
                &state,
                &bridge,
                "p1",
                &format!(
                    r#"{{"op":"fill_card","url":"{url}","frames":["{url}"],"vault":"{}","item":"{}"}}"#,
                    login["vault"].as_str().unwrap_or_default(),
                    login["item"].as_str().unwrap_or_default()
                ),
            )
        };
        assert_eq!(card_on("http://shop.example.com/")["error"], "insecure");
        // A login is not a card.
        assert_eq!(card_on("https://shop.example.com/")["error"], "not_found");
        // A payment company's frame is named first, and filled only once
        // agreed to; an insecure one never is.
        let card_in = |frame: &str, agreed: &str| {
            ask(
                &state,
                &bridge,
                "p1",
                &format!(
                    r#"{{"op":"fill_card","url":"https://shop.example.com/","frames":["https://pay.example.com/x","{frame}"],"agreed":[{agreed}],"vault":"{}","item":"{}"}}"#,
                    login["vault"].as_str().unwrap_or_default(),
                    login["item"].as_str().unwrap_or_default()
                ),
            )
        };
        let asked = card_in("https://pay.example.net/form?x=1", "");
        assert_eq!(asked["error"], "other_sites");
        assert_eq!(
            asked["sites"],
            serde_json::json!(["https://pay.example.net"])
        );
        assert_eq!(
            card_in(
                "https://pay.example.net/form",
                r#""https://ads.example.org""#
            )["error"],
            "other_sites"
        );
        assert_eq!(
            card_in(
                "https://pay.example.net/form",
                r#""https://pay.example.net""#
            )["error"],
            "not_found"
        );
        assert_eq!(
            card_in("http://pay.example.net/form", r#""http://pay.example.net""#)["error"],
            "insecure"
        );
        // An offer is used once.
        let again = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"save","offer":"{id}"}}"#),
        );
        assert_eq!(again["error"], "expired");

        // The same password again: nothing to offer.
        let same = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://example.com/","username":"alex","password":"first-pw"}"#,
        );
        assert!(same["offer"].is_null(), "{same}");

        // A new password: offered as an update, and the old one is kept.
        let update = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://example.com/","username":"alex","password":"second-pw"}"#,
        );
        assert_eq!(update["update"], true, "{update}");
        let id = update["offer"].as_str().unwrap_or_default().to_owned();
        let saved = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"save","offer":"{id}"}}"#),
        );
        assert_eq!(saved["updated"], true, "{saved}");
        let (vault, item) = (
            wire::unb64_array(login["vault"].as_str().unwrap_or_default())
                .map(vault_core::VaultId::from_bytes),
            wire::unb64_array(login["item"].as_str().unwrap_or_default())
                .map(vault_core::ItemId::from_bytes),
        );
        let (Some(vault), Some(item)) = (vault, item) else {
            panic!("bad ids");
        };
        let stored = state.read_session(|s| s.vaults.item(&vault, &item))?;
        assert_eq!(
            app_core::autofill::first(&stored, FieldKind::Password),
            Some("second-pw")
        );
        assert_eq!(
            stored.password_history().first().map(|(_, p)| *p),
            Some("first-pw")
        );

        // Declined: forgotten, nothing saved.
        let declined = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://shop.example.org/","username":"sam","password":"pw3"}"#,
        );
        let id = declined["offer"].as_str().unwrap_or_default().to_owned();
        let gone = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"discard","offer":"{id}"}}"#),
        );
        assert_eq!(gone["discarded"], true);
        assert_eq!(
            logins("https://shop.example.org")["logins"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );

        // With another vault: both are listed, and it's saved where it was
        // asked to be. One that isn't theirs is refused.
        let work = app_core::api::create_vault(&state, "Work".into())?;
        let work = json!(work)["id"].as_str().unwrap_or_default().to_owned();
        state.with_session(|s| s.vaults.sync(&state.transport, &s.unlocked))?;
        let offered = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://jira.example.org/","username":"sam","password":"pw5"}"#,
        );
        assert_eq!(offered["vaults"].as_array().map(Vec::len), Some(2));
        assert_eq!(offered["chosen"], login["vault"], "{offered}");
        let id = offered["offer"].as_str().unwrap_or_default().to_owned();
        let saved = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"save","offer":"{id}","vault":"{work}"}}"#),
        );
        assert_eq!(saved["vault_name"], "Work", "{saved}");
        // A passkey for that account starts where its login is.
        let to = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"passkey_vaults","origin":"https://jira.example.org","username":"sam"}"#,
        );
        assert_eq!(to["chosen"], work.as_str(), "{to}");
        let insecure = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"passkey_vaults","origin":"http://jira.example.org","username":"sam"}"#,
        );
        assert_eq!(insecure["error"], "insecure");

        // Pages that aren't web pages, and empty passwords, are refused.
        let refused = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"file:///x","username":"a","password":"b"}"#,
        );
        assert_eq!(refused["error"], "no_match");
        let empty = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://a.example","username":"a","password":""}"#,
        );
        assert_eq!(empty["error"], "invalid");

        // Locking forgets every waiting offer.
        let pending = ask(
            &state,
            &bridge,
            "p1",
            r#"{"op":"offer_save","url":"https://b.example.net/","username":"b","password":"pw4"}"#,
        );
        let id = pending["offer"].as_str().unwrap_or_default().to_owned();
        state.lock();
        assert_eq!(
            ask(&state, &bridge, "p1", r#"{"op":"status"}"#)["unlocked"],
            false
        );
        assert!(bridge.offers().is_empty());
        let after = ask(
            &state,
            &bridge,
            "p1",
            &format!(r#"{{"op":"save","offer":"{id}"}}"#),
        );
        assert_eq!(after["error"], "expired");

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    #[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
    fn passkeys_for_pages_against_the_server() -> Result<(), AppError> {
        let nonce = crate::state::now_ms();
        let email = format!("pagekeys-{nonce}@example.com");
        let dir = std::env::temp_dir().join(format!("blackboxus-pagekeys-{nonce}"));
        let transport = Https::new();
        let server = vault_core::ServerIdentity::new(ORIGIN)?;
        let (unlocked, _, _, _) = app_core::flows::create_account(
            &transport,
            &server,
            &email,
            "correct horse battery staple 42",
        )?;
        let identity = vault_core::ClientIdentity::new(&email)?;
        let record = AccountRecord::new(&identity, unlocked.session.account_id(), ORIGIN);
        let state = AppState::new(
            Storage::new(dir.clone()),
            transport,
            crate::device_unlock::DeviceUnlock::new(dir.join("hello"), hello_keys()),
        );
        state.set_account(record, unlocked)?;
        state.with_session(|s| s.vaults.sync(&state.transport, &s.unlocked))?;
        let bridge = Bridge::default();
        let op = |body: serde_json::Value| ask(&state, &bridge, "p1", &body.to_string());
        let origin = "https://login.example.com";
        let create = serde_json::json!({
            "rp": { "id": "example.com", "name": "Example" },
            "user": { "id": "dXNlci0x", "name": "maya@example.com", "displayName": "Maya" },
            "challenge": "Y2hhbGxlbmdlLWNyZWF0ZQ",
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
            "excludeCredentials": [],
        })
        .to_string();

        // Made for the page that asked, with the client data the app built
        // for that page's origin.
        let made =
            op(serde_json::json!({ "op": "passkey_create", "origin": origin, "request": create }));
        let response: serde_json::Value =
            serde_json::from_str(made["response"].as_str().unwrap_or("null")).unwrap_or_default();
        let client: serde_json::Value = serde_json::from_slice(
            &wire::unb64(
                response["response"]["clientDataJSON"]
                    .as_str()
                    .unwrap_or(""),
                4096,
            )
            .unwrap_or_default(),
        )
        .unwrap_or_default();
        assert_eq!(client["origin"], origin, "{made}");
        assert_eq!(client["type"], "webauthn.create");
        assert_eq!(client["challenge"], "Y2hhbGxlbmdlLWNyZWF0ZQ");
        let credential = response["id"].as_str().unwrap_or_default().to_owned();

        // Another site, or a page that isn't secure, gets nothing.
        let elsewhere = op(
            serde_json::json!({ "op": "passkey_create", "origin": "https://example.net", "request": create }),
        );
        assert_eq!(elsewhere["error"], "no_match");
        let plain = op(
            serde_json::json!({ "op": "passkey_create", "origin": "http://login.example.com", "request": create }),
        );
        assert_eq!(plain["error"], "insecure");
        let tricky = op(
            serde_json::json!({ "op": "passkey_list", "origin": "https://evil.net/@example.com", "request": "{}" }),
        );
        assert_eq!(tricky["error"], "insecure");
        // The site asked not to make a second one for this account.
        let again = serde_json::json!({
            "rp": { "id": "example.com" },
            "user": { "id": "dXNlci0x", "name": "maya@example.com" },
            "challenge": "AA",
            "excludeCredentials": [{ "type": "public-key", "id": credential }],
        })
        .to_string();
        assert_eq!(
            op(serde_json::json!({ "op": "passkey_create", "origin": origin, "request": again }))["error"],
            "exists"
        );

        // Asked for silently: nothing was filled, so no.
        assert_eq!(
            op(serde_json::json!({ "op": "passkey_upgrade", "origin": origin, "request": create }))
                ["error"],
            "not_recent"
        );
        // Right after that login was filled, but it has a passkey: still
        // no, and no second login is made for one.
        let logins = op(serde_json::json!({ "op": "logins", "url": origin }));
        let login = &logins["logins"][0];
        let filled = op(serde_json::json!({
            "op": "fill", "url": origin, "vault": login["vault"], "item": login["item"],
        }));
        assert_eq!(filled["username"], "maya@example.com", "{logins} {filled}");
        assert_eq!(
            op(serde_json::json!({ "op": "passkey_upgrade", "origin": origin, "request": create }))
                ["error"],
            "no_match"
        );
        assert_eq!(
            op(serde_json::json!({ "op": "logins", "url": origin }))["logins"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );

        // Signing in: listed for the site, then signed for the page.
        let get = serde_json::json!({ "rpId": "example.com", "challenge": "Y2hhbGxlbmdlLWdldA", "allowCredentials": [] })
            .to_string();
        let listed =
            op(serde_json::json!({ "op": "passkey_list", "origin": origin, "request": get }));
        let passkey = &listed["passkeys"][0];
        assert_eq!(passkey["user_name"], "maya@example.com", "{listed}");
        assert_eq!(
            op(
                serde_json::json!({ "op": "passkey_list", "origin": "https://example.org", "request": get })
            )["error"],
            "no_match"
        );
        let signed = op(serde_json::json!({
            "op": "passkey_get", "origin": origin, "request": get,
            "vault": passkey["vault"], "item": passkey["item"],
        }));
        assert!(signed["response"].is_string(), "{signed}");

        // For checking with a WebAuthn library, when asked.
        if let Ok(path) = std::env::var("BLACKBOXUS_PASSKEY_DUMP") {
            let dump = serde_json::json!({
                "origin": origin, "rpId": "example.com",
                "create": create, "made": made["response"],
                "get": get, "signed": signed["response"],
            });
            let _ = std::fs::write(path, dump.to_string());
        }
        state.lock();
        assert_eq!(
            op(serde_json::json!({ "op": "passkey_list", "origin": origin, "request": get }))["error"],
            "locked"
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn offers_expire_and_are_capped() {
        let bridge = Bridge::default();
        {
            let mut offers = bridge.offers();
            for i in 0..3 {
                offers.push(Offer {
                    id: format!("o{i}"),
                    pairing: "p".into(),
                    origin: "https://a.example".into(),
                    username: String::new(),
                    password: Zeroizing::new("pw".into()),
                    made: Instant::now()
                        .checked_sub(if i == 0 {
                            OFFER_LIFETIME
                        } else {
                            Duration::ZERO
                        })
                        .unwrap_or_else(Instant::now),
                });
            }
        }
        // The expired one is gone the next time offers are read.
        let ids: Vec<String> = bridge.offers().iter().map(|o| o.id.clone()).collect();
        assert_eq!(ids, ["o1", "o2"]);
    }
}
