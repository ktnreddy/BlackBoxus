//! The logic every BlackBoxus app shares: the account on this device,
//! unlocking, the vaults and their items, sync, sharing, trusted contacts,
//! import and export, password health and the generator. Everything that
//! touches keys or the server is here, over `client-core`.
//!
//! There is no user interface. An app shows the screens and gives this
//! crate what only the platform has, through small traits: a [`Host`]
//! that holds the [`state::AppState`] and tells the screens about events,
//! a [`clipboard::SecretClipboard`], and [`hello::HelloKeys`] for unlocking
//! with a fingerprint, a face or Windows Hello.

pub mod api;
pub mod asset_links;
pub mod autofill;
pub mod away;
pub mod breach;
pub mod clipboard;
pub mod cxf;
pub mod device_unlock;
pub mod drops;
pub mod enrol;
pub mod error;
pub mod export;
pub mod flows;
pub mod generator;
pub mod health;
pub mod hello;
pub mod http;
pub mod import;
pub mod import_apps;
pub mod importer;
pub mod items;
pub mod keepass;
pub mod live;
pub mod logos;
pub mod matching;
pub mod outbox;
pub mod passkey;
pub mod password_rules;
pub mod pending;
pub mod save_to;
pub mod sharing_id;
pub mod state;
pub mod storage;
pub mod strength;
pub mod totp;
pub mod trusted;
pub mod update;
pub mod vaults;

pub use error::AppError;
pub use state::now_ms;

/// What the running app gives the work that carries on in the background:
/// the app's state, and a way to tell its screens that something happened.
pub trait Host: Clone + Send + Sync + 'static {
    /// The app's state.
    fn state(&self) -> &state::AppState;

    /// Tells the screens about `event` (a sync hint, the vaults locking),
    /// with `payload`. Best effort: a screen that isn't listening misses it.
    fn emit(&self, event: &str, payload: serde_json::Value);
}
