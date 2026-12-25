import SwiftUI

/// Everything the unlocked app shows, shared by the tabs (`Main.svelte`).
@MainActor
final class VaultStore: ObservableObject {
    @Published var vaults: [VaultSummary] = []
    @Published var vaultId: String? {
        didSet {
            if let vaultId, !Preview.isOn { UserDefaults.standard.set(vaultId, forKey: Self.lastVaultKey) }
        }
    }
    @Published var items: [ItemSummary] = []
    @Published var syncing = false
    @Published var offline = false
    @Published var unknownKeys = false
    @Published var unchecked = 0
    @Published var offers: [VaultOffer] = []
    @Published var emergencyRequest: GrantView?
    @Published var waiting = 0
    @Published var conflicts = 0
    @Published var syncedAt: Date?
    @Published var autoLockMinutes = 10
    /// The edit form open over the vault list, if any.
    @Published var editing: EditRequest?
    let toast = Toaster()
    weak var model: AppModel?

    var vault: VaultSummary? { vaults.first { $0.id == vaultId } }
    var writable: Bool { vault?.writable ?? false }

    /// The vault last open on this device: only its random ID, no secret.
    private static let lastVaultKey = "vaults.last"

    /// The vault to open first: the one last open here, else the account's
    /// own "Personal", else the first in the list (its own ones come first).
    static func startVault(_ vaults: [VaultSummary]) -> String? {
        let last = UserDefaults.standard.string(forKey: lastVaultKey)
        let start = vaults.first { $0.id == last } ?? vaults.first { $0.mine && $0.name == "Personal" }
        return (start ?? vaults.first)?.id
    }

    func notify(_ text: String, seconds: Double = 3.5) { toast.show(text, seconds: seconds) }

    func start() async {
        if Preview.isOn { return }
        if model?.status?.deletionCancelled == true {
            notify("Signing in cancelled your account's deletion. Your account and vaults stay.", seconds: 12)
        }
        if let s = try? await Api.settings() { autoLockMinutes = s.autoLockMinutes }
        // This device's copy straight away; the sync then brings it up to date.
        if let local = try? await Api.localVaults(), vaults.isEmpty, !local.vaults.isEmpty {
            vaults = local.vaults
            waiting = local.waiting
            conflicts = local.conflicts
            if vault == nil { vaultId = Self.startVault(vaults) }
            await refreshItems()
        }
        await sync()
    }

    func refreshItems() async {
        guard let id = vaultId else { items = []; return }
        do {
            let fresh = try await Api.listItems(id)
            // A star tapped but not saved yet stays as tapped.
            let shown = Dictionary(items.map { ($0.id, $0.favorite) }, uniquingKeysWith: { a, _ in a })
            items = fresh.map { f in
                var f = f
                if starJobs[f.id] != nil, let on = shown[f.id] { f.favorite = on }
                return f
            }
        } catch { notify(errorMessage(error)) }
    }

    /// Each item's star as last saved, while a change to it waits.
    private var starSaved: [String: Bool] = [:]
    private var starJobs: [String: Task<Void, Never>] = [:]

    /// Shows the star at once and saves it a moment later, so tapping it a
    /// few times in a row saves only where it ends up (or nothing, if
    /// that's where it started).
    func setStar(_ item: ItemSummary, _ on: Bool) {
        guard let vault = vaultId else { return }
        Haptics.tap()
        if starSaved[item.id] == nil { starSaved[item.id] = item.favorite }
        if let i = items.firstIndex(where: { $0.id == item.id }) { items[i].favorite = on }
        if Preview.isOn { notify(Self.marked[on ? "favorite" : "unfavorite"] ?? "Done"); return }
        starJobs[item.id]?.cancel()
        let id = item.id
        starJobs[id] = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(600))
            guard let self, !Task.isCancelled else { return }
            self.starJobs[id] = nil
            guard let saved = self.starSaved.removeValue(forKey: id), saved != on else { return }
            do {
                try await Api.markItem(vault, id, on ? "favorite" : "unfavorite")
                self.notify(Self.marked[on ? "favorite" : "unfavorite"] ?? "Done")
            } catch {
                if let i = self.items.firstIndex(where: { $0.id == id }) { self.items[i].favorite = saved }
                self.notify(errorMessage(error))
            }
        }
    }

    /// The same action on several items, then one note.
    func markMany(_ picked: [ItemSummary], _ action: String) async {
        guard let id = vault?.id, !picked.isEmpty else { return }
        do {
            try await Api.markItems(id, picked.map(\.id), action)
            await changed()
            notify(Self.markedMany(action, picked.count))
        } catch {
            await changed()
            notify(errorMessage(error))
        }
    }

    func tagMany(_ picked: [ItemSummary], _ tag: String) async {
        guard let id = vault?.id, !picked.isEmpty else { return }
        do {
            try await Api.tagItems(id, picked.map(\.id), tag)
            await changed()
            notify(picked.count == 1 ? "\(picked[0].title) tagged \(tag)" : "\(picked.count) items tagged \(tag)")
        } catch {
            await changed()
            notify(errorMessage(error))
        }
    }

    /// Moves items to another vault, and says how it went.
    func moveMany(_ picked: [ItemSummary], to: VaultSummary) async {
        guard let id = vault?.id, !picked.isEmpty else { return }
        do {
            let done = try await Api.moveItems(id, picked.map(\.id), to: to.id)
            let moved = done.moved == 1 ? "1 item moved to \(to.name)" : "\(done.moved) items moved to \(to.name)"
            let stayed = done.withFiles == 1 ? "1 item with files stayed: files can't be moved yet" : "\(done.withFiles) items with files stayed: files can't be moved yet"
            notify(done.withFiles == 0 ? moved : done.moved == 0 ? stayed : "\(moved). \(stayed)", seconds: 5)
        } catch { notify(errorMessage(error)) }
        await changed()
        if let fresh = try? await Api.localVaults() { vaults = fresh.vaults }
    }

    /// The other vaults items can be moved to.
    var moveTargets: [VaultSummary] { vaults.filter { $0.id != vaultId && $0.writable } }

    /// Deletes several items from the trash for good.
    func deleteMany(_ picked: [ItemSummary]) async {
        guard let id = vault?.id, !picked.isEmpty else { return }
        var done = 0
        for item in picked {
            do { try await Api.deleteItem(id, item.id); done += 1 } catch { notify(errorMessage(error)); break }
        }
        await changed()
        if done > 0 { notify(done == 1 ? "1 item deleted for good" : "\(done) items deleted for good") }
    }

    static func markedMany(_ action: String, _ n: Int) -> String {
        let items = n == 1 ? "1 item" : "\(n) items"
        switch action {
        case "favorite": return "\(items) added to favourites"
        case "unfavorite": return "\(items) removed from favourites"
        case "trash": return "\(items) moved to the trash"
        case "restore": return "\(items) restored"
        case "archive": return "\(items) archived"
        case "unarchive": return "\(items) back in the vault"
        default: return "Done"
        }
    }

    func refreshPending() async {
        if let p = try? await Api.pendingChanges() {
            waiting = p.waiting
            conflicts = p.conflicts.count
        }
    }

    private func listed(_ all: [ItemSummary]) -> Int { all.filter { $0.trashedMs == nil && $0.archivedMs == nil }.count }

    func changed() async {
        await refreshItems()
        Task { await CredentialIdentities.refresh() }
        vaults = vaults.map { v in var v = v; if v.id == vaultId { v.items = listed(items) }; return v }
        if offline { await refreshPending() }
    }

    func lockNow(_ why: String? = nil) async {
        if let s = try? await Api.lock() { model?.changed(s, notice: why) }
    }

    func sync() async {
        if Preview.isOn { return }
        syncing = true
        defer { syncing = false }
        do {
            let synced = try await Api.sync()
            vaults = synced.vaults
            offline = synced.offline
            unknownKeys = synced.unknownKeys
            unchecked = synced.unchecked
            offers = synced.offers
            emergencyRequest = synced.emergencyRequest
            waiting = synced.waiting
            conflicts = synced.conflicts
            if vault == nil { vaultId = Self.startVault(vaults) }
            syncedAt = Date()
            await refreshItems()
            // Items in the trash for 30 days are deleted for good.
            if let n = try? await Api.purgeOldTrash(), n > 0 { await refreshItems() }
            // The logins iOS suggests above the keyboard, brought up to date.
            await CredentialIdentities.refresh()
        } catch let e as CoreError where e.code == "signed_out" {
            await lockNow(offline ? "You're back online. Unlock with your master password to sync." : "Your session ended. Unlock with your master password.")
        } catch {
            notify(errorMessage(error))
        }
    }

    func choose(_ id: String) {
        vaultId = id
        Task { await refreshItems() }
    }

    func copy(_ item: ItemSummary, kind: String) {
        guard let id = vault?.id else { return }
        Task {
            do {
                let full = try await Api.getItem(id, item.id)
                guard let index = full.fields.firstIndex(where: { $0.kind == kind }) else {
                    notify(kind == "password" ? "This login has no password." : "Nothing to copy.")
                    return
                }
                try await Api.copyField(id, item.id, index)
                Haptics.done()
                notify(kind == "username" ? "Username copied" : kind == "card_number" ? "Card number copied · clears in 30 s" : "Password copied · clears in 30 s")
            } catch { notify(errorMessage(error)) }
        }
    }

    static let marked = [
        "favorite": "Added to favourites", "unfavorite": "Removed from favourites",
        "trash": "Moved to the trash. It's deleted for good after 30 days", "restore": "Restored",
        "archive": "Archived. It's kept, but not listed or offered for autofill", "unarchive": "Back in the vault",
    ]

    func mark(_ item: ItemSummary, _ action: String) async {
        guard let id = vault?.id else { return }
        if action == "favorite" || action == "unfavorite" {
            setStar(item, action == "favorite")
            return
        }
        do {
            try await Api.markItem(id, item.id, action)
            await changed()
            notify(Self.marked[action] ?? "Done")
        } catch { notify(errorMessage(error)) }
    }

    func delete(_ item: ItemSummary) async {
        guard let id = vault?.id else { return }
        do {
            try await Api.deleteItem(id, item.id)
            await changed()
            notify(offline ? "Deleted on this \(Device.name). It syncs when you're back online." : "Deleted.")
        } catch { notify(errorMessage(error)) }
    }

    /// After an item was saved: back to the list (or the item) with a note.
    func saved(target: String) async {
        vaultId = target
        await changed()
        if offline {
            await refreshPending()
            notify("Saved on this \(Device.name). It syncs when you're back online.")
        } else {
            syncedAt = Date()
            notify("Saved and synced.")
        }
    }
}

enum MainTab: Hashable { case vaults, generator, security, settings }

/// The unlocked app: four tabs in Apple's own tab bar, which floats as
/// Liquid Glass over the content and shrinks while the list scrolls.
struct MainScreen: View {
    let status: AppStatus
    @EnvironmentObject private var model: AppModel
    @StateObject private var store = VaultStore()
    @ObservedObject private var quick = QuickActions.shared
    @State private var tab: MainTab = Preview.tab
    /// The kit on screen (Settings › Emergency Kit, or a new recovery key).
    @State private var kit: KitShown?
    @State private var lastTouch = Date()

    var body: some View {
        TabView(selection: $tab) {
            Tab("Vaults", image: "vault", value: .vaults) { VaultsTab() }
            Tab("Generator", image: "wand", value: .generator) { GeneratorTab() }
            Tab("Security", image: "shield", value: .security) { SecurityTab(goEdit: openForEdit) }
            Tab("Settings", image: "settings", value: .settings) {
                SettingsTab(status: status, showKit: { kit = KitShown(kit: $0, step: nil, again: $0.recoveryKey == nil) })
            }
        }
        .tabBarMinimizeBehavior(.onScrollDown)
        .tabViewStyle(.sidebarAdaptable)
        // A quick action from the app's icon, now that the app is unlocked.
        .onChange(of: quick.pending, initial: true) { _, action in
            switch action {
            case "generate": tab = .generator; quick.pending = nil
            case "search": tab = .vaults   // the list takes it from here
            default: break
            }
        }
        .environmentObject(store)
        .overlay { ToastView(toaster: store.toast) }
        .fullScreenCover(item: Binding(get: { kit.map { KitBox(shown: $0) } }, set: { kit = $0?.shown })) { box in
            KitScreen(shown: box.shown) { kit = nil }
        }
        .simultaneousGesture(TapGesture().onEnded { lastTouch = Date() })
        .task {
            store.model = model
            if Preview.isOn { Preview.fill(store); return }
            await store.start()
        }
        .task {
            // Sync shortly after the server says something changed; lock
            // when the Rust side locked because the app was left.
            if Preview.isOn { return }
            for await event in Core.events {
                switch event.name {
                case "server-hint":
                    try? await Task.sleep(for: .seconds(1.5))
                    if !store.syncing { await store.sync() }
                case "locked-away":
                    if let s = try? await Api.status() { model.changed(s, notice: event.payload.contains("elsewhere")
                            ? "Locked from another of your devices." : "Locked because you left the app.") }
                case "changes-sent":
                    // Changes kept on this device reached the server, or one
                    // clashed with a change made elsewhere.
                    await store.refreshPending()
                    if store.editing == nil { await store.refreshItems() }
                case "app-back":
                    lastTouch = Date()
                    if !store.syncing { await store.sync() }
                default: break
                }
            }
        }
        .task(id: store.offline) {
            // While offline, try again every 30 seconds.
            while store.offline && !Task.isCancelled {
                try? await Task.sleep(for: .seconds(30))
                if !store.syncing { await store.sync() }
            }
        }
        .task(id: store.autoLockMinutes) {
            // Lock after the chosen time without a touch; "straight away"
            // (0) means a minute without one.
            if Preview.isOn { return }
            let idle = Double(max(1, store.autoLockMinutes) * 60)
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                if Date().timeIntervalSince(lastTouch) > idle { await store.lockNow() }
            }
        }
    }

    /// Security's "Fix": the login's edit page.
    private func openForEdit(vault: String, item: String) {
        tab = .vaults
        store.vaultId = vault
        Task {
            await store.refreshItems()
            if let full = try? await Api.getItem(vault, item) { store.editing = EditRequest(item: full, type: editType(full.type)) }
        }
    }
}

private struct KitBox: Identifiable {
    let shown: KitShown
    var id: String { shown.kit.secretKey }
}

func editType(_ type: String) -> String { type == "note" || type == "card" ? type : "login" }

/// An edit form to open: an item to change, or a new one of a type.
struct EditRequest: Identifiable {
    var item: ItemView?
    var type: String
    var id: String { item?.id ?? "new-\(type)" }
}
