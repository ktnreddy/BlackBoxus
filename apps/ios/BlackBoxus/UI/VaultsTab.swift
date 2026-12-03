import SwiftUI

enum VaultRoute: Hashable { case item(String), members, newVault, conflicts, link(String) }

/// The vault's items, searchable, with Show and Sort menus (`VaultsTab.svelte`).
struct VaultsTab: View {
    @EnvironmentObject private var store: VaultStore
    @State private var path: [VaultRoute] = Preview.vaultPath
    @State private var query = ""
    @State private var filter = "all"
    @State private var byName = false
    @State private var confirmEmpty = false
    @State private var denying = false
    /// On a wide screen (iPad), the open item, shown beside the list.
    @State private var selected: String?
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var split: Bool { sizeClass == .regular }

    private var active: [ItemSummary] { store.items.filter { $0.trashedMs == nil && $0.archivedMs == nil } }
    private var archived: [ItemSummary] { store.items.filter { $0.trashedMs == nil && $0.archivedMs != nil } }
    private var trashed: [ItemSummary] { store.items.filter { $0.trashedMs != nil } }

    private var filters: [(String, String)] {
        var out = [("all", "All items")]
        if active.contains(where: \.favorite) { out.append(("favorite", "Favourites")) }
        out += [("login", "Logins"), ("card", "Cards"), ("note", "Notes"), ("code", "Codes")]
        for tag in Set(active.flatMap(\.tags)).sorted() { out.append(("#" + tag, "# " + tag)) }
        if !archived.isEmpty { out.append(("archive", "Archive · \(archived.count)")) }
        if !trashed.isEmpty { out.append(("trash", "Trash · \(trashed.count)")) }
        return out
    }

    private var shown: [ItemSummary] {
        let base: [ItemSummary]
        switch filter {
        case "trash": base = trashed
        case "archive": base = archived
        case "all": base = active
        case "favorite": base = active.filter(\.favorite)
        case "code": base = active.filter(\.hasCode)
        default:
            base = filter.hasPrefix("#") ? active.filter { $0.tags.contains(String(filter.dropFirst())) } : active.filter { $0.type == filter }
        }
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let found = q.isEmpty ? base : base.filter { "\($0.title) \($0.subtitle) \($0.tags.joined(separator: " "))".lowercased().contains(q) }
        if byName { return found.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending } }
        return found.sorted {
            if filter == "all" && $0.favorite != $1.favorite { return $0.favorite }
            return $0.modifiedMs > $1.modifiedMs
        }
    }

    var body: some View {
        if split {
            // The list and the open item side by side, like the desktop app.
            NavigationSplitView {
                stack.navigationSplitViewColumnWidth(min: 320, ideal: 380, max: 460)
                    // The tab bar already has a sidebar button; one is enough.
                    .toolbar(removing: .sidebarToggle)
            } detail: {
                NavigationStack {
                    if let id = selected {
                        ItemScreen(itemId: id, openLink: { path.append(.link(id)) }).id(id)
                    } else {
                        ContentUnavailableView {
                            Label {
                                Text("Choose an item")
                            } icon: {
                                Image("vault").sized(44)
                            }
                        } description: {
                            Text("Its details show here.")
                        }
                        .foregroundStyle(Color.bbMuted)
                    }
                }
                .background(Color.bbBackground.ignoresSafeArea())
            }
            .navigationSplitViewStyle(.balanced)
            // Anything that opens an item (a new one, a link) opens it here.
            .onChange(of: path, initial: true) { _, now in
                if case .item(let id) = now.last {
                    selected = id
                    path.removeLast()
                }
            }
        } else {
            stack
        }
    }

    private var stack: some View {
        NavigationStack(path: $path) {
            List {
                banners
                if filter == "trash" {
                    Section {
                        Text("Items in the trash are deleted for good 30 days after they were moved here. Touch and hold one to restore it.")
                            .font(.footnote).foregroundStyle(Color.bbMuted)
                        if store.writable {
                            Button(confirmEmpty ? "Tap again: this can't be undone" : "Empty the trash", role: .destructive) {
                                if confirmEmpty { emptyTrash() } else { confirmEmpty = true }
                            }
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                } else if filter == "archive" {
                    Text("Archived items are kept and synced, but not listed in the vault or offered for autofill.")
                        .font(.footnote).foregroundStyle(Color.bbMuted).listRowBackground(Color.clear)
                }
                Section {
                    ForEach(shown) { item in
                        row(item)
                            .swipeActions(edge: .leading) {
                                if item.trashedMs == nil && (item.type == "login" || item.type == "card") {
                                    Button { store.copy(item, kind: item.type == "card" ? "card_number" : "password") } label: {
                                        Label("Copy", image: "copy")
                                    }
                                    .tint(.bbAccent)
                                }
                            }
                            .swipeActions(edge: .trailing) {
                                if store.writable && item.trashedMs == nil {
                                    Button(role: .destructive) { Task { await store.mark(item, "trash") } } label: {
                                        Label("Move to trash", image: "trash")
                                    }
                                }
                            }
                            .contextMenu { ItemActions(item: item, openLink: { path.append(.link(item.id)) }) }
                    }
                }
                if shown.isEmpty { empty.listRowBackground(Color.clear) }
            }
            .listStyle(.insetGrouped)
            .bbScreen()
            .refreshable { await store.sync() }
            .searchable(text: $query, prompt: "Search \(store.vault?.name ?? "items")")
            .navigationTitle(store.vault?.name ?? "Vaults")
            .toolbarTitleDisplayMode(.inlineLarge)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { vaultMenu }
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Menu {
                        Picker("Show", selection: $filter) {
                            ForEach(filters, id: \.0) { Text($0.1).tag($0.0) }
                        }
                        Picker("Sort", selection: $byName) {
                            Text("Recent").tag(false)
                            Text("A–Z").tag(true)
                        }
                    } label: {
                        Label("Show and sort", image: "filter")
                    }
                    if store.writable && filter != "trash" && filter != "archive" {
                        Button { store.editing = EditRequest(item: nil, type: "login") } label: {
                            Label("Add an item", image: "plus")
                        }
                        .buttonStyle(.glassProminent)
                    }
                }
            }
            .onChange(of: filters.map(\.0)) { _, now in if !now.contains(filter) { filter = "all" } }
            .navigationDestination(for: VaultRoute.self) { route in
                switch route {
                case .item(let id): ItemScreen(itemId: id, openLink: { path.append(.link(id)) })
                case .members: if let v = store.vault { MembersScreen(vault: v) }
                case .newVault: NameVaultScreen(onDone: { path.removeLast() })
                case .conflicts: ConflictsScreen(onDone: { path.removeAll() })
                case .link(let id): if let v = store.vault { ShareLinkScreen(vault: v.id, itemId: id) }
                }
            }
            .sheet(item: $store.editing) { request in
                if let vault = store.vault {
                    EditItemScreen(vault: vault, existing: request.item, type: request.type) { id, target, wasNew in
                        store.editing = nil
                        Task {
                            await store.saved(target: target)
                            if wasNew { path.append(.item(id)) }
                        }
                    }
                }
            }
        }
    }

    /// An item in the list: it opens beside the list on a wide screen,
    /// or on its own page.
    @ViewBuilder private func row(_ item: ItemSummary) -> some View {
        if split {
            Button { selected = item.id } label: { ItemRow(item: item) }
                .buttonStyle(.plain)
                .listRowBackground(selected == item.id ? Color.bbPanel2 : Color.bbPanel)
        } else {
            NavigationLink(value: VaultRoute.item(item.id)) { ItemRow(item: item) }
                .listRowBackground(Color.bbPanel)
        }
    }

    private var vaultMenu: some View {
        Menu {
            Section("Your vaults") {
                ForEach(store.vaults) { v in
                    Button {
                        store.choose(v.id)
                    } label: {
                        if v.id == store.vaultId { Label("\(v.name) · \(v.items)", image: "check") } else { Text("\(v.name) · \(v.items)") }
                    }
                }
            }
            Button { path.append(.newVault) } label: { Label("New vault", image: "folder-plus") }
                .disabled(store.offline)
            if let v = store.vault {
                Button { path.append(.members) } label: { Label("Share \(v.name)", image: "users") }
                    .disabled(store.offline)
            }
            Button { Task { await store.lockNow() } } label: { Label("Lock now", image: "lock") }
        } label: {
            Label("Vaults", image: "vault")
        }
    }

    @ViewBuilder private var banners: some View {
        if store.offline {
            Section {
                Label {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("You're offline").font(.headline)
                        Text(store.waiting > 0
                             ? "\(store.waiting) \(store.waiting == 1 ? "change is" : "changes are") kept safe on this \(Device.name) and sync by themselves when you're back online."
                             : "Everything still works. New and edited items are kept safe on this \(Device.name) and sync by themselves when you're back online.")
                            .font(.footnote).foregroundStyle(Color.bbSoft)
                        Button(store.syncing ? "Trying…" : "Try again") { Task { await store.sync() } }.disabled(store.syncing)
                    }
                } icon: { Image("offline").foregroundStyle(Color.bbAccent) }
            }
            .listRowBackground(Color.bbAccent.opacity(0.1))
        }
        if store.conflicts > 0 {
            Section {
                NavigationLink(value: VaultRoute.conflicts) {
                    Label {
                        VStack(alignment: .leading) {
                            Text(store.conflicts == 1 ? "An item was changed in two places" : "\(store.conflicts) items were changed in two places")
                            Text("Choose which version to keep.").font(.footnote).foregroundStyle(Color.bbSoft)
                        }
                    } icon: { Image("alert").foregroundStyle(Color.bbAccent) }
                }
            }
            .listRowBackground(Color.bbAccent.opacity(0.1))
        }
        if let request = store.emergencyRequest {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Your trusted contact asked for access").font(.headline)
                    Text("If you do nothing, they can open your vaults in \(request.waitDays) days.").font(.footnote).foregroundStyle(Color.bbSoft)
                    Button("Deny", role: .destructive) {
                        denying = true
                        Task {
                            do {
                                _ = try await Api.denyEmergency(request.sharingId)
                                store.emergencyRequest = nil
                                store.notify("Request denied.")
                            } catch { store.notify(errorMessage(error)) }
                            denying = false
                        }
                    }
                    .disabled(denying)
                }
            }
            .listRowBackground(Color.bbAccent.opacity(0.1))
        }
        if store.unknownKeys {
            Section {
                Label {
                    VStack(alignment: .leading) {
                        Text("A device key you didn't add")
                        Text("If you didn't sign in on a new device, change your master password.").font(.footnote).foregroundStyle(Color.bbSoft)
                    }
                } icon: { Image("shield-alert").foregroundStyle(Color.bbError) }
            }
            .listRowBackground(Color.bbError.opacity(0.1))
        }
    }

    @ViewBuilder private var empty: some View {
        if !query.isEmpty {
            ContentUnavailableView.search(text: query)
        } else if active.isEmpty && filter == "all" {
            ContentUnavailableView {
                Label("Nothing here yet", image: "key")
            } description: {
                Text(store.writable ? "Add a login, card or note, or import your passwords in Settings." : "Items shared into this vault show here.")
            } actions: {
                if store.writable {
                    Button("Add an item") { store.editing = EditRequest(item: nil, type: "login") }.buttonStyle(.glassProminent)
                }
            }
        } else {
            ContentUnavailableView("No items here", image: "filter")
        }
    }

    private func emptyTrash() {
        guard let id = store.vault?.id else { return }
        Task {
            do {
                let n = try await Api.emptyTrash(id)
                await store.changed()
                store.notify(n == 1 ? "1 item deleted for good" : "\(n) items deleted for good")
            } catch { store.notify(errorMessage(error)) }
            confirmEmpty = false
        }
    }
}

/// One item in the list.
struct ItemRow: View {
    let item: ItemSummary
    var body: some View {
        HStack(spacing: 14) {
            LetterBadge(name: item.title, size: 40, icon: typeIcon(item.type), logo: item.logo)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    if item.favorite { Image("star-fill").sized(13).foregroundStyle(Color.bbAccent).accessibilityLabel("Favourite") }
                    Text(item.title).font(.body.weight(.medium)).lineLimit(1)
                }
                Text(item.subtitle).font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1)
            }
            Spacer(minLength: 4)
            if let pending = item.pending {
                Text(pending == "conflict" ? "Conflict" : "Not synced")
                    .font(.caption2.weight(.medium)).padding(.horizontal, 8).padding(.vertical, 3)
                    .background(Color.bbAccent.opacity(0.15), in: .capsule).foregroundStyle(Color.bbAccentSoft)
            }
            if item.hasCode { Image("clock").sized(14).foregroundStyle(Color.bbMuted).accessibilityLabel("Has a one-time code") }
        }
        .padding(.vertical, 4)
        .contentShape(.rect)
    }
}

/// An item's actions, in its touch-and-hold menu.
struct ItemActions: View {
    let item: ItemSummary
    let openLink: () -> Void
    @EnvironmentObject private var store: VaultStore

    var body: some View {
        if item.type == "login" {
            Button { store.copy(item, kind: "password") } label: { Label("Copy password", image: "key") }
            Button { store.copy(item, kind: "username") } label: { Label("Copy username", image: "user") }
        } else if item.type == "card" {
            Button { store.copy(item, kind: "card_number") } label: { Label("Copy card number", image: "card") }
        }
        if store.writable {
            if item.trashedMs != nil {
                Button { Task { await store.mark(item, "restore") } } label: { Label("Restore", image: "restore") }
                Button(role: .destructive) { Task { await store.delete(item) } } label: { Label("Delete for good", image: "trash") }
            } else {
                Button { Task { await store.mark(item, item.favorite ? "unfavorite" : "favorite") } } label: {
                    Label(item.favorite ? "Remove from favourites" : "Add to favourites", image: item.favorite ? "star" : "star")
                }
                Button {
                    guard let id = store.vault?.id else { return }
                    Task {
                        if let full = try? await Api.getItem(id, item.id) { store.editing = EditRequest(item: full, type: editType(full.type)) }
                    }
                } label: { Label("Edit", image: "edit") }
                Button(action: openLink) { Label("Share by link", image: "link") }.disabled(store.offline)
                Button { Task { await store.mark(item, item.archivedMs != nil ? "unarchive" : "archive") } } label: {
                    Label(item.archivedMs != nil ? "Take out of the archive" : "Archive", image: "archive")
                }
                Button(role: .destructive) { Task { await store.mark(item, "trash") } } label: { Label("Move to trash", image: "trash") }
            }
        }
    }
}
