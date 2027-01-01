import CoreImage.CIFilterBuiltins
import SwiftUI

/// Settings › Account › Email address. The other devices are signed out
/// and sign in again with the new address.
struct ChangeEmailScreen: View {
    let email: String
    let hasRecoveryKey: Bool?
    let onDone: () -> Void
    let onNewRecoveryKey: () -> Void
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var store: VaultStore
    @State private var next = ""
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""
    /// Changed, and there was a recovery key: offer a new one.
    @State private var recoveryGone = false

    var body: some View {
        if recoveryGone {
            FormPage(title: "Make a new recovery key",
                     lede: "Your old recovery key stopped working, because it was tied to your old email address.",
                     button: "Make a new recovery key", action: onNewRecoveryKey) {
                Section {
                    Label("Without one, a forgotten master password can't be undone. Make a new one now and keep it with your Emergency Kit.", image: "alert")
                        .foregroundStyle(Color.bbAccentSoft)
                    Button("Not now", action: onDone)
                }
                .listRowBackground(Color.bbPanel)
            }
        } else {
            FormPage(title: "Email address",
                     lede: "You sign in with \(email) now. Your other devices are signed out and sign in again with the new address. Your master password and Secret Key stay the same.",
                     button: busy ? "Changing…" : "Change email address",
                     busy: busy, enabled: !password.isEmpty && !next.trimmingCharacters(in: .whitespaces).isEmpty) {
                change()
            } content: {
                if hasRecoveryKey == true {
                    Section {
                        Label("Your recovery key is tied to your email address, so it stops working. You can make a new one straight after.", image: "alert")
                            .foregroundStyle(Color.bbAccentSoft)
                    }
                    .listRowBackground(Color.bbPanel)
                }
                Section {
                    TextField("New email address", text: $next, prompt: Text("you@example.com"))
                        .textContentType(.emailAddress).keyboardType(.emailAddress)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                    SecretField(title: "Master password", text: $password)
                }
                .listRowBackground(Color.bbPanel)
                ErrorText(text: error).listRowBackground(Color.clear)
            }
        }
    }

    private func change() {
        guard !busy else { return }
        busy = true
        error = ""
        let (p, n) = (password, next.trimmingCharacters(in: .whitespaces))
        password = ""
        Task {
            do {
                let had = try await Api.changeEmail(password: p, email: n)
                let status = try await Api.status()
                model.changed(status)
                store.notify("Your email address is now \(status.account?.email ?? n). Use it to sign in on your other devices.", seconds: 6)
                if had { recoveryGone = true } else { onDone() }
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Settings › Account › New Secret Key: for a lost or seen Emergency Kit.
/// The old kit stops working; the new one is shown next.
struct NewSecretKeyScreen: View {
    let onKit: (KitView) -> Void
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "New Secret Key",
                 lede: "If your Emergency Kit was lost, or someone may have seen it, replace the Secret Key so the old kit is useless.",
                 button: busy ? "Replacing…" : "Replace my Secret Key", busy: busy, enabled: !password.isEmpty, destructive: true) {
            busy = true
            error = ""
            let typed = password
            password = ""
            Task {
                do { onKit(try await Api.newSecretKey(typed)) } catch { self.error = errorMessage(error) }
                busy = false
            }
        } content: {
            Section {
                Label("Your other devices are signed out and need to be added again, with the new Emergency Kit. Your master password, vaults and recovery key stay the same.", image: "alert")
                    .foregroundStyle(Color.bbAccentSoft)
            }
            .listRowBackground(Color.bbPanel)
            Section { SecretField(title: "Master password", text: $password) }.listRowBackground(Color.bbPanel)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}

/// Settings › Sign-in & devices › Two-step login: a code from an
/// authenticator app when the account signs in on a new device.
struct TwoStepScreen: View {
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var status: TwoStepStatus?
    @State private var setup: TwoStepSetup?
    @State private var codes: [String]?
    /// "off", "codes" or "key": the master password is asked first.
    @State private var confirming: String?
    /// The security key being removed.
    @State private var removing: SecurityKey?
    @State private var code = ""
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        Group {
            if let codes {
                FormPage(title: "Backup codes",
                         lede: "Each one signs you in once, if you can't use your authenticator app. Write them down and keep them with your Emergency Kit.",
                         button: "I've saved them") { onDone() } content: {
                    Section {
                        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], alignment: .leading, spacing: 10) {
                            ForEach(codes, id: \.self) { Text($0).font(.body.monospaced()).textSelection(.enabled) }
                        }
                        .padding(.vertical, 6)
                    } footer: {
                        Text("They won't be shown again. New ones can be made here, which replaces these.")
                    }
                    .listRowBackground(Color.bbPanel)
                }
            } else if let setup {
                FormPage(title: "Turn on two-step login",
                         lede: "Scan this with your authenticator app (Google Authenticator, Microsoft Authenticator, 2FAS…) on another device, or type the key into it. Then enter the six-digit code it shows.",
                         button: busy ? "Turning on…" : "Turn on", busy: busy, enabled: code.count >= 6 && !password.isEmpty) {
                    let (c, p) = (code, password)
                    run {
                        codes = try await Api.twoStepTurnOn(password: p, code: c)
                        status = TwoStepStatus(enabled: true, backupCodesLeft: codes?.count ?? 0)
                        password = ""
                        code = ""
                    }
                } content: {
                    Section {
                        QRCodeImage(text: setup.link)
                            .frame(width: 220, height: 220).frame(maxWidth: .infinity)
                            .accessibilityLabel("Code for your authenticator app")
                        Text(stride(from: 0, to: setup.secret.count, by: 4).map { i -> String in
                            let start = setup.secret.index(setup.secret.startIndex, offsetBy: i)
                            let end = setup.secret.index(start, offsetBy: min(4, setup.secret.count - i))
                            return String(setup.secret[start..<end])
                        }.joined(separator: " "))
                        .font(.body.monospaced()).textSelection(.enabled)
                    } footer: {
                        Text("An authenticator on this same \(Device.name) protects less: whoever has it has both. Another device is better.")
                    }
                    .listRowBackground(Color.bbPanel)
                    Section {
                        TextField("Code", text: $code, prompt: Text("123456"))
                            .keyboardType(.numberPad).textContentType(.oneTimeCode).font(.body.monospaced())
                            .onChange(of: code) { _, now in
                                let digits = String(now.filter(\.isNumber).prefix(6))
                                if digits != now { code = digits }
                            }
                        SecretField(title: "Master password", text: $password)
                    }
                    .listRowBackground(Color.bbPanel)
                    ErrorText(text: error).listRowBackground(Color.clear)
                }
            } else if let action = confirming {
                let words = Self.words(action)
                FormPage(title: words.title, lede: words.lede,
                         button: busy ? "Working…" : words.button,
                         busy: busy, enabled: !password.isEmpty, destructive: action != "codes") {
                    let p = password
                    run {
                        if action == "off" {
                            try await Api.twoStepTurnOff(p)
                            status = TwoStepStatus(enabled: false, backupCodesLeft: 0)
                            store.notify("Two-step login is off.")
                        } else if action == "key", let key = removing {
                            try await Api.securityKeyRemove(password: p, id: key.id)
                            status = try await Api.twoStepStatus()
                            store.notify("Security key removed.")
                        } else {
                            codes = try await Api.twoStepNewCodes(p)
                        }
                        password = ""
                        confirming = nil
                    }
                } content: {
                    Section { SecretField(title: "Master password", text: $password) }.listRowBackground(Color.bbPanel)
                    ErrorText(text: error).listRowBackground(Color.clear)
                }
            } else {
                List {
                    Section {
                        Text("Asks for a code from an authenticator app when your account signs in on a new device, as well as your master password and Secret Key. Devices you use are asked again every 30 days.")
                            .foregroundStyle(Color.bbSoft)
                    }
                    .listRowBackground(Color.clear)
                    if let status {
                        if status.enabled {
                            Section {
                                Label("On. \(status.backupCodesLeft) backup code\(status.backupCodesLeft == 1 ? "" : "s") left.", image: "circle-check")
                                Button("New backup codes") { confirming = "codes" }.disabled(busy)
                                Button("Turn off", role: .destructive) { confirming = "off" }.disabled(busy)
                            }
                            .listRowBackground(Color.bbPanel)
                            Section {
                                ForEach(Array(status.keys.enumerated()), id: \.element.id) { i, key in
                                    HStack {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text("Security key \(i + 1)")
                                            Text("Added \(Dates.dayTime(key.addedMs))").font(.footnote).foregroundStyle(Color.bbMuted)
                                        }
                                        Spacer()
                                        Button("Remove") { removing = key; confirming = "key" }
                                            .buttonStyle(.borderless).disabled(busy)
                                            .accessibilityLabel("Remove security key \(i + 1)")
                                    }
                                }
                            } footer: {
                                Text("Security keys are added in BlackBoxus on Android or a computer, and sign you in there. On this \(Device.name), use the code from your authenticator app or a backup code.")
                            }
                            .listRowBackground(Color.bbPanel)
                        } else {
                            Text("If you lose your authenticator and your backup codes, your recovery key still gets you in, and turns two-step login off.")
                                .font(.footnote).foregroundStyle(Color.bbMuted)
                                .listRowBackground(Color.clear)
                        }
                    } else if error.isEmpty {
                        ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear)
                    }
                    ErrorText(text: error).listRowBackground(Color.clear)
                }
                .listStyle(.insetGrouped)
                .bbScreen()
                .navigationTitle("Two-step login")
                .navigationBarTitleDisplayMode(.inline)
                // Turning it on is the page's main action, at the bottom like
                // the other forms' buttons.
                .safeAreaBar(edge: .bottom) {
                    if status?.enabled == false {
                        MainButton(title: busy ? "Preparing…" : "Turn on two-step login", busy: busy) {
                            run { setup = try await Api.twoStepSetup() }
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 10)
                    }
                }
            }
        }
        .task {
            if Preview.isOn { status = TwoStepStatus(enabled: false); return }
            do { status = try await Api.twoStepStatus() } catch { self.error = errorMessage(error) }
        }
    }

    private static func words(_ action: String) -> (title: String, lede: String, button: String) {
        switch action {
        case "off": ("Turn off two-step login", "New devices will need only your master password and Secret Key again.", "Turn off")
        case "key": ("Remove security key", "It no longer signs you in. Your authenticator app and backup codes still do.", "Remove")
        default: ("New backup codes", "Your old backup codes stop working.", "Make new codes")
        }
    }

    private func run(_ work: @escaping () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = ""
        Task {
            do { try await work() } catch let e as CoreError {
                self.error = e.message
                if e.code == "wrong_code" { code = "" }
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Settings › Sign-in & devices › Sign-in history: recent sign-ins and
/// attempts with a wrong password or code.
struct SignInHistoryScreen: View {
    @State private var entries: [SignInEntry]?
    @State private var error = ""

    private func failed(_ e: SignInEntry) -> Bool { e.outcome == "wrong_password" || e.outcome == "wrong_code" }

    private func what(_ e: SignInEntry) -> String {
        switch e.outcome {
        case "new_device": "Signed in on a new device"
        case "wrong_password": "Wrong master password"
        case "wrong_code": "Wrong two-step code"
        default: "Signed in"
        }
    }

    var body: some View {
        List {
            Section {
                Text("The last 90 days: where your account signed in, and attempts with a wrong password or code. Unlocking with your master password counts as signing in.")
                    .foregroundStyle(Color.bbSoft)
            }
            .listRowBackground(Color.clear)
            if let entries {
                if entries.isEmpty {
                    Text("Nothing yet.").foregroundStyle(Color.bbMuted).listRowBackground(Color.clear)
                } else {
                    Section {
                        ForEach(Array(entries.enumerated()), id: \.offset) { _, e in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(what(e))
                                .foregroundStyle(failed(e) ? Color.bbError : Color.bbText)
                                Text("\(e.device.isEmpty ? "Unknown device" : e.device) · \(Dates.dayTime(e.atMs))")
                                    .font(.footnote).foregroundStyle(Color.bbMuted)
                            }
                            .padding(.vertical, 2)
                        }
                    } footer: {
                        if entries.contains(where: failed) {
                            Text("Attempts you don't recognise mean someone may know your email. They still need your Secret Key, but a stronger master password and two-step login keep them out.")
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                }
            } else if error.isEmpty {
                ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .listStyle(.insetGrouped)
        .bbScreen()
        .navigationTitle("Sign-in history")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            if Preview.isOn { entries = []; return }
            do { entries = try await Api.signInHistory() } catch { self.error = errorMessage(error) }
        }
    }
}

/// A QR code for `text`, drawn crisp at any size.
struct QRCodeImage: View {
    let text: String

    var body: some View {
        if let image = Self.make(text) {
            Image(uiImage: image).interpolation(.none).resizable().scaledToFit()
                .padding(12).background(Color.white, in: .rect(cornerRadius: 16))
        }
    }

    static func make(_ text: String) -> UIImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage,
              let cg = CIContext().createCGImage(output, from: output.extent) else { return nil }
        return UIImage(cgImage: cg)
    }
}
