import AuthenticationServices
import SwiftUI

/// BlackBoxus in iOS's AutoFill: the sheet that opens over Safari or an app
/// to fill a password or a one-time code. It unlocks by itself, with
/// Face ID or the master password, fills, and closes, so the person stays
/// on the page they were signing in to. The main app never opens.
///
/// Everything with keys happens in the Rust side, started here in the
/// folder the app shares with this extension (Core.folder); nothing is
/// kept after the sheet closes, and the vaults are locked again before it
/// hands anything over.
final class CredentialProviderViewController: ASCredentialProviderViewController {
    private let model = AutoFillModel()

    override func viewDidLoad() {
        super.viewDidLoad()
        model.context = extensionContext
        let host = UIHostingController(rootView: AutoFillRoot(model: model)
            .preferredColorScheme(.dark)
            .tint(.bbAccent))
        addChild(host)
        host.view.translatesAutoresizingMaskIntoConstraints = false
        host.view.backgroundColor = UIColor(Color.bbBackground)
        view.addSubview(host.view)
        NSLayoutConstraint.activate([
            host.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            host.view.topAnchor.constraint(equalTo: view.topAnchor),
            host.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        host.didMove(toParent: self)
    }

    /// The person opened BlackBoxus from the keyboard: the logins for this
    /// site or app, to choose one.
    override func prepareCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        model.begin(.passwords(page: AutoFillModel.page(serviceIdentifiers), passkey: nil))
    }

    /// The same when the site asked for a passkey too: its passkeys first.
    override func prepareCredentialList(
        for serviceIdentifiers: [ASCredentialServiceIdentifier],
        requestParameters: ASPasskeyCredentialRequestParameters
    ) {
        model.begin(.passwords(
            page: AutoFillModel.page(serviceIdentifiers),
            passkey: PasskeyAsk(
                rp: requestParameters.relyingPartyIdentifier,
                hash: requestParameters.clientDataHash,
                allowed: requestParameters.allowedCredentials)))
    }

    /// The same, for a one-time code field.
    override func prepareOneTimeCodeCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        model.begin(.codes(page: AutoFillModel.page(serviceIdentifiers)))
    }

    /// The person tapped a suggestion above the keyboard. Its password needs
    /// Face ID first, so this asks iOS to show the sheet instead.
    override func provideCredentialWithoutUserInteraction(for credentialRequest: any ASCredentialRequest) {
        extensionContext.cancelRequest(withError: NSError(
            domain: ASExtensionErrorDomain, code: ASExtensionError.userInteractionRequired.rawValue))
    }

    /// The sheet for that suggestion: unlock, then fill that very login.
    override func prepareInterfaceToProvideCredential(for credentialRequest: any ASCredentialRequest) {
        if let request = credentialRequest as? ASPasskeyCredentialRequest,
           let identity = request.credentialIdentity as? ASPasskeyCredentialIdentity {
            model.begin(.chosenPasskey(
                record: identity.recordIdentifier ?? "",
                ask: PasskeyAsk(rp: identity.relyingPartyIdentifier, hash: request.clientDataHash, allowed: [identity.credentialID])))
            return
        }
        let identity = credentialRequest.credentialIdentity
        model.begin(.chosen(
            record: identity.recordIdentifier ?? "",
            page: AutoFillModel.page([identity.serviceIdentifier]),
            code: credentialRequest.type == .oneTimeCode))
    }

    /// A site or app asks to make a passkey. BlackBoxus asks the person
    /// first, after unlocking (which is the verification WebAuthn wants).
    override func prepareInterface(forPasskeyRegistration registrationRequest: any ASCredentialRequest) {
        guard let request = registrationRequest as? ASPasskeyCredentialRequest,
              let identity = request.credentialIdentity as? ASPasskeyCredentialIdentity
        else {
            extensionContext.cancelRequest(withError: NSError(
                domain: ASExtensionErrorDomain, code: ASExtensionError.failed.rawValue))
            return
        }
        model.begin(.register(NewPasskey(
            rp: identity.relyingPartyIdentifier,
            userName: identity.userName,
            userHandle: identity.userHandle,
            hash: request.clientDataHash,
            algorithms: request.supportedAlgorithms.map { $0.rawValue },
            excluded: request.excludedCredentials?.map(\.credentialID) ?? [])))
    }

    /// Picking a card's or address's detail to put in any field, from the
    /// field's AutoFill menu.
    override func prepareInterfaceForUserChoosingTextToInsert() {
        model.begin(.text)
    }

    /// iOS caught a login after a sign-up or a password change (26.2+).
    /// Saving needs the vaults unlocked, so it always asks.
    @available(iOS 26.2, *)
    override func performWithoutUserInteractionIfPossible(savePasswordRequest: ASSavePasswordRequest) {
        extensionContext.cancelRequest(withError: NSError(
            domain: ASExtensionErrorDomain, code: ASExtensionError.userInteractionRequired.rawValue))
    }

    @available(iOS 26.2, *)
    override func prepareInterface(for savePasswordRequest: ASSavePasswordRequest) {
        let page = AutoFillModel.page([savePasswordRequest.serviceIdentifier])
        let host = page.flatMap { URL(string: $0)?.host() }?.replacingOccurrences(of: "www.", with: "")
        let title = savePasswordRequest.title.flatMap { $0.isEmpty ? nil : $0 } ?? host ?? "Login"
        model.begin(.save(LoginToSave(
            page: page,
            title: title,
            username: savePasswordRequest.credential.user,
            password: savePasswordRequest.credential.password)))
    }

    /// Strong passwords for a new-password field, offered by iOS itself
    /// (26.2+). Made without unlocking: nothing from the vaults is needed.
    @available(iOS 26.2, *)
    override func performWithoutUserInteraction(generatePasswordsRequest: ASGeneratePasswordsRequest) {
        let rules = [generatePasswordsRequest.passwordFieldPasswordRules, generatePasswordsRequest.passwordRulesFromQuirks]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "; ")
        Task { @MainActor in
            guard Core.start() else {
                extensionContext.cancelRequest(withError: NSError(
                    domain: ASExtensionErrorDomain, code: ASExtensionError.failed.rawValue))
                return
            }
            let rule = PasswordRules(rules)
            var results: [ASGeneratedPassword] = []
            if let strong = try? await Api.randomPassword(length: rule.length, digits: true, symbols: rule.symbols) {
                results.append(ASGeneratedPassword(kind: rule.symbols ? .strong : .alphanumeric, value: strong.password))
            }
            if rule.symbols, let plain = try? await Api.randomPassword(length: rule.length, digits: true, symbols: false) {
                results.append(ASGeneratedPassword(kind: .alphanumeric, value: plain.password))
            }
            if rules.isEmpty, let words = try? await Api.passphrase() {
                results.append(ASGeneratedPassword(kind: .passphrase, value: words.password))
            }
            extensionContext.completeGeneratePasswordRequest(results: results, completionHandler: nil)
        }
    }

    /// Shown once, when BlackBoxus is turned on in Settings.
    override func prepareInterfaceForExtensionConfiguration() {
        model.begin(.configure)
    }
}
