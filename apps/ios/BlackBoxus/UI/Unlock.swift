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
    @FocusState private var focused: Bool

    private var faceReady: Bool { status.hello.available && status.hello.enabled && !status.hello.needsPassword }
    private var faceName: String { status.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }

    var body: some View {
        NavigationStack {
            FlowPage(title: "Welcome back", lede: status.account?.email ?? "") {
                if !model.lockNotice.isEmpty {
                    Label(model.lockNotice, systemImage: "info.circle").font(.callout).foregroundStyle(Color.bbAccentSoft)
                }
                if faceReady && !usePassword {
                    Button(action: unlockWithFace) {
                        VStack(spacing: 14) {
                            Image(systemName: status.hello.kind == "touch_id" ? "touchid" : "faceid")
                                .font(.system(size: 56, weight: .light))
                            Text("Unlock with \(faceName)").font(.headline)
                        }
                        .frame(maxWidth: .infinity, minHeight: 150)
                    }
                    .buttonStyle(.glass)
                    .buttonBorderShape(.roundedRectangle(radius: 28))
                    .frame(maxWidth: 340)
                    .frame(maxWidth: .infinity)
                    .disabled(busy)
                } else {
                    if status.hello.needsPassword && status.hello.enabled {
                        Text("It's been 14 days, so type your master password this time. \(faceName) works again after that.")
                            .font(.callout).foregroundStyle(Color.bbSoft)
                    }
                    FlowField(label: "Master password") {
                        SecretField(title: "Master password", text: $password)
                            .focused($focused)
                            .onSubmit(unlockWithPassword)
                    }
                }
                ErrorText(text: error)
            } footer: {
                if faceReady && !usePassword {
                    Button("Use master password") { usePassword = true; focused = true }
                } else {
                    MainButton(title: busy ? "Unlocking…" : "Unlock", busy: busy, enabled: !password.isEmpty, action: unlockWithPassword)
                    if faceReady { Button("Use \(faceName)") { usePassword = false } }
                }
                HStack {
                    Button("Forgot your master password?") { forgot = true }
                    Spacer()
                    Button(confirmSignOut ? "Tap again to sign out" : "Not you? Sign out", role: .destructive) {
                        if confirmSignOut {
                            Task { if let s = try? await Api.signOut() { model.changed(s) } }
                        } else {
                            confirmSignOut = true
                        }
                    }
                }
                .font(.footnote)
            }
            .navigationDestination(isPresented: $forgot) {
                RecoverLocked(email: status.account?.email ?? "")
            }
        }
        .task {
            if faceReady && !Preview.isOn { unlockWithFace() }
        }
    }

    private func unlockWithFace() {
        busy = true
        error = ""
        Task {
            do { finish(try await Api.unlockWithFaceId()) }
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
        guard !password.isEmpty, !busy else { return }
        busy = true
        error = ""
        let typed = password
        password = ""
        Task {
            do { finish(try await Api.unlock(typed)) } catch { self.error = errorMessage(error) }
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
            Image(systemName: faceName == "Touch ID" ? "touchid" : "faceid")
                .font(.system(size: 64, weight: .light)).foregroundStyle(Color.bbAccent)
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
            Button("Not now") { done(nil) }.disabled(busy)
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
                    Text(recovery.split(separator: "-").joined(separator: " ")).font(.body.monospaced())
                    Text("A second, separate key: it lets you choose a new master password if you forget yours. Keep it apart from the Secret Key.")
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
