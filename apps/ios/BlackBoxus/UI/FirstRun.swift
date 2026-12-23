import SwiftUI

/// Sign-up and sign-in (`FirstRun.svelte`), as a navigation stack.
struct FirstRun: View {
    @EnvironmentObject private var model: AppModel
    @State private var path: [Step] = Preview.firstRunPath

    enum Step: Hashable { case email, password(String), signIn, phone, forgot, recover }

    var body: some View {
        NavigationStack(path: $path) {
            Welcome(path: $path)
                .navigationDestination(for: Step.self) { step in
                    switch step {
                    case .email: EmailStep(path: $path)
                    case .password(let email): PasswordStep(email: email)
                    case .signIn: SignInStep(path: $path)
                    case .phone: PhoneSignInStep()
                    case .forgot: ForgotStep(path: $path)
                    case .recover: RecoverStep()
                    }
                }
        }
    }
}

/// One line of the welcome screen's promises.
private struct Fact: View {
    let icon: String
    let text: String
    var body: some View {
        HStack(spacing: 12) {
            Image(icon).sized(20).foregroundStyle(Color.bbAccent).accessibilityHidden(true)
            Text(text).foregroundStyle(Color.bbSoft).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// The solid ground under a page's bottom buttons, fading in at the top,
/// so scrolled text never shows through them.
struct FooterBackground: View {
    var body: some View {
        VStack(spacing: 0) {
            LinearGradient(colors: [Color.bbBackground.opacity(0), Color.bbBackground], startPoint: .top, endPoint: .bottom)
                .frame(height: 16)
            Color.bbBackground
        }
        .padding(.top, -16)
        .ignoresSafeArea(edges: .bottom)
    }
}

/// A flow page: big title, words, fields; buttons at the bottom.
struct FlowPage<Content: View, Footer: View>: View {
    var step: String?
    var logo = false
    let title: String
    let lede: String
    @ViewBuilder var content: Content
    @ViewBuilder var footer: Footer

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if logo { Logo(size: 72).padding(.bottom, 4) }
                if let step { Text(step).font(.subheadline.weight(.medium)).foregroundStyle(Color.bbAccent) }
                Text(title).font(.largeTitle.weight(.light))
                Text(lede).foregroundStyle(Color.bbSoft)
                content
            }
            .frame(maxWidth: 560, alignment: .leading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .safeAreaBar(edge: .bottom) {
            VStack(spacing: 12) { footer }
                .frame(maxWidth: 560)
                .padding(.horizontal, 24)
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity)
                .background { FooterBackground() }
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Color.bbBackground.ignoresSafeArea())
    }
}

/// A field on a flow page: a label above a rounded field.
struct FlowField<Field: View>: View {
    let label: String
    @ViewBuilder var field: Field
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(label).font(.subheadline).foregroundStyle(Color.bbMuted)
            field
                .padding(.horizontal, 16)
                .frame(minHeight: 56)
                .background(Color.bbPanel, in: .rect(cornerRadius: 16))
                .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.bbLine))
        }
    }
}

/// The main button of a flow: orange glass.
struct MainButton: View {
    let title: String
    var busy = false
    var enabled = true
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            Group {
                if busy { ProgressView() } else { Text(title).fontWeight(.semibold) }
            }
            .frame(maxWidth: .infinity, minHeight: 34)
        }
        .buttonStyle(.glassProminent)
        .controlSize(.large)
        .disabled(!enabled || busy)
    }
}

/// The other way to do the same thing, under a main button: as wide and
/// tall, in grey glass, with bright text so it doesn't look switched off.
struct OtherWayButton: View {
    let title: String
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            Text(title).fontWeight(.semibold).foregroundStyle(Color.bbText)
                .frame(maxWidth: .infinity, minHeight: 34)
        }
        .buttonStyle(.glass)
        .controlSize(.large)
    }
}

private struct Welcome: View {
    @Binding var path: [FirstRun.Step]
    @EnvironmentObject private var model: AppModel

    var body: some View {
        ViewThatFits(in: .vertical) {
            VStack(alignment: .leading, spacing: 0) {
                Spacer(minLength: 24)
                words
                Spacer(minLength: 24)
            }
            .padding(.horizontal, 24)
            ScrollView { words.padding(24) }
        }
        .frame(maxWidth: 560, alignment: .leading)
        .frame(maxWidth: .infinity)
        .safeAreaBar(edge: .bottom) {
            VStack(spacing: 12) {
                MainButton(title: "Create an account") { path.append(.email) }
                Button("I already have one") { path.append(.signIn) }
                    .fontWeight(.medium).frame(minHeight: 44)
                if let accounts = model.status?.accounts, !accounts.isEmpty {
                    AccountsMenu(title: "Back to my other account\(accounts.count == 1 ? "" : "s")", accounts: accounts) { model.lockNotice = $0 }
                        .frame(minHeight: 44)
                }
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 24)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity)
            .background { FooterBackground() }
        }
        .background(Color.bbBackground.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 20) {
            Logo(size: 64)
            Text("Your passwords, \(Text("sealed.").foregroundStyle(Color.bbAccent))")
                .font(.system(size: 40, weight: .light))
            Text("Everything is encrypted on this \(Device.name) before it goes anywhere. Not even we can read it.")
                .foregroundStyle(Color.bbSoft)
            VStack(alignment: .leading, spacing: 14) {
                Fact(icon: "lock", text: "Only you hold the keys")
                Fact(icon: "shield", text: "Catches a server that lies")
                Fact(icon: "api", text: "Free and open source")
            }
            if !model.lockNotice.isEmpty {
                Text(model.lockNotice).font(.callout).foregroundStyle(Color.bbAccentSoft)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct EmailStep: View {
    @Binding var path: [FirstRun.Step]
    @EnvironmentObject private var model: AppModel
    @State private var email = ""
    private var valid: Bool { email.contains("@") && email.contains(".") && !email.hasSuffix(".") }
    /// Sign-up found this address already has an account.
    private var taken: Bool { model.takenEmail != nil && model.takenEmail == email.trimmingCharacters(in: .whitespaces) }
    @State private var checking = false

    /// Continue: a taken address is said here, before a password is chosen.
    /// Offline or past the server's limit, sign-up carries on and creating
    /// the account still catches it.
    private func next() {
        let address = email.trimmingCharacters(in: .whitespaces)
        guard valid, !taken, !checking else { return }
        checking = true
        Task {
            let free = try? await Api.emailAvailable(address)
            checking = false
            if free == false {
                model.takenEmail = address
            } else if email.trimmingCharacters(in: .whitespaces) == address {
                path.append(.password(address))
            }
        }
    }

    var body: some View {
        FlowPage(step: "Step 1 of 4", title: "What's your email?",
                 lede: "It finds your account when you sign in. It's the only thing our server can read.") {
            FlowField(label: "Email") {
                TextField(String("you@example.com"), text: $email)
                    .textContentType(.emailAddress).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                    .onSubmit { next() }
            }
            if taken {
                ErrorText(text: "There's already an account with this email. Use another address, or sign in to it.")
                Button("Sign in instead") {
                    model.takenEmail = nil
                    path = [.signIn]
                }
                .frame(maxWidth: .infinity)
            }
        } footer: {
            MainButton(title: checking ? "Checking…" : "Continue", enabled: valid && !taken && !checking) { next() }
            Text("Next: your master password, then your Emergency Kit").font(.footnote).foregroundStyle(Color.bbMuted)
        }
    }
}

/// A new master password typed twice, rated as it's typed.
struct NewPasswordFields: View {
    let email: String
    var label = "Master password"
    @Binding var password: String
    @Binding var confirm: String
    @Binding var ok: Bool
    @State private var rating: Rating?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            FlowField(label: label) { SecretField(title: label, text: $password, contentType: .newPassword) }
            if let rating { StrengthMeter(score: rating.score, label: rating.label) }
            if let hint = rating?.hint, !password.isEmpty { Text(hint).font(.footnote).foregroundStyle(Color.bbMuted) }
            FlowField(label: "Type it again") { SecretField(title: "Type it again", text: $confirm, contentType: .newPassword) }
            if !confirm.isEmpty && confirm != password {
                Text("The two passwords don't match yet.").font(.footnote).foregroundStyle(Color.bbError)
            }
        }
        .task(id: password) {
            guard !password.isEmpty else { rating = nil; ok = false; return }
            try? await Task.sleep(for: .milliseconds(150))
            rating = try? await Api.ratePassword(password, email: email)
            ok = (rating?.acceptable ?? false) && password == confirm
        }
        .onChange(of: confirm) { ok = (rating?.acceptable ?? false) && password == confirm }
    }
}

private struct PasswordStep: View {
    let email: String
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var password = ""
    @State private var confirm = ""
    @State private var ok = false
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FlowPage(step: "Step 2 of 4", title: "Choose a master password",
                 lede: "Long beats clever. Nobody, including us, can reset it for you.") {
            NewPasswordFields(email: email, password: $password, confirm: $confirm, ok: $ok)
            Text("Tip: four or five random words are easy to remember and hard to guess.")
                .font(.footnote).foregroundStyle(Color.bbMuted)
            ErrorText(text: error)
        } footer: {
            MainButton(title: busy ? "Creating your account…" : "Create account", busy: busy, enabled: ok) {
                busy = true
                error = ""
                Task {
                    do { model.created(try await Api.createAccount(email: email, password: password, confirm: confirm), step: "Step 3 of 4") }
                    catch let e as CoreError where e.code == "email_taken" {
                        // Shown with the email, where it can be changed or
                        // used to sign in; the password chosen for it is dropped.
                        password = ""
                        confirm = ""
                        model.takenEmail = email
                        dismiss()
                    }
                    catch { self.error = errorMessage(error) }
                    busy = false
                }
            }
        }
    }
}

private struct SignInStep: View {
    @Binding var path: [FirstRun.Step]
    @EnvironmentObject private var model: AppModel
    @State private var email = ""
    @State private var secretKey = ""
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""
    /// Two-step login: the password is held only while the code is asked for.
    @State private var held: String?
    @State private var code = ""

    var body: some View {
        FlowPage(title: "Sign in on this \(Device.name)",
                 lede: "You'll need your Emergency Kit. The Secret Key in it is typed only once on this \(Device.name).") {
            FlowField(label: "Email") {
                TextField(String("you@example.com"), text: $email)
                    .textContentType(.username).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            if held == nil {
                FlowField(label: "Secret Key, from your Emergency Kit") {
                    TextField("A3K7-QH2M-…", text: $secretKey)
                        .font(.body.monospaced()).textInputAutocapitalization(.characters).autocorrectionDisabled()
                }
                FlowField(label: "Master password") { SecretField(title: "Master password", text: $password) }
            } else {
                TwoStepCodeField(code: $code)
            }
            ErrorText(text: error)
        } footer: {
            MainButton(title: busy ? "Signing in…" : held != nil ? "Confirm code" : "Sign in", busy: busy,
                       enabled: held != nil ? TwoStepCodeField.ready(code)
                                            : !email.isEmpty && !secretKey.isEmpty && !password.isEmpty) {
                busy = true
                error = ""
                let typed = held ?? password
                let typedCode = held != nil ? TwoStepCodeField.clean(code) : nil
                password = ""
                Task {
                    do {
                        model.signedIn(try await Api.signIn(email: email, secretKey: secretKey, password: typed, code: typedCode))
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
            if held == nil {
                Button("Use a signed-in phone instead") { path.append(.phone) }.font(.callout)
            }
            Button("Forgot your master password?") { path.append(.forgot) }.font(.callout)
        }
    }
}

/// Signing in by approving this device from a signed-in phone (spec
/// section 10.3): the phone scans the code shown here and sends the
/// account's email and Secret Key, encrypted for this code. The master
/// password is typed here and never sent.
private struct PhoneSignInStep: View {
    @EnvironmentObject private var model: AppModel
    @State private var code: String?
    @State private var until = Date()
    @State private var expired = false
    @State private var email: String?
    @State private var password = ""
    @State private var held: String?
    @State private var twoStep = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FlowPage(title: email == nil ? "Scan this with your phone" : "Approved",
                 lede: email.map { "Type the master password for \($0) to finish signing in on this \(Device.name)." }
                     ?? "On your phone, open BlackBoxus › Settings › Sign-in & devices › Add a device and point the camera here. It sends your email and Secret Key, so you won't need to type them. Your master password is never sent.") {
            if email == nil {
                if let code {
                    QRCodeImage(text: code)
                        .frame(width: 240, height: 240).frame(maxWidth: .infinity)
                        .accessibilityLabel("Code for adding this \(Device.name)")
                    TimelineView(.periodic(from: .now, by: 1)) { context in
                        let left = max(0, Int(until.timeIntervalSince(context.date)))
                        Text(left > 0 ? "Waiting for approval · \(left / 60):\(String(format: "%02d", left % 60)) left" : "Waiting for approval…")
                            .font(.footnote).foregroundStyle(Color.bbMuted).frame(maxWidth: .infinity)
                    }
                } else if expired {
                    Text("That code ran out after five minutes.").foregroundStyle(Color.bbMuted)
                } else if error.isEmpty {
                    ProgressView().frame(maxWidth: .infinity)
                }
            } else if held == nil {
                FlowField(label: "Master password") { SecretField(title: "Master password", text: $password) }
            } else {
                TwoStepCodeField(code: $twoStep)
            }
            ErrorText(text: error)
        } footer: {
            if email != nil {
                MainButton(title: busy ? "Signing in…" : held != nil ? "Confirm code" : "Sign in", busy: busy,
                           enabled: held != nil ? TwoStepCodeField.ready(twoStep) : !password.isEmpty) { signIn() }
            } else if expired {
                MainButton(title: "Show a new code") { Task { await show() } }
            }
        }
        .task { await show() }
        .onDisappear { Task { try? await Api.deviceCodeCancel() } }
    }

    private func show() async {
        expired = false
        error = ""
        code = nil
        do {
            let shown = try await Api.deviceCode()
            until = Date().addingTimeInterval(Double(shown.seconds))
            code = shown.code
        } catch { self.error = errorMessage(error); return }
        // Asked every few seconds until the phone approves or it runs out.
        while !Task.isCancelled && email == nil && !expired {
            try? await Task.sleep(for: .seconds(3))
            guard let progress = try? await Api.deviceCodeCheck() else { continue }
            switch progress.status {
            case "ready": email = progress.email
            case "expired": expired = true; code = nil
            default: break
            }
        }
    }

    private func signIn() {
        busy = true
        error = ""
        let typed = held ?? password
        let typedCode = held != nil ? TwoStepCodeField.clean(twoStep) : nil
        password = ""
        Task {
            do {
                model.signedIn(try await Api.deviceCodeSignIn(password: typed, code: typedCode))
                held = nil
            } catch let e as CoreError where e.code == "two_step_needed" && held == nil {
                held = typed
            } catch {
                self.error = errorMessage(error)
                twoStep = ""
            }
            busy = false
        }
    }
}

private struct ForgotStep: View {
    @Binding var path: [FirstRun.Step]
    var body: some View {
        FlowPage(title: "Forgot your master password?",
                 lede: "Nobody can reset it for you, but there are two ways back in if you set them up.") {
            VStack(spacing: 0) {
                Button { path.append(.recover) } label: {
                    HStack {
                        VStack(alignment: .leading) {
                            Text("Use my recovery key").foregroundStyle(Color.bbText)
                            Text("Works straight away").font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                        Spacer()
                        Image("next").foregroundStyle(Color.bbMuted)
                    }
                    .padding(16)
                }
                Divider()
                VStack(alignment: .leading, spacing: 4) {
                    Text("Ask my trusted contact")
                    Text("They can read your vaults after the waiting period you chose. Ask them to open BlackBoxus, go to Settings › Account › Trusted contact and ask for access.")
                        .font(.footnote).foregroundStyle(Color.bbMuted)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
            }
            .background(Color.bbPanel, in: .rect(cornerRadius: 20))
        } footer: { EmptyView() }
    }
}

private struct RecoverStep: View {
    @EnvironmentObject private var model: AppModel
    @State private var email = ""
    @State private var key = ""
    @State private var password = ""
    @State private var confirm = ""
    @State private var ok = false
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FlowPage(title: "Choose a new master password",
                 lede: "Your vaults stay as they are. Other devices are signed out, and you'll get a new recovery key.") {
            FlowField(label: "Email") {
                TextField(String("you@example.com"), text: $email)
                    .textContentType(.username).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            FlowField(label: "Recovery key") { SecretField(title: "Recovery key", text: $key, contentType: nil) }
            NewPasswordFields(email: email, label: "New master password", password: $password, confirm: $confirm, ok: $ok)
            ErrorText(text: error)
        } footer: {
            MainButton(title: busy ? "Recovering…" : "Set the new password", busy: busy, enabled: ok && !key.isEmpty && !email.isEmpty) {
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
