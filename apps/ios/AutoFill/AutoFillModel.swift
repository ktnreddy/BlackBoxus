import AuthenticationServices
import SwiftUI

/// What the AutoFill sheet is doing, and the steps it goes through: start
/// the Rust side, unlock, show the logins, fill one.
@MainActor
final class AutoFillModel: ObservableObject {
    enum Mode {
        /// Choose a login whose password to fill.
        case passwords(page: String?)
        /// Choose a login whose one-time code to fill.
        case codes(page: String?)
        /// Fill the login the person chose above the keyboard.
        case chosen(record: String, page: String?, code: Bool)
        /// The welcome after turning BlackBoxus on in Settings.
        case configure
    }

    enum Phase: Equatable {
        case starting, locked, choosing, configured
        case failed(String)
    }

    @Published var phase: Phase = .starting
    @Published var status: AppStatus?
    @Published var logins: [AutofillLogin] = []
    /// Every login, not just this site's: the person chose to look further.
    @Published var showingAll = false
    @Published var busy = false
    @Published var error = ""
    private(set) var mode: Mode = .configure
    weak var context: ASCredentialProviderExtensionContext?

    /// The page being filled, as the Rust side's site rules want it:
    /// `https://example.com`, or `nil` in an app without a web address.
    static func page(_ services: [ASCredentialServiceIdentifier]) -> String? {
        if let url = services.first(where: { $0.type == .URL }) { return url.identifier }
        if let domain = services.first(where: { $0.type == .domain }) { return "https://" + domain.identifier }
        return nil
    }

    /// The site's name for the heading, such as "example.com".
    var siteName: String? {
        guard let page = page else { return nil }
        return URL(string: page)?.host()?.replacingOccurrences(of: "www.", with: "")
    }

    var page: String? {
        switch mode {
        case .passwords(let page), .codes(let page): page
        case .chosen(_, let page, _): page
        case .configure: nil
        }
    }

    var wantsCodes: Bool {
        switch mode {
        case .codes: true
        case .chosen(_, _, let code): code
        default: false
        }
    }

    var faceReady: Bool {
        guard let s = status else { return false }
        return s.hello.available && s.hello.enabled && !s.hello.needsPassword
    }

    var faceName: String { status?.hello.kind == "touch_id" ? "Touch ID" : "Face ID" }

    func begin(_ mode: Mode) {
        self.mode = mode
        Task { await start() }
    }

    private func start() async {
        guard Core.start() else {
            phase = .failed("BlackBoxus couldn't start here. Open the app once, then try again.")
            return
        }
        do { status = try await Api.status() } catch {
            phase = .failed(errorMessage(error))
            return
        }
        if case .configure = mode { phase = .configured; return }
        guard status?.account != nil else {
            phase = .failed("Sign in to BlackBoxus first. Then you can fill your passwords here.")
            return
        }
        if status?.locked == false {
            await unlocked()
        } else {
            phase = .locked
            // Face ID asks by itself once; after a cancel it waits for a tap.
            if faceReady { await unlockWithFace() }
        }
    }

    func unlockWithFace() async {
        busy = true
        error = ""
        defer { busy = false }
        do {
            status = try await Api.unlockWithFaceId()
            await unlocked()
        } catch let e as CoreError where e.code == "hello_cancelled" {
            // Closing Face ID leaves the master password to type.
        } catch {
            self.error = errorMessage(error)
        }
    }

    func unlock(password: String) async {
        busy = true
        error = ""
        defer { busy = false }
        do {
            status = try await Api.unlock(password)
            await unlocked()
        } catch {
            self.error = errorMessage(error)
        }
    }

    private func unlocked() async {
        Haptics.done()
        if case .chosen(let record, let page, let code) = mode {
            let parts = record.split(separator: "/").map(String.init)
            guard parts.count == 2 else { await load(); return }
            await fill(vault: parts[0], item: parts[1], page: page, code: code)
        } else {
            await load()
        }
    }

    func load() async {
        do {
            let answer = try await Api.autofillLogins(page: showingAll ? nil : page)
            if answer.error == "locked" { phase = .locked; return }
            logins = (answer.logins ?? []).filter { !wantsCodes || $0.hasCode }
            phase = .choosing
        } catch {
            phase = .failed(errorMessage(error))
        }
    }

    func showAll() async {
        showingAll = true
        await load()
    }

    func pick(_ login: AutofillLogin) async {
        // A login from the full list fills where the person chose it.
        await fill(vault: login.vault, item: login.item, page: showingAll ? nil : page, code: wantsCodes)
    }

    private func fill(vault: String, item: String, page: String?, code: Bool) async {
        busy = true
        defer { busy = false }
        do {
            if code {
                let answer = try await Api.autofillCode(vault, item, page: page)
                guard let value = answer.code else { return failed(answer.error) }
                await lockAgain()
                // The callback form: iOS 26 also has an async one, which would wait here.
                context?.completeOneTimeCodeRequest(using: ASOneTimeCodeCredential(code: value), completionHandler: nil)
            } else {
                let answer = try await Api.autofillFill(vault, item, page: page)
                guard let password = answer.password else { return failed(answer.error) }
                await lockAgain()
                context?.completeRequest(withSelectedCredential: ASPasswordCredential(user: answer.username ?? "", password: password), completionHandler: nil)
            }
        } catch {
            self.error = errorMessage(error)
        }
    }

    private func failed(_ word: String?) {
        error = switch word {
        case "no_match": "This login isn't saved for this site. Choose another, or use Show all logins."
        case "no_code": "This login has no one-time code."
        case "locked": "BlackBoxus locked. Unlock it again."
        default: "This login couldn't be filled. It may have been deleted."
        }
        if word == "locked" { phase = .locked }
    }

    /// The keys leave memory before the sheet closes.
    private func lockAgain() async {
        _ = try? await Api.lock()
    }

    func cancel() {
        Task {
            await lockAgain()
            context?.cancelRequest(withError: NSError(domain: ASExtensionErrorDomain, code: ASExtensionError.userCanceled.rawValue))
        }
    }

    func finishConfiguration() {
        context?.completeExtensionConfigurationRequest()
    }
}
