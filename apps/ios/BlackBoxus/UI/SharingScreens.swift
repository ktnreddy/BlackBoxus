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
                        TextField("Add someone by sharing ID", text: $sharingId).font(.body.monospaced())
                            .textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(lookUp)
                        Button(action: lookUp) { Image(systemName: "plus") }.buttonStyle(.glassProminent)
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
                                store.notify("Shared \(vault.name).")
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
                                Label("Safety number", systemImage: "number")
                            }
                        }
                        if owner && !m.you {
                            ForEach(["editor", "viewer"].filter { $0 != m.role }, id: \.self) { r in
                                Button { run { members = try await Api.changeMemberRole(vault.id, m.sharingId, role: r); store.notify("Role changed.") } } label: {
                                    Label("Make “\(roles[r] ?? r)”", systemImage: "person.badge.key")
                                }
                            }
                            Button(role: .destructive) {
                                run { members = try await Api.removeMember(vault.id, m.sharingId); store.notify("Removed. The vault key was replaced and items re-encrypted.") }
                            } label: { Label("Remove", systemImage: "person.badge.minus") }
                        }
                        if m.you && !owner {
                            Button(role: .destructive) {
                                run {
                                    try await Api.leaveVault(vault.id)
                                    store.notify("You left \(vault.name).")
                                    await store.sync()
                                    dismiss()
                                }
                            } label: { Label("Leave this vault", systemImage: "rectangle.portrait.and.arrow.right") }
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

/// Creates a vault (`NameVault.svelte`).
struct NameVaultScreen: View {
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var name = ""
    @State private var busy = false
    @State private var error = ""
    private var trimmed: String { name.trimmingCharacters(in: .whitespaces) }

    var body: some View {
        FormPage(title: "New vault", lede: "Use vaults to keep things apart, like Family or Work. You can share a vault with others.",
                 button: "Create vault", busy: busy, enabled: !trimmed.isEmpty && trimmed.count <= 64) {
            busy = true
            error = ""
            Task {
                do {
                    let created = try await Api.createVault(trimmed)
                    store.vaults = created.vaults
                    store.vaultId = created.id
                    await store.refreshItems()
                    onDone()
                } catch { self.error = errorMessage(error); busy = false }
            }
        } content: {
            Section { TextField("Name", text: $name).textInputAutocapitalization(.words) }.listRowBackground(Color.bbPanel)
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
                    Picker("Works for", selection: $hours) {
                        Text("1 hour").tag(1); Text("1 day").tag(24); Text("7 days").tag(168); Text("30 days").tag(720)
                    }
                    Picker("Opens", selection: $views) {
                        Text("Once").tag(1); Text("5 times").tag(5); Text("100 times").tag(100)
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
