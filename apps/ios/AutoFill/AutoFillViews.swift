import SwiftUI

/// The AutoFill sheet's screens, in the app's look.
struct AutoFillRoot: View {
    @ObservedObject var model: AutoFillModel

    var body: some View {
        NavigationStack {
            Group {
                switch model.phase {
                case .starting:
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                case .locked:
                    UnlockSheet(model: model)
                case .choosing:
                    LoginList(model: model)
                case .configured:
                    Configured(model: model)
                case .confirming:
                    Confirm(model: model)
                case .details:
                    DetailsList(model: model)
                case .failed(let message):
                    ContentUnavailableView {
                        Label { Text("Can't fill here") } icon: { Image("alert").sized(44) }
                    } description: {
                        Text(message)
                    }
                    .foregroundStyle(Color.bbMuted)
                }
            }
            .background(Color.bbBackground.ignoresSafeArea())
            .toolbar {
                if model.phase != .configured {
                    ToolbarItem(placement: .cancellationAction) {
                        Button(role: .cancel) { model.cancel() } label: { Label("Cancel", image: "x") }
                    }
                }
            }
        }
    }
}

/// Unlocking: Face ID first, the master password as the other way.
private struct UnlockSheet: View {
    @ObservedObject var model: AutoFillModel
    @State private var password = ""
    @State private var usePassword = false
    @FocusState private var focused: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Logo(size: 64)
                Text("Unlock BlackBoxus").font(.largeTitle.weight(.light))
                Text(model.unlockReason)
                    .foregroundStyle(Color.bbSoft)
                if let email = model.status?.account?.email {
                    Text(email).font(.callout).foregroundStyle(Color.bbMuted)
                }
                if !model.faceReady || usePassword {
                    SecretField(title: "Master password", text: $password)
                        .focused($focused)
                        .submitLabel(.go)
                        .onSubmit { unlock() }
                        .padding(.horizontal, 14).padding(.vertical, 12)
                        .background(Color.bbPanel, in: .rect(cornerRadius: 12))
                        .padding(.top, 8)
                }
                ErrorText(text: model.error)
            }
            .frame(maxWidth: 560, alignment: .leading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .safeAreaBar(edge: .bottom) {
            VStack(spacing: 12) {
                if model.faceReady && !usePassword {
                    SheetButton(title: model.busy ? "Waiting for \(model.faceName)…" : "Unlock with \(model.faceName)", prominent: true) {
                        Task { await model.unlockWithFace() }
                    }
                    .disabled(model.busy)
                    SheetButton(title: "Use master password", prominent: false) { usePassword = true; focused = true }
                } else {
                    SheetButton(title: model.busy ? "Unlocking…" : "Unlock", prominent: true) { unlock() }
                        .disabled(model.busy || password.isEmpty)
                    if model.faceReady {
                        SheetButton(title: "Use \(model.faceName)", prominent: false) { usePassword = false }
                    }
                }
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 24)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .background(Color.bbBackground.ignoresSafeArea(edges: .bottom))
        }
    }

    private func unlock() {
        let typed = password
        password = ""
        Task { await model.unlock(password: typed) }
    }
}

/// The logins to choose from: this site's, or all of them.
private struct LoginList: View {
    @ObservedObject var model: AutoFillModel
    @State private var query = ""

    private var shown: [AutofillLogin] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return model.logins }
        return model.logins.filter { "\($0.title) \($0.username) \($0.site ?? "")".lowercased().contains(q) }
    }

    var body: some View {
        List {
            if !model.error.isEmpty {
                ErrorText(text: model.error).listRowBackground(Color.clear)
            }
            if let like = model.lookalike, let site = model.siteName {
                Section {
                    Label("Careful: \(site) looks like \(like), where you have logins saved, but it isn't the same site. Fake sign-in pages work this way. Check the address before typing anything.", image: "alert")
                        .font(.callout).foregroundStyle(Color.bbAccentSoft)
                }
                .listRowBackground(Color.bbPanel)
            }
            if !model.passkeys.isEmpty && query.isEmpty {
                Section {
                    ForEach(model.passkeys) { passkey in
                        Button { Task { await model.pick(passkey) } } label: {
                            HStack(spacing: 14) {
                                LetterBadge(name: passkey.title, size: 40, logo: passkey.logo)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(passkey.userName?.isEmpty == false ? passkey.userName ?? "" : passkey.title)
                                        .font(.body.weight(.medium)).foregroundStyle(Color.bbText).lineLimit(1)
                                    Text("Passkey · \(passkey.vaultName ?? passkey.title)")
                                        .font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1)
                                }
                                Spacer(minLength: 4)
                                Image("key").sized(16).foregroundStyle(Color.bbMuted)
                            }
                            .padding(.vertical, 4)
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .disabled(model.busy)
                    }
                } header: {
                    Text("Passkeys")
                }
                .listRowBackground(Color.bbPanel)
            }
            Section {
                ForEach(shown) { login in
                    Button { Task { await model.pick(login) } } label: {
                        HStack(spacing: 14) {
                            LetterBadge(name: login.title, size: 40, logo: login.logo)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(login.title).font(.body.weight(.medium)).foregroundStyle(Color.bbText).lineLimit(2)
                                Text(login.username.isEmpty ? (login.vaultName ?? "") : login.username)
                                    .font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1).truncationMode(.middle)
                            }
                            Spacer(minLength: 4)
                            if model.wantsCodes { Image("clock").sized(16).foregroundStyle(Color.bbMuted) }
                        }
                        .padding(.vertical, 4)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .disabled(model.busy)
                }
            } header: {
                Text(model.showingAll || model.siteName == nil ? "All logins" : "Saved for \(model.siteName ?? "")")
            }
            .listRowBackground(Color.bbPanel)
            if shown.isEmpty {
                Text(model.siteName.map { "No login is saved for \($0) yet." } ?? "No logins yet.")
                    .font(.callout).foregroundStyle(Color.bbMuted).listRowBackground(Color.clear)
            }
            if !model.showingAll && model.siteName != nil {
                Section {
                    Button { Task { await model.showAll() } } label: {
                        Label { Text("Show all logins") } icon: { Image("search").sized(18) }
                    }
                } footer: {
                    Text("Only logins saved for this site are shown first, so a look-alike site can't get another site's password.")
                }
                .listRowBackground(Color.bbPanel)
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .searchable(text: $query, prompt: "Search logins")
        .navigationTitle(model.wantsCodes ? "Choose a code" : "Choose a login")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// Asking before saving: a passkey the site asked for, or a login iOS
/// caught after a sign-up or a password change.
private struct Confirm: View {
    @ObservedObject var model: AutoFillModel

    private var heading: String {
        if case .register = model.mode { return "Save a passkey?" }
        return "Save this login?"
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Logo(size: 64)
                Text(heading).font(.largeTitle.weight(.light))
                switch model.mode {
                case .register(let new):
                    Text("\(new.rp) wants to make a passkey, so you can sign in without a password. BlackBoxus keeps it in your vault, with the site's login if you have one.")
                        .foregroundStyle(Color.bbSoft)
                    row("Site", new.rp)
                    row("Account", new.userName.isEmpty ? "No name given" : new.userName)
                case .save(let login):
                    Text("BlackBoxus keeps it in your vault. If you already have a login for this with the same username, its password is updated and the old one kept in its history.")
                        .foregroundStyle(Color.bbSoft)
                    row("Site", login.title)
                    row("Username", login.username.isEmpty ? "None" : login.username)
                    row("Password", String(repeating: "•", count: min(login.password.count, 16)))
                default:
                    EmptyView()
                }
                whichVault
                ErrorText(text: model.error)
            }
            .frame(maxWidth: 560, alignment: .leading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .safeAreaBar(edge: .bottom) {
            VStack(spacing: 12) {
                SheetButton(title: model.busy ? "Saving…" : "Save", prominent: true) {
                    Task {
                        if case .register = model.mode { await model.register() } else { await model.save() }
                    }
                }
                .disabled(model.busy || (model.saveTo.all.count > 1 && model.into == nil))
                SheetButton(title: "Not now", prominent: false) { model.cancel() }
                    .disabled(model.busy)
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 24)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .background(Color.bbBackground.ignoresSafeArea(edges: .bottom))
        }
    }

    /// The vault it goes in: a choice when there are several, and a word
    /// when others see what is saved there.
    @ViewBuilder private var whichVault: some View {
        if case .save = model.mode, let name = model.saveTo.update {
            Text("You have this login already. Its password is updated in \(name).").font(.footnote).foregroundStyle(Color.bbSoft)
        } else {
            if model.saveTo.all.count > 1 {
                Dropdown("Save to", selection: $model.into, options: model.saveTo.all.map { Optional($0.id) }) { id in
                    model.saveTo.target(id)?.name ?? "Choose a vault"
                }
                .foregroundStyle(Color.bbText)
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(Color.bbPanel, in: .rect(cornerRadius: 12))
            }
            if let into = model.saveTo.target(model.into), into.shared {
                Text("\(into.name) is shared: everyone in it will see this.").font(.footnote).foregroundStyle(Color.bbSoft)
            }
        }
    }

    private func row(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(.footnote).foregroundStyle(Color.bbMuted)
            Text(value).foregroundStyle(Color.bbText).lineLimit(2).truncationMode(.middle)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(Color.bbPanel, in: .rect(cornerRadius: 12))
    }
}

/// Cards and addresses to fill any field from: choose one, then the part
/// to put in the field (a card's number, an address's postal code…).
private struct DetailsList: View {
    @ObservedObject var model: AutoFillModel

    var body: some View {
        List {
            if !model.error.isEmpty {
                ErrorText(text: model.error).listRowBackground(Color.clear)
            }
            if model.partsTitle.isEmpty {
                if !model.cards.isEmpty {
                    Section("Cards") {
                        ForEach(model.cards) { card in
                            choice(card.title, [card.last4.map { "•••• \($0)" }, card.expiry].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "), "card") {
                                await model.open(card: card)
                            }
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                }
                if !model.addresses.isEmpty {
                    Section("Addresses") {
                        ForEach(model.addresses) { address in
                            choice(address.title, address.line ?? address.name ?? "", "identity") {
                                await model.open(address: address)
                            }
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                }
                if model.cards.isEmpty && model.addresses.isEmpty {
                    Text("No cards or addresses yet. Add them in BlackBoxus, then fill them here.")
                        .font(.callout).foregroundStyle(Color.bbMuted).listRowBackground(Color.clear)
                }
            } else {
                Section {
                    ForEach(Array(model.parts.enumerated()), id: \.offset) { _, part in
                        choice(part.label, part.secret ? String(repeating: "•", count: min(part.value.count, 8)) + String(part.value.suffix(4)) : part.value, nil) {
                            await model.insert(part.value)
                        }
                    }
                } header: {
                    Text(model.partsTitle)
                } footer: {
                    Text("Choose what to put in the field you were typing in.")
                }
                .listRowBackground(Color.bbPanel)
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .navigationTitle(model.partsTitle.isEmpty ? "Fill a card or address" : "Choose what to fill")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !model.partsTitle.isEmpty {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Back") { model.closeParts() }
                }
            }
        }
    }

    private func choice(_ title: String, _ subtitle: String, _ icon: String?, action: @escaping () async -> Void) -> some View {
        Button { Task { await action() } } label: {
            HStack(spacing: 14) {
                if let icon { Image(icon).sized(22).foregroundStyle(Color.bbMuted).frame(width: 32) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.body.weight(.medium)).foregroundStyle(Color.bbText).lineLimit(1)
                    if !subtitle.isEmpty {
                        Text(subtitle).font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1).truncationMode(.middle)
                    }
                }
                Spacer(minLength: 4)
            }
            .padding(.vertical, 4)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(model.busy)
    }
}

/// Shown once, right after turning BlackBoxus on for AutoFill.
private struct Configured: View {
    @ObservedObject var model: AutoFillModel

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Spacer()
            Logo(size: 64)
            Text("AutoFill is on").font(.largeTitle.weight(.light))
            Text("When you sign in to a site or app, choose BlackBoxus above the keyboard. It unlocks with \(model.faceName) or your master password, fills, and you stay on the page.")
                .foregroundStyle(Color.bbSoft)
            Text("Open BlackBoxus once so your logins can be suggested above the keyboard.")
                .font(.callout).foregroundStyle(Color.bbMuted)
            Spacer()
            SheetButton(title: "Done", prominent: true) { model.finishConfiguration() }
        }
        .frame(maxWidth: 560, alignment: .leading)
        .padding(24)
        .frame(maxWidth: .infinity)
    }
}

/// The sheet's buttons: full width, orange for the main one, grey glass
/// for the other way, like the app's.
private struct SheetButton: View {
    let title: String
    let prominent: Bool
    let action: () -> Void

    var body: some View {
        if prominent {
            Button(action: action) {
                Text(title).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.glassProminent).controlSize(.large)
        } else {
            Button(action: action) {
                Text(title).fontWeight(.semibold).foregroundStyle(Color.bbText).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.glass).controlSize(.large)
        }
    }
}
