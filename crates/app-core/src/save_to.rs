//! Where something new is saved when it doesn't come from inside a vault:
//! a login typed into another app or a web page, a passkey, and what was
//! dropped in (spec sections 6.12, 14.7 and 14.8).
//!
//! Every screen that saves one shows the vault and lets another be chosen.
//! This is the one it starts with, and the one used when nobody is asked.

use std::fs;

use serde::Serialize;

use crate::autofill::AppId;
use crate::error::AppError;
use crate::state::AppState;
use crate::storage::write_atomically;
use crate::vaults::VaultSummary;

/// The chosen vault's ID, beside the account's other files. Vault IDs say
/// nothing by themselves, and the vaults' own files have them as names.
pub(crate) const FILE: &str = "save-to";

/// A vault something can be saved in.
#[derive(Debug, Clone, Serialize)]
pub struct Target {
    /// The vault ID, base64url.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Whether anyone else is a member, and so sees what is saved there.
    pub shared: bool,
}

/// What a screen that saves something needs to ask where.
#[derive(Debug, Serialize)]
pub struct SaveTo {
    /// Every vault this account can add to.
    pub vaults: Vec<Target>,
    /// The one to start with; `None` when only other people's are left,
    /// which are never used unless chosen.
    pub chosen: Option<String>,
    /// The vault with a login for this site and username already, which
    /// gets the new password there instead.
    pub update: Option<String>,
}

/// The vault things go to unless another is chosen: the one set in
/// Settings, or else the first private vault of one's own, or the first of
/// one's own. Someone else's vault only if it was set.
pub(crate) fn usual<'a>(state: &AppState, all: &'a [VaultSummary]) -> Option<&'a VaultSummary> {
    let set = fs::read_to_string(state.storage.account_dir().join(FILE)).ok();
    pick(set.as_deref(), all)
}

fn pick<'a>(set: Option<&str>, all: &'a [VaultSummary]) -> Option<&'a VaultSummary> {
    let mut can = all.iter().filter(|v| v.writable);
    can.clone()
        .find(|v| set == Some(v.id.as_str()))
        .or_else(|| can.clone().find(|v| v.mine && !v.shared))
        .or_else(|| can.find(|v| v.mine))
}

/// The vaults to choose from, for a new login with this `username` on
/// `page` or in `app` (or with this `title`), if it is one.
///
/// # Errors
///
/// Returns [`AppError::Locked`] while locked.
pub fn targets(
    state: &AppState,
    title: &str,
    username: &str,
    page: Option<&str>,
    app: Option<&AppId>,
) -> Result<SaveTo, AppError> {
    state.read_session(|s| {
        let all = s.vaults.summaries(&s.unlocked);
        let login = !title.is_empty() || page.is_some() || app.is_some();
        let has = all.iter().filter(|v| login && v.writable).find(|v| {
            wire::unb64_array(&v.id)
                .map(vault_core::VaultId::from_bytes)
                .and_then(|id| s.vaults.items(&id).ok())
                .is_some_and(|items| {
                    items.iter().any(|(_, item)| {
                        crate::autofill::same_login(item, title, username, page, app)
                    })
                })
        });
        Ok(SaveTo {
            chosen: has.or_else(|| usual(state, &all)).map(|v| v.id.clone()),
            update: has.map(|v| v.name.clone()),
            vaults: all
                .iter()
                .filter(|v| v.writable)
                .map(|v| Target {
                    id: v.id.clone(),
                    name: v.name.clone(),
                    shared: v.shared,
                })
                .collect(),
        })
    })
}

/// Sets the vault things go to unless another is chosen. On this device,
/// for this account.
///
/// # Errors
///
/// Returns [`AppError::Locked`], [`AppError::NotFound`],
/// [`AppError::ReadOnly`] or [`AppError::Storage`].
pub fn set_usual(state: &AppState, vault: &str) -> Result<SaveTo, AppError> {
    state.read_session(|s| {
        let all = s.vaults.summaries(&s.unlocked);
        let found = all
            .iter()
            .find(|v| v.id == vault)
            .ok_or(AppError::NotFound)?;
        if found.writable {
            Ok(())
        } else {
            Err(AppError::ReadOnly)
        }
    })?;
    write_atomically(&state.storage.account_dir(), FILE, vault.as_bytes())?;
    targets(state, "", "", None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(id: &str, mine: bool, shared: bool, writable: bool) -> VaultSummary {
        VaultSummary {
            id: id.into(),
            name: id.into(),
            items: 0,
            writable,
            owner: mine,
            shared,
            mine,
            newer: 0,
        }
    }

    #[test]
    fn private_vaults_come_first_and_other_peoples_only_if_set() {
        let all = [
            vault("family", true, true, true),
            vault("personal", true, false, true),
            vault("work", false, true, true),
            vault("read", false, true, false),
        ];
        let id = |set, all: &[VaultSummary]| pick(set, all).map(|v| v.id.clone());
        assert_eq!(id(None, &all).as_deref(), Some("personal"));
        assert_eq!(id(Some("family"), &all).as_deref(), Some("family"));
        assert_eq!(id(Some("work"), &all).as_deref(), Some("work"));
        // One that is gone, or can no longer be changed, isn't used.
        assert_eq!(id(Some("gone"), &all).as_deref(), Some("personal"));
        assert_eq!(id(Some("read"), &all).as_deref(), Some("personal"));
        assert_eq!(id(None, &all[..1]).as_deref(), Some("family"));
        // Only other people's left: nothing goes there by itself.
        assert_eq!(id(None, &all[2..]), None);
        assert_eq!(id(Some("work"), &all[2..]).as_deref(), Some("work"));
    }
}
