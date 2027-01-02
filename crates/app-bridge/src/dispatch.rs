//! The table of what the app can ask for: each command's name, read from
//! JSON, runs the `app_core::api` function of the same name. Written from
//! `app_core::api`; the test at the end checks no function was missed.

use app_core::api;
use app_core::error::AppError;
use app_core::generator::Options;
use app_core::items::ItemInput;
use app_core::vaults::Keep;
use serde_json::{Map, Value};
use zeroize::Zeroizing;

/// Takes argument `name` out of `args`. A missing one reads as `null`, for
/// optional arguments.
fn arg<T: serde::de::DeserializeOwned>(
    args: &mut Map<String, Value>,
    name: &str,
) -> Result<T, AppError> {
    serde_json::from_value(args.remove(name).unwrap_or(Value::Null))
        .map_err(|_| AppError::InvalidRequest)
}

fn out<T: serde::Serialize>(value: T) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|_| AppError::Internal)
}

/// How to draw the named site logos; logos aren't secret.
pub(crate) fn site_logos(a: &mut Map<String, Value>) -> Result<Value, AppError> {
    let names: Vec<String> = arg(a, "names")?;
    let size: u32 = arg(a, "size")?;
    out(api::site_logos(names, size))
}

/// Runs `command` with `args`. Commands that take a while hold the app's
/// one-flow-at-a-time lock, as on the desktop.
pub(crate) fn dispatch<H: app_core::Host>(
    host: &H,
    command: &str,
    mut args: Map<String, Value>,
) -> Result<Value, AppError> {
    let state = app_core::Host::state(host);
    let a = &mut args;
    // Away for longer than "Lock after": locked before anything is answered.
    // The two below work out the same for themselves.
    if !matches!(command, "app_left" | "app_back") {
        app_core::away::check(host);
    }
    match command {
        // Leaving the app and coming back (the activity's onStop and
        // onStart): the shared code erases the keys or locks as chosen.
        "app_left" => out(app_core::away::left(host)),
        "app_back" => {
            app_core::away::back(host);
            out(())
        }
        // The time away is up (the check above did it), or the lock tile.
        "away_check" => out(()),
        "lock_now" => {
            app_core::away::lock_now(host);
            out(())
        }
        // Android's own screens the app opens (file pickers): leaving for
        // them neither locks nor counts as time away.
        "system_screen_opened" => {
            state.away.opened();
            out(())
        }
        "system_screen_closed" => {
            state.away.closed();
            out(())
        }
        "app_status" => out(api::app_status(state)),
        "rate_password" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let email: String = arg(a, "email")?;
            out(api::rate_password(password, email))
        }
        "create_account" => {
            let email: String = arg(a, "email")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            let confirm: Zeroizing<String> = arg(a, "confirm")?;
            let _busy = state.begin()?;
            out(api::create_account(state, email, password, confirm)?)
        }
        "sign_in" | "sign_in_with_code" => {
            let email: String = arg(a, "email")?;
            let secret_key: Zeroizing<String> = arg(a, "secret_key")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            // The two-step code, when the account asked for one.
            let code: Option<Zeroizing<String>> = arg(a, "code")?;
            let _busy = state.begin()?;
            out(api::sign_in_with_code(
                state, email, secret_key, password, code,
            )?)
        }
        "unlock" | "unlock_with_code" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let code: Option<Zeroizing<String>> = arg(a, "code")?;
            let _busy = state.begin()?;
            out(api::unlock_with_code(state, password, code)?)
        }
        "lock" => out(api::lock(state)),
        "local_vaults" => out(api::local_vaults(state)?),
        "list_items" => {
            let vault: String = arg(a, "vault")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::list_items(state, vault, owner)?)
        }
        "get_item" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::get_item(state, vault, item, owner)?)
        }
        "reveal_field" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::reveal_field(state, vault, item, index, owner)?)
        }
        "copy_field" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::copy_field(state, vault, item, index, owner)?)
        }
        "reveal_old_value" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::reveal_old_value(state, vault, item, index, owner)?)
        }
        "copy_old_value" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::copy_old_value(state, vault, item, index, owner)?)
        }
        "restore_old_value" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            out(api::restore_old_value(state, vault, item, index)?)
        }
        // Files: the app opens them with Android's picker and hands over
        // the open descriptor, taken first so it's closed on any error.
        "add_attachment" => {
            let file = crate::take_file(arg(a, "fd")?)?;
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let name: String = arg(a, "name")?;
            let _busy = state.begin()?;
            out(api::add_attachment(state, vault, item, &name, file)?)
        }
        "open_attachment" => {
            use std::io::Write as _;
            let mut file = crate::take_file(arg(a, "fd")?)?;
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            let _busy = state.begin()?;
            // The app opened the file to write with truncation ("wt").
            let (_, bytes) = api::open_attachment(state, vault, item, index, owner)?;
            file.write_all(&bytes).map_err(|_| AppError::Storage)?;
            out(())
        }
        "view_attachment" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            let _busy = state.begin()?;
            out(api::view_attachment(state, vault, item, index, owner)?)
        }
        // The Security tab's check. The passwords stay here; the screens
        // get the findings.
        "password_health" => {
            let check_leaks: bool = arg(a, "check_leaks")?;
            out(app_core::health::run(state, check_leaks)?)
        }
        "export_file" => {
            use std::io::Write as _;
            let mut file = crate::take_file(arg(a, "fd")?)?;
            let request: api::ExportRequest = arg(a, "request")?;
            let _busy = state.begin()?;
            let (_, bytes, done) = api::export_file(state, request)?;
            file.write_all(&bytes).map_err(|_| AppError::Storage)?;
            out(done)
        }
        "import_chosen" => {
            let file = crate::take_file(arg(a, "fd")?)?;
            let name: String = arg(a, "name")?;
            let _busy = state.begin()?;
            let bytes = api::read_capped(file)?;
            // Picked through the system's document picker: read-only.
            let chosen = api::ExportFile {
                name,
                bytes,
                path: None,
            };
            out(api::import_chosen(state, chosen)?)
        }
        // A question from the autofill service or its screens.
        "autofill" => {
            let ask: app_core::autofill::Ask = arg(a, "ask")?;
            out(app_core::autofill::answer(state, &ask))
        }
        // Installing an update: the signed feed is checked in Rust, and the
        // APK is written to a file the app opened, then checked.
        "update_check" => out(app_core::update::check(state)?),
        "update_download" => {
            let mut file = crate::take_file(arg(a, "fd")?)?;
            let _busy = state.begin()?;
            let offer = app_core::update::check(state)?.ok_or(AppError::NotFound)?;
            app_core::update::download(state, &offer, &mut file)?;
            out(offer)
        }
        "website" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            out(api::website(state, vault, item)?)
        }
        "remove_attachment" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let _busy = state.begin()?;
            out(api::remove_attachment(state, vault, item, index)?)
        }
        "mark_items" => {
            let vault: String = arg(a, "vault")?;
            let items: Vec<String> = arg(a, "items")?;
            let action: String = arg(a, "action")?;
            let _busy = state.begin()?;
            out(api::mark_items(state, vault, items, action)?)
        }
        "tag_items" => {
            let vault: String = arg(a, "vault")?;
            let items: Vec<String> = arg(a, "items")?;
            let tag: String = arg(a, "tag")?;
            let remove: bool = arg(a, "remove")?;
            let _busy = state.begin()?;
            out(api::tag_items(state, vault, items, tag, remove)?)
        }
        "move_items" => {
            let vault: String = arg(a, "vault")?;
            let items: Vec<String> = arg(a, "items")?;
            let to: String = arg(a, "to")?;
            let _busy = state.begin()?;
            out(api::move_items(state, vault, items, to)?)
        }
        "mark_item" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let action: String = arg(a, "action")?;
            let _busy = state.begin()?;
            out(api::mark_item(state, vault, item, action)?)
        }
        "empty_trash" => {
            let vault: String = arg(a, "vault")?;
            let _busy = state.begin()?;
            out(api::empty_trash(state, vault)?)
        }
        "purge_old_trash" => {
            let _busy = state.begin()?;
            out(api::purge_old_trash(state)?)
        }
        "save_item" => {
            let vault: String = arg(a, "vault")?;
            let item: Option<String> = arg(a, "item")?;
            let input: ItemInput = arg(a, "input")?;
            let _busy = state.begin()?;
            out(api::save_item(state, vault, item, input)?)
        }
        "delete_item" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let _busy = state.begin()?;
            out(api::delete_item(state, vault, item)?)
        }
        "pending_changes" => out(api::pending_changes(state)?),
        "conflict_field" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let mine: bool = arg(a, "mine")?;
            let index: usize = arg(a, "index")?;
            out(api::conflict_field(state, vault, item, mine, index)?)
        }
        "resolve_conflict" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let keep: Keep = arg(a, "keep")?;
            let _busy = state.begin()?;
            out(api::resolve_conflict(state, vault, item, keep)?)
        }
        "generate_password" => {
            let options: Options = arg(a, "options")?;
            out(api::generate_password(options)?)
        }
        "site_logos" => site_logos(a),
        "my_sharing_id" => out(api::my_sharing_id(state)?),
        "vault_members" => {
            let vault: String = arg(a, "vault")?;
            out(api::vault_members(state, vault)?)
        }
        "look_up_member" => {
            let vault: String = arg(a, "vault")?;
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::look_up_member(state, vault, sharing_id)?)
        }
        "share_vault" => {
            let vault: String = arg(a, "vault")?;
            let sharing_id: String = arg(a, "sharing_id")?;
            let role: String = arg(a, "role")?;
            let _busy = state.begin()?;
            out(api::share_vault(state, vault, sharing_id, role)?)
        }
        "compare_safety_number" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::compare_safety_number(state, sharing_id)?)
        }
        "copy_text" => {
            let text: Zeroizing<String> = arg(a, "text")?;
            out(api::copy_text(state, text)?)
        }
        "import_open_export" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::import_open_export(state, password)?)
        }
        "import_duplicates" => {
            let vault: String = arg(a, "vault")?;
            out(api::import_duplicates(state, vault)?)
        }
        "import_progress" => out(api::import_progress(state)),
        "import_finish" => {
            let delete_file: bool = arg(a, "delete_file")?;
            out(api::import_finish(state, delete_file)?)
        }
        "hello_disable" => out(api::hello_disable(state)?),
        "unlock_with_hello" => {
            let _busy = state.begin()?;
            out(api::unlock_with_hello(state)?)
        }
        "totp_code" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let index: usize = arg(a, "index")?;
            let owner: Option<String> = arg(a, "owner")?;
            out(api::totp_code(state, vault, item, index, owner)?)
        }
        "get_settings" => out(api::get_settings(state)),
        "set_settings" | "update_settings" => {
            // Only the settings named change; the others stay.
            let settings: serde_json::Value = arg(a, "settings")?;
            out(api::update_settings(state, &settings)?)
        }
        "show_emergency_kit" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::show_emergency_kit(state, password)?)
        }
        "change_member_role" => {
            let vault: String = arg(a, "vault")?;
            let sharing_id: String = arg(a, "sharing_id")?;
            let role: String = arg(a, "role")?;
            let _busy = state.begin()?;
            out(api::change_member_role(state, vault, sharing_id, role)?)
        }
        "remove_member" => {
            let vault: String = arg(a, "vault")?;
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::remove_member(state, vault, sharing_id)?)
        }
        "accept_offer" => {
            let vault: String = arg(a, "vault")?;
            let _busy = state.begin()?;
            out(api::accept_offer(state, vault)?)
        }
        "decline_offer" => {
            let vault: String = arg(a, "vault")?;
            let _busy = state.begin()?;
            out(api::decline_offer(state, vault)?)
        }
        "leave_vault" => {
            let vault: String = arg(a, "vault")?;
            let _busy = state.begin()?;
            out(api::leave_vault(state, vault)?)
        }
        "recovery_key_status" => {
            let _busy = state.begin()?;
            out(api::recovery_key_status(state)?)
        }
        "create_recovery_key" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::create_recovery_key(state, password)?)
        }
        "remove_recovery_key" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::remove_recovery_key(state, password)?)
        }
        "change_password" => {
            let current: Zeroizing<String> = arg(a, "current")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            let confirm: Zeroizing<String> = arg(a, "confirm")?;
            let _busy = state.begin()?;
            out(api::change_password(state, current, password, confirm)?)
        }
        "emergency_status" => {
            let _busy = state.begin()?;
            out(api::emergency_status(state)?)
        }
        "look_up_contact" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::look_up_contact(state, sharing_id)?)
        }
        "set_trusted_contact" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let wait_days: u16 = arg(a, "wait_days")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::set_trusted_contact(
                state, sharing_id, wait_days, password,
            )?)
        }
        "remove_trusted_contact" => {
            let _busy = state.begin()?;
            out(api::remove_trusted_contact(state)?)
        }
        "create_share_link" => {
            let vault: String = arg(a, "vault")?;
            let item: String = arg(a, "item")?;
            let fields: Vec<usize> = arg(a, "fields")?;
            let hours: u32 = arg(a, "hours")?;
            let max_views: u32 = arg(a, "max_views")?;
            let _busy = state.begin()?;
            out(api::create_share_link(
                state, vault, item, fields, hours, max_views,
            )?)
        }
        "list_share_links" => {
            let _busy = state.begin()?;
            out(api::list_share_links(state)?)
        }
        "delete_share_link" => {
            let id: String = arg(a, "id")?;
            let _busy = state.begin()?;
            out(api::delete_share_link(state, id)?)
        }
        "check_for_update" => {
            let _busy = state.begin()?;
            out(api::check_for_update(state)?)
        }
        "send_feedback" => {
            let kind: String = arg(a, "kind")?;
            let message: String = arg(a, "message")?;
            let _busy = state.begin()?;
            out(api::send_feedback(state, kind, message)?)
        }
        "list_devices" => {
            let _busy = state.begin()?;
            out(api::list_devices(state)?)
        }
        "sign_out_device" => {
            let id: String = arg(a, "id")?;
            let _busy = state.begin()?;
            out(api::sign_out_device(state, id)?)
        }
        "sign_out_other_devices" => {
            let _busy = state.begin()?;
            out(api::sign_out_other_devices(state)?)
        }
        "lock_other_devices" => {
            let _busy = state.begin()?;
            out(api::lock_other_devices(state)?)
        }
        // Drop in: the first three work while locked.
        "drop_in" => {
            let kind: String = arg(a, "kind")?;
            let text: Zeroizing<String> = arg(a, "text")?;
            let name: String = arg(a, "name")?;
            out(app_core::drops::add_text(state, &kind, text, &name)?)
        }
        "drop_in_file" => {
            let file = crate::take_file(arg(a, "fd")?)?;
            let name: String = arg(a, "name")?;
            out(app_core::drops::add_file(state, &name, file)?)
        }
        "drops_waiting" => out(app_core::drops::Waiting::of(state)),
        "put_drop_away" => {
            let id: String = arg(a, "id")?;
            let vault: String = arg(a, "vault")?;
            let _busy = state.begin()?;
            out(app_core::drops::put_one_away(state, &id, &vault)?)
        }
        "save_to" => out(app_core::save_to::targets(state, "", "", None, None)?),
        "set_save_to" => {
            let vault: String = arg(a, "vault")?;
            out(app_core::save_to::set_usual(state, &vault)?)
        }
        "put_drops_away" => {
            let _busy = state.begin()?;
            out(app_core::drops::put_away(state)?)
        }
        "import_transfer" => {
            let from: String = arg(a, "from")?;
            let json: Zeroizing<String> = arg(a, "json")?;
            let _busy = state.begin()?;
            out(api::import_transfer(state, &from, json)?)
        }
        "export_transfer" => {
            let _busy = state.begin()?;
            let (json, items) = api::export_transfer(state)?;
            out(serde_json::json!({ "json": json.as_str(), "items": items }))
        }
        "change_email" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let email: String = arg(a, "email")?;
            let _busy = state.begin()?;
            out(
                serde_json::json!({ "had_recovery_key": api::change_email(state, password, email)? }),
            )
        }
        "new_secret_key" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::new_secret_key(state, password)?)
        }
        "two_step_status" => out(api::two_step_status(state)?),
        "two_step_setup" => out(api::two_step_setup(state)?),
        "two_step_turn_on" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let code: String = arg(a, "code")?;
            let _busy = state.begin()?;
            out(api::two_step_turn_on(state, password, code)?)
        }
        "two_step_turn_off" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::two_step_turn_off(state, password)?)
        }
        "sign_in_key_ask" => out(api::sign_in_key_ask(state)?),
        "security_key_start" => out(api::security_key_start(state)?),
        "security_key_add" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let client_data: String = arg(a, "client_data")?;
            let auth_data: String = arg(a, "auth_data")?;
            let _busy = state.begin()?;
            out(api::security_key_add(
                state,
                password,
                client_data,
                auth_data,
            )?)
        }
        "security_key_remove" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let id: String = arg(a, "id")?;
            let _busy = state.begin()?;
            out(api::security_key_remove(state, password, id)?)
        }
        "two_step_new_codes" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::two_step_new_codes(state, password)?)
        }
        "sign_in_history" => out(api::sign_in_history(state)?),
        "sign_in_notices" => out(api::sign_in_notices(state)?),
        "sign_in_notices_seen" => {
            let until_ms: u64 = arg(a, "until_ms")?;
            out(api::sign_in_notices_seen(state, until_ms)?)
        }
        "device_code" => out(app_core::enrol::show_code(state)?),
        // Asked every few seconds while the code is shown, so it doesn't
        // take the busy flag.
        "device_code_check" => out(app_core::enrol::check(state)?),
        "device_code_sign_in" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let code: Option<Zeroizing<String>> = arg(a, "code")?;
            let _busy = state.begin()?;
            out(app_core::enrol::sign_in(state, password, code)?)
        }
        "device_code_cancel" => {
            app_core::enrol::cancel(state);
            out(())
        }
        "approve_device" => {
            let code: Zeroizing<String> = arg(a, "code")?;
            let _busy = state.begin()?;
            out(app_core::enrol::approve(state, &code)?)
        }
        "deny_emergency" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::deny_emergency(state, sharing_id)?)
        }
        "request_emergency" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::request_emergency(state, sharing_id)?)
        }
        "open_emergency" => {
            let sharing_id: String = arg(a, "sharing_id")?;
            let _busy = state.begin()?;
            out(api::open_emergency(state, sharing_id)?)
        }
        "close_emergency" => {
            let _busy = state.begin()?;
            out(api::close_emergency(state)?)
        }
        "recover_account" => {
            let email: String = arg(a, "email")?;
            let recovery_key: Zeroizing<String> = arg(a, "recovery_key")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            let confirm: Zeroizing<String> = arg(a, "confirm")?;
            let _busy = state.begin()?;
            out(api::recover_account(
                state,
                email,
                recovery_key,
                password,
                confirm,
            )?)
        }
        "create_vault" => {
            let name: String = arg(a, "name")?;
            let _busy = state.begin()?;
            out(api::create_vault(state, name)?)
        }
        "rename_vault" => {
            let vault: String = arg(a, "vault")?;
            let name: String = arg(a, "name")?;
            let _busy = state.begin()?;
            out(api::rename_vault(state, vault, name)?)
        }
        "sync_vaults" => out(api::sync_vaults(host)?),
        "import_start" => {
            let vault: String = arg(a, "vault")?;
            out(api::import_start(host, vault)?)
        }
        "hello_enable" => {
            let _busy = state.begin()?;
            out(api::hello_enable(state)?)
        }
        "switch_account" => {
            let id: String = arg(a, "id")?;
            let _busy = state.begin()?;
            out(api::switch_account(state, id)?)
        }
        "add_account" => {
            let _busy = state.begin()?;
            out(api::add_account(state)?)
        }
        "sign_out" => {
            let _busy = state.begin()?;
            out(api::sign_out(state)?)
        }
        "email_available" => {
            let email: String = arg(a, "email")?;
            out(api::email_available(state, email)?)
        }
        "delete_vault" => {
            let vault: String = arg(a, "vault")?;
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::delete_vault(state, vault, password)?)
        }
        "delete_account" => {
            let password: Zeroizing<String> = arg(a, "password")?;
            let _busy = state.begin()?;
            out(api::delete_account(state, password)?)
        }
        _ => Err(AppError::InvalidRequest),
    }
}

/// Every command, for the test below.
#[cfg(test)]
const COMMANDS: &[&str] = &[
    "add_attachment",
    "open_attachment",
    "view_attachment",
    "website",
    "password_health",
    "export_file",
    "import_chosen",
    "app_status",
    "rate_password",
    "create_account",
    "sign_in",
    "unlock",
    "lock",
    "local_vaults",
    "list_items",
    "get_item",
    "reveal_field",
    "copy_field",
    "reveal_old_value",
    "copy_old_value",
    "restore_old_value",
    "remove_attachment",
    "mark_item",
    "mark_items",
    "tag_items",
    "move_items",
    "empty_trash",
    "purge_old_trash",
    "save_item",
    "delete_item",
    "pending_changes",
    "conflict_field",
    "resolve_conflict",
    "generate_password",
    "site_logos",
    "my_sharing_id",
    "vault_members",
    "look_up_member",
    "share_vault",
    "compare_safety_number",
    "copy_text",
    "import_open_export",
    "import_duplicates",
    "import_progress",
    "import_finish",
    "hello_disable",
    "unlock_with_hello",
    "totp_code",
    "get_settings",
    "set_settings",
    "show_emergency_kit",
    "change_member_role",
    "remove_member",
    "accept_offer",
    "decline_offer",
    "leave_vault",
    "delete_vault",
    "email_available",
    "recovery_key_status",
    "create_recovery_key",
    "remove_recovery_key",
    "change_password",
    "emergency_status",
    "look_up_contact",
    "set_trusted_contact",
    "remove_trusted_contact",
    "create_share_link",
    "list_share_links",
    "delete_share_link",
    "check_for_update",
    "send_feedback",
    "list_devices",
    "sign_out_device",
    "change_email",
    "new_secret_key",
    "import_transfer",
    "export_transfer",
    "sign_in_with_code",
    "update_settings",
    "unlock_with_code",
    "two_step_status",
    "two_step_setup",
    "two_step_turn_on",
    "two_step_turn_off",
    "two_step_new_codes",
    "sign_in_key_ask",
    "security_key_start",
    "security_key_add",
    "security_key_remove",
    "sign_in_history",
    "sign_in_notices",
    "sign_in_notices_seen",
    "device_code",
    "device_code_check",
    "device_code_sign_in",
    "device_code_cancel",
    "approve_device",
    "sign_out_other_devices",
    "lock_other_devices",
    "drop_in",
    "drop_in_file",
    "drops_waiting",
    "put_drop_away",
    "put_drops_away",
    "save_to",
    "set_save_to",
    "deny_emergency",
    "request_emergency",
    "open_emergency",
    "close_emergency",
    "recover_account",
    "create_vault",
    "rename_vault",
    "sync_vaults",
    "import_start",
    "hello_enable",
    "switch_account",
    "add_account",
    "sign_out",
    "delete_account",
];

#[cfg(test)]
mod tests {
    #[test]
    fn every_api_function_for_the_screens_is_in_the_table() {
        let source = include_str!("../../app-core/src/api.rs");
        for line in source.lines() {
            let Some(rest) = line.strip_prefix("pub fn ") else {
                continue;
            };
            let name = rest.split('(').next().unwrap_or_default();
            let takes_state = rest.contains("(state: &AppState")
                || rest.contains("(host: &impl Host")
                || source.contains(&format!("pub fn {name}(\n    state: &AppState"));
            // For computers only: it waits for the key itself, in one go.
            if takes_state && name != "security_key_add_with" {
                assert!(
                    super::COMMANDS.contains(&name),
                    "{name} is missing from the table"
                );
            }
        }
    }
}
