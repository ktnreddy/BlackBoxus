import SwiftUI

enum VaultRoute: Hashable { case item(String), members, newVault, renameVault, deleteVault, conflicts, link(String), bin(trash: Bool) }

/// The vault's items, searchable, with Show and Sort menus (`VaultsTab.svelte`).
struct VaultsTab: View {
    @EnvironmentObject private var store: VaultStore
    @State private var path: [VaultRoute] = Preview.vaultPath
    @State private var query = ""
    @State private var filter = "all"
    @State private var byName = Preview.sortByName
    @State private var denying = false
    /// The shared vault being looked at, before it's accepted.
    @State private var offer: VaultOffer?
    /// On a wide screen (iPad), the open item, shown beside the list.
    @State private var selected: String?
    @ObservedObject private var quick = QuickActions.shared
    @State private var searching = false
    /// Picking several items, and the ones picked.
    @State private var editMode: EditMode = .inactive
    @State private var picked = Set<String>()
    @State private var working = false
    @State private var typingTag = false
    @State private var newTag = ""
    /// Other vaults' items, read when a search starts, so one search finds
    /// things everywhere.
    @State private var elsewhere: [(VaultSummary, [ItemSummary])]?
    private var selecting: Bool { editMode.isEditing }
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var split: Bool { sizeClass == .regular }

    private var active: [ItemSummary] { store.items.filter { $0.trashedMs == nil && $0.archivedMs == nil } }
    private var archived: [ItemSummary] { store.items.filter { $0.trashedMs == nil && $0.archivedMs != nil } }
    private var trashed: [ItemSummary] { store.items.filter { $0.trashedMs != nil } }

    private var filters: [(String, String)] {
        var out = [("all", "All items")]
        if active.contains(where: \.favorite) { out.append(("favorite", "Favourites")) }
        out += [("login", "Logins"), ("card", "Cards"), ("note", "Notes"), ("code", "Codes")]
        for tag in Set(active.flatMap(\.tags)).sorted() { out.append(("#" + tag, "# " + tag)) }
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

    /// Matches for the search in the other vaults.
    private var foundElsewhere: [(VaultSummary, ItemSummary)] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty, let elsewhere else { return [] }
        return Array(elsewhere.flatMap { pair in
            pair.1.filter {
                $0.trashedMs == nil && $0.archivedMs == nil &&
                    "\($0.title) \($0.subtitle) \($0.tags.joined(separator: " "))".lowercased().contains(q)
            }.map { (pair.0, $0) }
        }.prefix(50))
    }

    /// A run of the list under one heading: favourites, a letter, or all.
    private struct ListGroup {
        var title: String?
        var letter: String
        var items: [ItemSummary]
    }

    /// Sorted by name with enough items to need it: favourites first, then
    /// a section per letter, with the letter strip down the side. Otherwise
    /// one plain list.
    private var groups: [ListGroup] {
        let items = shown
        guard byName, items.count >= 20 else { return [ListGroup(letter: "", items: items)] }
        var out: [ListGroup] = []
        var rest = items
        if filter == "all" {
            let favourites = items.filter(\.favorite)
            if !favourites.isEmpty {
                out.append(ListGroup(title: "Favourites", letter: "★", items: favourites))
                rest = items.filter { !$0.favorite }
            }
        }
        var byLetter: [String: [ItemSummary]] = [:]
        for item in rest {
            let first = item.title.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil)
                .uppercased().first.map(String.init) ?? "#"
            let key = first.range(of: "^[A-Z]$", options: .regularExpression) == nil ? "#" : first
            byLetter[key, default: []].append(item)
        }
        for key in byLetter.keys.sorted(by: { $0 == "#" ? false : $1 == "#" ? true : $0 < $1 }) {
            out.append(ListGroup(title: key, letter: key, items: byLetter[key] ?? []))
        }
        return out
    }

    /// The common filters as one-tap chips under the search bar; the
    /// filter button keeps sorting, tags, the archive and the trash.
    private var chips: some View {
        let common = filters.filter { ["all", "favorite", "login", "card", "note", "code"].contains($0.0) }
        return ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(common, id: \.0) { chip in
                    let key = chip.0, name = chip.1
                    let on = filter == key
                    Button { filter = key } label: {
                        Text(key == "all" ? "All" : name)
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(on ? Color.white : Color.bbSoft)
                            .padding(.horizontal, 14).padding(.vertical, 7)
                            .background(on ? Color.bbAccent : Color.bbPanel2, in: .capsule)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .padding(.horizontal, 20)
        }
        // The last chip fades into the edge, rather than being cut off.
        .mask {
            HStack(spacing: 0) {
                Color.black
                LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing).frame(width: 28)
            }
        }
        .listRowInsets(EdgeInsets())
        .listRowBackground(Color.clear)
    }

    /// The vaults to switch to, from the title.
    @ViewBuilder private var vaultChoices: some View {
        ForEach(store.vaults) { v in
            Button { store.choose(v.id) } label: {
                if v.id == store.vaultId { Label("\(v.name) · \(v.items)", image: "check") } else { Text("\(v.name) · \(v.items)") }
            }
        }
        Button { path.append(.newVault) } label: { Label("New vault", image: "folder-plus") }
            .disabled(store.offline)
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
            List(selection: $picked) {
                if !active.isEmpty && !selecting { chips }
                banners
                ForEach(groups, id: \.letter) { group in
                    Section {
                        ForEach(group.items) { item in
                            itemRow(item).tag(item.id)
                        }
                    } header: {
                        if let title = group.title { Text(title) }
                    }
                    .sectionIndexLabel(group.letter)
                }
                if shown.isEmpty && foundElsewhere.isEmpty { empty.listRowBackground(Color.clear) }
                if !foundElsewhere.isEmpty && !selecting {
                    Section("In other vaults") {
                        ForEach(foundElsewhere, id: \.1.id) { pair in
                            Button { openElsewhere(pair.0, pair.1) } label: {
                                ItemRow(item: Self.inVault(pair.1, pair.0))
                            }
                            .buttonStyle(.plain)
                            .listRowBackground(Color.bbPanel)
                        }
                    }
                }
            }
            .environment(\.editMode, $editMode)
            .listSectionIndexVisibility(byName && groups.count > 1 ? .visible : .hidden)
            .listSectionSpacing(.compact)
            // Items slide in and out rather than jump; banners and labels too.
            .animation(reduceMotion ? nil : .snappy, value: shown.map(\.id))
            .animation(reduceMotion ? nil : .snappy, value: store.offline)
            .listStyle(.insetGrouped)
            .bbScreen()
            .refreshable { await store.sync() }
            .searchable(text: $query, isPresented: $searching, prompt: "Search \(store.vault?.name ?? "items")")
            .onChange(of: quick.pending, initial: true) { _, action in
                if action == "search" { searching = true; quick.pending = nil }
            }
            // A long vault name is shortened, so the three buttons beside it
            // keep their room instead of folding into an overflow menu.
            .navigationTitle(Self.short(store.vault?.name ?? "Vaults"))
            .toolbarTitleDisplayMode(.inlineLarge)
            // Tap the vault's name to switch vaults.
            .toolbarTitleMenu { vaultChoices }
            // Show and sort, everything else in ⋯, and adding as the main
            // action, each its own button.
            .toolbar {
                if selecting {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button("Done") { withAnimation { editMode = .inactive }; picked = [] }
                    }
                } else {
                    ToolbarItem(placement: .topBarTrailing) { filterMenu }
                    ToolbarSpacer(.fixed, placement: .topBarTrailing)
                    ToolbarItem(placement: .topBarTrailing) { moreMenu }
                    if store.writable {
                        ToolbarSpacer(.fixed, placement: .topBarTrailing)
                        ToolbarItem(placement: .topBarTrailing) {
                            Button { store.editing = EditRequest(item: nil, type: "login") } label: {
                                Label("Add an item", image: "plus")
                            }
                            .buttonStyle(.glassProminent)
                        }
                    }
                }
            }
            .onChange(of: filters.map(\.0)) { _, now in if !now.contains(filter) { filter = "all" } }
            .toolbar {
                if selecting {
                    ToolbarItemGroup(placement: .bottomBar) {
                        let chosen = shown.filter { picked.contains($0.id) }
                        Button(picked.count == shown.count ? "Select none" : "Select all") {
                            picked = picked.count == shown.count ? [] : Set(shown.map(\.id))
                        }
                        Spacer()
                        Button(chosen.allSatisfy(\.favorite) && !chosen.isEmpty ? "Unfavourite" : "Favourite") {
                            act { await store.markMany(chosen, chosen.allSatisfy(\.favorite) ? "unfavorite" : "favorite") }
                        }
                        .disabled(picked.isEmpty || working)
                        Button("Archive") { act { await store.markMany(chosen, "archive") } }
                            .disabled(picked.isEmpty || working)
                        Button("Trash", role: .destructive) { act { await store.markMany(chosen, "trash") } }
                            .disabled(picked.isEmpty || working)
                        Menu {
                            Menu("Add a tag") {
                                ForEach(Set(active.flatMap(\.tags)).sorted(), id: \.self) { tag in
                                    Button { act { await store.tagMany(chosen, tag) } } label: { Label(tag, image: "tag") }
                                }
                                Button { newTag = ""; typingTag = true } label: { Label("New tag…", image: "plus") }
                            }
                            MoveMenu { to in act { await store.moveMany(chosen, to: to) } }
                        } label: { Label("Tag or move", image: "more") }
                            .disabled(picked.isEmpty || working)
                    }
                }
            }
            .alert("New tag", isPresented: $typingTag) {
                TextField("Tag", text: $newTag)
                Button("Add") {
                    let tag = newTag.trimmingCharacters(in: .whitespaces)
                    let chosen = shown.filter { picked.contains($0.id) }
                    if !tag.isEmpty { act { await store.tagMany(chosen, tag) } }
                }
                Button("Cancel", role: .cancel) {}
            }
            // Other vaults are read once a search starts, and again after a sync.
            .task(id: "\(query.isEmpty)-\(store.vaults.map { "\($0.id):\($0.items)" })-\(store.vaultId ?? "")") {
                if query.isEmpty { return }
                if elsewhere != nil { return }
                var found: [(VaultSummary, [ItemSummary])] = []
                for v in store.vaults where v.id != store.vaultId {
                    found.append((v, (try? await Api.listItems(v.id)) ?? []))
                }
                elsewhere = found
            }
            .onChange(of: store.vaults.map(\.items)) { elsewhere = nil }
            .onChange(of: store.vaultId) { elsewhere = nil }
            .navigationDestination(for: VaultRoute.self) { route in
                switch route {
                case .item(let id): ItemScreen(itemId: id, openLink: { path.append(.link(id)) })
                case .members: if let v = store.vault { MembersScreen(vault: v) }
                case .newVault: NameVaultScreen(onDone: { path.removeLast() })
                case .renameVault: if let v = store.vault { NameVaultScreen(renaming: v, onDone: { path.removeLast() }) }
                case .deleteVault: if let v = store.vault { DeleteVaultScreen(vault: v, onDone: { path.removeAll() }) }
                case .conflicts: ConflictsScreen(onDone: { path.removeAll() })
                case .link(let id): if let v = store.vault { ShareLinkScreen(vault: v.id, itemId: id) }
                case .bin(let trash): BinScreen(trash: trash)
                }
            }
            .sheet(item: $offer) { OfferScreen(offer: $0) }
            .onAppear { if Preview.screen == "offer" { offer = store.offers.first } }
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

    /// One item in the list, with its swipe and touch-and-hold actions.
    private func itemRow(_ item: ItemSummary) -> some View {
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

    /// An item in the list: it opens beside the list on a wide screen,
    /// or on its own page.
    @ViewBuilder private func row(_ item: ItemSummary) -> some View {
        if selecting {
            ItemRow(item: item).listRowBackground(Color.bbPanel)
        } else if split {
            Button { selected = item.id } label: { ItemRow(item: item) }
                .buttonStyle(.plain)
                .listRowBackground(selected == item.id ? Color.bbPanel2 : Color.bbPanel)
        } else {
            NavigationLink(value: VaultRoute.item(item.id)) { ItemRow(item: item) }
                .listRowBackground(Color.bbPanel)
        }
    }

    /// What's shown, and in which order.
    private var filterMenu: some View {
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
    }

    /// Picking several, the archive and trash, and the vaults.
    private var moreMenu: some View {
        Menu {
            Section {
                if store.writable && !active.isEmpty {
                    Button { withAnimation { editMode = .active } } label: { Label("Select items", image: "check") }
                }
                Button { path.append(.bin(trash: false)) } label: { Label("Archive · \(archived.count)", image: "archive") }
                Button { path.append(.bin(trash: true)) } label: { Label("Trash · \(trashed.count)", image: "trash") }
            }
            Section("Your vaults") {
                ForEach(store.vaults) { v in
                    Button {
                        store.choose(v.id)
                    } label: {
                        if v.id == store.vaultId { Label("\(v.name) · \(v.items)", image: "check") } else { Text("\(v.name) · \(v.items)") }
                    }
                }
                Button { path.append(.newVault) } label: { Label("New vault", image: "folder-plus") }
                    .disabled(store.offline)
                if let v = store.vault {
                    if store.writable {
                        Button { path.append(.renameVault) } label: { Label("Rename \(v.name)", image: "edit") }
                            .disabled(store.offline)
                    }
                    Button { path.append(.members) } label: { Label("Share \(v.name)", image: "users") }
                        .disabled(store.offline)
                    if v.owner {
                        Button(role: .destructive) { path.append(.deleteVault) } label: { Label("Delete \(v.name)", image: "trash") }
                            .disabled(store.offline)
                    }
                }
            }
            Button { Task { await store.lockNow() } } label: { Label("Lock now", image: "lock") }
        } label: {
            Label("More", image: "more")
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
        if let first = store.offers.first {
            Section {
                Label {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(store.offers.count == 1 ? "Someone wants to share a vault with you" : "\(store.offers.count) vaults are shared with you").font(.headline)
                        Text(store.offers.count == 1 ? "It's called “\(first.name)”. It isn't added until you accept." : "They aren't added until you accept.")
                            .font(.footnote).foregroundStyle(Color.bbSoft)
                        Button("Take a look") { offer = first }
                    }
                } icon: { Image("users").foregroundStyle(Color.bbAccent) }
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
        if store.unchecked > 0 {
            Section {
                Label {
                    VStack(alignment: .leading) {
                        Text(store.unchecked == 1 ? "A vault couldn't be checked" : "\(store.unchecked) vaults couldn't be checked")
                        Text("\(store.unchecked == 1 ? "It's" : "They're") missing or out of date here. Your other vaults are up to date.").font(.footnote).foregroundStyle(Color.bbSoft)
                    }
                } icon: { Image("shield-alert").foregroundStyle(Color.bbError) }
            }
            .listRowBackground(Color.bbError.opacity(0.1))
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
                Label { Text("Nothing here yet") } icon: { Image("key").sized(44) }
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

    private func act(_ work: @escaping () async -> Void) {
        guard !working else { return }
        working = true
        Task {
            await work()
            picked = []
            working = false
            withAnimation { editMode = .inactive }
        }
    }

    /// Opens an item found in another vault, in its own vault.
    private func openElsewhere(_ vault: VaultSummary, _ item: ItemSummary) {
        query = ""
        searching = false
        store.vaultId = vault.id
        Task {
            await store.refreshItems()
            path.append(.item(item.id))
        }
    }

    /// A vault name short enough for the title beside the buttons.
    private static func short(_ name: String) -> String {
        name.count > 16 ? String(name.prefix(15)).trimmingCharacters(in: .whitespaces) + "…" : name
    }

    /// An item from another vault, with the vault's name where the
    /// username usually is.
    private static func inVault(_ item: ItemSummary, _ vault: VaultSummary) -> ItemSummary {
        var shown = item
        shown.subtitle = item.subtitle.isEmpty ? vault.name : "\(vault.name) · \(item.subtitle)"
        return shown
    }
}

/// One item in the list.
struct ItemRow: View {
    let item: ItemSummary
    @Environment(\.dynamicTypeSize) private var typeSize
    var body: some View {
        HStack(spacing: 14) {
            LetterBadge(name: item.title, size: 40, icon: typeIcon(item.type), logo: item.logo)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    if item.favorite { Image("star-fill").sized(13).foregroundStyle(Color.bbAccent).accessibilityLabel("Favourite") }
                    Text(item.title).font(.body.weight(.medium)).lineLimit(2)
                }
                Text(item.subtitle).font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1)
                // At large text sizes the label goes under the name, so the
                // name keeps the width.
                if typeSize.isAccessibilitySize { pendingLabel.padding(.top, 2) }
            }
            Spacer(minLength: 4)
            if !typeSize.isAccessibilitySize { pendingLabel }
            if item.hasCode { Image("clock").sized(14).foregroundStyle(Color.bbMuted).accessibilityLabel("Has a one-time code") }
        }
        .padding(.vertical, 4)
        .contentShape(.rect)
        // "Not synced" fades away once it has synced.
        .animation(.easeOut, value: item.pending)
    }

    @ViewBuilder private var pendingLabel: some View {
        if let pending = item.pending {
            Text(pending == "conflict" ? "Conflict" : "Not synced")
                .font(.caption2.weight(.medium)).padding(.horizontal, 8).padding(.vertical, 3)
                .background(Color.bbAccent.opacity(0.15), in: .capsule).foregroundStyle(Color.bbAccentSoft)
                .lineLimit(1).fixedSize()
        }
    }
}

/// The other vaults to move items to, as a submenu.
struct MoveMenu: View {
    let onMove: (VaultSummary) -> Void
    @EnvironmentObject private var store: VaultStore

    var body: some View {
        if !store.moveTargets.isEmpty {
            Menu {
                ForEach(store.moveTargets) { v in
                    Button { onMove(v) } label: { Label(v.shared ? "\(v.name) · shared" : v.name, image: "vault") }
                }
            } label: { Label("Move to another vault", image: "vault") }
                .disabled(store.offline)
        }
    }
}

/// An item's actions, in its touch-and-hold menu.
struct ItemActions: View {
    let item: ItemSummary
    /// Shares the item by link; nil where that isn't offered (the archive).
    var openLink: (() -> Void)?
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
                if let openLink {
                    Button(action: openLink) { Label("Share by link", image: "link") }.disabled(store.offline)
                }
                MoveMenu { to in Task { await store.moveMany([item], to: to) } }
                Button { Task { await store.mark(item, item.archivedMs != nil ? "unarchive" : "archive") } } label: {
                    Label(item.archivedMs != nil ? "Take out of the archive" : "Archive", image: "archive")
                }
                Button(role: .destructive) { Task { await store.mark(item, "trash") } } label: { Label("Move to trash", image: "trash") }
            }
        }
    }
}
