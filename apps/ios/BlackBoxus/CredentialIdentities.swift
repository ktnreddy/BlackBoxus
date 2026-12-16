import AuthenticationServices
import Foundation

/// iOS's own list of logins to suggest above the keyboard, which it shows
/// before BlackBoxus opens. It holds each login's site and username (and a
/// passkey's IDs), never its password or key: the password comes from the AutoFill extension, after
/// Face ID, when one is chosen. Kept up to date after each sync, emptied on
/// sign-out, and off entirely if the person turns suggestions off.
enum CredentialIdentities {
    /// The Settings switch, on unless turned off.
    static let settingKey = "autofill.suggestions"
    static var enabled: Bool { UserDefaults.standard.object(forKey: settingKey) as? Bool ?? true }

    /// Puts the current logins in iOS's list, or empties it if suggestions
    /// are off. Does nothing until BlackBoxus is turned on for AutoFill.
    static func refresh() async {
        if Preview.isOn { return }
        let store = ASCredentialIdentityStore.shared
        guard await store.state().isEnabled else { return }
        guard enabled else { await clear(); return }
        guard let answer = try? await Api.autofillIdentities(), let logins = answer.identities else { return }
        var identities: [any ASCredentialIdentity] = []
        for login in logins {
            let record = login.vault + "/" + login.item
            if let passkey = login.passkey,
               let credential = Data(base64url: passkey.credentialId),
               let handle = Data(base64url: passkey.userHandle) {
                identities.append(ASPasskeyCredentialIdentity(
                    relyingPartyIdentifier: passkey.rpId, userName: passkey.userName,
                    credentialID: credential, userHandle: handle, recordIdentifier: record))
            }
            for site in login.sites {
                let service = ASCredentialServiceIdentifier(identifier: site, type: .domain)
                if login.hasPassword {
                    identities.append(ASPasswordCredentialIdentity(serviceIdentifier: service, user: login.username, recordIdentifier: record))
                }
                if login.hasCode {
                    identities.append(ASOneTimeCodeCredentialIdentity(
                        serviceIdentifier: service, label: login.username.isEmpty ? site : login.username, recordIdentifier: record))
                }
            }
        }
        try? await store.replaceCredentialIdentities(identities)
    }

    /// Empties iOS's list (signing out, or suggestions turned off).
    static func clear() async {
        try? await ASCredentialIdentityStore.shared.removeAllCredentialIdentities()
    }

    /// Whether BlackBoxus is turned on in Settings › General › AutoFill & Passwords.
    static func turnedOn() async -> Bool {
        await ASCredentialIdentityStore.shared.state().isEnabled
    }
}
