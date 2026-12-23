//! The keyboard shortcut that opens quick search from any app. Off until
//! turned on in Settings, since it is taken from every other app.
//!
//! Pressing it only brings the window forward and tells it to show the
//! search: the vaults stay locked until unlocked as usual.

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::error::AppError;

/// Ctrl+Shift+K, or Cmd+Shift+K on a Mac.
fn shortcut() -> Shortcut {
    let main = if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    };
    Shortcut::new(Some(main | Modifiers::SHIFT), Code::KeyK)
}

/// The plugin, with what happens when the shortcut is pressed.
pub(crate) fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                // Best effort: the window may be closing.
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
                let _ = app.emit("quick-search", ());
            }
        })
        .build()
}

/// Takes the shortcut, or gives it back.
///
/// # Errors
///
/// Returns [`AppError::ShortcutTaken`] if another app has it, or the
/// system has no such shortcuts.
pub(crate) fn set(app: &AppHandle, on: bool) -> Result<(), AppError> {
    let shortcuts = app.global_shortcut();
    let held = shortcuts.is_registered(shortcut());
    match (on, held) {
        (true, false) => shortcuts
            .register(shortcut())
            .map_err(|_| AppError::ShortcutTaken),
        (false, true) => shortcuts
            .unregister(shortcut())
            .map_err(|_| AppError::Internal),
        _ => Ok(()),
    }
}
