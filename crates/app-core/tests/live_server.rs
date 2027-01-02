//! Account flows against a running server. Ignored by default; run with a
//! local server (see docs/deployment.md):
//!
//! ```sh
//! BLACKBOXUS_API_URL=http://127.0.0.1:8787 cargo test -p blackboxus-desktop -- --ignored
//! ```

use app_core::AppError;
use app_core::flows::{create_account, sign_in};
use app_core::http::{Https, ORIGIN};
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
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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

    // Bob's next sync only offers it: it's in no list, and he can't be made
    // to save anything there.
    b.sync(&transport, &bob)?;
    assert_eq!(b.summaries(&bob).len(), 1);
    assert!(b.item(&id, &item_id).is_err());
    let offers = b.offers();
    assert_eq!(offers.len(), 1);
    assert_eq!(
        (
            offers[0].name.as_str(),
            offers[0].role,
            offers[0].items,
            offers[0].people
        ),
        ("Personal", "viewer", 1, 1)
    );
    assert_eq!(
        offers[0].from,
        app_core::sharing_id::encode(alice.session.account_id())
    );
    // Still offered after another sync; accepting shows it, read-only.
    b.sync(&transport, &bob)?;
    assert_eq!(b.offers().len(), 1);
    b.accept_offer(&transport, &bob, id)?;
    assert!(b.offers().is_empty());
    b.sync(&transport, &bob)?;
    assert!(b.offers().is_empty());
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
    use app_core::http::Transport;
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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

    for person in rest.iter_mut() {
        person.1.sync(&transport, &person.0)?;
        person.1.accept_offer(&transport, &person.0, id)?;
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
    // Carol accepted it before, so its new key comes without asking.
    carol.1.sync(&transport, &carol.0)?;
    assert!(carol.1.offers().is_empty());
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
    use app_core::flows::{recover, recovery_key_set, set_recovery_key};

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
    client_core::vaults::written(&app_core::http::Transport::send(&transport, &request)?)?;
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
    use app_core::vaults::{VaultFiles, Vaults, log_key};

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
fn a_taken_email_is_said_before_the_password() -> Result<(), AppError> {
    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let email = format!("taken-{nonce}@example.com");
    let available = |email: &str| -> Result<bool, AppError> {
        let request = client_core::signup::email_check_request(email)?;
        Ok(client_core::signup::email_available(
            &app_core::http::Transport::send(&transport, &request)?,
        )?)
    };
    assert!(available(&email)?);
    create_account(&transport, &server, &email, PASSWORD)?;
    assert!(!available(&email.to_uppercase())?);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn deleting_a_vault_for_good() -> Result<(), AppError> {
    use app_core::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::{Field, FieldKind, Item, ItemType};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-delete-vault-{nonce}"));
    let email = format!("delete-vault-{nonce}@example.com");
    let (unlocked, _, secret_key, _) = create_account(&transport, &server, &email, PASSWORD)?;
    let mut vaults = Vaults::new(VaultFiles::new(dir.clone()), log_key()?);
    vaults.sync(&transport, &unlocked)?;
    let names = |v: &Vaults| -> Vec<String> {
        v.summaries(&unlocked).into_iter().map(|s| s.name).collect()
    };
    let personal = vault_core::VaultId::from_bytes(
        wire::unb64_array(&vaults.summaries(&unlocked)[0].id).unwrap_or_default(),
    );
    let (fresh, _) = sign_in(&transport, &server, &email, &secret_key, PASSWORD)?;
    // Not the only vault of one's own.
    assert_eq!(
        vaults
            .delete_vault(&transport, &unlocked, &fresh, personal)
            .err(),
        Some(AppError::LastVault)
    );

    let work = vaults.create(&transport, &unlocked, "Work")?;
    let note = Item {
        item_type: ItemType::SecureNote,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![Field::new(FieldKind::Title, "Door code")],
    };
    vaults.put(&transport, &unlocked, work, None, &note)?;
    assert_eq!(names(&vaults), ["Personal", "Work"]);
    vaults.delete_vault(&transport, &unlocked, &fresh, work)?;
    assert_eq!(names(&vaults), ["Personal"]);

    // Gone from the server too: another device never sees it.
    let mut other = Vaults::new(VaultFiles::new(dir.join("other")), log_key()?);
    other.sync(&transport, &unlocked)?;
    assert_eq!(names(&other), ["Personal"]);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn changing_the_master_password() -> Result<(), AppError> {
    use app_core::flows::{change_password, recovery_key_set};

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
    use app_core::vaults::{VaultFiles, Vaults, log_key};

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
    use app_core::flows::set_trusted_contact;
    use app_core::http::Transport;
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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

    let contact_text = app_core::sharing_id::encode(&contact_id);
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

    use app_core::http::Transport;
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    use app_core::vaults::{Keep, VaultFiles, Vaults, log_key};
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
    use app_core::http::Transport;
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
    use app_core::http::Transport;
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
    use app_core::http::Transport;
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    use app_core::http::Transport;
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
    use app_core::http::Transport;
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
    use app_core::http::Transport;
    use app_core::vaults::{VaultFiles, Vaults, log_key};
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
    // Not accepted yet, so nothing Bob is told about.
    assert!(b.shared_vaults(&bob).is_empty());
    b.accept_offer(&transport, &bob, alice_vault)?;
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

#[test]
#[ignore = "needs a running server"]
fn passkeys_are_made_kept_and_used() -> Result<(), AppError> {
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::passkey::{self, Caller};
    use app_core::state::AppState;
    use app_core::storage::Storage;
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::sync::Arc;

    #[derive(Clone)]
    struct TestHost(Arc<AppState>);
    impl app_core::Host for TestHost {
        fn state(&self) -> &AppState {
            &self.0
        }
        fn emit(&self, _: &str, _: Value) {}
    }

    // The Secret Key goes to an in-memory store: no system keychain here.
    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-passkeys-{nonce}"));
    std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
    let state = AppState::new(
        Storage::new(dir.clone()),
        Https::new(),
        DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
    );
    let email = format!("passkeys-{nonce}@example.com");
    app_core::api::create_account(
        &state,
        email,
        PASSWORD.to_owned().into(),
        PASSWORD.to_owned().into(),
    )
    .expect("an account");
    let host = TestHost(Arc::new(state));
    app_core::api::sync_vaults(&host).expect("the first vault");
    let state: &AppState = &host.0;

    let page = Caller {
        origin: "https://login.example.com".into(),
        package: None,
        fingerprint: None,
    };
    let create = |alg: i64, exclude: &[&str]| {
        json!({
            "rp": { "id": "example.com", "name": "Example" },
            "user": { "id": "dXNlci0x", "name": "maya@example.com", "displayName": "Maya" },
            "challenge": "Y2hhbGxlbmdlLTE",
            "pubKeyCredParams": [{ "type": "public-key", "alg": alg }],
            "excludeCredentials": exclude.iter().map(|id| json!({ "type": "public-key", "id": id })).collect::<Vec<_>>(),
        })
        .to_string()
    };

    // Made and saved, as a new login for the site.
    let made = passkey::create(state, &create(-7, &[]), &page, None, None);
    assert!(made.get("error").is_none(), "{made}");
    let response: Value =
        serde_json::from_str(made["response"].as_str().unwrap_or("")).unwrap_or_default();
    let id = response["id"].as_str().unwrap_or_default().to_owned();
    assert_eq!(B64URL.decode(&id).map(|b| b.len()).ok(), Some(16));
    let spki = B64URL
        .decode(response["response"]["publicKey"].as_str().unwrap_or(""))
        .unwrap_or_default();

    // The site asked not to make another for the same account.
    let again = passkey::create(state, &create(-7, &[&id]), &page, None, None);
    assert_eq!(again["error"], "exists");

    // Listed for the site, and for no other.
    let request =
        json!({ "rpId": "example.com", "challenge": "c2lnbi1pbg", "allowCredentials": [] })
            .to_string();
    let listed = passkey::list(state, &request, &page);
    let passkeys = listed["passkeys"].as_array().cloned().unwrap_or_default();
    assert_eq!(passkeys.len(), 1, "{listed}");
    assert_eq!(passkeys[0]["user_name"], "maya@example.com");
    let other = Caller {
        origin: "https://example.org".into(),
        package: None,
        fingerprint: None,
    };
    assert_eq!(passkey::list(state, &request, &other)["error"], "no_match");

    // Signing in: the signature checks out with the public key the site kept.
    let (vault, item) = (
        passkeys[0]["vault"].as_str().unwrap_or(""),
        passkeys[0]["item"].as_str().unwrap_or(""),
    );
    let signed = passkey::get(state, &request, &page, None, vault, item);
    let answer: Value =
        serde_json::from_str(signed["response"].as_str().unwrap_or("")).unwrap_or_default();
    assert_eq!(answer["id"], id.as_str());
    assert_eq!(answer["response"]["userHandle"], "dXNlci0x");
    let auth_data = B64URL
        .decode(
            answer["response"]["authenticatorData"]
                .as_str()
                .unwrap_or(""),
        )
        .unwrap_or_default();
    let client_data = B64URL
        .decode(answer["response"]["clientDataJSON"].as_str().unwrap_or(""))
        .unwrap_or_default();
    let signature = B64URL
        .decode(answer["response"]["signature"].as_str().unwrap_or(""))
        .unwrap_or_default();
    let mut message = auth_data.clone();
    message.extend(Sha256::digest(&client_data));
    {
        use p256::ecdsa::signature::Verifier as _;
        use p256::pkcs8::DecodePublicKey as _;
        let public = p256::ecdsa::VerifyingKey::from_public_key_der(&spki)
            .expect("the public key the site kept");
        let parsed = p256::ecdsa::Signature::from_der(&signature).expect("a DER signature");
        assert!(public.verify(&message, &parsed).is_ok());
    }
    assert_eq!(&auth_data[..32], Sha256::digest(b"example.com").as_slice());

    // Another site's page can't use it, even with the right login named.
    assert_eq!(
        passkey::get(state, &request, &other, None, vault, item)["error"],
        "no_match"
    );

    // An EdDSA passkey for another account goes into a second login.
    let second = json!({
        "rp": { "id": "example.com" },
        "user": { "id": "dXNlci0y", "name": "sam@example.com", "displayName": "Sam" },
        "challenge": "Y2hhbGxlbmdlLTI",
        "pubKeyCredParams": [{ "type": "public-key", "alg": -8 }],
    })
    .to_string();
    assert!(
        passkey::create(state, &second, &page, None, None)
            .get("error")
            .is_none()
    );
    assert_eq!(
        passkey::list(state, &request, &page)["passkeys"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );

    // A passkey upgrade: only straight after this app filled the password
    // for the same site and account.
    use app_core::autofill::{Ask, answer as ask};
    let shop = Caller {
        origin: "https://shop.example.net".into(),
        package: None,
        fingerprint: None,
    };
    let upgrade = |check: bool, user: &str| Ask::PasskeyUpgrade {
        request: json!({
            "rp": { "id": "shop.example.net" },
            "user": { "id": "dXNlci0z", "name": user, "displayName": "Maya" },
            "challenge": "Y2hhbGxlbmdlLTM",
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
        })
        .to_string(),
        caller: shop.clone(),
        client_data_hash: None,
        check,
    };
    let saved = ask(
        state,
        &Ask::Save {
            title: "Shop".into(),
            username: "maya".into(),
            password: "a long shop password".to_owned().into(),
            page: Some("https://shop.example.net/login".into()),
            app: None,
            vault: None,
        },
    );
    assert!(saved.get("error").is_none(), "{saved}");
    assert_eq!(ask(state, &upgrade(true, "maya"))["error"], "not_recent");
    let logins = ask(
        state,
        &Ask::Logins {
            page: Some("https://shop.example.net/login".into()),
            app: None,
        },
    );
    let login = &logins["logins"][0];
    let filled = ask(
        state,
        &Ask::Fill {
            vault: login["vault"].as_str().unwrap_or("").into(),
            item: login["item"].as_str().unwrap_or("").into(),
            page: Some("https://shop.example.net/login".into()),
        },
    );
    assert_eq!(filled["username"], "maya");
    // Another account, or another site, gets nothing.
    assert_eq!(ask(state, &upgrade(true, "sam"))["error"], "no_match");
    assert_eq!(ask(state, &upgrade(true, "maya"))["ok"], true);
    let made = ask(state, &upgrade(false, "maya"));
    assert!(made.get("error").is_none(), "{made}");
    // Into the same login, and once per fill.
    assert_eq!(ask(state, &upgrade(false, "maya"))["error"], "not_recent");
    let shop_request =
        json!({ "rpId": "shop.example.net", "challenge": "c2lnbi1pbg", "allowCredentials": [] })
            .to_string();
    let shop_keys = passkey::list(state, &shop_request, &shop);
    assert_eq!(shop_keys["passkeys"].as_array().map(Vec::len), Some(1));
    assert_eq!(shop_keys["passkeys"][0]["item"], login["item"]);
    // Turned off, nothing is made.
    app_core::api::update_settings(state, &json!({ "passkey_upgrades": false }))?;
    assert_eq!(ask(state, &upgrade(true, "maya"))["error"], "off");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn a_new_device_is_added_by_code_and_noticed() -> Result<(), AppError> {
    use app_core::device_unlock::DeviceUnlock;
    use app_core::enrol::{self, Progress};
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let device = |name: &str| {
        let dir = std::env::temp_dir().join(format!("blackboxus-enrol-{name}-{nonce}"));
        std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
        Ok::<_, AppError>(AppState::new(
            Storage::new(dir.clone()),
            Https::new(),
            DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
        ))
    };
    let phone = device("phone")?;
    let laptop = device("laptop")?;
    let email = format!("enrol-{nonce}@example.com");
    app_core::api::create_account(
        &phone,
        email.clone(),
        PASSWORD.to_owned().into(),
        PASSWORD.to_owned().into(),
    )?;
    // Unlocking again on the same phone is no new device.
    app_core::api::lock(&phone);
    app_core::api::unlock(&phone, PASSWORD.to_owned().into())?;

    // The laptop shows a code; nothing has been approved yet.
    let shown = enrol::show_code(&laptop)?;
    assert!(shown.code.starts_with("blackboxus-enrol:1:"));
    assert!(matches!(enrol::check(&laptop)?, Progress::Waiting));
    assert_eq!(
        enrol::approve(&phone, "not a code").err(),
        Some(AppError::InvalidDeviceCode)
    );

    // The phone scans and approves it; the laptop collects it once.
    enrol::approve(&phone, &shown.code)?;
    assert_eq!(
        enrol::approve(&phone, &shown.code).err(),
        Some(AppError::DeviceCodeExpired)
    );
    match enrol::check(&laptop)? {
        Progress::Ready { email: got } => assert_eq!(got, email),
        _ => panic!("approved"),
    }
    assert_eq!(
        enrol::sign_in(&laptop, "not-the-password".to_owned().into(), None).err(),
        Some(AppError::WrongCredentials)
    );
    let status = enrol::sign_in(&laptop, PASSWORD.to_owned().into(), None)?;
    assert!(!status.locked);

    // The phone hears of the laptop; the laptop of nothing.
    let notices = app_core::api::sign_in_notices(&phone)?;
    assert_eq!(notices.len(), 1);
    assert!(app_core::api::sign_in_notices(&laptop)?.is_empty());
    let seen = serde_json::to_value(&notices).map_err(|_| AppError::Internal)?;
    let at = seen[0]["signed_in_ms"].as_u64().unwrap_or_default();
    app_core::api::sign_in_notices_seen(&phone, at)?;
    assert!(app_core::api::sign_in_notices(&phone)?.is_empty());

    // Unlocking the laptop again isn't a new sign-in to tell about.
    app_core::api::lock(&laptop);
    app_core::api::unlock(&laptop, PASSWORD.to_owned().into())?;
    assert!(app_core::api::sign_in_notices(&phone)?.is_empty());
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn the_email_and_secret_key_can_be_changed() -> Result<(), AppError> {
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let device = |name: &str| {
        let dir = std::env::temp_dir().join(format!("blackboxus-change-{name}-{nonce}"));
        std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
        Ok::<_, AppError>(AppState::new(
            Storage::new(dir.clone()),
            Https::new(),
            DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
        ))
    };
    let pw = || PASSWORD.to_owned().into();
    let phone = device("phone")?;
    let old = format!("old-{nonce}@example.com");
    let new = format!("new-{nonce}@example.com");
    let other = format!("other-{nonce}@example.com");
    app_core::api::create_account(&phone, old.clone(), pw(), pw())?;
    let first_kit = app_core::api::show_emergency_kit(&phone, pw())?;
    let first_key = serde_json::to_value(&first_kit).map_err(|_| AppError::Internal)?["secret_key"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    app_core::api::create_recovery_key(&phone, pw())?;
    // Someone else holds one address already.
    let someone = device("someone")?;
    app_core::api::create_account(&someone, other.clone(), pw(), pw())?;

    // Refused: the same address, a taken one. (A wrong password is
    // refused as for a password change; each try counts against the
    // address's ten sign-ins in 15 minutes, which this test stays under.)
    assert_eq!(
        app_core::api::change_email(&phone, pw(), old.clone()).err(),
        Some(AppError::SameEmail)
    );
    assert_eq!(
        app_core::api::change_email(&phone, pw(), other.clone()).err(),
        Some(AppError::EmailTaken)
    );

    // Moved: the recovery key went with the old address.
    assert!(app_core::api::change_email(
        &phone,
        pw(),
        format!("  {}  ", new.to_uppercase())
    )?);
    assert!(!app_core::api::recovery_key_status(&phone)?);
    assert_eq!(phone.account().map(|a| a.email), Some(new.clone()));
    // Signing in elsewhere works with the new address only.
    let laptop = device("laptop")?;
    assert_eq!(
        app_core::api::sign_in(&laptop, old.clone(), first_key.clone().into(), pw()).err(),
        Some(AppError::WrongCredentials)
    );
    app_core::api::sign_in(&laptop, new.clone(), first_key.clone().into(), pw())?;
    // And unlocking the phone again does too.
    app_core::api::lock(&phone);
    app_core::api::unlock(&phone, pw())?;

    app_core::api::local_vaults(&phone)?;

    // A new Secret Key (on an account of its own, to stay under each
    // address's ten sign-ins in 15 minutes): the old one stops working,
    // the new one works, and nothing else changes.
    let owner = device("owner")?;
    let mail = format!("key-{nonce}@example.com");
    app_core::api::create_account(&owner, mail.clone(), pw(), pw())?;
    let old_key = serde_json::to_value(app_core::api::show_emergency_kit(&owner, pw())?)
        .map_err(|_| AppError::Internal)?["secret_key"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let kit = serde_json::to_value(app_core::api::new_secret_key(&owner, pw())?)
        .map_err(|_| AppError::Internal)?;
    let new_key = kit["secret_key"].as_str().unwrap_or_default().to_owned();
    assert_ne!(new_key, old_key);
    assert_eq!(kit["email"].as_str(), Some(mail.as_str()));
    let tablet = device("tablet")?;
    assert_eq!(
        app_core::api::sign_in(&tablet, mail.clone(), old_key.into(), pw()).err(),
        Some(AppError::WrongCredentials)
    );
    app_core::api::sign_in(&tablet, mail, new_key.into(), pw())?;
    app_core::api::lock(&owner);
    app_core::api::unlock(&owner, pw())?;
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn two_accounts_share_a_device_and_stay_apart() -> Result<(), AppError> {
    use app_core::api;
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-several-{nonce}"));
    std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
    let state = AppState::new(
        Storage::new(dir.clone()),
        Https::new(),
        DeviceUnlock::new(dir, Box::new(Unavailable)),
    );
    let pw = || PASSWORD.to_owned().into();
    let vaults = || -> Result<Vec<String>, AppError> {
        state.with_session(|s| {
            s.vaults.sync(&state.transport, &s.unlocked)?;
            Ok(s.vaults
                .summaries(&s.unlocked)
                .into_iter()
                .map(|v| v.name)
                .collect())
        })
    };
    let create = |name: &str| {
        state.with_session(|s| {
            s.vaults
                .create(&state.transport, &s.unlocked, name)
                .map(|_| ())
        })
    };
    let home = format!("home-{nonce}@example.com");
    let work = format!("work-{nonce}@example.com");

    api::create_account(&state, home.clone(), pw(), pw())?;
    create("Only at home")?;
    let status = api::add_account(&state)?;
    assert!(status.account.is_none() && status.locked);
    assert_eq!(status.accounts.len(), 1);
    // The same address again is refused before the server is asked.
    assert_eq!(
        api::create_account(&state, home.clone(), pw(), pw()).err(),
        Some(AppError::AccountHere)
    );
    api::create_account(&state, work.clone(), pw(), pw())?;
    create("Only at work")?;
    let names = vaults()?;
    assert!(names.contains(&"Only at work".into()) && !names.contains(&"Only at home".into()));

    let id = |email: &str| {
        let accounts = state.status().accounts;
        accounts
            .into_iter()
            .find(|a| a.email == email)
            .map(|a| a.id)
            .ok_or(AppError::NoAccount)
    };
    let status = api::switch_account(&state, id(&home)?)?;
    assert!(status.locked);
    assert_eq!(status.account.map(|a| a.email), Some(home.clone()));
    api::unlock(&state, pw())?;
    let names = vaults()?;
    assert!(names.contains(&"Only at home".into()) && !names.contains(&"Only at work".into()));

    // Signing out of one opens the other's lock screen.
    let status = api::sign_out(&state)?;
    assert_eq!(status.account.map(|a| a.email), Some(work));
    assert_eq!(status.accounts.len(), 1);
    api::unlock(&state, pw())?;
    assert!(vaults()?.contains(&"Only at work".into()));
    Ok(())
}

/// A security key in software: touches itself, and counts its uses.
struct SoftKey {
    key: p256::ecdsa::SigningKey,
    uses: u32,
}

impl SoftKey {
    fn header(&mut self, rp_id: &str, flags: u8) -> Vec<u8> {
        use sha2::Digest as _;
        self.uses = self.uses.saturating_add(1);
        let mut data = sha2::Sha256::digest(rp_id.as_bytes()).to_vec();
        data.push(flags);
        data.extend(self.uses.to_be_bytes());
        data
    }

    fn create(&mut self, ask: &app_core::api::KeyAsk) -> String {
        let mut data = self.header(&ask.rp_id, 0x41);
        data.extend([0; 16]);
        data.extend([0, 5]);
        data.extend(b"soft1");
        let point = self.key.verifying_key().to_sec1_point(false);
        let point = point.as_bytes();
        data.extend([0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 0x20]);
        data.extend(point.get(1..33).unwrap_or_default());
        data.extend([0x22, 0x58, 0x20]);
        data.extend(point.get(33..).unwrap_or_default());
        wire::b64(&data)
    }

    fn answer(&mut self, ask: &app_core::api::KeyAsk) -> zeroize::Zeroizing<String> {
        use p256::ecdsa::signature::Signer as _;
        let mut signed = self.header(&ask.rp_id, 0x01);
        let auth_data = wire::b64(&signed);
        signed.extend(wire::unb64(&ask.client_data_hash, 32).unwrap_or_default());
        let signature: p256::ecdsa::Signature = self.key.sign(&signed);
        serde_json::json!({
            "id": wire::b64(b"soft1"),
            "client_data": ask.client_data,
            "auth_data": auth_data,
            "signature": wire::b64(signature.to_der().as_bytes()),
        })
        .to_string()
        .into()
    }
}

#[test]
#[ignore = "needs a running server"]
fn a_security_key_signs_in_in_place_of_a_code() -> Result<(), AppError> {
    use app_core::api;
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;
    use app_core::totp::Totp;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let device = |name: &str| {
        let dir = std::env::temp_dir().join(format!("blackboxus-key-{name}-{nonce}"));
        std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
        Ok::<_, AppError>(AppState::new(
            Storage::new(dir.clone()),
            Https::new(),
            DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
        ))
    };
    let pw = || PASSWORD.to_owned().into();
    let value = |v: Result<serde_json::Value, serde_json::Error>| v.map_err(|_| AppError::Internal);

    let phone = device("phone")?;
    let email = format!("key-{nonce}@example.com");
    api::create_account(&phone, email.clone(), pw(), pw())?;
    let kit = value(serde_json::to_value(api::show_emergency_kit(&phone, pw())?))?;
    let secret_key = kit["secret_key"].as_str().unwrap_or_default().to_owned();

    // Only on top of an authenticator app.
    assert!(api::security_key_start(&phone).is_err());
    let setup = value(serde_json::to_value(api::two_step_setup(&phone)?))?;
    let totp = Totp::parse(setup["link"].as_str().unwrap_or_default())?;
    let now = u64::try_from(nonce / 1_000_000_000).unwrap_or_default();
    let code = totp.code_at(now)?.code.to_string();
    api::two_step_turn_on(&phone, pw(), code)?;

    let mut key = SoftKey {
        key: p256::ecdsa::SigningKey::from_slice(&[9; 32]).map_err(|_| AppError::Internal)?,
        uses: 0,
    };
    let ask = api::security_key_start(&phone)?;
    assert!(ask.keys.is_empty());
    let made = key.create(&ask);
    // A wrong password adds nothing, and the same answer can be sent again.
    assert_eq!(
        api::security_key_add(
            &phone,
            "not the password".to_owned().into(),
            ask.client_data.clone(),
            made.clone()
        )
        .err(),
        Some(AppError::WrongPassword)
    );
    api::security_key_add(&phone, pw(), ask.client_data.clone(), made.clone())?;
    // Its challenge is used up.
    assert!(api::security_key_add(&phone, pw(), ask.client_data, made).is_err());
    let status = value(serde_json::to_value(api::two_step_status(&phone)?))?;
    assert_eq!(status["keys"].as_array().map(Vec::len), Some(1));

    // A new device signs in with the key.
    let sign_in = |on: &AppState, step: Option<zeroize::Zeroizing<String>>| {
        api::sign_in_with_code(on, email.clone(), secret_key.clone().into(), pw(), step)
    };
    let laptop = device("laptop")?;
    assert!(api::sign_in_key_ask(&laptop)?.is_none());
    assert_eq!(sign_in(&laptop, None).err(), Some(AppError::TwoStepNeeded));
    let ask = api::sign_in_key_ask(&laptop)?.ok_or(AppError::Internal)?;
    assert_eq!(ask.keys, [wire::b64(b"soft1")]);
    // Another key's signature is a wrong code; then the right key.
    let mut thief = SoftKey {
        key: p256::ecdsa::SigningKey::from_slice(&[8; 32]).map_err(|_| AppError::Internal)?,
        uses: 50,
    };
    assert_eq!(
        sign_in(&laptop, Some(thief.answer(&ask))).err(),
        Some(AppError::WrongCode)
    );
    // That used the challenge up, so even the right key needs a new one.
    assert_eq!(
        sign_in(&laptop, Some(key.answer(&ask))).err(),
        Some(AppError::WrongCode)
    );
    let ask = api::sign_in_key_ask(&laptop)?.ok_or(AppError::Internal)?;
    let answer = key.answer(&ask);
    sign_in(&laptop, Some(answer.clone()))?;

    // An answer can't be replayed on another device's sign-in.
    let other = device("other")?;
    assert_eq!(sign_in(&other, None).err(), Some(AppError::TwoStepNeeded));
    assert_eq!(
        sign_in(&other, Some(answer)).err(),
        Some(AppError::WrongCode)
    );
    // Removed, the key is no longer offered; a code still works.
    api::security_key_remove(&phone, pw(), wire::b64(b"soft1"))?;
    assert!(api::sign_in_key_ask(&other)?.is_none());
    let next = totp.code_at(now + 30)?.code.to_string();
    sign_in(&other, Some(next.into()))?;
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn two_step_login_asks_new_devices_for_a_code() -> Result<(), AppError> {
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;
    use app_core::totp::Totp;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let device = |name: &str| {
        let dir = std::env::temp_dir().join(format!("blackboxus-2fa-{name}-{nonce}"));
        std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
        Ok::<_, AppError>(AppState::new(
            Storage::new(dir.clone()),
            Https::new(),
            DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
        ))
    };
    let pw = || PASSWORD.to_owned().into();
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default()
    };
    let key_of = |state: &AppState| -> Result<String, AppError> {
        Ok(
            serde_json::to_value(app_core::api::show_emergency_kit(state, pw())?)
                .map_err(|_| AppError::Internal)?["secret_key"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        )
    };
    let turn_on = |state: &AppState| -> Result<(Totp, Vec<String>), AppError> {
        let setup = serde_json::to_value(app_core::api::two_step_setup(state)?)
            .map_err(|_| AppError::Internal)?;
        let link = setup["link"].as_str().unwrap_or_default().to_owned();
        assert!(link.starts_with("otpauth://totp/BlackBoxus:"));
        let totp = Totp::parse(&link)?;
        // A wrong code doesn't turn it on.
        assert_eq!(
            app_core::api::two_step_turn_on(state, pw(), "000000".into()).err(),
            Some(AppError::WrongCode)
        );
        let code = totp.code_at(now())?.code.to_string();
        let codes = app_core::api::two_step_turn_on(state, pw(), code)?;
        Ok((totp, codes))
    };

    // Account one: codes from the authenticator.
    let phone = device("phone")?;
    let email = format!("2fa-{nonce}@example.com");
    app_core::api::create_account(&phone, email.clone(), pw(), pw())?;
    let secret_key = key_of(&phone)?;
    let off = serde_json::to_value(app_core::api::two_step_status(&phone)?)
        .map_err(|_| AppError::Internal)?;
    assert_eq!(off["enabled"], false);
    let (totp, codes) = turn_on(&phone)?;
    assert_eq!(codes.len(), 10);
    let on = serde_json::to_value(app_core::api::two_step_status(&phone)?)
        .map_err(|_| AppError::Internal)?;
    assert_eq!(
        (on["enabled"].clone(), on["backup_codes_left"].clone()),
        (true.into(), 10.into())
    );

    // A new device needs the code: none, a wrong one, then the right one
    // (the next step's, since the step used to turn it on can't be reused).
    let laptop = device("laptop")?;
    assert_eq!(
        app_core::api::sign_in(&laptop, email.clone(), secret_key.clone().into(), pw()).err(),
        Some(AppError::TwoStepNeeded)
    );
    assert_eq!(
        app_core::api::sign_in_with_code(
            &laptop,
            email.clone(),
            secret_key.clone().into(),
            pw(),
            Some("123456".to_owned().into())
        )
        .err(),
        Some(AppError::WrongCode)
    );
    let next = totp.code_at(now() + 30)?.code.to_string();
    app_core::api::sign_in_with_code(
        &laptop,
        email.clone(),
        secret_key.into(),
        pw(),
        Some(next.into()),
    )?;
    // The history shows the attempts; the phone heard of the new device.
    let history = serde_json::to_value(app_core::api::sign_in_history(&phone)?)
        .map_err(|_| AppError::Internal)?;
    let outcomes: Vec<&str> = history
        .as_array()
        .map(|a| a.iter().filter_map(|e| e["outcome"].as_str()).collect())
        .unwrap_or_default();
    assert!(outcomes.contains(&"wrong_code"), "{outcomes:?}");
    assert!(outcomes.contains(&"new_device"), "{outcomes:?}");

    // Account two: a backup code works once; turning it off stops asking.
    let owner = device("owner")?;
    let mail = format!("2fa-b-{nonce}@example.com");
    app_core::api::create_account(&owner, mail.clone(), pw(), pw())?;
    let key = key_of(&owner)?;
    let (_, codes) = turn_on(&owner)?;
    let backup = codes.first().cloned().unwrap_or_default();
    let tablet = device("tablet")?;
    app_core::api::sign_in_with_code(
        &tablet,
        mail.clone(),
        key.clone().into(),
        pw(),
        Some(backup.to_lowercase().into()),
    )?;
    let other = device("other")?;
    assert_eq!(
        app_core::api::sign_in_with_code(
            &other,
            mail.clone(),
            key.clone().into(),
            pw(),
            Some(backup.into())
        )
        .err(),
        Some(AppError::WrongCode)
    );
    let left = serde_json::to_value(app_core::api::two_step_status(&owner)?)
        .map_err(|_| AppError::Internal)?;
    assert_eq!(left["backup_codes_left"], 9);
    // Asking for the account to be deleted keeps the other backup codes:
    // every device is forgotten, so signing in to keep it needs one.
    app_core::api::delete_account(&owner, pw())?;
    let back = device("back")?;
    app_core::api::sign_in_with_code(
        &back,
        mail.clone(),
        key.clone().into(),
        pw(),
        Some(codes.get(1).cloned().unwrap_or_default().into()),
    )?;
    let left = serde_json::to_value(app_core::api::two_step_status(&back)?)
        .map_err(|_| AppError::Internal)?;
    assert_eq!(left["backup_codes_left"], 8);
    app_core::api::two_step_turn_off(&back, pw())?;
    app_core::api::sign_in(&other, mail, key.into(), pw())?;
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn changes_kept_here_first_reach_other_devices() -> Result<(), AppError> {
    use app_core::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let phone_dir = std::env::temp_dir().join(format!("blackboxus-outbox-a-{nonce}"));
    let laptop_dir = std::env::temp_dir().join(format!("blackboxus-outbox-b-{nonce}"));
    let (unlocked, _, _, _) = create_account(
        &transport,
        &server,
        &format!("outbox-{nonce}@example.com"),
        PASSWORD,
    )?;
    let mut phone = Vaults::new(VaultFiles::new(phone_dir.clone()), log_key()?);
    phone.sync(&transport, &unlocked)?;
    let id = VaultId::from_bytes(
        wire::unb64_array(
            &phone
                .summaries(&unlocked)
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let mut item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![
            Field::new(FieldKind::Title, "Harbor Mail"),
            Field::new(FieldKind::Password, "tX9#q2Lm"),
        ],
    };

    // Added and starred here: shown at once, nothing sent yet.
    let item_id = phone.put_offline(&unlocked, id, None, &item)?;
    item.set_favorite(true);
    phone.put_offline(&unlocked, id, Some(item_id), &item)?;
    assert_eq!(phone.pending_kind(&id, &item_id), Some("new"));
    assert_eq!(phone.item(&id, &item_id)?, item);

    let mut laptop = Vaults::new(VaultFiles::new(laptop_dir.clone()), log_key()?);
    laptop.sync(&transport, &unlocked)?;
    assert!(laptop.items(&id)?.is_empty());

    // Sent in the background: the other device sees it as last changed.
    phone.send_waiting(&transport, &unlocked)?;
    assert_eq!(phone.pending_kind(&id, &item_id), None);
    laptop.sync(&transport, &unlocked)?;
    assert_eq!(laptop.item(&id, &item_id)?, item);

    // Changed elsewhere first: the change made here waits for the person.
    let mut theirs = item.clone();
    theirs.set_favorite(false);
    laptop.put(&transport, &unlocked, id, Some(item_id), &theirs)?;
    let mut mine = item.clone();
    mine.set_archived(Some(5));
    phone.put_offline(&unlocked, id, Some(item_id), &mine)?;
    phone.send_waiting(&transport, &unlocked)?;
    assert_eq!(phone.pending_kind(&id, &item_id), Some("conflict"));

    // An unsent new item that's deleted never reaches the server.
    let gone = phone.put_offline(&unlocked, id, None, &item)?;
    phone.delete_offline(&unlocked, id, &gone)?;
    assert!(!phone.has_waiting(&id, &gone));

    let _ = std::fs::remove_dir_all(&phone_dir);
    let _ = std::fs::remove_dir_all(&laptop_dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn used_up_sign_ins_do_not_keep_the_owner_out() -> Result<(), AppError> {
    use std::sync::Arc;

    use app_core::Host;
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;

    #[derive(Clone)]
    struct TestHost(Arc<AppState>);
    impl Host for TestHost {
        fn state(&self) -> &AppState {
            &self.0
        }
        fn emit(&self, _: &str, _: serde_json::Value) {}
    }

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-limited-{nonce}"));
    std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
    let host = TestHost(Arc::new(AppState::new(
        Storage::new(dir.clone()),
        Https::new(),
        DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
    )));
    let state: &AppState = &host.0;
    let email = format!("limited-{nonce}@example.com");
    app_core::api::create_account(
        state,
        email.clone(),
        PASSWORD.to_owned().into(),
        PASSWORD.to_owned().into(),
    )?;
    let vaults = app_core::api::sync_vaults(&host)?.vaults.len();
    app_core::api::lock(state);

    // Someone else, knowing only the address, uses up its sign-ins.
    let stranger = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let guess = SecretKey::generate()?;
    let mut refused = false;
    for _ in 0..12 {
        if let Err(AppError::RateLimited(_)) =
            sign_in(&stranger, &server, &email, &guess, "not-the-password")
        {
            refused = true;
            break;
        }
    }
    assert!(refused);

    // The owner still opens their own copy, and only with the password.
    assert_eq!(
        app_core::api::unlock(state, "not-the-password".to_owned().into()).err(),
        Some(AppError::WrongPassword)
    );
    let status = app_core::api::unlock(state, PASSWORD.to_owned().into())?;
    assert!(!status.locked && status.offline);
    // Syncing waits instead of ending the session it doesn't have.
    let synced = app_core::api::sync_vaults(&host)?;
    assert!(synced.offline);
    assert_eq!(synced.vaults.len(), vaults);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn many_items_are_tagged_moved_and_keep_their_history() -> Result<(), AppError> {
    use std::sync::Arc;

    use app_core::Host;
    use app_core::api;
    use app_core::device_unlock::DeviceUnlock;
    use app_core::hello::Unavailable;
    use app_core::state::AppState;
    use app_core::storage::Storage;

    #[derive(Clone)]
    struct TestHost(Arc<AppState>);
    impl Host for TestHost {
        fn state(&self) -> &AppState {
            &self.0
        }
        fn emit(&self, _: &str, _: serde_json::Value) {}
    }

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-many-{nonce}"));
    std::fs::create_dir_all(&dir).map_err(|_| AppError::Storage)?;
    let host = TestHost(Arc::new(AppState::new(
        Storage::new(dir.clone()),
        Https::new(),
        DeviceUnlock::new(dir.join("unlock"), Box::new(Unavailable)),
    )));
    let state: &AppState = &host.0;
    api::create_account(
        state,
        format!("many-{nonce}@example.com"),
        PASSWORD.to_owned().into(),
        PASSWORD.to_owned().into(),
    )?;
    let home = api::sync_vaults(&host)?.vaults[0].id.clone();
    api::create_vault(state, "Work".to_owned())?;
    let vaults = api::sync_vaults(&host)?.vaults;
    let work = vaults
        .iter()
        .find(|v| v.name == "Work")
        .ok_or(AppError::NotFound)?
        .id
        .clone();
    let input = |title: &str, username: &str| {
        serde_json::from_value::<app_core::items::ItemInput>(serde_json::json!({
            "type": "login", "title": title,
            "fields": [{ "kind": "username", "label": "", "value": username }],
        }))
        .map_err(|_| AppError::Internal)
    };
    let mut ids = Vec::new();
    for title in ["One", "Two", "Three"] {
        ids.push(api::save_item(
            state,
            home.clone(),
            None,
            input(title, "old@example.com")?,
        )?);
    }
    // An edit is remembered, and can be put back.
    api::save_item(
        state,
        home.clone(),
        Some(ids[0].clone()),
        input("One", "new@example.com")?,
    )?;
    let one = api::get_item(state, home.clone(), ids[0].clone(), None)?;
    assert_eq!(one.history.len(), 1);
    api::restore_old_value(state, home.clone(), ids[0].clone(), 0)?;
    let one = api::get_item(state, home.clone(), ids[0].clone(), None)?;
    assert_eq!(one.fields[0].value.as_deref(), Some("old@example.com"));

    api::tag_items(state, home.clone(), ids.clone(), " Job ".to_owned(), false)?;
    api::tag_items(
        state,
        home.clone(),
        ids[..1].to_vec(),
        "job".to_owned(),
        true,
    )?;
    api::mark_items(state, home.clone(), ids.clone(), "favorite".to_owned())?;
    let listed = api::list_items(state, home.clone(), None)?;
    assert!(listed.iter().all(|i| i.favorite));
    assert_eq!(listed.iter().filter(|i| i.tags == ["Job"]).count(), 2);

    // One with a file stays; the others go, history and all.
    api::add_attachment(state, home.clone(), ids[2].clone(), "id.txt", &b"scan"[..])?;
    let moved = api::move_items(state, home.clone(), ids.clone(), work.clone())?;
    assert_eq!((moved.moved, moved.with_files), (2, 1));
    assert_eq!(api::list_items(state, home.clone(), None)?.len(), 1);
    let there = api::list_items(state, work.clone(), None)?;
    assert_eq!(there.len(), 2);
    let one = there
        .iter()
        .find(|i| i.title == "One")
        .ok_or(AppError::NotFound)?;
    let one = api::get_item(state, work.clone(), one.id.clone(), None)?;
    assert_eq!(one.history.len(), 1);
    assert_eq!(
        api::move_items(state, home.clone(), ids, home).err(),
        Some(AppError::InvalidSetting)
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// Counts what is copied and cleared.
#[derive(Clone, Default)]
struct Board(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl app_core::clipboard::SecretClipboard for Board {
    fn copy(&self, _: zeroize::Zeroizing<String>, _: core::time::Duration) -> Result<(), AppError> {
        Ok(())
    }

    fn clear_now(&self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// An app with `state`, without screens.
#[derive(Clone)]
struct NoScreens(std::sync::Arc<app_core::state::AppState>);

impl app_core::Host for NoScreens {
    fn state(&self) -> &app_core::state::AppState {
        &self.0
    }
    fn emit(&self, _: &str, _: serde_json::Value) {}
}

#[test]
#[ignore = "needs a running server"]
fn the_vaults_lock_on_time_while_the_app_is_away() -> Result<(), AppError> {
    use app_core::{api, away};
    use std::sync::atomic::Ordering;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-away-{nonce}"));
    let board = Board::default();
    let state = app_core::state::AppState::new(
        app_core::storage::Storage::new(dir.clone()),
        Https::new(),
        app_core::device_unlock::DeviceUnlock::new(
            dir.join("unlock"),
            Box::new(app_core::hello::Unavailable),
        ),
    )
    .with_clipboard(Box::new(board.clone()));
    let app = NoScreens(std::sync::Arc::new(state));
    let state = &app.0;
    let password = || zeroize::Zeroizing::new(PASSWORD.to_owned());
    api::create_account(
        state,
        format!("away-{nonce}@example.com"),
        password(),
        password(),
    )?;
    let locked = || api::app_status(state).locked;
    assert!(!locked());

    // On the screen, or away for less than its time: open.
    api::update_settings(state, &serde_json::json!({ "auto_lock_minutes": 1 }))?;
    away::check(&app);
    assert!(!locked());
    assert_eq!(away::left(&app), Some(60_000));
    away::check(&app);
    assert!(!locked());

    // Away for its time: locked by the first question, and what was copied
    // is cleared.
    std::thread::sleep(std::time::Duration::from_secs(61));
    assert!(!locked());
    away::check(&app);
    assert!(locked());
    assert_eq!(board.0.load(Ordering::SeqCst), 1);

    // Back, and left with "straight away": locked at once, but a copy made
    // just before stays until its own time.
    away::back(&app);
    api::unlock(state, password())?;
    away::check(&app);
    assert!(!locked());
    let cleared = board.0.load(Ordering::SeqCst);
    api::update_settings(state, &serde_json::json!({ "auto_lock_minutes": 0 }))?;
    assert_eq!(away::left(&app), None);
    assert!(locked());
    assert_eq!(board.0.load(Ordering::SeqCst), cleared);

    // The lock tile.
    away::back(&app);
    api::unlock(state, password())?;
    away::lock_now(&app);
    assert!(locked());
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// An app on another device, with its own folder.
fn app_in(dir: &std::path::Path) -> NoScreens {
    NoScreens(std::sync::Arc::new(app_core::state::AppState::new(
        app_core::storage::Storage::new(dir.to_owned()),
        Https::new(),
        app_core::device_unlock::DeviceUnlock::new(
            dir.join("unlock"),
            Box::new(app_core::hello::Unavailable),
        ),
    )))
}

#[test]
#[ignore = "needs a running server"]
fn one_device_locks_the_others() -> Result<(), AppError> {
    use app_core::api;

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-lock-{nonce}"));
    let (here, there) = (app_in(&dir.join("a")), app_in(&dir.join("b")));
    let email = format!("lock-{nonce}@example.com");
    let password = || zeroize::Zeroizing::new(PASSWORD.to_owned());
    api::create_account(&here.0, email.clone(), password(), password())?;
    let record = here.0.account().ok_or(AppError::NoAccount)?;
    let key = here.0.storage.secret_key(&record)?;
    api::sign_in(&there.0, email, key.to_display_string(), password())?;
    let locked = |app: &NoScreens| api::app_status(&app.0).locked;
    let soon = |app: &NoScreens| {
        (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            locked(app)
        })
    };
    let listen = |app: &NoScreens| -> Result<(), AppError> {
        api::sync_vaults(app)?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        Ok(())
    };

    // Connected: at once. The one that asked stays open.
    listen(&here)?;
    listen(&there)?;
    api::lock_other_devices(&here.0)?;
    assert!(soon(&there));
    assert!(!locked(&here));

    // Opened again since: reconnecting tells it of the old request, and it
    // stays open.
    api::unlock(&there.0, password())?;
    listen(&there)?;
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!locked(&there));

    // Open but not listening (asleep, offline) when asked: it locks when
    // it's back.
    api::lock(&there.0);
    api::unlock(&there.0, password())?;
    std::thread::sleep(std::time::Duration::from_millis(1100));
    api::lock_other_devices(&here.0)?;
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(!locked(&there));
    listen(&there)?;
    assert!(soon(&there));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server"]
fn what_is_dropped_in_while_locked_is_put_away() -> Result<(), AppError> {
    use app_core::{api, drops, save_to};

    if keyring_core::get_default_store().is_none() {
        keyring_core::set_default_store(
            keyring_core::mock::Store::new().map_err(|_| AppError::Storage)?,
        );
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-drop-{nonce}"));
    let app = app_in(&dir);
    let state = &app.0;
    let password = || zeroize::Zeroizing::new(PASSWORD.to_owned());
    let secret = |t: &str| zeroize::Zeroizing::new(t.to_owned());
    api::create_account(
        state,
        format!("drop-{nonce}@example.com"),
        password(),
        password(),
    )?;
    api::sync_vaults(&app)?;

    // Never unlocked with this: nothing to seal to yet.
    assert_eq!(
        drops::add_text(state, "note", secret("x"), "").err(),
        Some(AppError::DropInNotReady)
    );
    assert_eq!(drops::put_away(state)?.count, 0);
    api::lock(state);

    drops::add_text(state, "note", secret("Gate code 4711"), "")?;
    drops::add_text(state, "password", secret("Zk4!pq9#"), " Wi-Fi ")?;
    assert_eq!(drops::waiting(state), 2);
    let code = "otpauth://totp/Mail:alex?secret=JBSWY3DPEHPK3PXP&issuer=Mail";
    drops::add_text(state, "code", secret(code), "")?;
    drops::add_file(state, "scan.txt", &b"a scan"[..])?;
    assert_eq!(drops::waiting(state), 4);
    assert_eq!(
        drops::put_away(state).err(),
        Some(AppError::Locked),
        "only once unlocked"
    );
    // Nothing readable on the disk.
    let waiting: Vec<u8> = std::fs::read_dir(dir.join("drop-in"))
        .map_err(|_| AppError::Storage)?
        .flatten()
        .flat_map(|e| std::fs::read(e.path()).unwrap_or_default())
        .collect();
    assert!(!waiting.windows(9).any(|w| w == b"Gate code"));

    api::unlock(state, password())?;
    let vault = api::sync_vaults(&app)?.vaults[0].id.clone();
    let filed = drops::put_away(state)?;
    assert_eq!((filed.count, filed.waiting), (4, 0));
    let items = api::list_items(state, vault.clone(), None)?;
    assert_eq!(items.len(), 4);
    assert!(items.iter().all(|i| i.tags == ["Dropped in"]));
    assert!(items.iter().any(|i| i.title == "Mail" && i.has_code));
    assert!(items.iter().any(|i| i.title == "Wi-Fi"));
    assert!(
        items
            .iter()
            .any(|i| i.title == "scan.txt" && i.attachments == 1)
    );
    // Once is enough.
    assert_eq!(drops::put_away(state)?.count, 0);

    // Added straight away, into the vault chosen, and only that one.
    api::create_vault(state, "Holidays".into())?;
    let holidays = api::sync_vaults(&app)?
        .vaults
        .iter()
        .find(|v| v.name == "Holidays")
        .ok_or(AppError::NotFound)?
        .id
        .clone();
    api::lock(state);
    let now = drops::add_text(state, "note", secret("Bring the keys"), "Cabin")?;
    drops::add_text(state, "note", secret("for later"), "Later")?;
    assert_eq!(
        drops::put_one_away(state, &now, &holidays).err(),
        Some(AppError::Locked)
    );
    api::unlock(state, password())?;
    for wrong in ["", "nothing", "../drop-in", "../drop-in.key"] {
        assert_eq!(
            drops::put_one_away(state, wrong, &holidays).err(),
            Some(AppError::NotFound)
        );
    }
    // Unlocked without the app's screens, which sync: the vaults are there.
    assert_eq!(save_to::targets(state, "", "", None, None)?.vaults.len(), 2);
    drops::put_one_away(state, &now, &holidays)?;
    assert_eq!(
        drops::put_one_away(state, &now, &holidays).err(),
        Some(AppError::NotFound),
        "not twice"
    );
    let there = api::list_items(state, holidays.clone(), None)?;
    assert_eq!(there.len(), 1);
    assert_eq!(there[0].title, "Cabin");
    assert_eq!(drops::waiting(state), 1);
    // The rest goes where Settings says.
    assert_eq!(
        save_to::set_usual(state, "nothing").err(),
        Some(AppError::NotFound)
    );
    let to = save_to::set_usual(state, &holidays)?;
    assert_eq!(to.chosen.as_deref(), Some(holidays.as_str()));
    assert_eq!((to.vaults.len(), to.update), (2, None));
    assert_eq!(drops::put_away(state)?.vault, "Holidays");
    assert_eq!(api::list_items(state, holidays, None)?.len(), 2);

    // A file that isn't a picture isn't shown as one; a picture is, whole.
    let text = items.iter().find(|i| i.title == "scan.txt");
    let text = text.ok_or(AppError::NotFound)?.id.clone();
    let shown = api::view_attachment(state, vault.clone(), text.clone(), 0, None);
    assert_eq!(shown.err(), Some(AppError::NotAPicture));
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), &[0xff; 5]].concat();
    api::add_attachment(state, vault.clone(), text.clone(), "id.txt", png.as_slice())?;
    let shown = api::view_attachment(state, vault, text, 1, None)?;
    assert_eq!((shown.name.as_str(), shown.mime), ("id.txt", "image/png"));
    assert_eq!(shown.data.as_str(), "iVBORw0KGgr//////w==");

    // Nothing stays after signing out.
    api::lock(state);
    drops::add_text(state, "note", secret("later"), "")?;
    api::unlock(state, password())?;
    api::sign_out(state)?;
    assert!(!dir.join("drop-in").exists() && !dir.join("drop-in.key").exists());
    assert!(!dir.join("save-to").exists());
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A connection that drops at the `PUT` of a vault key, while `cut`.
struct Cut {
    inner: Https,
    cut: std::cell::Cell<bool>,
}

impl app_core::http::Transport for Cut {
    fn send(&self, request: &client_core::Request) -> Result<client_core::Response, AppError> {
        if self.cut.get()
            && request.method == client_core::Method::Put
            && request.path.ends_with("/keys")
        {
            return Err(AppError::Offline);
        }
        app_core::http::Transport::send(&self.inner, request)
    }
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn other_peoples_vaults_and_cut_connections() -> Result<(), AppError> {
    use app_core::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::log::Role;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Cut {
        inner: Https::new(),
        cut: std::cell::Cell::new(false),
    };
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-others-{nonce}"));
    let person = |name: &str| -> Result<_, AppError> {
        let email = format!("{name}-{nonce}@example.com");
        let (unlocked, _, _, _) = create_account(&transport.inner, &server, &email, PASSWORD)?;
        Ok((
            unlocked,
            Vaults::new(VaultFiles::new(dir.join(name)), log_key()?),
        ))
    };
    let (alice, mut a) = person("alice")?;
    let (bob, mut b) = person("bob")?;
    let first = |v: &Vaults, who: &client_core::login::Unlocked| {
        v.summaries(who)
            .first()
            .map(|v| v.id.clone())
            .unwrap_or_default()
    };
    let id_of = |text: &str| VaultId::from_bytes(wire::unb64_array(text).unwrap_or_default());

    // The connection drops before the first vault's key is stored: the next
    // sync gives the vault a new key instead of leaving it unusable.
    transport.cut.set(true);
    assert_eq!(a.sync(&transport, &alice), Err(AppError::Offline));
    transport.cut.set(false);
    a.sync(&transport, &alice)?;
    let id = id_of(&first(&a, &alice));
    let item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![Field::new(FieldKind::Title, "Family Wi-Fi")],
    };
    a.put(&transport, &alice, id, None, &item)?;
    assert_eq!(a.items(&id)?.len(), 1);

    // Bob is made an owner before his own first sync, of a vault with a
    // name before his own. He still gets a vault of his own, listed first,
    // so nothing he saves goes to Alice's by itself.
    let bob_id = app_core::sharing_id::encode(bob.session.account_id());
    a.rename(&transport, &alice, id, "Accounts")?;
    a.look_up(&transport, &alice, id, &bob_id)?;
    a.share(&transport, &alice, id, &bob_id, Role::Owner)?;
    b.sync(&transport, &bob)?;
    b.accept_offer(&transport, &bob, id)?;
    let listed = b.summaries(&bob);
    assert_eq!(listed.len(), 2);
    assert!(listed[0].mine && listed[0].owner && listed[0].name == "Personal");
    assert!(!listed[1].mine && listed[1].owner && listed[1].name == "Accounts");
    assert_eq!(b.items(&id)?.len(), 1);
    // The last vault of one's own can't be deleted, whatever else is owned.
    assert_eq!(
        b.delete_vault(&transport, &bob, &bob, id_of(&listed[0].id)),
        Err(AppError::LastVault)
    );

    // Bob's connection drops while he replaces the key; his next sync
    // finishes it, and Alice's old item is still there.
    let alice_id = app_core::sharing_id::encode(alice.session.account_id());
    transport.cut.set(true);
    assert_eq!(
        b.remove_member(&transport, &bob, id, &alice_id),
        Err(AppError::Offline)
    );
    transport.cut.set(false);
    b.sync(&transport, &bob)?;
    b.put(&transport, &bob, id, None, &item)?;
    assert_eq!(b.items(&id)?.len(), 2);
    assert_eq!(b.unchecked(), 0);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
#[ignore = "needs a running server and BLACKBOXUS_LOG_KEY"]
fn a_vault_not_accepted_can_be_declined() -> Result<(), AppError> {
    use app_core::vaults::{VaultFiles, Vaults, log_key};
    use vault_core::log::Role;
    use vault_core::{Field, FieldKind, Item, ItemType, VaultId};

    let transport = Https::new();
    let server = ServerIdentity::new(ORIGIN)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("blackboxus-offers-{nonce}"));
    let person = |name: &str| -> Result<_, AppError> {
        let email = format!("{name}-{nonce}@example.com");
        let (unlocked, _, _, _) = create_account(&transport, &server, &email, PASSWORD)?;
        let mut vaults = Vaults::new(VaultFiles::new(dir.join(name)), log_key()?);
        vaults.sync(&transport, &unlocked)?;
        Ok((unlocked, vaults))
    };
    let (alice, mut a) = person("alice")?;
    let (bob, mut b) = person("bob")?;
    let (carol, mut c) = person("carol")?;
    let id = VaultId::from_bytes(wire::unb64_array(&a.summaries(&alice)[0].id).unwrap_or_default());
    // A name made to hide the words around it is cleaned.
    a.create(&transport, &alice, "Spare")?;
    a.rename(&transport, &alice, id, "Bank \u{202e}knab")?;
    let bob_id = app_core::sharing_id::encode(bob.session.account_id());
    let carol_id = app_core::sharing_id::encode(carol.session.account_id());
    let share = |a: &mut Vaults, who: &str, role| -> Result<(), AppError> {
        a.look_up(&transport, &alice, id, who)?;
        a.share(&transport, &alice, id, who, role)
    };

    // Declining leaves the vault; it isn't offered again until it is shared
    // again.
    share(&mut a, &bob_id, Role::Owner)?;
    b.sync(&transport, &bob)?;
    assert_eq!(b.offers()[0].name, "Bank knab");
    b.decline_offer(&transport, &bob, id)?;
    b.sync(&transport, &bob)?;
    assert!(b.offers().is_empty());
    assert_eq!(b.summaries(&bob).len(), 1);
    a.sync(&transport, &alice)?;
    assert_eq!(a.members(&id, &alice)?.len(), 1);

    // Shared again, and the key replaced while Bob hasn't answered.
    share(&mut a, &bob_id, Role::Owner)?;
    share(&mut a, &carol_id, Role::Viewer)?;
    a.remove_member(&transport, &alice, id, &carol_id)?;
    b.sync(&transport, &bob)?;
    assert_eq!(b.offers().len(), 1);
    b.accept_offer(&transport, &bob, id)?;
    let item = Item {
        item_type: ItemType::Login,
        created_ms: 1,
        modified_ms: 1,
        fields: vec![Field::new(FieldKind::Title, "Heating")],
    };
    b.put(&transport, &bob, id, None, &item)?;
    // On another device of his it is there without asking again.
    let mut b2 = Vaults::new(VaultFiles::new(dir.join("bob2")), log_key()?);
    b2.sync(&transport, &bob)?;
    assert!(b2.offers().is_empty());
    assert_eq!(b2.items(&id)?.len(), 1);
    // Left, then shared once more: he is asked again.
    b.leave(&transport, &bob, id)?;
    a.sync(&transport, &alice)?;
    share(&mut a, &bob_id, Role::Viewer)?;
    b2.sync(&transport, &bob)?;
    assert_eq!(b2.offers().len(), 1);
    assert_eq!(b2.summaries(&bob).len(), 1);
    b2.decline_offer(&transport, &bob, id)?;

    // Carol is made an owner, and Alice leaves: left as the only owner of a
    // vault she never accepted, Carol can still decline it, and Bob gets it.
    a.sync(&transport, &alice)?;
    share(&mut a, &bob_id, Role::Viewer)?;
    share(&mut a, &carol_id, Role::Owner)?;
    a.leave(&transport, &alice, id)?;
    c.sync(&transport, &carol)?;
    assert_eq!(c.offers()[0].people, 1);
    c.leave_all_unaccepted(&transport, &carol)?;
    c.sync(&transport, &carol)?;
    assert!(c.offers().is_empty());
    b.sync(&transport, &bob)?;
    assert_eq!(b.offers()[0].role, "owner");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
