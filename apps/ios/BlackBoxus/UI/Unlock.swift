import SwiftUI

/// The locked app (`Unlock.svelte`): Face ID first where it's on, or the
/// master password.
struct UnlockScreen: View {
    let status: AppStatus
    @EnvironmentObject private var model: AppModel
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""
    @State private var usePassword = false
    @State private var forgot = false
    @State private var confirmSignOut = false
    /// Two-step login: the password is held only while the code is asked for.
    @State private var held: String?
    @State private var code = ""
    /// Face ID has asked by itself once; after a cancel it waits for a tap.
    @State private var askedOnce = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Face ID can only ask while the app is on screen: the vaults may lock
    /// while it's in the background, and asking then fails.
    @Environment(\.scenePhase) private var phase
    @FocusState private var focused: Bool

    private var faceReady: Bool { status.hello.available && status.hello.enabled && !status.hello.needsPassword }
    private var faceName: String { status.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }

    var body: some View {
        NavigationStack {
            FlowPage(logo: true, title: "Welcome back", lede: status.account?.email ?? "") {
                if !model.lockNotice.isEmpty {
                    Label(model.lockNotice, image: "info").font(.callout).foregroundStyle(Color.bbAccentSoft)
                }
                if faceReady && !usePassword {
                    // The button is at the bottom, in reach; this shows what it does.
                    Image(status.hello.kind == "touch_id" ? "fingerprint-large" : "face-large")
                        .sized(64).foregroundStyle(Color.bbAccent)
                        .phaseAnimator(busy && !reduceMotion ? [1.0, 0.35] : [1.0]) { face, opacity in
                            face.opacity(opacity)
                        } animation: { _ in .easeInOut(duration: 0.6) }
                        .frame(maxWidth: .infinity).padding(.top, 40)
                        .accessibilityHidden(true)
                } else {
                    if status.hello.needsPassword && status.hello.enabled {
                        Text("It's been 14 days, so type your master password this time. \(faceName) works again after that.")
                            .font(.callout).foregroundStyle(Color.bbSoft)
                    }
                    if held == nil {
                        FlowField(label: "Master password") {
                            SecretField(title: "Master password", text: $password)
                                .focused($focused)
                                .onSubmit(unlockWithPassword)
                        }
                    } else {
                        TwoStepCodeField(code: $code).onSubmit(unlockWithPassword)
                    }
                }
                ErrorText(text: error)
            } footer: {
                if faceReady && !usePassword {
                    MainButton(title: busy ? "Waiting for \(faceName)…" : "Unlock with \(faceName)", busy: busy, enabled: true, action: unlockWithFace)
                    OtherWayButton(title: "Use master password") { usePassword = true; focused = true }
                } else {
                    MainButton(title: busy ? "Unlocking…" : held != nil ? "Confirm code" : "Unlock", busy: busy,
                               enabled: held != nil ? TwoStepCodeField.ready(code) : !password.isEmpty,
                               action: unlockWithPassword)
                    if faceReady {
                        OtherWayButton(title: "Use \(faceName)") { usePassword = false }
                    }
                }
                VStack(spacing: 4) {
                    if status.accounts.count > 1 { AccountsMenu(title: "Switch account", accounts: status.accounts) { error = $0 } }
                    Button("Forgot your master password?") { forgot = true }
                        // Wraps at large text sizes rather than "Forgot your master pass…".
                        .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    Button(confirmSignOut ? "Tap again to sign out" : "Not you? Sign out", role: .destructive) {
                        if confirmSignOut {
                            Task { if let s = try? await Api.signOut() { model.changed(s) } }
                        } else {
                            confirmSignOut = true
                        }
                    }
                }
                .font(.callout)
            }
            .task(id: phase) {
                guard phase == .active, !askedOnce, faceReady, !usePassword, !Preview.isOn else { return }
                askedOnce = true
                // A moment for the screen to appear before the Face ID sheet.
                try? await Task.sleep(for: .milliseconds(400))
                guard phase == .active else { askedOnce = false; return }
                unlockWithFace()
            }
            .navigationDestination(isPresented: $forgot) {
                RecoverLocked(email: status.account?.email ?? "")
            }
        }
    }

    private func unlockWithFace() {
        busy = true
        error = ""
        Task {
            do { finish(try await Api.unlockWithFaceId()); Haptics.done() }
            catch let e as CoreError {
                switch e.code {
                case "hello_cancelled": break
                case "hello_missing":
                    model.faceIdChanged = true
                    usePassword = true
                    error = e.message
                default: error = e.message
                }
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }

    private func unlockWithPassword() {
        guard !busy, held != nil ? TwoStepCodeField.ready(code) : !password.isEmpty else { return }
        busy = true
        error = ""
        let typed = held ?? password
        let typedCode = held != nil ? TwoStepCodeField.clean(code) : nil
        password = ""
        Task {
            do {
                finish(try await Api.unlock(typed, code: typedCode))
                held = nil
            } catch let e as CoreError where e.code == "two_step_needed" && held == nil {
                held = typed
            } catch {
                self.error = errorMessage(error)
                code = ""
            }
            busy = false
        }
    }

    private func finish(_ next: AppStatus) {
        model.lockNotice = ""
        model.status = next
        if !next.locked && model.faceIdChanged {
            model.offerInSignup = false
            model.offerFaceId = next.hello.available && !next.hello.enabled
            if !model.offerFaceId { model.faceIdChanged = false }
        }
    }
}

/// The two-step login code: six digits from an authenticator app, or a
/// ten-letter backup code.
struct TwoStepCodeField: View {
    @Binding var code: String
    @FocusState private var focused: Bool

    static func clean(_ typed: String) -> String {
        String(typed.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.uppercased().prefix(12))
    }
    static func ready(_ typed: String) -> Bool { clean(typed).count >= 6 }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            FlowField(label: "Two-step login code") {
                TextField(String("123456"), text: $code)
                    .font(.body.monospaced())
                    .textContentType(.oneTimeCode)
                    .textInputAutocapitalization(.characters).autocorrectionDisabled()
                    .focused($focused)
            }
            Text("From your authenticator app, or one of your backup codes.")
                .font(.footnote).foregroundStyle(Color.bbMuted)
        }
        .onAppear { focused = true }
    }
}

/// Forgot the master password on a locked iPhone: the recovery key.
private struct RecoverLocked: View {
    let email: String
    @EnvironmentObject private var model: AppModel
    @State private var key = ""
    @State private var password = ""
    @State private var confirm = ""
    @State private var ok = false
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FlowPage(title: "Forgot your master password?",
                 lede: "Your recovery key from the Emergency Kit lets you choose a new master password. Your vaults stay as they are, and other devices are signed out.") {
            FlowField(label: "Recovery key") { SecretField(title: "Recovery key", text: $key, contentType: nil) }
            NewPasswordFields(email: email, label: "New master password", password: $password, confirm: $confirm, ok: $ok)
            ErrorText(text: error)
        } footer: {
            MainButton(title: busy ? "Recovering…" : "Continue and set the new password", busy: busy, enabled: ok && !key.isEmpty) {
                busy = true
                error = ""
                Task {
                    do { model.created(try await Api.recoverAccount(email: email, recoveryKey: key, password: password, confirm: confirm), step: nil) }
                    catch { self.error = errorMessage(error) }
                    busy = false
                }
            }
        }
    }
}

/// Offered once after sign-up or sign-in, or after the enrolled faces
/// changed (`FingerprintOffer.svelte`).
struct FaceIdOffer: View {
    @EnvironmentObject private var model: AppModel
    @State private var busy = false
    @State private var error = ""

    private var faceName: String { model.status?.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }

    var body: some View {
        FlowPage(step: model.offerInSignup ? "Step 4 of 4" : nil,
                 title: model.faceIdChanged ? "Set up \(faceName) unlock again?" : "Unlock with \(faceName)?",
                 lede: model.faceIdChanged
                     ? "\(faceName) on this \(Device.name) changed, so \(faceName) unlock was turned off to keep your vault safe. Turn it back on with a quick check."
                     : "Faster than typing your master password every time. The key stays in this \(Device.name)'s secure chip and never leaves it.") {
            Image(faceName == "Touch ID" ? "fingerprint-large" : "face-large")
                .sized(72).foregroundStyle(Color.bbAccent)
                .frame(maxWidth: .infinity).padding(.vertical, 32)
                .accessibilityHidden(true)
            Text("You'll still type your master password once every 14 days, so you don't forget it.")
                .font(.footnote).foregroundStyle(Color.bbMuted).frame(maxWidth: .infinity)
            ErrorText(text: error)
        } footer: {
            MainButton(title: "Turn on \(faceName) unlock", busy: busy) {
                busy = true
                error = ""
                Task {
                    do { done(try await Api.helloEnable()) }
                    catch let e as CoreError { if e.code != "hello_cancelled" { error = e.message } }
                    catch { self.error = errorMessage(error) }
                    busy = false
                }
            }
            Button("Not now") { done(nil) }.fontWeight(.medium).frame(minHeight: 44).disabled(busy)
        }
    }

    private func done(_ next: AppStatus?) {
        model.offerFaceId = false
        model.faceIdChanged = false
        if let next { model.status = next }
    }
}

/// The Emergency Kit (`Kit.svelte`): the Secret Key, and a new recovery
/// key when there is one, to write down.
struct KitScreen: View {
    let shown: KitShown
    let onDone: () -> Void
    @State private var written = false

    var body: some View {
        let kit = shown.kit
        FlowPage(step: shown.step,
                 title: shown.again ? "Your Emergency Kit" : kit.recoveryKey != nil && shown.step == nil ? "Write down your new recovery key" : "Write down your Secret Key",
                 lede: "You need it with your master password on any new device. Write it on paper rather than taking a screenshot, which could end up in your photo library or iCloud.") {
            VStack(alignment: .leading, spacing: 8) {
                Text("Secret Key · for \(kit.email)").font(.footnote).foregroundStyle(Color.bbMuted)
                Text(kit.secretKey).font(.title3.monospaced()).textSelection(.disabled)
            }
            .padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.bbPanel, in: .rect(cornerRadius: 20))
            if let recovery = kit.recoveryKey {
                VStack(alignment: .leading, spacing: 8) {
                    Text("Recovery key · shown only now").font(.footnote).foregroundStyle(Color.bbMuted)
                    // Shown like the Secret Key, dashes and all, so it reads as one key.
                    Text(recovery).font(.title3.monospaced()).textSelection(.disabled)
                    Text("A second, separate key, also in one piece: write all of it down, in this order. It lets you choose a new master password if you forget yours. Keep it apart from the Secret Key.")
                        .font(.footnote).foregroundStyle(Color.bbMuted)
                }
                .padding(18)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.bbPanel, in: .rect(cornerRadius: 20))
            }
            if !shown.again {
                Toggle("I've written it down and kept it somewhere safe", isOn: $written).tint(.bbAccent)
            }
        } footer: {
            MainButton(title: shown.again ? "Done" : "Continue", enabled: shown.again || written, action: onDone)
        }
        .privacySensitive()
    }
}

/// The accounts on this device, as a menu: choosing another locks the one in
/// use. Only one is ever open, and AutoFill offers only its logins.
struct AccountsMenu: View {
    let title: String
    let accounts: [AccountChoice]
    let onError: (String) -> Void
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Menu(title) {
            ForEach(accounts) { account in
                Button {
                    guard !account.active else { return }
                    run { try await Api.switchAccount(account.id) }
                } label: {
                    if account.active { Label(account.email, image: "check") } else { Text(account.email) }
                }
            }
            if accounts.count < 5, accounts.contains(where: \.active) {
                Divider()
                Button("Add another account") { run { try await Api.addAccount() } }
            }
        }
    }

    private func run(_ work: @escaping () async throws -> AppStatus) {
        Task {
            do { model.changed(try await work()) } catch { onError(errorMessage(error)) }
        }
    }
}
