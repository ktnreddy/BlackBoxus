import AuthenticationServices
import SwiftUI

/// A passkey sign-in iOS asked for: the site, the hash of the browser's or
/// app's client data, and the passkeys the site will take (any, if empty).
struct PasskeyAsk {
    let rp: String
    let hash: Data
    var allowed: [Data] = []

    /// The site's request as the Rust side reads it
    /// (`PublicKeyCredentialRequestOptionsJSON`). The challenge is in the
    /// hash iOS gives, so it isn't needed here.
    var request: String {
        json([
            "rpId": rp,
            "challenge": "",
            "allowCredentials": allowed.map { ["id": $0.base64url, "type": "public-key"] },
        ])
    }
}

/// A new passkey a site asked for.
struct NewPasskey {
    let rp: String
    let userName: String
    let userHandle: Data
    let hash: Data
    let algorithms: [Int]
    let excluded: [Data]

    /// As `PublicKeyCredentialCreationOptionsJSON`.
    var request: String {
        json([
            "rp": ["id": rp, "name": rp],
            "user": ["id": userHandle.base64url, "name": userName, "displayName": userName],
            "challenge": "",
            "pubKeyCredParams": algorithms.map { ["type": "public-key", "alg": $0] as [String: Any] },
            "excludeCredentials": excluded.map { ["id": $0.base64url, "type": "public-key"] },
        ])
    }
}

/// A login iOS offers to save, after a sign-up or a password change.
struct LoginToSave {
    let page: String?
    let title: String
    let username: String
    let password: String
}

private func json(_ object: [String: Any]) -> String {
    let data = (try? JSONSerialization.data(withJSONObject: object)) ?? Data("{}".utf8)
    return String(decoding: data, as: UTF8.self)
}

/// What the AutoFill sheet is doing, and the steps it goes through: start
/// the Rust side, unlock, show the logins, fill one.
@MainActor
final class AutoFillModel: ObservableObject {
    enum Mode {
        /// Choose a login whose password to fill, or a passkey when the
        /// site asked for one too.
        case passwords(page: String?, passkey: PasskeyAsk?)
        /// Choose a login whose one-time code to fill.
        case codes(page: String?)
        /// Fill the login the person chose above the keyboard.
        case chosen(record: String, page: String?, code: Bool)
        /// Sign in with the passkey the person chose above the keyboard.
        case chosenPasskey(record: String, ask: PasskeyAsk)
        /// Make a passkey for a site.
        case register(NewPasskey)
        /// Save a login iOS caught (iOS 26.2 and later).
        case save(LoginToSave)
        /// Insert a card's or address's details into any field.
        case text
        /// The welcome after turning BlackBoxus on in Settings.
        case configure
    }

    enum Phase: Equatable {
        case starting, locked, choosing, configured
        /// Asking before making a passkey or saving a login.
        case confirming
        /// Cards and addresses, then one's parts.
        case details
        case failed(String)
    }

    @Published var phase: Phase = .starting
    @Published var status: AppStatus?
    @Published var logins: [AutofillLogin] = []
    @Published var passkeys: [PasskeyChoice] = []
    @Published var cards: [CardChoice] = []
    @Published var addresses: [AddressChoice] = []
    /// The parts of the card or address chosen, in the order to show.
    @Published var parts: [(label: String, value: String, secret: Bool)] = []
    @Published var partsTitle = ""
    /// A saved site this page only looks like, to warn about.
    @Published var lookalike: String?
    /// Every login, not just this site's: the person chose to look further.
    @Published var showingAll = false
    /// Where a new login or passkey can go, and the vault chosen.
    @Published var saveTo = SaveTo()
    @Published var into: String?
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
        if case .register(let new) = mode { return new.rp }
        if case .chosenPasskey(_, let ask) = mode { return ask.rp }
        guard let page = page else { return nil }
        return URL(string: page)?.host()?.replacingOccurrences(of: "www.", with: "")
    }

    var page: String? {
        switch mode {
        case .passwords(let page, _), .codes(let page): page
        case .chosen(_, let page, _): page
        case .save(let login): login.page
        case .chosenPasskey, .register, .text, .configure: nil
        }
    }

    var wantsCodes: Bool {
        switch mode {
        case .codes: true
        case .chosen(_, _, let code): code
        default: false
        }
    }

    /// The words under "Unlock BlackBoxus".
    var unlockReason: String {
        switch mode {
        case .register: "To save a passkey for \(siteName ?? "this site")."
        case .chosenPasskey: "To sign in to \(siteName ?? "this site") with your passkey."
        case .save: "To save this login."
        case .text: "To fill a card or an address."
        default: siteName.map { "To fill your login for \($0)." } ?? "To fill your login."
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
        switch mode {
        case .chosen(let record, let page, let code):
            let parts = record.split(separator: "/").map(String.init)
            guard parts.count == 2 else { await load(); return }
            await fill(vault: parts[0], item: parts[1], page: page, code: code)
        case .chosenPasskey(let record, let ask):
            let parts = record.split(separator: "/").map(String.init)
            guard parts.count == 2 else { return failed("not_found") }
            await signIn(vault: parts[0], item: parts[1], ask: ask)
        case .register, .save:
            phase = await askWhere() ? .confirming : .locked
        case .text:
            await loadDetails()
        default:
            await load()
        }
    }

    func load() async {
        do {
            let answer = try await Api.autofillLogins(page: showingAll ? nil : page)
            if answer.error == "locked" { phase = .locked; return }
            // Kept while looking through all logins: that is when it matters.
            if !showingAll { lookalike = answer.lookalike }
            logins = (answer.logins ?? []).filter { !wantsCodes || $0.hasCode }
            if case .passwords(_, let ask?) = mode, !showingAll {
                let found = try await Api.autofillPasskeys(rp: ask.rp, request: ask.request)
                passkeys = found.passkeys ?? []
            }
            phase = .choosing
        } catch {
            phase = .failed(errorMessage(error))
        }
    }

    func showAll() async {
        showingAll = true
        passkeys = []
        await load()
    }

    func pick(_ login: AutofillLogin) async {
        // A login from the full list fills where the person chose it.
        await fill(vault: login.vault, item: login.item, page: showingAll ? nil : page, code: wantsCodes)
    }

    func pick(_ passkey: PasskeyChoice) async {
        guard case .passwords(_, let ask?) = mode else { return }
        await signIn(vault: passkey.vault, item: passkey.item, ask: ask)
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

    /// Signs the site's request with one login's passkey.
    private func signIn(vault: String, item: String, ask: PasskeyAsk) async {
        busy = true
        defer { busy = false }
        do {
            let answer = try await Api.autofillPasskeyGet(
                rp: ask.rp, request: ask.request, hash: ask.hash.base64url, vault: vault, item: item)
            guard let text = answer.response, let site = Self.siteAnswer(text),
                  let id = site.id, let data = site.authenticatorData, let signature = site.signature
            else { return failed(answer.error) }
            await lockAgain()
            context?.completeAssertionRequest(
                using: ASPasskeyAssertionCredential(
                    userHandle: site.userHandle ?? Data(), relyingParty: ask.rp, signature: signature,
                    clientDataHash: ask.hash, authenticatorData: data, credentialID: id),
                completionHandler: nil)
        } catch {
            self.error = errorMessage(error)
            if phase != .choosing { phase = .failed(self.error) }
        }
    }

    /// Which vaults it could go in, starting with the one that has the
    /// login already, or the usual one. False if they locked meanwhile.
    private func askWhere() async -> Bool {
        let found: SaveTo? = switch mode {
        case .register(let new): try? await Api.autofillSaveTo(title: "", username: new.userName, page: "https://" + new.rp)
        case .save(let login): try? await Api.autofillSaveTo(title: login.title, username: login.username, page: login.page)
        default: nil
        }
        if found?.error == "locked" { return false }
        saveTo = found ?? SaveTo()
        into = saveTo.chosen
        return true
    }

    /// Makes the passkey the site asked for, once the person said yes.
    func register() async {
        guard case .register(let new) = mode else { return }
        busy = true
        error = ""
        defer { busy = false }
        do {
            let answer = try await Api.autofillPasskeyCreate(rp: new.rp, request: new.request, hash: new.hash.base64url, vault: into)
            guard let text = answer.response, let site = Self.siteAnswer(text),
                  let id = site.id, let attestation = site.attestationObject
            else {
                error = switch answer.error {
                case "exists": "You already have a passkey for this account here."
                case "unsupported": "This site wants a kind of passkey BlackBoxus can't make yet."
                case "read_only": "No vault you can change. Ask the vault's owner, or make a vault of your own."
                default: "The passkey couldn't be saved. Please try again."
                }
                return
            }
            Haptics.done()
            await lockAgain()
            context?.completeRegistrationRequest(
                using: ASPasskeyRegistrationCredential(
                    relyingParty: new.rp, clientDataHash: new.hash, credentialID: id, attestationObject: attestation),
                completionHandler: nil)
        } catch {
            self.error = errorMessage(error)
        }
    }

    /// Saves the login iOS caught, once the person said yes.
    func save() async {
        guard case .save(let login) = mode else { return }
        busy = true
        error = ""
        defer { busy = false }
        do {
            let answer = try await Api.autofillSave(
                title: login.title, username: login.username, password: login.password, page: login.page,
                // One there already is updated where it is.
                vault: saveTo.update == nil ? into : nil)
            guard answer.saved == true else {
                error = answer.error == "locked" ? "BlackBoxus locked. Unlock it again." : answer.message ?? "The login couldn't be saved. Please try again."
                if answer.error == "locked" { phase = .locked }
                return
            }
            Haptics.done()
            await lockAgain()
            if #available(iOS 26.2, *) {
                context?.completeSavePasswordRequest(completionHandler: nil)
            }
        } catch {
            self.error = errorMessage(error)
        }
    }

    /// The parts of the site's answer the system wants, as bytes.
    private struct SiteAnswer {
        var id: Data?
        var authenticatorData: Data?
        var signature: Data?
        var userHandle: Data?
        var attestationObject: Data?
    }

    private static func siteAnswer(_ text: String) -> SiteAnswer? {
        guard let object = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
              let response = object["response"] as? [String: Any] else { return nil }
        func bytes(_ value: Any?) -> Data? { (value as? String).flatMap { Data(base64url: $0) } }
        return SiteAnswer(
            id: bytes(object["rawId"] ?? object["id"]),
            authenticatorData: bytes(response["authenticatorData"]),
            signature: bytes(response["signature"]),
            userHandle: bytes(response["userHandle"]),
            attestationObject: bytes(response["attestationObject"]))
    }

    // ----- Cards and addresses, inserted as text -----

    func loadDetails() async {
        do {
            let c = try await Api.autofillCards()
            let a = try await Api.autofillAddresses()
            if c.error == "locked" || a.error == "locked" { phase = .locked; return }
            cards = c.cards ?? []
            addresses = a.addresses ?? []
            parts = []
            phase = .details
        } catch {
            phase = .failed(errorMessage(error))
        }
    }

    func open(card: CardChoice) async {
        await open(card: true, vault: card.vault, item: card.item, title: card.title)
    }

    func open(address: AddressChoice) async {
        await open(card: false, vault: address.vault, item: address.item, title: address.title)
    }

    private static let cardParts: [(String, String, Bool)] = [
        ("number", "Card number", true), ("name", "Name on card", false), ("expiry", "Expiry (MM/YY)", false),
        ("month", "Expiry month", false), ("year", "Expiry year", false), ("code", "Security code", true),
    ]
    private static let addressParts: [(String, String, Bool)] = [
        ("name", "Full name", false), ("given_name", "First name", false), ("family_name", "Last name", false),
        ("company", "Company", false), ("street", "Street", false), ("line2", "Address line 2", false),
        ("city", "City", false), ("region", "State or region", false), ("postal_code", "Postal code", false),
        ("country", "Country", false), ("email", "Email", false), ("phone", "Phone", false),
    ]

    private func open(card: Bool, vault: String, item: String, title: String) async {
        busy = true
        defer { busy = false }
        do {
            let answer = try await Api.autofillDetails(card: card, vault: vault, item: item)
            if let word = answer["error"] { return failed(word) }
            parts = (card ? Self.cardParts : Self.addressParts).compactMap { part in
                let (key, label, secret) = part
                guard let value = answer[key], !value.isEmpty else { return nil }
                return (label: label, value: value, secret: secret)
            }
            partsTitle = title
        } catch {
            self.error = errorMessage(error)
        }
    }

    func closeParts() {
        parts = []
        partsTitle = ""
    }

    /// Puts one part into the field the person was typing in.
    func insert(_ value: String) async {
        await lockAgain()
        context?.completeRequest(withTextToInsert: value, completionHandler: nil)
    }

    private func failed(_ word: String?) {
        error = switch word {
        case "no_match": "This login isn't saved for this site. Choose another, or use Show all logins."
        case "no_code": "This login has no one-time code."
        case "locked": "BlackBoxus locked. Unlock it again."
        case "not_found": "This passkey or login couldn't be found. It may have been deleted."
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
