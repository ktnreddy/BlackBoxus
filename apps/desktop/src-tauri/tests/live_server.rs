//! Account flows against a running server. Ignored by default; run with a
//! local server (see docs/deployment.md):
//!
//! ```sh
//! BLACKBOXUS_API_URL=http://127.0.0.1:8787 cargo test -p blackboxus-desktop -- --ignored
//! ```

use blackboxus_desktop::AppError;
use blackboxus_desktop::flows::{create_account, sign_in};
use blackboxus_desktop::http::{Https, ORIGIN};
use vault_core::{SecretKey, ServerIdentity};

const PASSWORD: &str = "lantern-orbit-velvet-quarry";

#[test]
#[ignore = "needs a running server"]
fn create_sign_in_and_reject_a_wrong_password() -> Result<(), AppError> {
    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("desktop-{nonce}@example.com");

    let (created, _, secret_key, kit) = create_account(&transport, &server, &email, PASSWORD)?;
    assert_eq!(kit.email, email);
    assert!(SecretKey::parse(&kit.secret_key)? == secret_key);

    let (again, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;
    assert_eq!(again.session.account_id(), created.session.account_id());

    let wrong = sign_in(&transport, &server, &email, &secret_key, "not-the-password");
    assert_eq!(wrong.err(), Some(AppError::WrongCredentials));

    let taken = create_account(&transport, &server, &email, PASSWORD);
    assert_eq!(taken.err(), Some(AppError::EmailTaken));
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn vaults_sync_write_and_survive_a_restart() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::{Field, FieldKind, Item, ItemType};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("vaults-{nonce}@example.com");
    let dir = std::env::temp_dir().join(format!("blackboxus-live-{nonce}"));
    let (unlocked, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;

    // The first sync creates the account's first vault.
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &unlocked)?;
    let list = vaults.summaries(&unlocked);
    assert_eq!(list.len(), 1);
    assert!(
        list.first()
            .is_some_and(|v| v.name == "Personal" && v.writable)
    );
    let id = vault_core::VaultId::from_bytes(
        wire::unb64_array(&list.first().map(|v| v.id.clone()).unwrap_or_default())
            .unwrap_or_default(),
    );

    let item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![
            Field::new(FieldKind::Title, "Northwind Bank"),
            Field::new(FieldKind::Password, "Xq7#vL0o-Wd2!kO1"),
        ],
    };
    let item_id = vaults.put(&transport, &unlocked, id, None, &item)?;
    assert_eq!(vaults.item(&id, &item_id)?, item);

    // Another device signs in, syncs from its own empty folder and sees it.
    let (other, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;
    let other_dir = dir.join("other");
    let mut elsewhere = Vaults::new(VaultFiles::new(other_dir), log_key()?);
    elsewhere.sync(&transport, &other)?;
    assert_eq!(elsewhere.item(&id, &item_id)?, item);

    // It edits the item; the first device picks the change up.
    let mut changed = item.clone();
    changed.modified_ms = 2;
    elsewhere.put(&transport, &other, id, Some(item_id), &changed)?;
    vaults.sync(&transport, &unlocked)?;
    assert_eq!(vaults.item(&id, &item_id)?, changed);

    // A restart loads the sealed local copy and syncs on from it.
    let mut restarted = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    restarted.sync(&transport, &unlocked)?;
    assert_eq!(restarted.item(&id, &item_id)?, changed);

    restarted.delete(&transport, &unlocked, id, &item_id)?;
    assert_eq!(restarted.items(&id)?.len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn sharing_a_vault_after_checking_the_safety_number() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::log::Role;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-share-{nonce}"));
    let (alice, _, _, _) = create_account(
        &transport,
        &server,
        &format!("alice-{nonce}@example.com"),
        PASSWORD,
    )?;
    let (bob, _, _, _) = create_account(
        &transport,
        &server,
        &format!("bob-{nonce}@example.com"),
        PASSWORD,
    )?;
    let mut a = Vaults::new(VaultFiles::new(dir.join("a")), log_key()?);
    let mut b = Vaults::new(VaultFiles::new(dir.join("b")), log_key()?);
    a.sync(&transport, &alice)?;
    b.sync(&transport, &bob)?;

    let vault_text = a
        .summaries(&alice)
        .first()
        .map(|v| v.id.clone())
        .unwrap_or_default();
    let id = VaultId::from_bytes(wire::unb64_array(&vault_text).unwrap_or_default());
    let item = Item {
        item_type: ItemType::SecureNote,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![
            Field::new(FieldKind::Title, "Wi-Fi at home"),
            Field::new(FieldKind::Notes, "Lantern-5G"),
        ],
    };
    let item_id = a.put(&transport, &alice, id, None, &item)?;

    // Bob gives Alice his sharing ID; both see the same safety number.
    let bob_id = b
        .members(
            &VaultId::from_bytes(
                wire::unb64_array(
                    &b.summaries(&bob)
                        .first()
                        .map(|v| v.id.clone())
                        .unwrap_or_default(),
                )
                .unwrap_or_default(),
            ),
            &bob,
        )?
        .into_iter()
        .find(|m| m.you)
        .map(|m| m.sharing_id)
        .unwrap_or_default();
    // Sharing needs a lookup first.
    assert_eq!(
        a.share(&transport, &alice, id, &bob_id, Role::Viewer).err(),
        Some(AppError::NotVerified)
    );
    let found = a.look_up(&transport, &alice, id, &bob_id)?;
    assert_eq!(found.safety_number.len(), 12);
    a.share(&transport, &alice, id, &bob_id, Role::Viewer)?;
    assert_eq!(a.members(&id, &alice)?.len(), 2);
    assert_eq!(
        a.look_up(&transport, &alice, id, &bob_id).err(),
        Some(AppError::AlreadyMember)
    );

    // Bob's next sync accepts the share and shows the vault, read-only.
    b.sync(&transport, &bob)?;
    let shared = b.summaries(&bob);
    assert_eq!(shared.len(), 2);
    assert!(
        shared
            .iter()
            .any(|v| v.id == vault_text && v.name == "Personal" && !v.writable)
    );
    assert_eq!(b.item(&id, &item_id)?, item);

    // Bob compares from his side and sees the same number.
    let alice_id = a
        .members(&id, &alice)?
        .into_iter()
        .find(|m| m.you)
        .map(|m| m.sharing_id)
        .unwrap_or_default();
    assert_eq!(
        b.compare(&transport, &bob, &alice_id)?.safety_number,
        found.safety_number
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn importing_many_items_in_batches() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use client_core::vaults::written;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-import-{nonce}"));
    let (unlocked, _, _, _) = create_account(
        &transport,
        &server,
        &format!("import-{nonce}@example.com"),
        PASSWORD,
    )?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &unlocked)?;
    let id = VaultId::from_bytes(
        wire::unb64_array(
            &vaults
                .summaries(&unlocked)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let items: Vec<Item> = (0..120)
        .map(|i| Item {
            item_type: ItemType::Login,
            created_ms: 1,
            modified_ms: 1,
            fields: vec![
                Field::new(FieldKind::Title, &format!("site {i:03}")),
                Field::new(FieldKind::Password, "pw"),
            ],
        })
        .collect();
    let started = std::time::Instant::now();
    for batch in items.chunks(50) {
        for request in vaults.new_items_batch(&unlocked, &id, batch)? {
            written(&transport.send(&request)?)?;
        }
        vaults.sync_vault(&transport, &unlocked, id)?;
    }
    assert_eq!(vaults.items(&id)?.len(), 120);
    assert!(started.elapsed().as_secs() < 60);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn offline_unlock_shows_the_last_synced_copy() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use client_core::Session;
    use client_core::login::{OfflineRecord, Unlocked};
    use vault_core::login::SessionToken;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-offline-{nonce}"));
    let (unlocked, record, secret_key, _) = create_account(
        &transport,
        &server,
        &format!("offline-{nonce}@example.com"),
        PASSWORD,
    )?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &unlocked)?;
    let id = VaultId::from_bytes(
        wire::unb64_array(
            &vaults
                .summaries(&unlocked)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![
            Field::new(FieldKind::Title, "Northwind Bank"),
            Field::new(FieldKind::Password, "Xq7#vL0o"),
        ],
    };
    vaults.put(&transport, &unlocked, id, None, &item)?;

    // No server from here on.
    let record = OfflineRecord::from_json(&record.to_json()?)?;
    let opened = record.unlock(PASSWORD, &secret_key)?;
    let offline = Unlocked {
        session: Session::restore(SessionToken::from_bytes([0; 32]), opened.account_id),
        key_set: opened.key_set,
        key_set_version: opened.key_set_version,
        deletion_cancelled: false,
    };
    let mut local = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    local.load_local(&offline);
    assert_eq!(local.summaries(&offline).len(), 1);
    assert_eq!(
        local.items(&id)?.first().map(|(_, i)| i.clone()),
        Some(item)
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn removing_and_leaving_replace_the_key() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::log::Role;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-members-{nonce}"));
    let mut people = Vec::new();
    for name in ["alice", "bob", "carol"] {
        let (unlocked, _, _, _) = create_account(
            &transport,
            &server,
            &format!("{name}-{nonce}@example.com"),
            PASSWORD,
        )?;
        let mut vaults = Vaults::new(VaultFiles::new(dir.join(name)), log_key()?);
        vaults.sync(&transport, &unlocked)?;
        people.push((unlocked, vaults));
    }
    let sharing_id = |p: &(client_core::login::Unlocked, Vaults)| -> Result<String, AppError> {
        let own = VaultId::from_bytes(
            wire::unb64_array(
                &p.1.summaries(&p.0)
                    .first()
                    .map(|v| v.id.clone())
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        );
        Ok(p.1
            .members(&own, &p.0)?
            .into_iter()
            .find(|m| m.you)
            .map(|m| m.sharing_id)
            .unwrap_or_default())
    };
    let (bob_id, carol_id) = (sharing_id(&people[1])?, sharing_id(&people[2])?);
    let (alice, rest) = people.split_first_mut().ok_or(AppError::Internal)?;
    let id = VaultId::from_bytes(
        wire::unb64_array(
            &alice
                .1
                .summaries(&alice.0)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![Field::new(FieldKind::Title, "Family Wi-Fi")],
    };
    alice.1.put(&transport, &alice.0, id, None, &item)?;
    for who in [&bob_id, &carol_id] {
        alice.1.look_up(&transport, &alice.0, id, who)?;
        alice.1.share(&transport, &alice.0, id, who, Role::Editor)?;
    }

    // Removing Bob replaces the key and re-encrypts the item.
    alice.1.remove_member(&transport, &alice.0, id, &bob_id)?;
    assert_eq!(alice.1.members(&id, &alice.0)?.len(), 2);
    // The server no longer lets Bob write to or download the vault, and his
    // app stops listing it.
    let bob = rest.get_mut(0).ok_or(AppError::Internal)?;
    assert!(bob.1.put(&transport, &bob.0, id, None, &item).is_err());
    bob.1.sync(&transport, &bob.0)?;
    assert!(
        bob.1
            .summaries(&bob.0)
            .iter()
            .all(|v| v.id != wire::b64(id.as_bytes()))
    );
    let carol = rest.get_mut(1).ok_or(AppError::Internal)?;
    carol.1.sync(&transport, &carol.0)?;
    assert_eq!(carol.1.item(&id, &alice.1.items(&id)?[0].0)?, item);

    // Carol leaves; Alice's next sync replaces the key again by itself.
    carol.1.leave(&transport, &carol.0, id)?;
    assert!(
        carol
            .1
            .summaries(&carol.0)
            .iter()
            .all(|v| v.id != wire::b64(id.as_bytes()))
    );
    alice.1.sync(&transport, &alice.0)?;
    assert_eq!(alice.1.members(&id, &alice.0)?.len(), 1);
    alice.1.put(&transport, &alice.0, id, None, &item)?;
    assert_eq!(alice.1.items(&id)?.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn recovering_with_a_recovery_key() -> Result<(), AppError> {
    use blackboxus_desktop::flows::{recover, recovery_key_set, set_recovery_key};

    const NEW_PASSWORD: &str = "harbor-cinder-mosaic-thistle";
    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("recover-{nonce}@example.com");
    let (created, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let account = *created.session.account_id();
    assert!(!recovery_key_set(&transport, &created)?);

    // Making a key needs the right master password.
    assert_eq!(
        set_recovery_key(
            &transport,
            &server,
            &email,
            &secret_key,
            "wrong-password",
            &account
        )
        .err(),
        Some(AppError::WrongPassword)
    );
    let key = set_recovery_key(&transport, &server, &email, &secret_key, PASSWORD, &account)?;
    assert!(recovery_key_set(&transport, &created)?);
    let typed = key.to_display_string();

    // A mistyped or wrong key is refused before anything changes.
    assert!(matches!(
        recover(&transport, &server, &email, "BR1-ABC", NEW_PASSWORD, None),
        Err(AppError::InvalidRecoveryKey(_))
    ));
    let other = vault_core::recovery::RecoveryKey::generate()?.to_display_string();
    assert_eq!(
        recover(&transport, &server, &email, &other, NEW_PASSWORD, None).err(),
        Some(AppError::WrongRecoveryKey)
    );

    // Recovering on a new computer makes a new Secret Key; the old password
    // and session stop working.
    let recovered = recover(&transport, &server, &email, &typed, NEW_PASSWORD, None)?;
    assert!(recovered.new_secret_key);
    assert_eq!(recovered.account_id, account);
    assert_eq!(
        recovery_key_set(&transport, &created).err(),
        Some(AppError::SignedOut)
    );
    assert_eq!(
        sign_in(&transport, &server, &email, &secret_key, PASSWORD).err(),
        Some(AppError::WrongCredentials)
    );
    let (again, _) = sign_in(
        &transport,
        &server,
        &email,
        &recovered.secret_key,
        NEW_PASSWORD,
    )?;
    assert_eq!(again.session.account_id(), &account);

    // Removing the key, with that fresh session, stops it working. (Each
    // sign-in counts twice towards the per-address limit of 10 every 15
    // minutes, so this reuses the session instead of signing in again.)
    let request = client_core::recovery::remove_recovery_key(&again);
    client_core::vaults::written(&blackboxus_desktop::http::Transport::send(
        &transport, &request,
    )?)?;
    assert!(!recovery_key_set(&transport, &again)?);
    assert_eq!(
        recover(&transport, &server, &email, &typed, PASSWORD, None).err(),
        Some(AppError::WrongRecoveryKey)
    );
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn creating_and_renaming_vaults() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-names-{nonce}"));
    let (unlocked, _, _, _) = create_account(
        &transport,
        &server,
        &format!("names-{nonce}@example.com"),
        PASSWORD,
    )?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &unlocked)?;
    let names = |v: &Vaults| -> Vec<String> {
        v.summaries(&unlocked).into_iter().map(|s| s.name).collect()
    };
    // The first vault is named when it is made.
    assert_eq!(names(&vaults), ["Personal"]);

    let work = vaults.create(&transport, &unlocked, "  Work  ")?;
    assert_eq!(names(&vaults), ["Personal", "Work"]);
    assert_eq!(
        vaults.create(&transport, &unlocked, " ").err(),
        Some(AppError::InvalidVaultName)
    );
    vaults.rename(&transport, &unlocked, work, "Acme projects")?;
    assert_eq!(names(&vaults), ["Acme projects", "Personal"]);
    assert_eq!(vaults.items(&work)?.len(), 0);

    // Another computer sees the same names after a fresh sync.
    let mut other = Vaults::new(VaultFiles::new(dir.join("other")), log_key()?);
    other.sync(&transport, &unlocked)?;
    assert_eq!(names(&other), ["Acme projects", "Personal"]);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn changing_the_master_password() -> Result<(), AppError> {
    use blackboxus_desktop::flows::{change_password, recovery_key_set};

    const NEW_PASSWORD: &str = "meadow-copper-signal-ember";
    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("change-{nonce}@example.com");
    let (created, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let account = *created.session.account_id();

    // The current password must be right.
    assert_eq!(
        change_password(
            &transport,
            &server,
            &email,
            &secret_key,
            "wrong-password",
            NEW_PASSWORD,
            &account
        )
        .err(),
        Some(AppError::WrongPassword)
    );

    let (fresh, offline) = change_password(
        &transport,
        &server,
        &email,
        &secret_key,
        PASSWORD,
        NEW_PASSWORD,
        &account,
    )?;
    // The old session ended; the one used for the change carries on.
    assert_eq!(
        recovery_key_set(&transport, &created).err(),
        Some(AppError::SignedOut)
    );
    assert!(!recovery_key_set(&transport, &fresh)?);
    // The offline record follows the new password.
    assert!(offline.unlock(PASSWORD, &secret_key).is_err());
    assert_eq!(
        offline.unlock(NEW_PASSWORD, &secret_key)?.account_id,
        account
    );

    assert_eq!(
        sign_in(&transport, &server, &email, &secret_key, PASSWORD).err(),
        Some(AppError::WrongCredentials)
    );
    let (again, _) = sign_in(&transport, &server, &email, &secret_key, NEW_PASSWORD)?;
    assert_eq!(again.session.account_id(), &account);
    assert_eq!(again.key_set_version, created.key_set_version);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn checking_our_own_keys_in_the_log() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("selfcheck-{nonce}@example.com");
    let dir = std::env::temp_dir().join(format!("blackboxus-live-{nonce}"));
    let (unlocked, _, _, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);

    // The real server lists only this account's own keys.
    assert!(!vaults.check_own_keys(&transport, &unlocked, 1_000)?);
    assert!(dir.join("self-check.json").exists());
    // Within a day it is not asked again; after a day it is.
    assert!(!vaults.check_own_keys(&transport, &unlocked, 2_000)?);
    assert!(!vaults.check_own_keys(&transport, &unlocked, 1_000 + 86_400_000)?);
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn naming_a_trusted_contact() -> Result<(), AppError> {
    use blackboxus_desktop::flows::set_trusted_contact;
    use blackboxus_desktop::http::Transport;
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use client_core::emergency::{
        GrantStage, access_requested, deny_request, open_release, release_request, request_access,
        status, status_request,
    };

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let owner_email = format!("owner-{nonce}@example.com");
    let (owner, _, owner_secret, _) = create_account(&transport, &server, &owner_email, PASSWORD)?;
    let (contact, _, _, _) = create_account(
        &transport,
        &server,
        &format!("contact-{nonce}@example.com"),
        PASSWORD,
    )?;
    let owner_id = *owner.session.account_id();
    let contact_id = *contact.session.account_id();
    let dir = std::env::temp_dir().join(format!("blackboxus-live-{nonce}"));
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);

    let contact_text = blackboxus_desktop::sharing_id::encode(&contact_id);
    vaults.look_up_contact(&transport, &owner, &contact_text)?;
    let keys = vaults.take_contact(&contact_text)?;
    assert_eq!(
        set_trusted_contact(
            &transport,
            &server,
            &owner_email,
            &owner_secret,
            "wrong-password",
            &owner_id,
            &keys,
            1
        )
        .err(),
        Some(AppError::WrongPassword)
    );
    set_trusted_contact(
        &transport,
        &server,
        &owner_email,
        &owner_secret,
        PASSWORD,
        &owner_id,
        &keys,
        1,
    )?;
    let mine = status(&owner_id, &transport.send(&status_request(&owner))?)?;
    assert_eq!(mine.granted.as_ref().map(|g| g.contact), Some(contact_id));

    // The contact asks; the owner sees it and denies it; they ask again.
    let release_at = access_requested(&transport.send(&request_access(&contact, &owner_id))?)?;
    let theirs = status(&contact_id, &transport.send(&status_request(&contact))?)?;
    assert_eq!(theirs.received.len(), 1);
    assert_eq!(
        theirs.received[0].stage,
        GrantStage::Requested {
            requested_ms: release_at - 86_400_000,
            release_at_ms: release_at
        }
    );
    client_core::vaults::written(&transport.send(&deny_request(&owner, &contact_id))?)?;
    access_requested(&transport.send(&request_access(&contact, &owner_id))?)?;

    // A day has not passed, so nothing opens.
    let owner_keys = vaults.verified_keys(&transport, &contact, &owner_id)?;
    let early = transport.send(&release_request(&contact, &owner_id))?;
    assert_eq!(
        open_release(&contact, &owner_keys, &early).err(),
        Some(client_core::ClientError::Server {
            status: 403,
            code: "too_early".into()
        })
    );
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn hints_arrive_when_a_vault_changes() -> Result<(), AppError> {
    use std::time::{Duration, Instant};

    use blackboxus_desktop::http::Transport;
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use tungstenite::client::IntoClientRequest;
    use tungstenite::stream::MaybeTlsStream;

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("hints-{nonce}@example.com");
    let (listener, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let (writer, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;

    let url = transport.base().replace("http://", "ws://") + "/v1/notifications";
    let connect = |authorization: Option<String>| {
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|_| AppError::Offline)?;
        if let Some(a) = authorization {
            request
                .headers_mut()
                .insert("Authorization", a.parse().map_err(|_| AppError::Offline)?);
        }
        tungstenite::connect(request)
            .map(|(ws, _)| ws)
            .map_err(|e| match e {
                tungstenite::Error::Http(r) if r.status().as_u16() == 401 => AppError::SignedOut,
                _ => AppError::Offline,
            })
    };
    // Without a session nothing connects.
    assert_eq!(connect(None).err(), Some(AppError::SignedOut));
    let mut ws = connect(Some(listener.session.authorization()))?;
    if let MaybeTlsStream::Plain(s) = ws.get_ref() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    }

    // Another device makes the account's first vault: a hint names it.
    let dir = std::env::temp_dir().join(format!("blackboxus-live-{nonce}"));
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &writer)?;
    let vault = vaults
        .summaries(&writer)
        .first()
        .map(|v| v.id.clone())
        .unwrap_or_default();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        if let Ok(tungstenite::Message::Text(t)) = ws.read() {
            seen = t.as_str() == format!(r#"{{"t":"vault","id":"{vault}"}}"#);
        }
    }
    assert!(seen, "no hint for the new vault");

    // Signing out of the listening session closes its connection.
    client_core::vaults::written(&transport.send(&listener.session.logout_request())?)?;
    let closed = loop {
        match ws.read() {
            Ok(tungstenite::Message::Close(_)) | Err(_) => break true,
            Ok(_) if Instant::now() > deadline + Duration::from_secs(10) => break false,
            Ok(_) => {}
        }
    };
    assert!(closed, "connection stayed open after signing out");
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn changes_made_offline_sync_later_and_clashes_wait_for_the_user() -> Result<(), AppError> {
    use blackboxus_desktop::vaults::{Keep, VaultFiles, Vaults, log_key};
    use vault_core::{Field, FieldKind, Item, ItemType};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("offline-{nonce}@example.com");
    let dir = std::env::temp_dir().join(format!("blackboxus-offline-{nonce}"));
    let (phone, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let (laptop, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;
    let login = |title: &str, at: u64| Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: at,
        fields: vec![Field::new(FieldKind::Title, title)],
    };

    let mut a = Vaults::new(VaultFiles::new(dir.join("phone")), log_key()?);
    a.sync(&transport, &phone)?;
    let id = vault_core::VaultId::from_bytes(
        wire::unb64_array(
            &a.summaries(&phone)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let shared = a.put(&transport, &phone, id, None, &login("Netflix", 1))?;
    let mut b = Vaults::new(VaultFiles::new(dir.join("laptop")), log_key()?);
    b.sync(&transport, &laptop)?;

    // Offline on the phone: one new item, and an edit to the shared one.
    let added = a.put_offline(&phone, id, None, &login("IRCTC", 2))?;
    a.put_offline(&phone, id, Some(shared), &login("Netflix (phone)", 3))?;
    assert_eq!(a.pending(&phone)?.waiting, 2);
    assert_eq!(a.items(&id)?.len(), 2);

    // Meanwhile the laptop changes the shared item too.
    b.put(
        &transport,
        &laptop,
        id,
        Some(shared),
        &login("Netflix (laptop)", 4),
    )?;

    // Back online: the new item goes out, the clash waits.
    a.sync(&transport, &phone)?;
    let pending = a.pending(&phone)?;
    assert_eq!(pending.waiting, 0);
    assert_eq!(pending.conflicts.len(), 1);
    b.sync(&transport, &laptop)?;
    assert_eq!(b.item(&id, &added)?, login("IRCTC", 2));

    // Keeping both turns the phone's version into its own item.
    a.resolve(&transport, &phone, id, shared, Keep::Both)?;
    assert!(a.pending(&phone)?.conflicts.is_empty());
    assert_eq!(a.item(&id, &shared)?, login("Netflix (laptop)", 4));
    assert_eq!(a.items(&id)?.len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn listing_and_signing_out_devices() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    use client_core::devices;

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("devices-{nonce}@example.com");
    let (first, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let (second, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;
    let (third, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;

    let listed = devices::list(&transport.send(&devices::list_request(&third.session))?)?;
    assert_eq!(listed.len(), 3);
    let here = listed
        .iter()
        .find(|d| d.current)
        .expect("this device is listed");
    // Labelled from this app's User-Agent: platform and version.
    assert!(here.label.contains(" · BlackBoxus "), "{}", here.label);

    // Sign out the first, then the rest but this one.
    let first_id = devices::list(&transport.send(&devices::list_request(&first.session))?)?
        .into_iter()
        .find(|d| d.current)
        .expect("listed")
        .id;
    let out = devices::sign_out_request(&third.session, &first_id)?;
    assert_eq!(transport.send(&out)?.status, 200);
    assert_eq!(
        transport
            .send(&devices::list_request(&first.session))?
            .status,
        401
    );
    let again = devices::sign_out_request(&third.session, &first_id)?;
    assert_eq!(transport.send(&again)?.status, 404);

    let ended =
        devices::signed_out(&transport.send(&devices::sign_out_others_request(&third.session))?)?;
    assert_eq!(ended, 1);
    assert_eq!(
        transport
            .send(&devices::list_request(&second.session))?
            .status,
        401
    );
    let left = devices::list(&transport.send(&devices::list_request(&third.session))?)?;
    assert_eq!(left.len(), 1);
    assert!(left[0].current);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn share_links_open_until_used_up_or_removed() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    use client_core::{Method, Request, links};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("links-{nonce}@example.com");
    let (me, _, _, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let now = u64::try_from(nonce / 1_000_000).unwrap_or_default();
    let open = |id: &[u8; 16]| Request {
        method: Method::Post,
        path: format!("/v1/links/{}/open", wire::b64(id)),
        body: None,
        authorization: None,
    };

    let payload = br#"{"v":1,"title":"Office Wi-Fi","fields":[{"label":"Network","value":"Northwind","hidden":false},{"label":"Password","value":"lantern <b>&amp; orbit","hidden":true}]}"#;
    let link = vault_core::link::seal_link(payload)?;
    let made = links::create_request(&me.session, &link, now + 3_600_000, 2)?;
    assert_eq!(transport.send(&made)?.status, 200);
    // The same ID can't be stored twice.
    assert_eq!(transport.send(&made)?.status, 409);
    if let Ok(path) = std::env::var("BLACKBOXUS_LINK_OUT") {
        std::fs::write(path, links::url(&link.id, &link.key)).ok();
        // Left for the browser test to open, once.
        let spare = vault_core::link::seal_link(payload)?;
        let request = links::create_request(&me.session, &spare, now + 3_600_000, 1)?;
        assert_eq!(transport.send(&request)?.status, 200);
        std::fs::write(
            std::env::var("BLACKBOXUS_LINK_OUT").unwrap_or_default() + ".browser",
            links::url(&spare.id, &spare.key),
        )
        .ok();
    }

    let listed = links::list(&transport.send(&links::list_request(&me.session))?)?;
    assert!(
        listed
            .iter()
            .any(|l| l.id == wire::b64(&link.id) && l.views == 0 && l.max_views == 2)
    );

    // Two views, then gone; the contents open with the key in the link.
    for left in [1, 0] {
        let answer = transport.send(&open(&link.id))?;
        assert_eq!(answer.status, 200);
        let opened: wire::LinkOpenResponse =
            serde_json::from_slice(&answer.body).unwrap_or_else(|_| panic!("bad answer"));
        assert_eq!(opened.views_left, left);
        let sealed = wire::unb64(&opened.sealed, 64 * 1024).unwrap_or_default();
        let plain = vault_core::link::open_link(&link.id, &link.key, &sealed)?;
        assert_eq!(plain.as_slice(), payload);
    }
    assert_eq!(transport.send(&open(&link.id))?.status, 404);

    // Removed by its owner: gone at once.
    let other = vault_core::link::seal_link(b"{}")?;
    let request = links::create_request(&me.session, &other, now + 3_600_000, 5)?;
    assert_eq!(transport.send(&request)?.status, 200);
    let removed = links::delete_request(&me.session, &wire::b64(&other.id))?;
    assert_eq!(transport.send(&removed)?.status, 200);
    assert_eq!(transport.send(&open(&other.id))?.status, 404);

    // Limits: expiry in the past or too far ahead, and too many views.
    for (expires, views) in [
        (now - 1, 1),
        (now + 31 * 86_400_000, 1),
        (now + 60_000, 101),
        (now + 60_000, 0),
    ] {
        let bad = vault_core::link::seal_link(b"{}")?;
        let request = links::create_request(&me.session, &bad, expires, views)?;
        assert_eq!(transport.send(&request)?.status, 400, "{expires} {views}");
    }
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn attached_files_upload_download_and_delete() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use client_core::{Method, Request, files};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("files-{nonce}@example.com");
    let dir = std::env::temp_dir().join(format!("blackboxus-files-{nonce}"));
    let (me, _, _, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &me)?;
    let id = vault_core::VaultId::from_bytes(
        wire::unb64_array(
            &vaults
                .summaries(&me)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );

    // Three pieces: two full, one short.
    let contents: Vec<u8> = (0..(2 * wire::FILE_PIECE_BYTES + 1000))
        .map(|i| (i % 251) as u8)
        .collect();
    let file = vault_core::file::seal_file(&id, &contents)?;
    let size = file.sealed.len() as u64;
    let create = files::create_request(&me.session, &id, &file.id, file.sealed.len())?;
    assert_eq!(transport.send(&create)?.status, 200);
    assert_eq!(transport.send(&create)?.status, 409, "the same ID twice");

    // Not downloadable until every piece is there.
    let downloads = files::download_requests(&me.session, &id, &file.id, size)?;
    assert_eq!(downloads.len(), 3);
    assert_eq!(transport.send(&downloads[0])?.status, 404);
    let pieces = files::piece_requests(&me.session, &id, &file.id, &file.sealed)?;
    // A piece of the wrong size is refused.
    let mut wrong = pieces[0].clone();
    wrong.body = Some(
        serde_json::to_string(&wire::FilePiece {
            data: wire::b64(&[0; 10]),
        })
        .unwrap_or_default(),
    );
    assert_eq!(transport.send(&wrong)?.status, 400);
    for piece in &pieces {
        assert_eq!(transport.send(piece)?.status, 200);
    }
    // Sending a piece again changes nothing.
    assert_eq!(transport.send(&pieces[1])?.status, 200);

    // Downloaded together, in one batch, and decrypted.
    let answers = transport.send_many(&downloads)?;
    let sealed = files::join(&answers, size)?;
    let opened = vault_core::file::open_file(&id, &file.id, &file.key, &sealed)?;
    assert_eq!(opened.as_slice(), contents.as_slice());

    // Someone who isn't a member can neither read nor delete it.
    let (other, _, _, _) = create_account(
        &transport,
        &server,
        &format!("files-other-{nonce}@example.com"),
        PASSWORD,
    )?;
    let theirs = files::download_requests(&other.session, &id, &file.id, size)?;
    assert_eq!(transport.send(&theirs[0])?.status, 403);
    let delete = files::delete_request(&other.session, &id, &file.id);
    assert_eq!(transport.send(&delete)?.status, 403);

    // The owner deletes it: gone.
    assert_eq!(
        transport
            .send(&files::delete_request(&me.session, &id, &file.id))?
            .status,
        200
    );
    assert_eq!(transport.send(&downloads[0])?.status, 404);

    // Too large, and a piece number past the end.
    let big = files::create_request(&me.session, &id, &[9; 16], (5 << 20) + 41)?;
    assert_eq!(transport.send(&big)?.status, 400);
    let past = Request {
        method: Method::Get,
        path: format!(
            "/v1/vaults/{}/files/{}/3",
            wire::b64(id.as_bytes()),
            wire::b64(&file.id)
        ),
        body: None,
        authorization: Some(me.session.authorization()),
    };
    assert_eq!(transport.send(&past)?.status, 404);
    std::fs::remove_dir_all(dir).ok();
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn asking_for_the_latest_version() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    let answer = Https::new().send(&client_core::updates::latest_request())?;
    assert_eq!(answer.status, 200);
    let latest: wire::VersionResponse =
        serde_json::from_slice(&answer.body).map_err(|_| AppError::Internal)?;
    if let Some(v) = &latest.latest {
        assert!(wire::version_parts(v).is_some(), "{v}");
    }
    // Never offers an older or the same version.
    assert_eq!(
        client_core::updates::newer_than("999.0.0", &answer)
            .ok()
            .flatten(),
        None
    );
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn sending_feedback_is_limited_per_address() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    let https = Https::new();
    let send = |message: &str| -> Result<(), AppError> {
        let request = client_core::feedback::send_request(wire::FeedbackKind::Idea, message)
            .ok_or(AppError::Internal)?;
        let answer = https.send(&request)?;
        client_core::feedback::sent(&answer).map_err(AppError::from)
    };
    // The server refuses what the client would never send.
    let raw = client_core::Request {
        method: client_core::Method::Post,
        path: "/v1/feedback".into(),
        body: Some(r#"{"kind":"idea","message":"   "}"#.into()),
        authorization: None,
    };
    assert_eq!(https.send(&raw)?.status, 400);
    // Every attempt counts towards the 5 an hour, refused ones too: that
    // was the first.
    for n in 1..=4 {
        send(&format!("Live test feedback {n}"))?;
    }
    assert!(matches!(
        send("Live test feedback 5"),
        Err(AppError::RateLimited(_))
    ));
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn deleting_an_account_waits_and_signing_in_cancels() -> Result<(), AppError> {
    use blackboxus_desktop::http::Transport;
    use blackboxus_desktop::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::VaultId;
    use vault_core::log::Role;

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-delete-{nonce}"));
    let bob_email = format!("deleted-bob-{nonce}@example.com");
    let (alice, _, _, _) = create_account(
        &transport,
        &server,
        &format!("alice-{nonce}@example.com"),
        PASSWORD,
    )?;
    let (bob, _, bob_key, _) = create_account(&transport, &server, &bob_email, PASSWORD)?;
    let mut a = Vaults::new(VaultFiles::new(dir.join("a")), log_key()?);
    let mut b = Vaults::new(VaultFiles::new(dir.join("b")), log_key()?);
    a.sync(&transport, &alice)?;
    b.sync(&transport, &bob)?;
    let first_id = |v: &Vaults, u: &client_core::login::Unlocked| {
        VaultId::from_bytes(
            wire::unb64_array(
                &v.summaries(u)
                    .first()
                    .map(|s| s.id.clone())
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        )
    };
    let alice_vault = first_id(&a, &alice);
    let bob_id = b
        .members(&first_id(&b, &bob), &bob)?
        .into_iter()
        .find(|m| m.you)
        .map(|m| m.sharing_id)
        .unwrap_or_default();
    a.look_up(&transport, &alice, alice_vault, &bob_id)?;
    a.share(&transport, &alice, alice_vault, &bob_id, Role::Viewer)?;
    b.sync(&transport, &bob)?;
    let delete = |u: &client_core::login::Unlocked| -> Result<u64, client_core::ClientError> {
        let answer = transport
            .send(&client_core::account::delete_request(&u.session))
            .map_err(|_| client_core::ClientError::InvalidResponse)?;
        client_core::account::deletion_scheduled(&answer)
    };
    let refused = |r: Result<u64, client_core::ClientError>| {
        matches!(r, Err(client_core::ClientError::Server { status: 409, .. }))
    };

    // Neither can ask while they share a vault: Alice owns it, Bob is in it.
    assert!(refused(delete(&alice)));
    assert!(refused(delete(&bob)));
    assert_eq!(b.shared_vaults(&bob).len(), 1);
    assert!(!b.shared_vaults(&bob)[0].2, "Bob isn't its only owner");
    assert!(a.shared_vaults(&alice)[0].2, "Alice is");

    // Bob leaves it, then asks: 7 days from now.
    b.leave(&transport, &bob, alice_vault)?;
    let asked = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    let after = delete(&bob).map_err(AppError::from)?;
    let week = 7 * 86_400_000;
    assert!(
        after >= asked + week - 60_000 && after <= asked + week + 60_000,
        "{after}"
    );

    // Every session of Bob's ended, and others can't find him to share.
    assert_eq!(b.sync(&transport, &bob).err(), Some(AppError::SignedOut));
    a.sync(&transport, &alice)?;
    let personal = a.create(&transport, &alice, "Spare")?;
    assert_eq!(
        a.look_up(&transport, &alice, personal, &bob_id).err(),
        Some(AppError::AccountDeleted)
    );

    // Signing in cancels it, and says so once.
    let (again, _) = sign_in(&transport, &server, &bob_email, &bob_key, PASSWORD)?;
    assert!(again.deletion_cancelled);
    let (later, _) = sign_in(&transport, &server, &bob_email, &bob_key, PASSWORD)?;
    assert!(!later.deletion_cancelled);
    a.look_up(&transport, &alice, personal, &bob_id)?;

    // Bob asks again with a fresh session and stays waiting.
    delete(&later).map_err(AppError::from)?;

    // The daily job deletes him once the time has come. Against a local
    // server, BLACKBOXUS_RUN_DELETIONS is a command that brings every
    // waiting deletion's date forward and runs the job. Bob's public keys
    // stay, so Alice's vault, which holds his signed entries, still syncs.
    if let Ok(command) = std::env::var("BLACKBOXUS_RUN_DELETIONS") {
        let ran = std::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .status();
        assert!(ran.as_ref().is_ok_and(|s| s.success()), "{ran:?}");
        a.sync(&transport, &alice)?;
        assert_eq!(
            a.look_up(&transport, &alice, personal, &bob_id).err(),
            Some(AppError::AccountDeleted)
        );
        assert_eq!(
            sign_in(&transport, &server, &bob_email, &bob_key, PASSWORD).err(),
            Some(AppError::WrongCredentials)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
