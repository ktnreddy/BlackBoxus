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
                Text(model.siteName.map { "To fill your login for \($0)." } ?? "To fill your login.")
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
