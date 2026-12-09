//! Filling logins into other apps on Android, through Android's autofill
//! framework, for the Tauri app. The answers come from
//! `app_core::autofill`; this is the Tauri plugin that carries them.

// On desktops only the saving code is used, by the browser extension.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

pub use app_core::autofill::*;

#[cfg(target_os = "android")]
pub use android::{init, open_settings, status};

/// The phone's autofill service, as Settings shows it.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct AutofillStatus {
    /// Whether BlackBoxus is the phone's autofill service.
    pub enabled: bool,
    /// The last time Android asked about a form: when, which app, and
    /// what came of it. Kept only on the phone.
    #[serde(default)]
    pub last: Option<serde_json::Value>,
    /// Whether Chrome lets autofill services fill its pages: `None` when
    /// Chrome isn't installed or too old to say.
    #[serde(default)]
    pub chrome: Option<bool>,
}

#[cfg(target_os = "android")]
mod android {
    use std::time::Duration;

    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    use super::{Answer, Question, answer};
    use crate::state::AppState;

    /// The plugin's handle, for the settings commands.
    struct Bridge(PluginHandle<Wry>);

    /// Whether BlackBoxus is the phone's autofill service, and what
    /// happened the last time Android asked it about a form.
    pub fn status(app: &AppHandle) -> super::AutofillStatus {
        app.try_state::<Bridge>()
            .and_then(|b| {
                b.0.run_mobile_plugin::<super::AutofillStatus>("status", ())
                    .ok()
            })
            .unwrap_or_default()
    }

    /// Opens the phone's setting for choosing the autofill service, or
    /// Chrome's.
    pub fn open_settings(app: &AppHandle, chrome: bool) {
        if let Some(bridge) = app.try_state::<Bridge>() {
            // Best effort: some phones have no such setting.
            let command = if chrome {
                "openChromeSettings"
            } else {
                "openSettings"
            };
            let _: Result<serde_json::Value, _> = bridge.0.run_mobile_plugin(command, ());
        }
    }

    /// Registers the autofill bridge and starts answering its questions.
    pub fn init() -> TauriPlugin<Wry> {
        Builder::new("autofill")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("io.github.ktnreddy.blackboxus", "AutofillPlugin")?;
                app.manage(Bridge(handle.clone()));
                let app = app.clone();
                std::thread::Builder::new()
                    .name("autofill".into())
                    .spawn(move || serve(&app, &handle))?;
                Ok(())
            })
            .build()
    }

    /// Waits for each question and answers it, for as long as the app runs.
    fn serve(app: &AppHandle, handle: &PluginHandle<Wry>) {
        loop {
            match handle.run_mobile_plugin::<Question>("next", ()) {
                Ok(question) => {
                    let body = answer(&app.state::<AppState>(), &question.ask).to_string();
                    let sent: Result<serde_json::Value, _> = handle.run_mobile_plugin(
                        "answer",
                        Answer {
                            id: question.id,
                            body,
                        },
                    );
                    if sent.is_err() {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
                // The Android side is not ready yet, or a malformed question.
                Err(_) => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    }
}
