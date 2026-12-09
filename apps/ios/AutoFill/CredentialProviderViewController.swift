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
        model.begin(.passwords(page: AutoFillModel.page(serviceIdentifiers)))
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
        let identity = credentialRequest.credentialIdentity
        model.begin(.chosen(
            record: identity.recordIdentifier ?? "",
            page: AutoFillModel.page([identity.serviceIdentifier]),
            code: credentialRequest.type == .oneTimeCode))
    }

    /// Shown once, when BlackBoxus is turned on in Settings.
    override func prepareInterfaceForExtensionConfiguration() {
        model.begin(.configure)
    }
}
