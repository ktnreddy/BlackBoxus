import SwiftUI

private let roles = ["owner": "Owner", "editor": "Can edit", "viewer": "Can view"]

/// A vault's members, and sharing it with someone (`SharePage.svelte`).
struct MembersScreen: View {
    let vault: VaultSummary
    @EnvironmentObject private var store: VaultStore
    @Environment(\.dismiss) private var dismiss
    @State private var members: [MemberView] = []
    @State private var sharingId = ""
    @State private var role = "editor"
    @State private var found: LookedUp?
    @State private var comparing: LookedUp?
    @State private var busy = false
    @State private var error = ""
    private var owner: Bool { members.contains { $0.you && $0.role == "owner" } }

    var body: some View {
        Form {
            if owner {
                Section {
                    HStack {
                        TextField("Add someone by sharing ID", text: $sharingId).font(sharingId.isEmpty ? .body : .body.monospaced())
                            .textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(lookUp)
                        Button(action: lookUp) { Image("plus").foregroundStyle(.white) }.buttonStyle(.glassProminent)
                            .disabled(busy || sharingId.trimmingCharacters(in: .whitespaces).isEmpty).accessibilityLabel("Look up")
                    }
                } footer: { Text("They'll find their sharing ID in their BlackBoxus Settings.") }
                .listRowBackground(Color.bbPanel)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
            if let f = found {
                Section("Check their safety number") {
                    SafetyNumberView(found: f)
                    Picker("Role", selection: $role) {
                        Text("Can edit").tag("editor")
                        Text("Can view").tag("viewer")
                    }
                    .pickerStyle(.segmented)
                    HStack {
                        Button("Doesn't match") {
                            found = nil
                            sharingId = ""
                            store.notify("Not shared. Check the sharing ID with them again.")
                        }
                        .buttonStyle(.glass)
                        Spacer()
                        Button("It matches") {
                            run {
                                members = try await Api.shareVault(vault.id, f.sharingId, role: role)
                                found = nil
                                sharingId = ""
                                store.notify("Shared \(vault.name). They'll be asked to accept it.")
                                await store.sync()
                            }
                        }
                        .buttonStyle(.glassProminent)
                    }
                }
                .listRowBackground(Color.bbPanel)
            }
            if let c = comparing {
                Section("Safety number") { SafetyNumberView(found: c) }.listRowBackground(Color.bbPanel)
            }
            Section {
                ForEach(members) { m in
                    HStack(spacing: 12) {
                        LetterBadge(name: m.sharingId, size: 36)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(m.you ? "You" : m.sharingId).font(m.you ? .body : .footnote.monospaced()).lineLimit(1)
                            Text(roles[m.role] ?? m.role).font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                    }
                    .contextMenu {
                        if !m.you {
                            Button { run { found = nil; comparing = try await Api.compareSafetyNumber(m.sharingId) } } label: {
                                Label("Safety number", image: "hash")
                            }
                        }
                        if owner && !m.you {
                            ForEach(["editor", "viewer"].filter { $0 != m.role }, id: \.self) { r in
                                Button { run { members = try await Api.changeMemberRole(vault.id, m.sharingId, role: r); store.notify("Role changed.") } } label: {
                                    Label("Make “\(roles[r] ?? r)”", image: "key")
                                }
                            }
                            Button(role: .destructive) {
                                run { members = try await Api.removeMember(vault.id, m.sharingId); store.notify("Removed. The vault key was replaced and items re-encrypted.") }
                            } label: { Label("Remove", image: "user-minus") }
                        }
                        if m.you && !owner {
                            Button(role: .destructive) {
                                run {
                                    try await Api.leaveVault(vault.id)
                                    store.notify("You left \(vault.name).")
                                    await store.sync()
                                    dismiss()
                                }
                            } label: { Label("Leave this vault", image: "logout") }
                        }
                    }
                }
            } header: {
                Text("Members")
            } footer: {
                Text(owner ? "Touch and hold someone for their safety number, role or to remove them. Removing someone replaces the vault key, so they can't read anything added later. Change passwords they could see."
                           : "Touch and hold someone for their safety number.")
            }
            .listRowBackground(Color.bbPanel)
        }
        .bbScreen()
        .disabled(busy)
        .navigationTitle("Members of \(vault.name)")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            if Preview.isOn { members = Preview.members; return }
            do { members = try await Api.vaultMembers(vault.id) } catch { self.error = errorMessage(error) }
        }
    }

    private func lookUp() {
        let id = sharingId.trimmingCharacters(in: .whitespaces)
        guard !id.isEmpty else { return }
        run { comparing = nil; found = try await Api.lookUpMember(vault.id, id) }
    }

    private func run(_ task: @escaping () async throws -> Void) {
        busy = true
        error = ""
        Task {
            do { try await task() } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// A vault someone shares with this account, before it's accepted. Until
/// then it isn't in the list, isn't searched and never fills anything.
struct OfferScreen: View {
    let offer: VaultOffer
    @EnvironmentObject private var store: VaultStore
    @Environment(\.dismiss) private var dismiss
    @State private var number: LookedUp?
    @State private var confirming = false
    @State private var busy = false
    @State private var error = ""
    private static let could = [
        "owner": "See, change and share everything", "editor": "See and change everything",
        "viewer": "See everything, change nothing",
    ]

    var body: some View {
        NavigationStack {
            Form {
                Text("Someone wants to share this vault with you.").foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
                Section {
                    fact("From this sharing ID", offer.from, mono: true)
                    fact("You will be able to", Self.could[offer.role] ?? offer.role)
                    fact("In it now", "\(offer.items == 1 ? "1 item" : "\(offer.items) items"), \(offer.people == 1 ? "1 other person" : "\(offer.people) other people")")
                    if let number {
                        SafetyNumberView(found: number)
                    } else {
                        Button("Check it's really them") { run { number = try await Api.compareSafetyNumber(offer.from) } }
                    }
                } footer: {
                    Text("Accept only if you were expecting it. They chose the name, and everyone in the vault sees what you save there.")
                }
                .listRowBackground(Color.bbPanel)
                ErrorText(text: error).listRowBackground(Color.clear)
            }
            .bbScreen()
            .navigationTitle(offer.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
            }
            .safeAreaBar(edge: .bottom) {
                VStack(spacing: 10) {
                    MainButton(title: "Accept", busy: busy, enabled: true, action: accept)
                    Button("Decline", role: .destructive) { confirming = true }.disabled(busy)
                        .frame(minHeight: 44)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 10)
            }
            .confirmationDialog("Decline “\(offer.name)”?", isPresented: $confirming, titleVisibility: .visible) {
                Button("Decline", role: .destructive, action: decline)
            } message: { Text("You leave the vault. They'd have to share it again.") }
        }
    }

    private func fact(_ label: String, _ value: String, mono: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(.footnote).foregroundStyle(Color.bbMuted)
            Text(value).font(mono ? .callout.monospaced() : .body)
        }
        .accessibilityElement(children: .combine)
    }

    private func accept() {
        run {
            store.vaults = try await Api.acceptOffer(offer.vault)
            store.offers.removeAll { $0.id == offer.id }
            store.choose(offer.vault)
            store.notify("“\(offer.name)” is in your vaults now.")
            dismiss()
        }
    }

    private func decline() {
        run {
            try await Api.declineOffer(offer.vault)
            store.offers.removeAll { $0.id == offer.id }
            store.notify("Declined. You're not in that vault.")
            dismiss()
        }
    }

    private func run(_ task: @escaping () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = ""
        Task {
            do { try await task() } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Creates a vault, or renames one (`NameVault.svelte`).
struct NameVaultScreen: View {
    var renaming: VaultSummary?
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var name = ""
    @State private var busy = false
    @State private var error = ""
    private var trimmed: String { name.trimmingCharacters(in: .whitespaces) }

    var body: some View {
        FormPage(title: renaming == nil ? "New vault" : "Rename vault",
                 lede: "Use vaults to keep things apart, like Family or Work. You can share a vault with others.",
                 button: renaming == nil ? "Create vault" : "Save", busy: busy,
                 enabled: !trimmed.isEmpty && trimmed.count <= 64 && trimmed != renaming?.name) {
            busy = true
            error = ""
            Task {
                do {
                    if let v = renaming {
                        store.vaults = try await Api.renameVault(v.id, trimmed)
                    } else {
                        let created = try await Api.createVault(trimmed)
                        store.vaults = created.vaults
                        store.vaultId = created.id
                        await store.refreshItems()
                    }
                    onDone()
                } catch { self.error = errorMessage(error); busy = false }
            }
        } content: {
            Section { TextField("Name", text: $name).textInputAutocapitalization(.words) }.listRowBackground(Color.bbPanel)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .onAppear { if let v = renaming, name.isEmpty { name = v.name } }
    }
}

/// Deletes a vault for good, after the master password.
struct DeleteVaultScreen: View {
    let vault: VaultSummary
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "Delete \(vault.name)",
                 lede: "\(vault.name) and \(vault.items == 1 ? "its 1 item" : "its \(vault.items) items"), with their files and history, are deleted from every device and from our server. This can't be undone.",
                 button: busy ? "Deleting…" : "Delete \(vault.name) for good", busy: busy,
                 enabled: !password.isEmpty && !vault.shared, destructive: true) {
            busy = true
            error = ""
            let typed = password
            Task {
                do {
                    let left = try await Api.deleteVault(vault.id, password: typed)
                    password = ""
                    store.vaults = left
                    store.vaultId = VaultStore.startVault(left)
                    await store.refreshItems()
                    store.notify("\(vault.name) deleted")
                    onDone()
                } catch {
                    self.error = errorMessage(error)
                    busy = false
                }
            }
        } content: {
            Section {
                Label(vault.shared
                      ? "Others are in this vault. Remove them first, from Share, so nobody loses what you shared with them."
                      : "Export your vaults first if you want a copy (Settings › Data).",
                      image: "alert").foregroundStyle(Color.bbAccentSoft)
            }
            .listRowBackground(Color.bbAccent.opacity(0.1))
            if !vault.shared {
                Section { SecretField(title: "Master password", text: $password) }.listRowBackground(Color.bbPanel)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}

/// Some fields of one item, by link, for someone without BlackBoxus.
struct ShareLinkScreen: View {
    let vault: String
    let itemId: String
    @EnvironmentObject private var store: VaultStore
    @State private var item: ItemView?
    @State private var chosen: Set<Int> = []
    @State private var hours = 24
    @State private var views = 1
    @State private var busy = false
    @State private var error = ""
    @State private var made: LinkMade?

    var body: some View {
        FormPage(title: "Share by link",
                 lede: made.map { m in "Anyone with this link can see what you chose, until \(Dates.dayTime(m.expiresMs)) or \(m.maxViews == 1 ? "it's opened once" : "it's opened \(m.maxViews) times"). It's only shown now: send it straight away." }
                     ?? "Send \(item?.title ?? "this item") to someone without BlackBoxus. It's encrypted on this \(Device.name); the key is only in the link, so we can't read it.",
                 button: made != nil ? "Copy link" : busy ? "Making the link…" : "Make the link",
                 busy: busy, enabled: made != nil || (item != nil && !chosen.isEmpty)) {
            if let m = made {
                Task { do { try await Api.copyText(m.url); store.notify("Link copied. The clipboard clears in 30 seconds.") } catch { self.error = errorMessage(error) } }
                return
            }
            busy = true
            error = ""
            Task {
                do { made = try await Api.createShareLink(vault, itemId, fields: chosen.sorted(), hours: hours, maxViews: views) }
                catch { self.error = errorMessage(error) }
                busy = false
            }
        } content: {
            if let m = made {
                Section { Text(m.url).font(.footnote.monospaced()).textSelection(.enabled) }.listRowBackground(Color.bbPanel)
            } else if let item {
                Section {
                    ForEach(Array(item.fields.enumerated()).filter { $0.element.kind != "totp" }, id: \.offset) { i, f in
                        Toggle(isOn: Binding(get: { chosen.contains(i) }, set: { if $0 { chosen.insert(i) } else { chosen.remove(i) } })) {
                            VStack(alignment: .leading) {
                                Text(label(f))
                                if f.concealed { Text("Hidden until they tap Show").font(.footnote).foregroundStyle(Color.bbMuted) }
                            }
                        }
                    }
                } header: { Text("What to share") } footer: {
                    if item.fields.contains(where: { $0.kind == "totp" }) { Text("One-time codes can't be shared by link.") }
                }
                .listRowBackground(Color.bbPanel)
                Section {
                    Dropdown("Works for", selection: $hours, options: [1, 24, 168, 720]) {
                        [1: "1 hour", 24: "1 day", 168: "7 days", 720: "30 days"][$0] ?? "\($0) hours"
                    }
                    Dropdown("Opens", selection: $views, options: [1, 5, 100]) {
                        $0 == 1 ? "Once" : "\($0) times"
                    }
                }
                .listRowBackground(Color.bbPanel)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .task {
            do {
                let full: ItemView?
                if Preview.isOn { full = Preview.item(itemId) } else { full = try await Api.getItem(vault, itemId) }
                item = full
                chosen = Set(full?.fields.enumerated().filter { $0.element.kind != "totp" && $0.element.kind != "notes" }.map(\.offset) ?? [])
            } catch { self.error = errorMessage(error) }
        }
    }
}
