//! The commands the window can call. Each is also listed in `build.rs`
//! and allowed in `capabilities/main.json`; anything else is refused.
//!
//! Most run a function of the shared `app_core::api` on a worker thread;
//! the rest need the desktop itself: file dialogs, the browser, the
//! browser extension bridge.
//!
//! Secrets arrive as [`Zeroizing`] strings, so the Rust copy is wiped as
//! soon as a command returns.

use app_core::api::{
    self, Created, DeviceView, ExportDone, ExportFile, ExportRequest, ImportChosen, KitView,
    LinkMade, LinkView, NewVault, SITE_PAGES, Synced, item_id, read_capped, vault_id,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::generator::{Generated, Options};
use crate::items::{ItemInput, ItemSummary, ItemView};
use crate::state::{AppState, AppStatus};
use crate::strength::Rating;
use crate::vaults::{Keep, LookedUp, MemberView, PendingView, VaultSummary};

/// Runs `job` on a worker thread with the app state, so slow key
/// derivation does not freeze the window.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    job: impl FnOnce(&AppState) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _busy = state.begin()?;
        job(&state)
    })
    .await
    .map_err(|_| AppError::Internal)?
}

/// The name of a file chosen to attach, and the file opened to read.
fn open_chosen_attachment(
    chosen: tauri_plugin_dialog::FilePath,
) -> Result<(String, std::fs::File), AppError> {
    let path = chosen.into_path().map_err(|_| AppError::Storage)?;
    let file = std::fs::File::open(&path).map_err(|_| AppError::Storage)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((name, file))
}

fn write_chosen(chosen: tauri_plugin_dialog::FilePath, bytes: &[u8]) -> Result<(), AppError> {
    let path = chosen.into_path().map_err(|_| AppError::Storage)?;
    std::fs::write(path, bytes).map_err(|_| AppError::Storage)
}

fn read_export(chosen: tauri_plugin_dialog::FilePath) -> Result<Option<ExportFile>, AppError> {
    let Ok(path) = chosen.into_path() else {
        return Ok(None);
    };
    let file = std::fs::File::open(&path).map_err(|_| AppError::ImportUnreadable)?;
    let bytes = read_capped(file)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Some(ExportFile {
        name,
        bytes,
        path: Some(path),
    }))
}

fn app_bridge_forget(app: &AppHandle) -> Result<(), AppError> {
    app.state::<crate::browser::Bridge>().forget_all()
}

/// The browser bridge, for Settings.
#[derive(Debug, Serialize)]
pub struct BrowserStatus {
    enabled: bool,
    pairings: Vec<crate::browser::PairingView>,
    pending: Option<crate::browser::PairingRequest>,
}

fn browser_view(app: &AppHandle) -> BrowserStatus {
    let bridge = app.state::<crate::browser::Bridge>();
    BrowserStatus {
        enabled: bridge.enabled(),
        pairings: bridge.pairings(),
        pending: bridge.pending_request(),
    }
}

/// Reports whether there is an account and whether it is locked.
#[tauri::command]
pub(crate) fn app_status(state: State<'_, AppState>) -> AppStatus {
    api::app_status(&state)
}

/// Rates a new master password for the strength meter.
#[tauri::command]
pub(crate) fn rate_password(password: Zeroizing<String>, email: String) -> Rating {
    api::rate_password(password, email)
}

/// Creates an account, stores its Secret Key on this computer, signs in
/// and returns the Emergency Kit.
#[tauri::command]
pub(crate) async fn create_account(
    app: AppHandle,
    email: String,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<Created, AppError> {
    blocking(app, move |state| {
        api::create_account(state, email, password, confirm)
    })
    .await
}

/// Signs in to an existing account on this computer with the Secret Key
/// from the Emergency Kit.
#[tauri::command]
pub(crate) async fn sign_in(
    app: AppHandle,
    email: String,
    secret_key: Zeroizing<String>,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    blocking(app, move |state| {
        api::sign_in_with_code(state, email, secret_key, password, code)
    })
    .await
}

/// Unlocks the vaults with the master password.
#[tauri::command]
pub(crate) async fn unlock(
    app: AppHandle,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    blocking(app, move |state| {
        api::unlock_with_code(state, password, code)
    })
    .await
}

/// Locks the vaults.
#[tauri::command]
pub(crate) fn lock(state: State<'_, AppState>) -> AppStatus {
    api::lock(&state)
}

/// Syncs every vault with the server and lists them. Without a connection,
/// lists this computer's copies instead, read-only.
///
/// The sync works on its own copy of the vaults, so the app stays usable
/// while it talks to the server: reading, copying and locking don't wait.
/// Changes wait for it to finish (see [`AppState::with_session`]).
#[tauri::command]
pub(crate) async fn sync_vaults(app: AppHandle) -> Result<Synced, AppError> {
    tauri::async_runtime::spawn_blocking(move || api::sync_vaults(&crate::App(app)))
        .await
        .map_err(|_| AppError::Internal)?
}

/// The vaults as this device has them, straight away and without the
/// server, so the screens can show them while the first sync runs.
#[tauri::command]
pub(crate) fn local_vaults(state: State<'_, AppState>) -> Result<Synced, AppError> {
    api::local_vaults(&state)
}

/// Lists a vault's items, sorted by title. Carries no secrets.
#[tauri::command]
pub(crate) fn list_items(
    state: State<'_, AppState>,
    vault: String,
    owner: Option<String>,
) -> Result<Vec<ItemSummary>, AppError> {
    api::list_items(&state, vault, owner)
}

/// One item, with concealed values left out.
#[tauri::command]
pub(crate) fn get_item(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    owner: Option<String>,
) -> Result<ItemView, AppError> {
    api::get_item(&state, vault, item, owner)
}

/// The value of one concealed field, when the user asks to see it.
#[tauri::command]
pub(crate) fn reveal_field(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<Zeroizing<String>, AppError> {
    api::reveal_field(&state, vault, item, index, owner)
}

/// Copies one field to the clipboard from here, so concealed values never
/// pass through the window. Cleared after 30 seconds.
#[tauri::command]
pub(crate) fn copy_field(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<(), AppError> {
    api::copy_field(&state, vault, item, index, owner)
}

/// Puts what a field held before back in it.
#[tauri::command]
pub(crate) async fn restore_old_value(
    app: AppHandle,
    vault: String,
    item: String,
    index: usize,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::restore_old_value(state, vault, item, index)
    })
    .await
}

/// What a field held before (the item's history, newest first), shown.
#[tauri::command]
pub(crate) fn reveal_old_value(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<Zeroizing<String>, AppError> {
    api::reveal_old_value(&state, vault, item, index, owner)
}

/// Copies what a field held before, like [`copy_field`].
#[tauri::command]
pub(crate) fn copy_old_value(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<(), AppError> {
    api::copy_old_value(&state, vault, item, index, owner)
}

/// Picks a file and attaches it to an item: encrypted here, uploaded, then
/// added to the item. Returns `false` if the picker was cancelled.
#[tauri::command]
pub(crate) async fn add_attachment(
    app: AppHandle,
    vault: String,
    item: String,
) -> Result<bool, AppError> {
    vault_id(&vault)?;
    item_id(&item)?;
    app.state::<AppState>().require_online()?;
    let picker = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let state = picker.state::<AppState>();
        let _screen = state.away.system_screen();
        picker
            .dialog()
            .file()
            .set_title("Choose a file to attach")
            .blocking_pick_file()
    })
    .await
    .map_err(|_| AppError::Internal)?;
    let Some(chosen) = chosen else {
        return Ok(false);
    };
    blocking(app, move |state| {
        let (name, file) = open_chosen_attachment(chosen)?;
        api::add_attachment(state, vault, item, &name, file).map(|()| true)
    })
    .await
}

/// Downloads, decrypts and saves an attached file where the user chooses.
/// Returns `false` if the save dialog was cancelled.
#[tauri::command]
pub(crate) async fn save_attachment(
    app: AppHandle,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<bool, AppError> {
    let fetcher = app.clone();
    let (name, bytes) = blocking(fetcher, move |state| {
        api::open_attachment(state, vault, item, index, owner)
    })
    .await?;
    let picker = app.clone();
    let suggested = name;
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let state = picker.state::<AppState>();
        let _screen = state.away.system_screen();
        picker
            .dialog()
            .file()
            .set_title("Save the attached file")
            .set_file_name(&suggested)
            .blocking_save_file()
    })
    .await
    .map_err(|_| AppError::Internal)?;
    let Some(chosen) = chosen else {
        return Ok(false);
    };
    write_chosen(chosen, &bytes)?;
    Ok(true)
}

/// An attached picture, to look at in the window.
#[tauri::command]
pub(crate) async fn view_attachment(
    app: AppHandle,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<api::Picture, AppError> {
    blocking(app, move |state| {
        api::view_attachment(state, vault, item, index, owner)
    })
    .await
}

/// Removes an attached file from an item, and from the server.
#[tauri::command]
pub(crate) async fn remove_attachment(
    app: AppHandle,
    vault: String,
    item: String,
    index: usize,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::remove_attachment(state, vault, item, index)
    })
    .await
}

/// Favourites, trashes, restores or archives an item: `favorite`,
/// `unfavorite`, `trash`, `restore`, `archive` or `unarchive`. Trashed
/// items are deleted for good after 30 days ([`purge_old_trash`]).
#[tauri::command]
pub(crate) async fn mark_item(
    app: AppHandle,
    vault: String,
    item: String,
    action: String,
) -> Result<(), AppError> {
    blocking(app, move |state| api::mark_item(state, vault, item, action)).await
}

/// [`mark_item`] for several items of a vault.
#[tauri::command]
pub(crate) async fn mark_items(
    app: AppHandle,
    vault: String,
    items: Vec<String>,
    action: String,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::mark_items(state, vault, items, action)
    })
    .await
}

/// Adds a tag to several items, or takes it off them.
#[tauri::command]
pub(crate) async fn tag_items(
    app: AppHandle,
    vault: String,
    items: Vec<String>,
    tag: String,
    remove: bool,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::tag_items(state, vault, items, tag, remove)
    })
    .await
}

/// Moves items to another vault.
#[tauri::command]
pub(crate) async fn move_items(
    app: AppHandle,
    vault: String,
    items: Vec<String>,
    to: String,
) -> Result<api::Moved, AppError> {
    blocking(app, move |state| api::move_items(state, vault, items, to)).await
}

/// Deletes everything in a vault's trash for good. Returns how many.
#[tauri::command]
pub(crate) async fn empty_trash(app: AppHandle, vault: String) -> Result<usize, AppError> {
    blocking(app, move |state| api::empty_trash(state, vault)).await
}

/// Deletes items that have been in the trash for 30 days, in every vault
/// this account can change. Runs after a sync; does nothing offline.
#[tauri::command]
pub(crate) async fn purge_old_trash(app: AppHandle) -> Result<usize, AppError> {
    blocking(app, api::purge_old_trash).await
}

/// Adds an item (no `item`) or saves changes to one. Returns its ID.
/// Offline, the change is kept on this device and sent once online.
#[tauri::command]
pub(crate) async fn save_item(
    app: AppHandle,
    vault: String,
    item: Option<String>,
    input: ItemInput,
) -> Result<String, AppError> {
    blocking(app, move |state| api::save_item(state, vault, item, input)).await
}

/// Deletes an item. Offline, the deletion is kept and sent once online.
#[tauri::command]
pub(crate) async fn delete_item(
    app: AppHandle,
    vault: String,
    item: String,
) -> Result<(), AppError> {
    blocking(app, move |state| api::delete_item(state, vault, item)).await
}

/// Changes made offline that are waiting, and conflicts to settle.
#[tauri::command]
pub(crate) fn pending_changes(state: State<'_, AppState>) -> Result<PendingView, AppError> {
    api::pending_changes(&state)
}

/// One field of either version of a conflict, to compare them.
#[tauri::command]
pub(crate) fn conflict_field(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    mine: bool,
    index: usize,
) -> Result<Zeroizing<String>, AppError> {
    api::conflict_field(&state, vault, item, mine, index)
}

/// Settles a conflict by keeping one version, or both.
#[tauri::command]
pub(crate) async fn resolve_conflict(
    app: AppHandle,
    vault: String,
    item: String,
    keep: Keep,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::resolve_conflict(state, vault, item, keep)
    })
    .await
}

/// Generates a random password.
#[tauri::command]
pub(crate) fn generate_password(options: Options) -> Result<Generated, AppError> {
    api::generate_password(options)
}

/// The site logos the list shows, drawn `size` pixels square
/// (`site_logos` in app-core).
#[tauri::command]
pub(crate) fn site_logos(
    names: Vec<String>,
    size: u32,
) -> std::collections::HashMap<String, app_core::logos::LogoImage> {
    api::site_logos(names, size)
}

/// This account's sharing ID, for others to share vaults with it.
#[tauri::command]
pub(crate) fn my_sharing_id(state: State<'_, AppState>) -> Result<String, AppError> {
    api::my_sharing_id(&state)
}

/// The members of a vault.
#[tauri::command]
pub(crate) fn vault_members(
    state: State<'_, AppState>,
    vault: String,
) -> Result<Vec<MemberView>, AppError> {
    api::vault_members(&state, vault)
}

/// Looks someone up by sharing ID and returns the safety number.
#[tauri::command]
pub(crate) async fn look_up_member(
    app: AppHandle,
    vault: String,
    sharing_id: String,
) -> Result<LookedUp, AppError> {
    blocking(app, move |state| {
        api::look_up_member(state, vault, sharing_id)
    })
    .await
}

/// Shares a vault with the person just looked up.
#[tauri::command]
pub(crate) async fn share_vault(
    app: AppHandle,
    vault: String,
    sharing_id: String,
    role: String,
) -> Result<Vec<MemberView>, AppError> {
    blocking(app, move |state| {
        api::share_vault(state, vault, sharing_id, role)
    })
    .await
}

/// The safety number with a member, to compare with them.
#[tauri::command]
pub(crate) async fn compare_safety_number(
    app: AppHandle,
    sharing_id: String,
) -> Result<LookedUp, AppError> {
    blocking(app, move |state| {
        api::compare_safety_number(state, sharing_id)
    })
    .await
}

/// Copies text the window already shows, such as a newly generated
/// password, with the same protections as copying a field.
#[tauri::command]
pub(crate) fn copy_text(
    state: State<'_, AppState>,
    text: Zeroizing<String>,
) -> Result<(), AppError> {
    api::copy_text(&state, text)
}

/// Opens the chosen BlackBoxus export with its password, so its items
/// can be imported like any other file's.
#[tauri::command]
pub(crate) async fn import_open_export(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<crate::import::Preview, AppError> {
    blocking(app, move |state| api::import_open_export(state, password)).await
}

/// Exports every vault this account can read to a file the person picks:
/// encrypted with an export password (spec section 6.9), or as plain CSV.
/// Returns `None` if they cancelled choosing where to save it.
#[tauri::command]
pub(crate) async fn export_vaults(
    app: AppHandle,
    request: ExportRequest,
) -> Result<Option<ExportDone>, AppError> {
    let encrypted = request.format == "encrypted";
    let (name, bytes, done) =
        blocking(app.clone(), move |state| api::export_file(state, request)).await?;
    let picker = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let state = picker.state::<AppState>();
        let _screen = state.away.system_screen();
        let dialog = picker
            .dialog()
            .file()
            .set_title("Save the export")
            .set_file_name(&name);
        let dialog = if encrypted {
            dialog.add_filter("BlackBoxus export", &["blackboxus"])
        } else {
            dialog.add_filter("CSV", &["csv"])
        };
        dialog.blocking_save_file()
    })
    .await
    .map_err(|_| AppError::Internal)?;
    let Some(chosen) = chosen else {
        return Ok(None);
    };
    write_chosen(chosen, &bytes)?;
    Ok(Some(done))
}

/// Opens the system file picker, reads the chosen CSV export here in Rust
/// and keeps its items until the user confirms. Returns `None` if the user
/// cancelled the picker.
#[tauri::command]
pub(crate) async fn import_choose_file(app: AppHandle) -> Result<Option<ImportChosen>, AppError> {
    use tauri_plugin_dialog::DialogExt;
    let picker = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        // The system's file picker pauses the app.
        let state = picker.state::<AppState>();
        let _screen = state.away.system_screen();
        let dialog = picker
            .dialog()
            .file()
            .set_title("Choose a password export or KeePass database");
        // Exports from before 0.3 were named .bbx; they're recognised by
        // their contents, so they still open.
        let dialog = dialog
            .add_filter(
                "Password exports",
                &["blackboxus", "bbx", "csv", "json", "1pux", "kdbx", "xml"],
            )
            .add_filter("All files", &["*"]);
        dialog.blocking_pick_file()
    })
    .await
    .map_err(|_| AppError::Internal)?;
    let Some(chosen) = chosen else {
        return Ok(None);
    };
    blocking(app, move |state| {
        let Some(file) = read_export(chosen)? else {
            return Ok(None);
        };
        api::import_chosen(state, file).map(Some)
    })
    .await
}

/// Starts importing the chosen file into a vault.
#[tauri::command]
pub(crate) fn import_start(app: AppHandle, vault: String) -> Result<(), AppError> {
    api::import_start(&crate::App(app), vault)
}

/// How many of the chosen file's items are already in `vault`, exactly,
/// and would be left out.
#[tauri::command]
pub(crate) fn import_duplicates(
    state: State<'_, AppState>,
    vault: String,
) -> Result<usize, AppError> {
    api::import_duplicates(&state, vault)
}

/// How the import is going.
#[tauri::command]
pub(crate) fn import_progress(state: State<'_, AppState>) -> crate::importer::Progress {
    api::import_progress(&state)
}

/// Forgets the chosen file. With `delete_file`, also deletes it, since it
/// holds passwords in plain text.
#[tauri::command]
pub(crate) fn import_finish(state: State<'_, AppState>, delete_file: bool) -> Result<(), AppError> {
    api::import_finish(&state, delete_file)
}

/// Turns on unlocking with Windows Hello. Windows asks the user to verify.
#[tauri::command]
pub(crate) async fn hello_enable(app: AppHandle) -> Result<AppStatus, AppError> {
    blocking(app, api::hello_enable).await
}

/// Turns off unlocking with Windows Hello and deletes its key.
#[tauri::command]
pub(crate) fn hello_disable(state: State<'_, AppState>) -> Result<AppStatus, AppError> {
    api::hello_disable(&state)
}

/// Unlocks with Windows Hello. Windows asks the user to verify.
#[tauri::command]
pub(crate) async fn unlock_with_hello(app: AppHandle) -> Result<AppStatus, AppError> {
    blocking(app, api::unlock_with_hello).await
}

/// Opens an item's website in the browser. Only http and https links open.
#[tauri::command]
pub(crate) fn open_website(
    app: AppHandle,
    state: State<'_, AppState>,
    vault: String,
    item: String,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let url = api::website(&state, vault, item)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| AppError::Internal)
}

/// Checks the saved passwords for the Security tab: weak, reused and, if
/// asked, leaked. The passwords stay here; the window gets the findings.
#[tauri::command]
pub(crate) async fn password_health(
    app: AppHandle,
    check_leaks: bool,
) -> Result<crate::health::Health, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::health::run(&app.state::<AppState>(), check_leaks)
    })
    .await
    .map_err(|_| AppError::Internal)?
}

/// The current one-time code from an item's code secret.
#[tauri::command]
pub(crate) fn totp_code(
    state: State<'_, AppState>,
    vault: String,
    item: String,
    index: usize,
    owner: Option<String>,
) -> Result<crate::totp::Code, AppError> {
    api::totp_code(&state, vault, item, index, owner)
}

/// This computer's settings.
#[tauri::command]
pub(crate) fn get_settings(state: State<'_, AppState>) -> crate::storage::Settings {
    api::get_settings(&state)
}

/// Changes this computer's settings.
#[tauri::command]
pub(crate) fn set_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: serde_json::Value,
) -> Result<crate::storage::Settings, AppError> {
    // Taken first, so the setting never says on when the shortcut isn't.
    if let Some(on) = settings
        .get("quick_search")
        .and_then(serde_json::Value::as_bool)
    {
        crate::shortcut::set(&app, on)?;
    }
    // Only the settings named change; the others (some used only on
    // phones) stay as they are.
    api::update_settings(&state, &settings)
}

/// The Emergency Kit, shown again after the master password is entered.
/// The password is checked on this computer against the offline unlock
/// record, so this works offline too.
#[tauri::command]
pub(crate) async fn show_emergency_kit(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<KitView, AppError> {
    blocking(app, move |state| api::show_emergency_kit(state, password)).await
}

/// Locks and switches to another account on this computer.
#[tauri::command]
pub(crate) async fn switch_account(app: AppHandle, id: String) -> Result<AppStatus, AppError> {
    let handle = app.clone();
    let done = blocking(app, move |state| api::switch_account(state, id)).await?;
    handle.state::<crate::browser::Bridge>().forget_offers();
    Ok(done)
}

/// Locks and gets ready for another account to be signed in to or made.
#[tauri::command]
pub(crate) async fn add_account(app: AppHandle) -> Result<AppStatus, AppError> {
    let handle = app.clone();
    let done = blocking(app, api::add_account).await?;
    handle.state::<crate::browser::Bridge>().forget_offers();
    Ok(done)
}

/// Signs out and removes the account from this computer: its Secret Key,
/// vault copies, offline record and Windows Hello unlock. The account and
/// its vaults stay on the server.
#[tauri::command]
pub(crate) async fn sign_out(app: AppHandle) -> Result<AppStatus, AppError> {
    let handle = app.clone();
    let done = blocking(app, api::sign_out).await?;
    // Paired browsers belonged to that account's use of this computer.
    let _ = app_bridge_forget(&handle);
    Ok(done)
}

/// Asks for the account to be deleted in 7 days (spec section 12.13),
/// after the master password is entered again. Leaves the vaults shared
/// with others first, refusing if it is the only owner of any, then
/// removes the account from this device. Signing in again within the 7
/// days cancels it. Returns when it will be deleted.
/// Whether an account can be made with an address (sign-up, step 1).
#[tauri::command]
pub(crate) async fn email_available(app: AppHandle, email: String) -> Result<bool, AppError> {
    blocking(app, move |state| api::email_available(state, email)).await
}

/// Deletes a vault for good, after the master password; returns the
/// vaults left.
#[tauri::command]
pub(crate) async fn delete_vault(
    app: AppHandle,
    vault: String,
    password: Zeroizing<String>,
) -> Result<Vec<VaultSummary>, AppError> {
    blocking(app, move |state| api::delete_vault(state, vault, password)).await
}

#[tauri::command]
pub(crate) async fn delete_account(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<u64, AppError> {
    let handle = app.clone();
    let done = blocking(app, move |state| api::delete_account(state, password)).await?;
    // Paired browsers belonged to that account's use of this computer.
    let _ = app_bridge_forget(&handle);
    Ok(done)
}

/// Changes a member's role.
#[tauri::command]
pub(crate) async fn change_member_role(
    app: AppHandle,
    vault: String,
    sharing_id: String,
    role: String,
) -> Result<Vec<MemberView>, AppError> {
    blocking(app, move |state| {
        api::change_member_role(state, vault, sharing_id, role)
    })
    .await
}

/// Removes a member and replaces the vault key.
#[tauri::command]
pub(crate) async fn remove_member(
    app: AppHandle,
    vault: String,
    sharing_id: String,
) -> Result<Vec<MemberView>, AppError> {
    blocking(app, move |state| {
        api::remove_member(state, vault, sharing_id)
    })
    .await
}

/// Accepts a vault someone shares with this account.
#[tauri::command]
pub(crate) async fn accept_offer(
    app: AppHandle,
    vault: String,
) -> Result<Vec<VaultSummary>, AppError> {
    blocking(app, move |state| api::accept_offer(state, vault)).await
}

/// Declines a vault someone shares with this account.
#[tauri::command]
pub(crate) async fn decline_offer(app: AppHandle, vault: String) -> Result<(), AppError> {
    blocking(app, move |state| api::decline_offer(state, vault)).await
}

/// Leaves a vault shared with this account.
#[tauri::command]
pub(crate) async fn leave_vault(app: AppHandle, vault: String) -> Result<(), AppError> {
    blocking(app, move |state| api::leave_vault(state, vault)).await
}

/// Whether the account has a recovery key. Needs a connection.
#[tauri::command]
pub(crate) async fn recovery_key_status(app: AppHandle) -> Result<bool, AppError> {
    blocking(app, api::recovery_key_status).await
}

/// Creates a recovery key, replacing any earlier one, after the master
/// password is entered. Returns a new Emergency Kit holding it, shown once.
#[tauri::command]
pub(crate) async fn create_recovery_key(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<KitView, AppError> {
    blocking(app, move |state| api::create_recovery_key(state, password)).await
}

/// Removes the recovery key, after the master password is entered.
#[tauri::command]
pub(crate) async fn remove_recovery_key(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<(), AppError> {
    blocking(app, move |state| api::remove_recovery_key(state, password)).await
}

/// Changes the master password after the current one is entered. The
/// account carries on with the session used for the change, since the
/// server ends every other one; the offline unlock record and the Windows
/// Hello session are replaced too.
#[tauri::command]
pub(crate) async fn change_password(
    app: AppHandle,
    current: Zeroizing<String>,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::change_password(state, current, password, confirm)
    })
    .await
}

/// Trusted contacts: the one this account named, and people who named it.
#[tauri::command]
pub(crate) async fn emergency_status(
    app: AppHandle,
) -> Result<crate::trusted::EmergencyView, AppError> {
    blocking(app, api::emergency_status).await
}

/// Looks someone up to be the trusted contact, for comparing the safety
/// number.
#[tauri::command]
pub(crate) async fn look_up_contact(
    app: AppHandle,
    sharing_id: String,
) -> Result<LookedUp, AppError> {
    blocking(app, move |state| api::look_up_contact(state, sharing_id)).await
}

/// Names the person just looked up as the trusted contact, after the
/// master password is entered.
#[tauri::command]
pub(crate) async fn set_trusted_contact(
    app: AppHandle,
    sharing_id: String,
    wait_days: u16,
    password: Zeroizing<String>,
) -> Result<crate::trusted::EmergencyView, AppError> {
    blocking(app, move |state| {
        api::set_trusted_contact(state, sharing_id, wait_days, password)
    })
    .await
}

/// Removes the trusted contact, ending any access they were given.
#[tauri::command]
pub(crate) async fn remove_trusted_contact(
    app: AppHandle,
) -> Result<crate::trusted::EmergencyView, AppError> {
    blocking(app, api::remove_trusted_contact).await
}

/// Makes a share link for some fields of an item (spec section 6.10). The
/// fields are numbered as in the item pane. One-time code secrets can't be
/// shared this way.
#[tauri::command]
pub(crate) async fn create_share_link(
    app: AppHandle,
    vault: String,
    item: String,
    fields: Vec<usize>,
    hours: u32,
    max_views: u32,
) -> Result<LinkMade, AppError> {
    blocking(app, move |state| {
        api::create_share_link(state, vault, item, fields, hours, max_views)
    })
    .await
}

/// The account's live share links, newest first.
#[tauri::command]
pub(crate) async fn list_share_links(app: AppHandle) -> Result<Vec<LinkView>, AppError> {
    blocking(app, api::list_share_links).await
}

/// Stops a share link working.
#[tauri::command]
pub(crate) async fn delete_share_link(app: AppHandle, id: String) -> Result<(), AppError> {
    blocking(app, move |state| api::delete_share_link(state, id)).await
}

/// A newer version of BlackBoxus, if one has been published, such as
/// `0.3.1`; nothing if this is the latest or the server can't be reached.
#[tauri::command]
pub(crate) async fn check_for_update(app: AppHandle) -> Result<Option<String>, AppError> {
    blocking(app, api::check_for_update).await
}

/// Installs the newest version itself, where it can (Windows, and the
/// Linux AppImage, with an update key built in): the signed feed is
/// checked, the file is downloaded and its hash checked, then it runs and
/// this app closes. Returns `false` when there's no update to install this
/// way; the window then opens the download page instead.
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Result<bool, AppError> {
    if !app_core::update::available() {
        return Ok(false);
    }
    let path = blocking(app.clone(), |state| {
        let Some(offer) = app_core::update::check(state)? else {
            return Ok(None);
        };
        let (folder, extension) = update_target()?;
        // A new file with a random name, never one that was already there.
        let mut name = [0_u8; 12];
        getrandom::fill(&mut name).map_err(|_| AppError::Internal)?;
        let path = folder.join(format!(
            ".BlackBoxus-{}-{}{extension}",
            offer.version,
            wire::b64(&name)
        ));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| AppError::Storage)?;
        if let Err(e) = app_core::update::download(state, &offer, &mut file) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        drop(file);
        finish_update(&path)
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&path);
            })
            .map(Some)
    })
    .await?;
    let Some(path) = path else {
        return Ok(false);
    };
    std::process::Command::new(&path)
        .spawn()
        .map_err(|_| AppError::Internal)?;
    app.exit(0);
    Ok(true)
}

/// Where the update is downloaded to, and its extension: this user's
/// temporary folder for the Windows installer; next to the running
/// AppImage, so it can replace it in one step.
fn update_target() -> Result<(std::path::PathBuf, &'static str), AppError> {
    if cfg!(windows) {
        return Ok((std::env::temp_dir(), ".exe"));
    }
    let current = std::env::var_os("APPIMAGE").ok_or(AppError::NotFound)?;
    let folder = std::path::Path::new(&current)
        .parent()
        .ok_or(AppError::Storage)?
        .to_path_buf();
    Ok((folder, ".AppImage"))
}

/// Makes the checked download the one to run: the Windows installer as it
/// is; a new AppImage made runnable and moved over the old one.
fn finish_update(path: &std::path::Path) -> Result<std::path::PathBuf, AppError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let current = std::env::var_os("APPIMAGE").ok_or(AppError::NotFound)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|_| AppError::Storage)?;
        std::fs::rename(path, &current).map_err(|_| AppError::Storage)?;
        Ok(std::path::PathBuf::from(current))
    }
    #[cfg(not(unix))]
    {
        Ok(path.to_path_buf())
    }
}

/// Sends feedback to the server (spec section 12.6), without a session, so
/// it isn't linked to the account. `kind` is "problem", "idea" or "other".
#[tauri::command]
pub(crate) async fn send_feedback(
    app: AppHandle,
    kind: String,
    message: String,
) -> Result<(), AppError> {
    blocking(app, move |state| api::send_feedback(state, kind, message)).await
}

/// Opens one of the website's pages ([`SITE_PAGES`]) in the browser.
#[tauri::command]
pub(crate) fn open_site_page(app: AppHandle, page: String) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let (_, url) = SITE_PAGES
        .iter()
        .find(|(name, _)| *name == page)
        .ok_or(AppError::NotFound)?;
    app.opener()
        .open_url(*url, None::<&str>)
        .map_err(|_| AppError::Internal)
}

/// The account's signed-in devices, most recently used first.
#[tauri::command]
pub(crate) async fn list_devices(app: AppHandle) -> Result<Vec<DeviceView>, AppError> {
    blocking(app, api::list_devices).await
}

/// Signs one of the account's other devices out. It asks for the master
/// password next time.
#[tauri::command]
pub(crate) async fn sign_out_device(app: AppHandle, id: String) -> Result<(), AppError> {
    blocking(app, move |state| api::sign_out_device(state, id)).await
}

/// Locks every other device: now, or once it's online.
#[tauri::command]
pub(crate) async fn lock_other_devices(app: AppHandle) -> Result<(), AppError> {
    blocking(app, api::lock_other_devices).await
}

/// Signs out every device but this one. Returns how many.
#[tauri::command]
pub(crate) async fn sign_out_other_devices(app: AppHandle) -> Result<u64, AppError> {
    blocking(app, api::sign_out_other_devices).await
}

/// Denies the trusted contact's pending request.
#[tauri::command]
pub(crate) async fn deny_emergency(
    app: AppHandle,
    sharing_id: String,
) -> Result<crate::trusted::EmergencyView, AppError> {
    blocking(app, move |state| api::deny_emergency(state, sharing_id)).await
}

/// Asks for access to the account of someone who named this account as
/// their trusted contact.
#[tauri::command]
pub(crate) async fn request_emergency(
    app: AppHandle,
    sharing_id: String,
) -> Result<crate::trusted::EmergencyView, AppError> {
    blocking(app, move |state| api::request_emergency(state, sharing_id)).await
}

/// Opens, read-only, the account of someone who named this account as
/// their trusted contact, once the waiting period is over. Returns their
/// vaults.
#[tauri::command]
pub(crate) async fn open_emergency(
    app: AppHandle,
    sharing_id: String,
) -> Result<Vec<VaultSummary>, AppError> {
    blocking(app, move |state| api::open_emergency(state, sharing_id)).await
}

/// Closes an account opened as its trusted contact, ending the read-only
/// session and deleting its vault copies from this computer.
#[tauri::command]
pub(crate) async fn close_emergency(app: AppHandle) -> Result<(), AppError> {
    blocking(app, api::close_emergency).await
}

/// Sets a new master password with the recovery key, signs in, and makes a
/// new recovery key, because the old one has been typed here. Works with
/// no account on this computer, or for the account already set up on it,
/// whose Secret Key is then kept. Returns a new Emergency Kit to save.
#[tauri::command]
pub(crate) async fn recover_account(
    app: AppHandle,
    email: String,
    recovery_key: Zeroizing<String>,
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
) -> Result<Created, AppError> {
    blocking(app, move |state| {
        api::recover_account(state, email, recovery_key, password, confirm)
    })
    .await
}

/// The vaults new things can go to, and the usual one.
#[tauri::command]
pub(crate) async fn save_to(app: AppHandle) -> Result<app_core::save_to::SaveTo, AppError> {
    blocking(app, |state| {
        app_core::save_to::targets(state, "", "", None, None)
    })
    .await
}

/// Sets the vault new things go to unless another is chosen.
#[tauri::command]
pub(crate) async fn set_save_to(
    app: AppHandle,
    vault: String,
) -> Result<app_core::save_to::SaveTo, AppError> {
    blocking(app, move |state| {
        app_core::save_to::set_usual(state, &vault)
    })
    .await
}

/// Creates a vault with a name. Needs a connection.
#[tauri::command]
pub(crate) async fn create_vault(app: AppHandle, name: String) -> Result<NewVault, AppError> {
    blocking(app, move |state| api::create_vault(state, name)).await
}

/// Renames a vault. Needs a connection.
#[tauri::command]
pub(crate) async fn rename_vault(
    app: AppHandle,
    vault: String,
    name: String,
) -> Result<Vec<VaultSummary>, AppError> {
    blocking(app, move |state| api::rename_vault(state, vault, name)).await
}

/// Whether the browser extension may ask for logins, and which browsers
/// are paired.
#[tauri::command]
pub(crate) fn browser_status(app: AppHandle) -> BrowserStatus {
    browser_view(&app)
}

/// Turns the browser bridge on or off. Off forgets every paired browser.
#[tauri::command]
pub(crate) async fn set_browser_integration(
    app: AppHandle,
    enabled: bool,
) -> Result<BrowserStatus, AppError> {
    let handle = app.clone();
    blocking(app, move |state| {
        handle
            .state::<crate::browser::Bridge>()
            .set_enabled(&handle, enabled)?;
        let settings = crate::storage::Settings {
            browser_integration: enabled,
            ..state.storage.settings()
        };
        state.storage.save_settings(&settings)?;
        Ok(browser_view(&handle))
    })
    .await
}

/// The user's answer to a browser asking to pair.
#[tauri::command]
pub(crate) fn answer_browser_pairing(app: AppHandle, allow: bool) {
    app.state::<crate::browser::Bridge>().answer(allow);
}

/// Forgets one paired browser.
#[tauri::command]
pub(crate) fn forget_browser(app: AppHandle, id: String) -> Result<BrowserStatus, AppError> {
    app.state::<crate::browser::Bridge>().forget(&id)?;
    Ok(browser_view(&app))
}

/// A QR code for `text`, as an SVG drawing (black on white, with the
/// quiet zone the standard asks for), to put in the window.
fn qr_svg(text: &str) -> Result<String, AppError> {
    use core::fmt::Write as _;
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|_| AppError::Internal)?;
    let width = code.width();
    let quiet = 4;
    let size = width.saturating_add(quiet * 2);
    let mut path = String::new();
    let colours = code.to_colors();
    for (y, row) in colours.chunks(width.max(1)).enumerate() {
        for (x, colour) in row.iter().enumerate() {
            if *colour == qrcode::Color::Dark {
                let _ = write!(
                    path,
                    "M{},{}h1v1h-1z",
                    x.saturating_add(quiet),
                    y.saturating_add(quiet)
                );
            }
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\">\
         <rect width=\"{size}\" height=\"{size}\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>"
    ))
}

/// Moves the account to a new email address (spec section 4.8), after the
/// master password. Returns whether a recovery key was removed by it.
#[tauri::command]
pub(crate) async fn change_email(
    app: AppHandle,
    email: String,
    password: Zeroizing<String>,
) -> Result<bool, AppError> {
    blocking(app, move |state| api::change_email(state, password, email)).await
}

/// A new Secret Key for the account, after the master password: the new
/// Emergency Kit to write down.
#[tauri::command]
pub(crate) async fn new_secret_key(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<KitView, AppError> {
    blocking(app, move |state| api::new_secret_key(state, password)).await
}

/// Whether two-step login is on, and how many backup codes are left.
#[tauri::command]
pub(crate) async fn two_step_status(app: AppHandle) -> Result<api::TwoStepView, AppError> {
    blocking(app, api::two_step_status).await
}

/// A new authenticator secret to set up: its text, its `otpauth://` link
/// and the link as a QR code.
#[derive(Serialize)]
pub(crate) struct TwoStepShown {
    setup: serde_json::Value,
    qr: String,
}

#[tauri::command]
pub(crate) async fn two_step_setup(app: AppHandle) -> Result<TwoStepShown, AppError> {
    blocking(app, |state| {
        let setup =
            serde_json::to_value(api::two_step_setup(state)?).map_err(|_| AppError::Internal)?;
        let link = setup
            .get("link")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let qr = qr_svg(link)?;
        Ok(TwoStepShown { setup, qr })
    })
    .await
}

/// Turns two-step login on with a code from the authenticator, after the
/// master password. Returns the backup codes, shown once.
#[tauri::command]
pub(crate) async fn two_step_turn_on(
    app: AppHandle,
    password: Zeroizing<String>,
    code: String,
) -> Result<Vec<String>, AppError> {
    blocking(app, move |state| {
        api::two_step_turn_on(state, password, code)
    })
    .await
}

/// Turns two-step login off, after the master password.
#[tauri::command]
pub(crate) async fn two_step_turn_off(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<(), AppError> {
    blocking(app, move |state| api::two_step_turn_off(state, password)).await
}

/// Whether the sign-in waiting for its second step can use a security key.
#[tauri::command]
pub(crate) async fn sign_in_has_key(app: AppHandle) -> Result<bool, AppError> {
    blocking(app, |state| Ok(api::sign_in_key_ask(state)?.is_some())).await
}

/// Asks a security key to sign the waiting sign-in; its answer is given in
/// place of the code.
#[tauri::command]
pub(crate) async fn sign_in_key(
    app: AppHandle,
    pin: Option<Zeroizing<String>>,
) -> Result<String, AppError> {
    blocking(app, move |state| {
        crate::security_key::begin();
        let ask = api::sign_in_key_ask(state)?.ok_or(AppError::KeyFailed)?;
        crate::security_key::sign(&ask, pin.as_ref())
    })
    .await
}

/// Adds a security key, after the master password: the key is asked for
/// once the password is right.
#[tauri::command]
pub(crate) async fn security_key_add(
    app: AppHandle,
    password: Zeroizing<String>,
    pin: Option<Zeroizing<String>>,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        crate::security_key::begin();
        api::security_key_add_with(state, &password, |ask| {
            crate::security_key::add(ask, pin.as_ref())
        })
    })
    .await
}

/// Stops waiting for a security key.
#[tauri::command]
pub(crate) fn security_key_cancel() {
    crate::security_key::cancel();
}

/// Removes a security key from the account, after the master password.
#[tauri::command]
pub(crate) async fn security_key_remove(
    app: AppHandle,
    password: Zeroizing<String>,
    id: String,
) -> Result<(), AppError> {
    blocking(app, move |state| {
        api::security_key_remove(state, password, id)
    })
    .await
}

/// New backup codes, replacing any left, after the master password.
#[tauri::command]
pub(crate) async fn two_step_new_codes(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<Vec<String>, AppError> {
    blocking(app, move |state| api::two_step_new_codes(state, password)).await
}

/// The account's recent sign-ins and failed attempts.
#[tauri::command]
pub(crate) async fn sign_in_history(app: AppHandle) -> Result<Vec<api::SignInEntry>, AppError> {
    blocking(app, api::sign_in_history).await
}

/// New devices that signed in to the account and haven't been seen here.
#[tauri::command]
pub(crate) async fn sign_in_notices(app: AppHandle) -> Result<Vec<api::SignInNotice>, AppError> {
    blocking(app, api::sign_in_notices).await
}

/// The notices up to `until_ms` were seen here.
#[tauri::command]
pub(crate) async fn sign_in_notices_seen(app: AppHandle, until_ms: u64) -> Result<(), AppError> {
    blocking(app, move |state| api::sign_in_notices_seen(state, until_ms)).await
}

/// The code this computer shows, for a signed-in phone to scan and
/// approve (spec section 10.3), with it as a QR code.
#[derive(Serialize)]
pub(crate) struct DeviceCodeShown {
    code: Zeroizing<String>,
    seconds: u64,
    qr: String,
}

#[tauri::command]
pub(crate) async fn device_code(app: AppHandle) -> Result<DeviceCodeShown, AppError> {
    blocking(app, |state| {
        let shown = app_core::enrol::show_code(state)?;
        let qr = qr_svg(&shown.code)?;
        Ok(DeviceCodeShown {
            code: shown.code,
            seconds: shown.seconds,
            qr,
        })
    })
    .await
}

/// Whether the code was approved yet. Asked every few seconds while it's
/// shown, so it doesn't wait for other work.
#[tauri::command]
pub(crate) async fn device_code_check(
    app: AppHandle,
) -> Result<app_core::enrol::Progress, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        app_core::enrol::check(&state)
    })
    .await
    .map_err(|_| AppError::Internal)?
}

/// Signs in with what the phone sent and the master password, and the
/// two-step code when the account asks for one.
#[tauri::command]
pub(crate) async fn device_code_sign_in(
    app: AppHandle,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    blocking(app, move |state| {
        app_core::enrol::sign_in(state, password, code)
    })
    .await
}

/// Stops showing the code.
#[tauri::command]
pub(crate) async fn device_code_cancel(app: AppHandle) {
    let state = app.state::<AppState>();
    app_core::enrol::cancel(&state);
}

#[cfg(test)]
mod qr_tests {
    #[test]
    fn qr_codes_are_svg_with_a_quiet_zone() {
        let svg = super::qr_svg("blackboxus-enrol:1:00ff").expect("a code");
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        // A version 2 code is 25 modules, plus 4 on each side.
        assert!(svg.contains("viewBox=\"0 0 33 33\""), "{svg}");
        assert!(!svg.contains("M0,") && svg.contains("M4,4h1v1h-1z"));
    }
}
