import SwiftUI

let sitePages = [
    "download": "https://blackboxus.pages.dev/download",
    "whats-new": "https://blackboxus.pages.dev/whats-new",
    "privacy": "https://blackboxus.pages.dev/privacy",
    "source": "https://github.com/ktnreddy/BlackBoxus",
]

enum SettingsRoute: Hashable { case password, recovery, kit, trusted, devices, links, importer, exporter, feedback, delete }

private let lockChoices = [0, 1, 5, 15, 60]

private func lockLabel(_ m: Int) -> String {
    m == 0 ? "Straight away" : m == 60 ? "After 1 hour" : "After \(m) minute\(m == 1 ? "" : "s")"
}

/// Settings (`SettingsTab.svelte`), as Apple's grouped list.
struct SettingsTab: View {
    let status: AppStatus
    let showKit: (KitView) -> Void
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var store: VaultStore
    @Environment(\.openURL) private var openURL
    @State private var path: [SettingsRoute] = Preview.settingsPath
    @State private var busy = false
    @State private var recoveryOn: Bool?
    @State private var contactSet: Bool?
    @State private var sharingId = ""
    @State private var newer: String?
    @State private var confirmSignOut = false
    @AppStorage("updates.checkedAt") private var checkedAt = 0.0
    @AppStorage("updates.version") private var keptVersion = ""

    private var faceName: String { status.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }
    private var synced: String {
        if store.offline { return "Offline · changes sync later" }
        guard let at = store.syncedAt else { return "Syncing…" }
        let minutes = Int(Date().timeIntervalSince(at) / 60)
        return minutes < 1 ? "Synced just now" : "Synced \(minutes) min ago"
    }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                Section {
                    HStack(spacing: 14) {
                        Text(status.account?.email.first.map { String($0).uppercased() } ?? "?")
                            .font(.headline).foregroundStyle(Color.bbAccentSoft)
                            .frame(width: 44, height: 44).background(Color.bbAccent.opacity(0.14), in: .circle)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(status.account?.email ?? "").font(.body.weight(.medium)).lineLimit(1)
                            Text(store.syncing ? "Syncing…" : synced).font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                        Spacer()
                        Button { Task { await store.sync() } } label: { Image("refresh") }
                            .buttonStyle(.glass).buttonBorderShape(.circle)
                            .disabled(store.syncing).accessibilityLabel(store.syncing ? "Syncing" : "Sync now")
                    }
                }
                if let newer {
                    Section {
                        Button { open("download") } label: {
                            row("BlackBoxus \(newer) is available", "Opens the download page. Your vaults stay as they are.")
                        }
                    }
                }
                Section {
                    if status.hello.available || status.hello.setupNeeded {
                        Toggle(isOn: Binding(get: { status.hello.enabled }, set: { _ in toggleFaceId() })) {
                            row("Unlock with \(faceName)",
                                !status.hello.available ? "Set up \(faceName) in Settings first"
                                    : store.offline && !status.hello.enabled ? "Needs a connection to turn on"
                                    : status.hello.enabled ? "Master password still needed every 14 days"
                                    : "Uses the \(faceName == "Face ID" ? "face" : "fingerprints") saved on this \(Device.name)")
                        }
                        .disabled(busy || !status.hello.available || (store.offline && !status.hello.enabled))
                    }
                    Picker(selection: Binding(get: { store.autoLockMinutes }, set: { setLock($0) })) {
                        ForEach(lockChoices, id: \.self) { m in Text(lockLabel(m) + (m == 1 ? " (recommended)" : "")).tag(m) }
                    } label: {
                        row("Lock after", "How long BlackBoxus stays open while you're away. Locking erases the keys from memory.")
                    }
                } header: { Text("Unlocking") } footer: {
                    if status.hello.available || status.hello.setupNeeded {
                        Text("If \(faceName) on this \(Device.name) is reset or changed, \(faceName) unlock turns off until you turn it on again here.")
                    }
                }
                Section("Security") {
                    link(.password, "Change master password", "The password you type to unlock. Your other devices ask for the new one next time.", online: true)
                    link(.recovery, "Recovery key", "A spare key for choosing a new master password if you forget yours.", value: recoveryOn.map { $0 ? "On" : "Off" }, online: true)
                    link(.trusted, "Trusted contact", "Someone who can ask to read your vaults if you can't. You get a waiting period to say no.", value: contactSet.map { $0 ? "Set" : "Not set" }, online: true)
                    link(.devices, "Signed-in devices", "Where your account is signed in. Sign out any you don't recognise.", online: true)
                    link(.links, "Shared links", "Links you made to share an item. Stop any you no longer need.", online: true)
                    link(.kit, "Emergency Kit", "Your email and Secret Key, needed to sign in on a new device. Keep it on paper.", value: "View")
                }
                Section("Data") {
                    link(.importer, "Import passwords", "From Bitwarden, 1Password, KeePass, Chrome, a CSV file, or a BlackBoxus export.", online: true)
                    link(.exporter, "Export your vaults", "An encrypted backup file, or a CSV to move to another app.")
                    if !sharingId.isEmpty {
                        Button {
                            Task {
                                do { try await Api.copyText(sharingId); store.notify("Sharing ID copied. Send it to people who want to share a vault with you.") }
                                catch { store.notify(errorMessage(error)) }
                            }
                        } label: {
                            LabeledContent { Text(sharingId.prefix(8) + "…").font(.footnote.monospaced()) } label: {
                                row("Your sharing ID", "Give this to someone so they can share a vault with you. Tap to copy.")
                            }
                        }
                    }
                    Button(role: .destructive) { confirmSignOut = true } label: {
                        row("Sign out of this \(Device.name)", "Your vaults stay safe on the server. Signing in again needs your email, Secret Key and master password.", danger: true)
                    }
                    link(.delete, "Delete your account", "After 7 days, unless you sign in again before then.", online: true, danger: true)
                }
                Section("About") {
                    link(.feedback, "Send feedback", "Tell us what's wrong or what you'd like. Not linked to your account.", online: true)
                    Button { open("whats-new") } label: { row("What's new", "What changed in each version, on the BlackBoxus website.") }
                    Button { open("privacy") } label: { row("Privacy", "What BlackBoxus stores about you, and why.") }
                    Button { open("source") } label: { row("Source code", "BlackBoxus is free software. Read or check every line.") }
                }
                Text("BlackBoxus \(status.version)").font(.footnote).foregroundStyle(Color.bbMuted)
                    .frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
            .listStyle(.insetGrouped)
            .bbScreen()
            .navigationTitle("Settings")
            .confirmationDialog("Sign out of this \(Device.name)?", isPresented: $confirmSignOut, titleVisibility: .visible) {
                Button("Sign out", role: .destructive) {
                    Task { do { model.changed(try await Api.signOut()) } catch { store.notify(errorMessage(error)) } }
                }
            } message: {
                Text("Your vaults stay safe on the server. To sign in again you'll need your email, Secret Key and master password.")
            }
            .navigationDestination(for: SettingsRoute.self) { route in
                switch route {
                case .password: ChangePasswordScreen(email: status.account?.email ?? "") { path.removeAll() }
                case .recovery: RecoveryScreen { kit in path.removeAll(); showKit(kit) }
                case .kit: KitPasswordScreen { kit in path.removeAll(); showKit(kit) }
                case .trusted: TrustedScreen()
                case .devices: DevicesScreen()
                case .links: LinksScreen()
                case .importer: ImportScreen { path.removeAll() }
                case .exporter: ExportScreen(email: status.account?.email ?? "") { path.removeAll() }
                case .feedback: FeedbackScreen { path.removeAll() }
                case .delete: DeleteAccountScreen()
                }
            }
            .task(id: path.isEmpty) {
                guard path.isEmpty, !Preview.isOn else { return }
                if sharingId.isEmpty, let id = try? await Api.mySharingId() { sharingId = id }
                if !store.offline {
                    recoveryOn = try? await Api.recoveryKeyStatus()
                    contactSet = (try? await Api.emergencyStatus()).map { $0.contact != nil }
                }
                newer = await dailyUpdateCheck()
            }
        }
    }

    private func row(_ title: String, _ sub: String, danger: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).foregroundStyle(danger ? Color.bbError : Color.bbText)
            Text(sub).font(.footnote).foregroundStyle(Color.bbMuted)
        }
        .padding(.vertical, 2)
    }

    private func link(_ route: SettingsRoute, _ title: String, _ sub: String, value: String? = nil, online: Bool = false, danger: Bool = false) -> some View {
        let blocked = online && store.offline
        return NavigationLink(value: route) {
            LabeledContent {
                if blocked { Text("Needs a connection") } else if let value { Text(value) }
            } label: { row(title, sub, danger: danger) }
        }
        .disabled(blocked)
    }

    private func open(_ page: String) {
        if let url = sitePages[page].flatMap(URL.init(string:)) { openURL(url) }
    }

    /// A newer published version, asked about at most once a day.
    private func dailyUpdateCheck() async -> String? {
        let now = Date().timeIntervalSince1970
        if now - checkedAt < 86_400 { return keptVersion.isEmpty ? nil : keptVersion }
        let version = (try? await Api.checkForUpdate()) ?? nil
        checkedAt = now
        keptVersion = version ?? ""
        return version
    }

    private func toggleFaceId() {
        guard !busy else { return }
        busy = true
        Task {
            do {
                let next = try await (status.hello.enabled ? Api.helloDisable() : Api.helloEnable())
                model.changed(next)
                store.notify("\(faceName) unlock is \(next.hello.enabled ? "on" : "off").")
            } catch let e as CoreError {
                if e.code != "hello_cancelled" { store.notify(e.message) }
            } catch { store.notify(errorMessage(error)) }
            busy = false
        }
    }

    private func setLock(_ minutes: Int) {
        Task {
            do { store.autoLockMinutes = try await Api.setAutoLock(minutes).autoLockMinutes } catch { store.notify(errorMessage(error)) }
        }
    }
}

/// A form page with its main button at the bottom.
struct FormPage<Content: View>: View {
    let title: String
    let lede: String
    let button: String
    var busy = false
    var enabled = true
    var destructive = false
    let action: () -> Void
    @ViewBuilder var content: Content

    var body: some View {
        Form {
            Text(lede).foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            content
        }
        .bbScreen()
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .safeAreaBar(edge: .bottom) {
            Group {
                if destructive {
                    Button(role: .destructive, action: action) {
                        Group { if busy { ProgressView() } else { Text(button).fontWeight(.semibold) } }.frame(maxWidth: .infinity, minHeight: 34)
                    }
                    .buttonStyle(.glass)
                    .controlSize(.large)
                    .disabled(!enabled || busy)
                } else {
                    MainButton(title: button, busy: busy, enabled: enabled, action: action)
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 10)
        }
    }
}

private struct ChangePasswordScreen: View {
    let email: String
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var current = ""
    @State private var next = ""
    @State private var again = ""
    @State private var ok = false
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "Change master password", lede: "Your other devices will ask for the new one next time they unlock. Your recovery key keeps working.",
                 button: busy ? "Changing…" : "Change password", busy: busy, enabled: !current.isEmpty && ok) {
            busy = true
            error = ""
            let (c, n, a) = (current, next, again)
            current = ""
            Task {
                do {
                    try await Api.changePassword(current: c, password: n, confirm: a)
                    store.notify("Master password changed. Your other devices need the new one to sign in.")
                    onDone()
                } catch { self.error = errorMessage(error) }
                busy = false
            }
        } content: {
            Section { SecretField(title: "Current password", text: $current) }.listRowBackground(Color.bbPanel)
            Section { NewPasswordFields(email: email, label: "New password", password: $next, confirm: $again, ok: $ok) }
                .listRowBackground(Color.clear)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}

private struct RecoveryScreen: View {
    let onKit: (KitView) -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var has: Bool?
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "Recovery key",
                 lede: "If you forget your master password, a recovery key lets you choose a new one. Keep it on paper, away from your \(Device.name).",
                 button: has == true ? "Make a new key (old one stops working)" : "Make a recovery key",
                 busy: busy, enabled: has != nil && !password.isEmpty, destructive: has == true) {
            run { onKit(try await Api.createRecoveryKey($0)) }
        } content: {
            if let has {
                Section {
                    Label(has ? "Your account has a recovery key. It was shown once, when it was made."
                              : "Your account has no recovery key. Without one, a forgotten password means losing your data.",
                          image: has ? "circle-check" : "alert")
                        .foregroundStyle(has ? Color.bbSoft : Color.bbAccentSoft)
                    Label("Anyone with this key can open your vaults.", image: "info").foregroundStyle(Color.bbSoft)
                }
                .listRowBackground(Color.bbPanel)
                Section { SecretField(title: "Master password, to confirm", text: $password) }.listRowBackground(Color.bbPanel)
                if has {
                    Button("Remove recovery key", role: .destructive) {
                        run {
                            try await Api.removeRecoveryKey($0)
                            self.has = false
                            store.notify("Recovery key removed.")
                        }
                    }
                    .disabled(busy || password.isEmpty)
                    .listRowBackground(Color.bbPanel)
                }
            } else {
                ProgressView().listRowBackground(Color.clear)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .task { has = try? await Api.recoveryKeyStatus() }
    }

    private func run(_ task: @escaping (String) async throws -> Void) {
        busy = true
        error = ""
        let typed = password
        password = ""
        Task {
            do { try await task(typed) } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

private struct KitPasswordScreen: View {
    let onKit: (KitView) -> Void
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "Emergency Kit",
                 lede: "It shows your Secret Key, which you need to sign in on a new device. Enter your master password to see it.",
                 button: "Show the kit", busy: busy, enabled: !password.isEmpty) {
            busy = true
            error = ""
            let typed = password
            password = ""
            Task {
                do { onKit(try await Api.showEmergencyKit(typed)) } catch { self.error = errorMessage(error) }
                busy = false
            }
        } content: {
            Section { SecretField(title: "Master password", text: $password) }.listRowBackground(Color.bbPanel)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}
