import Foundation

/// The calls the screens make, by name, as the desktop's lib/api.ts.
enum Api {
    static func status() async throws -> AppStatus { try await Core.request("app_status") }
    static func ratePassword(_ password: String, email: String) async throws -> Rating {
        try await Core.request("rate_password", ["password": password, "email": email])
    }
    /// Whether an account can be made with `email` (sign-up, step 1).
    static func emailAvailable(_ email: String) async throws -> Bool {
        try await Core.request("email_available", ["email": email])
    }
    static func createAccount(email: String, password: String, confirm: String) async throws -> Created {
        try await Core.request("create_account", ["email": email, "password": password, "confirm": confirm])
    }
    /// `code`: the two-step code, after an attempt failed with `two_step_needed`.
    static func signIn(email: String, secretKey: String, password: String, code: String? = nil) async throws -> AppStatus {
        try await Core.request("sign_in", ["email": email, "secret_key": secretKey, "password": password,
                                           "code": (code as Any?) ?? NSNull()])
    }
    static func recoverAccount(email: String, recoveryKey: String, password: String, confirm: String) async throws -> Created {
        try await Core.request("recover_account", ["email": email, "recovery_key": recoveryKey, "password": password, "confirm": confirm])
    }
    static func unlock(_ password: String, code: String? = nil) async throws -> AppStatus {
        try await Core.request("unlock", ["password": password, "code": (code as Any?) ?? NSNull()])
    }
    static func unlockWithFaceId() async throws -> AppStatus { try await Core.request("unlock_with_hello") }

    // The AutoFill extension's questions (crates/app-core/src/autofill.rs).
    static func autofillLogins(page: String?) async throws -> AutofillLogins {
        try await Core.request("autofill", ["ask": ["kind": "logins", "page": (page as Any?) ?? NSNull()] as [String: Any]])
    }
    static func autofillIdentities() async throws -> AutofillIdentities {
        try await Core.request("autofill", ["ask": ["kind": "identities"] as [String: Any]])
    }
    static func autofillFill(_ vault: String, _ item: String, page: String?) async throws -> AutofillFill {
        try await Core.request("autofill", ["ask": ["kind": "fill", "vault": vault, "item": item, "page": (page as Any?) ?? NSNull()] as [String: Any]])
    }
    static func autofillCode(_ vault: String, _ item: String, page: String?) async throws -> AutofillCode {
        try await Core.request("autofill", ["ask": ["kind": "code", "vault": vault, "item": item, "page": (page as Any?) ?? NSNull()] as [String: Any]])
    }
    static func autofillSaveTo(title: String, username: String, page: String?) async throws -> SaveTo {
        try await Core.request("autofill", ["ask": [
            "kind": "save_to", "title": title, "username": username,
            "page": (page as Any?) ?? NSNull(), "app": NSNull(),
        ] as [String: Any]])
    }
    static func autofillSave(title: String, username: String, password: String, page: String?, vault: String?) async throws -> SavedLogin {
        try await Core.request("autofill", ["ask": [
            "kind": "save", "title": title, "username": username, "password": password,
            "page": (page as Any?) ?? NSNull(), "app": NSNull(),
            "vault": (vault as Any?) ?? NSNull(),
        ] as [String: Any]])
    }
    /// A passkey question (crates/app-core/src/passkey.rs). `request` is the
    /// site's WebAuthn options as JSON; iOS has already checked that the
    /// app or page may use `rp`, so the caller is that site.
    static func autofillPasskeys(rp: String, request: String) async throws -> PasskeyList {
        try await Core.request("autofill", ["ask": [
            "kind": "passkey_list", "request": request, "caller": ["origin": "https://" + rp],
        ] as [String: Any]])
    }
    static func autofillPasskeyGet(rp: String, request: String, hash: String, vault: String, item: String) async throws -> PasskeyAnswer {
        try await Core.request("autofill", ["ask": [
            "kind": "passkey_get", "request": request, "caller": ["origin": "https://" + rp],
            "client_data_hash": hash, "vault": vault, "item": item,
        ] as [String: Any]])
    }
    static func autofillPasskeyCreate(rp: String, request: String, hash: String, vault: String?) async throws -> PasskeyAnswer {
        try await Core.request("autofill", ["ask": [
            "kind": "passkey_create", "request": request, "caller": ["origin": "https://" + rp],
            "client_data_hash": hash, "vault": (vault as Any?) ?? NSNull(),
        ] as [String: Any]])
    }
    static func autofillCards() async throws -> CardList {
        try await Core.request("autofill", ["ask": ["kind": "cards"] as [String: Any]])
    }
    static func autofillAddresses() async throws -> AddressList {
        try await Core.request("autofill", ["ask": ["kind": "addresses"] as [String: Any]])
    }
    /// One card's or address's details by part, or `["error": …]`.
    static func autofillDetails(card: Bool, vault: String, item: String) async throws -> [String: String] {
        try await Core.request("autofill", ["ask": ["kind": card ? "fill_card" : "fill_address", "vault": vault, "item": item] as [String: Any]])
    }
    static func lock() async throws -> AppStatus { try await Core.request("lock") }
    /// Locks, and uses another account on this device.
    static func switchAccount(_ id: String) async throws -> AppStatus { try await Core.request("switch_account", ["id": id]) }
    /// Locks, and gets ready for another account to be signed in to or made.
    static func addAccount() async throws -> AppStatus { try await Core.request("add_account") }
    static func signOut() async throws -> AppStatus { try await Core.request("sign_out") }
    static func helloEnable() async throws -> AppStatus { try await Core.request("hello_enable") }
    static func helloDisable() async throws -> AppStatus { try await Core.request("hello_disable") }
    static func appLeft() async { try? await Core.perform("app_left") }
    static func appBack() async { try? await Core.perform("app_back") }

    static func sync() async throws -> Synced { try await Core.request("sync_vaults") }
    static func localVaults() async throws -> Synced { try await Core.request("local_vaults") }
    static func listItems(_ vault: String) async throws -> [ItemSummary] { try await Core.request("list_items", ["vault": vault]) }
    static func getItem(_ vault: String, _ item: String) async throws -> ItemView {
        try await Core.request("get_item", ["vault": vault, "item": item])
    }
    static func revealField(_ vault: String, _ item: String, _ index: Int) async throws -> String {
        try await Core.request("reveal_field", ["vault": vault, "item": item, "index": index])
    }
    static func copyField(_ vault: String, _ item: String, _ index: Int) async throws {
        try await Core.perform("copy_field", ["vault": vault, "item": item, "index": index])
    }
    static func revealOldValue(_ vault: String, _ item: String, _ index: Int) async throws -> String {
        try await Core.request("reveal_old_value", ["vault": vault, "item": item, "index": index])
    }
    /// Puts an earlier value back in its field; what it holds now joins the history.
    static func restoreOldValue(_ vault: String, _ item: String, _ index: Int) async throws {
        try await Core.perform("restore_old_value", ["vault": vault, "item": item, "index": index])
    }
    static func copyOldValue(_ vault: String, _ item: String, _ index: Int) async throws {
        try await Core.perform("copy_old_value", ["vault": vault, "item": item, "index": index])
    }
    static func totpCode(_ vault: String, _ item: String, _ index: Int) async throws -> TotpCode {
        try await Core.request("totp_code", ["vault": vault, "item": item, "index": index])
    }
    static func copyText(_ text: String) async throws { try await Core.perform("copy_text", ["text": text]) }
    static func website(_ vault: String, _ item: String) async throws -> String {
        try await Core.request("website", ["vault": vault, "item": item])
    }
    /// `favorite`, `unfavorite`, `trash`, `restore`, `archive` or `unarchive`.
    static func markItem(_ vault: String, _ item: String, _ action: String) async throws {
        try await Core.perform("mark_item", ["vault": vault, "item": item, "action": action])
    }
    /// `markItem` for several items.
    static func markItems(_ vault: String, _ items: [String], _ action: String) async throws {
        try await Core.perform("mark_items", ["vault": vault, "items": items, "action": action])
    }
    static func tagItems(_ vault: String, _ items: [String], _ tag: String) async throws {
        try await Core.perform("tag_items", ["vault": vault, "items": items, "tag": tag, "remove": false])
    }
    /// Moves items to another vault; ones with files stay.
    static func moveItems(_ vault: String, _ items: [String], to: String) async throws -> Moved {
        try await Core.request("move_items", ["vault": vault, "items": items, "to": to])
    }
    static func deleteItem(_ vault: String, _ item: String) async throws {
        try await Core.perform("delete_item", ["vault": vault, "item": item])
    }
    static func emptyTrash(_ vault: String) async throws -> Int { try await Core.request("empty_trash", ["vault": vault]) }
    static func purgeOldTrash() async throws -> Int { try await Core.request("purge_old_trash") }
    static func saveItem(vault: String, item: String?, type: String, title: String, fields: [FieldInput], tags: [String], expires: String?) async throws -> String {
        var input: [String: Any] = [
            "type": type,
            "title": title,
            "fields": fields.map { ["kind": $0.kind, "label": $0.label, "value": $0.value] },
            "tags": tags,
        ]
        if let expires { input["expires"] = expires }
        return try await Core.request("save_item", ["vault": vault, "item": item, "input": input])
    }
    static func addAttachment(_ vault: String, _ item: String, name: String, fd: Int32) async throws {
        try await Core.perform("add_attachment", ["vault": vault, "item": item, "name": name, "fd": Int(fd)])
    }
    static func openAttachment(_ vault: String, _ item: String, _ index: Int, fd: Int32) async throws {
        try await Core.perform("open_attachment", ["vault": vault, "item": item, "index": index, "fd": Int(fd)])
    }
    /// An attached picture, to look at.
    static func viewAttachment(_ vault: String, _ item: String, _ index: Int) async throws -> Picture {
        try await Core.request("view_attachment", ["vault": vault, "item": item, "index": index])
    }
    static func removeAttachment(_ vault: String, _ item: String, _ index: Int) async throws {
        try await Core.perform("remove_attachment", ["vault": vault, "item": item, "index": index])
    }
    static func pendingChanges() async throws -> PendingView { try await Core.request("pending_changes") }
    static func conflictField(_ vault: String, _ item: String, mine: Bool, index: Int) async throws -> String {
        try await Core.request("conflict_field", ["vault": vault, "item": item, "mine": mine, "index": index])
    }
    static func resolveConflict(_ vault: String, _ item: String, keep: String) async throws {
        try await Core.perform("resolve_conflict", ["vault": vault, "item": item, "keep": keep])
    }

    /// The named site logos, drawn `size` pixels square; unknown names
    /// are left out. Read without the snake-case decoder, as the names are keys.
    static func siteLogos(_ names: [String], size: Int) async throws -> [String: SiteLogo] {
        try JSONDecoder().decode([String: SiteLogo].self, from: try await Core.call("site_logos", ["names": names, "size": size]))
    }

    static func passphrase(words: Int = 4, separator: String = "-", number: Bool = true) async throws -> Generated {
        try await Core.request("generate_password", ["options": [
            "kind": "passphrase", "words": words, "separator": separator, "capitalise": false, "number": number,
        ]])
    }
    /// What the site at `url` accepts, or a four-word passphrase.
    static func password(for url: String) async throws -> Generated {
        try await Core.request("generate_password", ["options": ["kind": "site", "url": url]])
    }
    static func randomPassword(length: Int, digits: Bool, symbols: Bool) async throws -> Generated {
        try await Core.request("generate_password", ["options": [
            "kind": "random", "length": length, "digits": digits, "symbols": symbols,
        ]])
    }
    static func passwordHealth(checkLeaks: Bool) async throws -> Health {
        try await Core.request("password_health", ["check_leaks": checkLeaks])
    }

    static func settings() async throws -> Settings { try await Core.request("get_settings") }
    static func setAutoLock(_ minutes: Int) async throws -> Settings {
        try await Core.request("set_settings", ["settings": ["auto_lock_minutes": minutes]])
    }
    static func mySharingId() async throws -> String { try await Core.request("my_sharing_id") }
    static func recoveryKeyStatus() async throws -> Bool { try await Core.request("recovery_key_status") }
    static func createRecoveryKey(_ password: String) async throws -> KitView { try await Core.request("create_recovery_key", ["password": password]) }
    static func removeRecoveryKey(_ password: String) async throws { try await Core.perform("remove_recovery_key", ["password": password]) }
    static func showEmergencyKit(_ password: String) async throws -> KitView { try await Core.request("show_emergency_kit", ["password": password]) }
    static func changePassword(current: String, password: String, confirm: String) async throws {
        try await Core.perform("change_password", ["current": current, "password": password, "confirm": confirm])
    }
    /// Moves the account to `email`; true if a recovery key stopped working.
    static func changeEmail(password: String, email: String) async throws -> Bool {
        let changed: EmailChanged = try await Core.request("change_email", ["password": password, "email": email])
        return changed.hadRecoveryKey
    }
    static func newSecretKey(_ password: String) async throws -> KitView { try await Core.request("new_secret_key", ["password": password]) }
    static func twoStepStatus() async throws -> TwoStepStatus { try await Core.request("two_step_status") }
    static func twoStepSetup() async throws -> TwoStepSetup { try await Core.request("two_step_setup") }
    static func twoStepTurnOn(password: String, code: String) async throws -> [String] {
        try await Core.request("two_step_turn_on", ["password": password, "code": code])
    }
    static func twoStepTurnOff(_ password: String) async throws { try await Core.perform("two_step_turn_off", ["password": password]) }
    static func twoStepNewCodes(_ password: String) async throws -> [String] { try await Core.request("two_step_new_codes", ["password": password]) }
    static func securityKeyRemove(password: String, id: String) async throws {
        try await Core.perform("security_key_remove", ["password": password, "id": id])
    }
    static func signInHistory() async throws -> [SignInEntry] { try await Core.request("sign_in_history") }
    static func signInNotices() async throws -> [SignInNotice] { try await Core.request("sign_in_notices") }
    static func signInNoticesSeen(until ms: Int64) async throws { try await Core.perform("sign_in_notices_seen", ["until_ms": ms]) }
    /// On a new device: a code to show, then asked about until approved.
    static func deviceCode() async throws -> DeviceCode { try await Core.request("device_code") }
    static func deviceCodeCheck() async throws -> DeviceCodeProgress { try await Core.request("device_code_check") }
    static func deviceCodeSignIn(password: String, code: String?) async throws -> AppStatus {
        try await Core.request("device_code_sign_in", ["password": password, "code": (code as Any?) ?? NSNull()])
    }
    static func deviceCodeCancel() async throws { try await Core.perform("device_code_cancel") }
    static func checkForUpdate() async throws -> String? { try await Core.request("check_for_update") }
    static func listDevices() async throws -> [DeviceView] { try await Core.request("list_devices") }
    static func signOutDevice(_ id: String) async throws { try await Core.perform("sign_out_device", ["id": id]) }
    /// On a signed-in device: approves the new device whose code was scanned.
    static func approveDevice(_ code: String) async throws { try await Core.perform("approve_device", ["code": code]) }
    /// Locks every other device: now, or once it's online.
    static func lockOtherDevices() async throws { try await Core.perform("lock_other_devices") }
    static func signOutOtherDevices() async throws -> Int { try await Core.request("sign_out_other_devices") }
    static func listShareLinks() async throws -> [ShareLinkView] { try await Core.request("list_share_links") }
    static func deleteShareLink(_ id: String) async throws { try await Core.perform("delete_share_link", ["id": id]) }
    static func createShareLink(_ vault: String, _ item: String, fields: [Int], hours: Int, maxViews: Int) async throws -> LinkMade {
        try await Core.request("create_share_link", ["vault": vault, "item": item, "fields": fields, "hours": hours, "max_views": maxViews])
    }
    static func sendFeedback(kind: String, message: String) async throws {
        try await Core.perform("send_feedback", ["kind": kind, "message": message])
    }
    static func deleteAccount(_ password: String) async throws -> Int64 { try await Core.request("delete_account", ["password": password]) }

    static func emergencyStatus() async throws -> EmergencyView { try await Core.request("emergency_status") }
    static func denyEmergency(_ id: String) async throws -> EmergencyView { try await Core.request("deny_emergency", ["sharing_id": id]) }
    static func requestEmergency(_ id: String) async throws -> EmergencyView { try await Core.request("request_emergency", ["sharing_id": id]) }
    static func lookUpContact(_ id: String) async throws -> LookedUp { try await Core.request("look_up_contact", ["sharing_id": id]) }
    static func setTrustedContact(_ id: String, waitDays: Int, password: String) async throws -> EmergencyView {
        try await Core.request("set_trusted_contact", ["sharing_id": id, "wait_days": waitDays, "password": password])
    }
    static func removeTrustedContact() async throws -> EmergencyView { try await Core.request("remove_trusted_contact") }

    /// The vaults new things can go to, and the usual one.
    static func saveTo() async throws -> SaveTo { try await Core.request("save_to") }
    static func setSaveTo(_ vault: String) async throws -> SaveTo { try await Core.request("set_save_to", ["vault": vault]) }
    static func createVault(_ name: String) async throws -> NewVault { try await Core.request("create_vault", ["name": name]) }
    static func renameVault(_ vault: String, _ name: String) async throws -> [VaultSummary] {
        try await Core.request("rename_vault", ["vault": vault, "name": name])
    }
    static func vaultMembers(_ vault: String) async throws -> [MemberView] { try await Core.request("vault_members", ["vault": vault]) }
    static func lookUpMember(_ vault: String, _ id: String) async throws -> LookedUp {
        try await Core.request("look_up_member", ["vault": vault, "sharing_id": id])
    }
    static func shareVault(_ vault: String, _ id: String, role: String) async throws -> [MemberView] {
        try await Core.request("share_vault", ["vault": vault, "sharing_id": id, "role": role])
    }
    static func compareSafetyNumber(_ id: String) async throws -> LookedUp { try await Core.request("compare_safety_number", ["sharing_id": id]) }
    static func changeMemberRole(_ vault: String, _ id: String, role: String) async throws -> [MemberView] {
        try await Core.request("change_member_role", ["vault": vault, "sharing_id": id, "role": role])
    }
    static func removeMember(_ vault: String, _ id: String) async throws -> [MemberView] {
        try await Core.request("remove_member", ["vault": vault, "sharing_id": id])
    }
    /// Accepts a vault someone shares; the vaults with it.
    static func acceptOffer(_ vault: String) async throws -> [VaultSummary] {
        try await Core.request("accept_offer", ["vault": vault])
    }
    static func declineOffer(_ vault: String) async throws { try await Core.perform("decline_offer", ["vault": vault]) }
    static func leaveVault(_ vault: String) async throws { try await Core.perform("leave_vault", ["vault": vault]) }

    /// Deletes a vault for good, after the master password; the vaults left.
    static func deleteVault(_ vault: String, password: String) async throws -> [VaultSummary] {
        try await Core.request("delete_vault", ["vault": vault, "password": password])
    }

    static func importChosen(name: String, fd: Int32) async throws -> ImportChosen {
        try await Core.request("import_chosen", ["name": name, "fd": Int(fd)])
    }
    static func importOpenExport(_ password: String) async throws -> ImportPreview {
        try await Core.request("import_open_export", ["password": password])
    }
    static func importDuplicates(_ vault: String) async throws -> Int { try await Core.request("import_duplicates", ["vault": vault]) }
    static func importStart(_ vault: String) async throws { try await Core.perform("import_start", ["vault": vault]) }
    static func importProgress() async throws -> ImportProgress { try await Core.request("import_progress") }
    static func importFinish() async { try? await Core.perform("import_finish", ["delete_file": false]) }
    static func exportFile(fd: Int32, format: String, master: String, password: String?, confirm: String?, day: String) async throws -> ExportDone {
        var request: [String: Any] = ["format": format, "master": master, "day": day]
        if let password { request["password"] = password }
        if let confirm { request["confirm"] = confirm }
        return try await Core.request("export_file", ["fd": Int(fd), "request": request])
    }
}
