import SwiftUI

/// Sign-up and sign-in (`FirstRun.svelte`), as a navigation stack.
struct FirstRun: View {
    @EnvironmentObject private var model: AppModel
    @State private var path: [Step] = Preview.firstRunPath

    enum Step: Hashable { case email, password(String), signIn, forgot, recover }

    var body: some View {
        NavigationStack(path: $path) {
            Welcome(path: $path)
                .navigationDestination(for: Step.self) { step in
                    switch step {
                    case .email: EmailStep(path: $path)
                    case .password(let email): PasswordStep(email: email)
                    case .signIn: SignInStep(path: $path)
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
            Text(text).foregroundStyle(Color.bbSoft)
        }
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

private struct Welcome: View {
    @Binding var path: [FirstRun.Step]
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Spacer()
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
            Spacer()
            MainButton(title: "Create an account") { path.append(.email) }
            Button("I already have one") { path.append(.signIn) }
                .buttonStyle(.glass).controlSize(.large).frame(maxWidth: .infinity)
        }
        .padding(24)
        .frame(maxWidth: 560)
        .frame(maxWidth: .infinity)
        .background(Color.bbBackground.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
    }
}

private struct EmailStep: View {
    @Binding var path: [FirstRun.Step]
    @State private var email = ""
    private var valid: Bool { email.contains("@") && email.contains(".") && !email.hasSuffix(".") }

    var body: some View {
        FlowPage(step: "Step 1 of 4", title: "What's your email?",
                 lede: "It finds your account when you sign in. It's the only thing our server can read.") {
            FlowField(label: "Email") {
                TextField(String("you@example.com"), text: $email)
                    .textContentType(.emailAddress).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                    .onSubmit { if valid { path.append(.password(email)) } }
            }
        } footer: {
            MainButton(title: "Continue", enabled: valid) { path.append(.password(email.trimmingCharacters(in: .whitespaces))) }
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

    var body: some View {
        FlowPage(title: "Sign in on this \(Device.name)",
                 lede: "You'll need your Emergency Kit. The Secret Key in it is typed only once on this \(Device.name).") {
            FlowField(label: "Email") {
                TextField(String("you@example.com"), text: $email)
                    .textContentType(.username).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            FlowField(label: "Secret Key, from your Emergency Kit") {
                TextField("A3K7-QH2M-…", text: $secretKey)
                    .font(.body.monospaced()).textInputAutocapitalization(.characters).autocorrectionDisabled()
            }
            FlowField(label: "Master password") { SecretField(title: "Master password", text: $password) }
            ErrorText(text: error)
        } footer: {
            MainButton(title: busy ? "Signing in…" : "Sign in", busy: busy,
                       enabled: !email.isEmpty && !secretKey.isEmpty && !password.isEmpty) {
                busy = true
                error = ""
                let typed = password
                password = ""
                Task {
                    do { model.signedIn(try await Api.signIn(email: email, secretKey: secretKey, password: typed)) }
                    catch { self.error = errorMessage(error) }
                    busy = false
                }
            }
            Button("Forgot your master password?") { path.append(.forgot) }.font(.callout)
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
                    Text("They can read your vaults after the waiting period you chose. Ask them to open BlackBoxus, go to Settings › Trusted contact and ask for access.")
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
