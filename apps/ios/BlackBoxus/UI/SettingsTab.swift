import AuthenticationServices
import SwiftUI

let sitePages = [
    "download": "https://blackboxus.pages.dev/download",
    "whats-new": "https://blackboxus.pages.dev/whats-new",
    "privacy": "https://blackboxus.pages.dev/privacy",
    "source": "https://github.com/ktnreddy/BlackBoxus",
]

enum SettingsRoute: Hashable {
    // The pages the Settings list opens.
    case unlocking, autofill, signIn, account, data, about
    // Their own pages.
    case password, recovery, kit, trusted, devices, links, importer, exporter, feedback, delete
    case email, secretKey, twoStep, history, addDevice
}

private let lockChoices = [0, 1, 5, 15, 60]

private func lockLabel(_ m: Int) -> String {
    m == 0 ? "Straight away" : m == 60 ? "After 1 hour" : "After \(m) minute\(m == 1 ? "" : "s")"
}

private func lockShort(_ m: Int) -> String { m == 0 ? "At once" : m == 60 ? "1 hour" : "\(m) min" }

/// Settings (`SettingsTab.svelte`): a short list of pages, each showing how
/// it's set, with a warning on top only when something needs doing.
struct SettingsTab: View {
    let status: AppStatus
    let showKit: (KitView) -> Void
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var store: VaultStore
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var path: [SettingsRoute] = Preview.settingsPath
    @State private var busy = false
    @State private var recoveryOn: Bool?
    @State private var contactSet: Bool?
    @State private var sharingId = ""
    @State private var newer: String?
    @State private var confirmSignOut = false
    @State private var checking = false
    @AppStorage(CredentialIdentities.settingKey) private var suggestions = true
    /// Whether BlackBoxus is turned on for AutoFill in iOS's Settings.
    @State private var autofillOn: Bool?
    /// The vault new things go to unless another is chosen.
    @State private var newTo = SaveTo()
    @AppStorage("updates.checkedAt") private var checkedAt = 0.0
    @AppStorage("updates.version") private var keptVersion = ""

    private var faceName: String { status.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }
    private var faceIcon: String { status.hello.kind == "touch_id" ? "fingerprint" : "face" }
    private var hasFace: Bool { status.hello.available || status.hello.setupNeeded }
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
                            Text(status.account?.email ?? "").font(.body.weight(.medium))
                                .lineLimit(1).truncationMode(.middle)
                            Text(store.syncing ? "Syncing…" : synced).font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                        Spacer()
                        Button { Task { await store.sync() } } label: {
                            Image("refresh")
                                .rotationEffect(.degrees(store.syncing ? 360 : 0))
                                .animation(store.syncing ? .linear(duration: 1).repeatForever(autoreverses: false) : .snappy, value: store.syncing)
                        }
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
                if autofillOn == false {
                    // The one thing worth a warning: without it, nothing is filled.
                    Section {
                        Button {
                            Task { try? await ASSettingsHelper.openCredentialProviderAppSettings() }
                        } label: {
                            Label {
                                Text("AutoFill is off, so BlackBoxus can't fill passwords in Safari and apps. Tap to turn it on.")
                                    .font(.callout).foregroundStyle(Color.bbText)
                            } icon: { Image("alert").foregroundStyle(Color.bbAccent) }
                        }
                    }
                    .listRowBackground(Color.bbAccent.opacity(0.12))
                }
                Section {
                    area(.unlocking, hasFace ? faceIcon : "lock", "Unlocking",
                         hasFace ? "\(faceName), lock timer" : "Lock timer", value: lockShort(store.autoLockMinutes))
                    area(.autofill, "key", "AutoFill", "Safari and apps",
                         value: autofillOn.map { $0 ? "On" : "Off" }, warn: autofillOn == false)
                    area(.signIn, "phone", "Sign-in & devices", "Two-step, devices")
                    area(.account, "shield", "Account", "Email, password, kit")
                    area(.data, "file", "Data", "Import, export, links")
                    area(.about, "info", "About", "Feedback, privacy")
                }
                Section {
                    LabeledContent {
                        AccountsMenu(title: status.accounts.count > 1 ? "Switch" : "Add another", accounts: status.accounts) { store.notify($0) }
                    } label: {
                        Text("Accounts")
                        Text(status.account?.email ?? "")
                    }
                } footer: {
                    Text("Up to 5 on this \(Device.name). Switching locks the one in use, and AutoFill fills only from it.")
                }
                Section {
                    Button(role: .destructive) { confirmSignOut = true } label: {
                        Label { Text("Sign out of this \(Device.name)").foregroundStyle(Color.bbError) } icon: {
                            Image("logout").foregroundStyle(Color.bbError)
                        }
                    }
                } footer: {
                    Text("Your vaults stay safe on the server. Signing in again needs your email, Secret Key and master password.")
                }
                Text("BlackBoxus \(status.version)").font(.footnote).foregroundStyle(Color.bbMuted)
                    .frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
            .listStyle(.insetGrouped)
            .bbScreen()
            .navigationTitle("Settings")
            .task {
                autofillOn = Preview.isOn ? true : await CredentialIdentities.turnedOn()
                newTo = Preview.isOn
                    ? SaveTo(vaults: [SaveTarget(id: "1", name: "Personal"), SaveTarget(id: "2", name: "Family", shared: true)], chosen: "1")
                    : (try? await Api.saveTo()) ?? SaveTo()
            }
            .confirmationDialog("Sign out of this \(Device.name)?", isPresented: $confirmSignOut, titleVisibility: .visible) {
                Button("Sign out", role: .destructive) {
                    Task { do { model.changed(try await Api.signOut()) } catch { store.notify(errorMessage(error)) } }
                }
            } message: {
                Text("Your vaults stay safe on the server. To sign in again you'll need your email, Secret Key and master password.")
            }
            .navigationDestination(for: SettingsRoute.self) { route in
                switch route {
                case .unlocking: unlockingPage
                case .autofill: autofillPage
                case .signIn: signInPage
                case .account: accountPage
                case .data: dataPage
                case .about: aboutPage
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
                case .email:
                    ChangeEmailScreen(email: status.account?.email ?? "", hasRecoveryKey: recoveryOn,
                                      onDone: { path.removeAll() },
                                      onNewRecoveryKey: { path = [.account, .recovery] })
                case .secretKey: NewSecretKeyScreen { kit in path.removeAll(); showKit(kit) }
                case .twoStep: TwoStepScreen { path.removeLast() }
                case .history: SignInHistoryScreen()
                case .addDevice: AddDeviceScreen { path.removeLast() }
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

    /// A row of the Settings list: an icon, what's inside, and how it's set.
    private func area(_ route: SettingsRoute, _ icon: String, _ title: String, _ sub: String, value: String? = nil, warn: Bool = false) -> some View {
        NavigationLink(value: route) {
            HStack(spacing: 14) {
                Image(icon).sized(19).foregroundStyle(Color.bbText)
                    .frame(width: 34, height: 34).background(Color.bbPanel2, in: .circle)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).foregroundStyle(Color.bbText)
                    // At the largest text sizes the name alone, as in
                    // Apple's own Settings.
                    if !typeSize.isAccessibilitySize {
                        Text(sub).font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1)
                    }
                }
                Spacer(minLength: 4)
                if let value { Text(value).foregroundStyle(warn ? Color.bbAccentSoft : Color.bbMuted).lineLimit(1) }
            }
            .padding(.vertical, 2)
        }
    }

    /// One of the pages the Settings list opens.
    private func page<Content: View>(_ title: String, @ViewBuilder _ content: () -> Content) -> some View {
        List { content() }
            .listStyle(.insetGrouped)
            .bbScreen()
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
    }

    private var unlockingPage: some View {
        page("Unlocking") {
            Section {
                if hasFace {
                    Toggle(isOn: Binding(get: { status.hello.enabled }, set: { _ in toggleFaceId() })) {
                        row("Unlock with \(faceName)",
                            !status.hello.available ? "Set up \(faceName) in Settings first"
                                : store.offline && !status.hello.enabled ? "Needs a connection to turn on"
                                : status.hello.enabled ? "Master password still needed every 14 days"
                                : "Uses the \(faceName == "Face ID" ? "face" : "fingerprints") saved on this \(Device.name)")
                    }
                    .disabled(busy || !status.hello.available || (store.offline && !status.hello.enabled))
                }
                Dropdown(name: "Lock after",
                         selection: Binding(get: { store.autoLockMinutes }, set: { setLock($0) }),
                         options: lockChoices,
                         text: { lockLabel($0) + ($0 == 1 ? " (recommended)" : "") },
                         short: { lockLabel($0) },
                         stacked: true) {
                    row("Lock after", "How long BlackBoxus stays open while you're away. Locking erases the keys from memory.")
                }
            } footer: {
                if hasFace {
                    Text("If \(faceName) on this \(Device.name) is reset or changed, \(faceName) unlock turns off until you turn it on again here, so someone who adds their own face or finger can't open your vaults.")
                }
            }
        }
    }

    private var autofillPage: some View {
        page("AutoFill") {
            Section {
                if autofillOn == false {
                    Button {
                        Task { try? await ASSettingsHelper.openCredentialProviderAppSettings() }
                    } label: {
                        row("Turn on AutoFill", "Fill passwords and one-time codes in Safari and apps. Opens Settings, where you choose BlackBoxus.")
                    }
                }
                Toggle(isOn: $suggestions) {
                    row("Suggest logins above the keyboard",
                        "iOS shows a login's site and username there. Its password stays in BlackBoxus until you choose it.")
                }
                .onChange(of: suggestions) { Task { await CredentialIdentities.refresh() } }
                if newTo.all.count > 1 || (newTo.chosen == nil && !newTo.all.isEmpty) {
                    Dropdown(name: "New items go to",
                             selection: Binding(get: { newTo.chosen }, set: { setNewTo($0) }),
                             options: newTo.all.map { Optional($0.id) },
                             text: { id in newTo.target(id)?.name ?? "Choose a vault" },
                             stacked: true) {
                        row("New items go to", "Logins and passkeys you save from Safari and apps. You can choose another vault each time.")
                    }
                }
            } footer: {
                Text(autofillOn == true
                     ? "BlackBoxus fills passwords and one-time codes in Safari and apps, after \(faceName) or your master password."
                     : "Turn it on in Settings › General › AutoFill & Passwords.")
            }
        }
    }

    private var signInPage: some View {
        page("Sign-in & devices") {
            Section {
                link(.twoStep, "Two-step login", "A code from an authenticator app when your account signs in on a new device.", online: true)
                link(.devices, "Signed-in devices", "Where your account is signed in. Sign out any you don't recognise.", online: true)
                link(.addDevice, "Add a device", "Scan the code a new phone or computer shows, so it signs in without your Secret Key.", online: true)
                link(.history, "Sign-in history", "Recent sign-ins, and attempts with a wrong password or code.", online: true)
            }
        }
    }

    private var accountPage: some View {
        page("Account") {
            Section {
                link(.email, "Email address", "The address you sign in with.", online: true)
                link(.password, "Change master password", "The password you type to unlock. Your other devices ask for the new one next time.", online: true)
                link(.kit, "Emergency Kit", "Your email and Secret Key, needed to sign in on a new device. Keep it on paper.")
                link(.secretKey, "New Secret Key", "If your Emergency Kit was lost or seen. Signs out your other devices.", online: true)
                link(.recovery, "Recovery key", "A spare key for choosing a new master password if you forget yours.", value: recoveryOn.map { $0 ? "On" : "Off" }, online: true)
                link(.trusted, "Trusted contact", "Someone who can ask to read your vaults if you can't. You get a waiting period to say no.", value: contactSet.map { $0 ? "Set" : "Not set" }, online: true)
            }
            Section {
                link(.delete, "Delete your account", "After 7 days, unless you sign in again before then.", online: true, danger: true)
            }
        }
    }

    private var dataPage: some View {
        page("Data") {
            Section {
                link(.importer, "Import passwords", "From Bitwarden, 1Password, KeePass, Chrome, a CSV file, or a BlackBoxus export.", online: true)
                link(.exporter, "Export your vaults", "An encrypted backup file, or a CSV to move to another app.")
                link(.links, "Shared links", "Links you made to share an item. Stop any you no longer need.", online: true)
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
            }
        }
    }

    private var aboutPage: some View {
        page("About") {
            Section {
                link(.feedback, "Send feedback", "Tell us what's wrong or what you'd like. Not linked to your account.", online: true)
                Button { open("whats-new") } label: { row("What's new", "What changed in each version, on the BlackBoxus website.") }
                Button { open("privacy") } label: { row("Privacy", "What BlackBoxus stores about you, and why.") }
                Button { open("source") } label: { row("Source code", "BlackBoxus is free software. Read or check every line.") }
            }
            Section {
                // Asked now, rather than waiting for the daily check.
                Button { checkNow() } label: {
                    LabeledContent {
                        if checking { ProgressView() } else if store.offline { Text("Needs a connection") }
                    } label: {
                        row("Check for updates", newer.map { "BlackBoxus \($0) is available. Tap to open the download page." }
                            ?? "You have BlackBoxus \(status.version).")
                    }
                }
                .disabled(checking || store.offline)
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

    /// Asks for a newer version now; a newer one opens the download page.
    private func checkNow() {
        if newer != nil { open("download"); return }
        checking = true
        Task {
            do {
                let version = try await Api.checkForUpdate()
                checkedAt = Date().timeIntervalSince1970
                keptVersion = version ?? ""
                newer = version
                store.notify(version.map { "BlackBoxus \($0) is available." } ?? "You have the latest version.")
            } catch { store.notify(errorMessage(error)) }
            checking = false
        }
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
        guard !busy, !Preview.isOn else { return }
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

    private func setNewTo(_ vault: String?) {
        guard let vault else { return }
        if Preview.isOn { newTo.chosen = vault; return }
        Task {
            do { newTo = try await Api.setSaveTo(vault) } catch { store.notify(errorMessage(error)) }
        }
    }

    private func setLock(_ minutes: Int) {
        // Screenshot mode: the choice changes on screen only.
        if Preview.isOn { store.autoLockMinutes = minutes; return }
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
