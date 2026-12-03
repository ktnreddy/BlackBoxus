# Passkeys: design

Status: proposal for review before building (1.0). The item format change
it needed (schema version 2) shipped in 0.3, so imported passkeys are
already kept. Changes since the first draft are marked *(updated)*.

## What we want

People can save passkeys to BlackBoxus and sign in with them on every
device where they use BlackBoxus, the same way they use its passwords:
end-to-end encrypted, synced, shareable through vaults, and exportable.

## How passkeys work, in one paragraph

A passkey is a key pair made for one website (the *relying party*, named
by its *RP ID*, such as `github.com`). The site keeps the public key; the
password manager keeps the private key. To sign in, the site sends a
random challenge and the manager signs it, after checking the person is
present (a fingerprint, the device PIN, or an unlocked app). There is no
secret the site could leak, and a passkey can't be phished, because the
browser or operating system tells the manager which site is asking and
the manager only answers for the passkey's own RP ID.

## Where BlackBoxus must plug in

| Platform | System interface | Needs |
| --- | --- | --- |
| Android 14+ | Credential Manager provider (`androidx.credentials` `CredentialProviderService`) | A provider service and two activities (create, get). The person enables BlackBoxus in Settings › Passwords, passkeys & autofill. |
| iOS 17+ / macOS 14+ | `ASCredentialProviderExtension` with passkey support | An app extension. It runs in its own process, so it needs the vault keys in a way that doesn't need the main app running (see "Open questions"). |
| Windows 11 | The WebAuthn plugin authenticator interface (`webauthn.h`) | A plugin registered with Windows; the person turns it on in Settings › Accounts › Passkeys › Advanced options. Microsoft's sample is a packaged (MSIX) WinUI app; we need to confirm what an unpackaged Tauri app must do. |
| Browsers on desktop | Our browser extension | The extension answers `navigator.credentials.create()` and `.get()` on pages, and asks the desktop app over the existing native-messaging channel (spec section 14). Works on Linux and older Windows too. |

Android and the browser extension come first: both reuse code we already
have (the autofill service's question broker; the extension's pairing).

## Storage

*(updated)* Schema version 2 added the passkey as fields of a login, not a
separate item type, so a site's password and passkey live in one item:

- `PasskeyRpId`: the site, such as `github.com`.
- `PasskeyCredentialId`: random, 16 bytes, base64url.
- `PasskeyUserHandle`: the site's ID for the account, base64url.
- `PasskeyUserName` / `PasskeyUserDisplayName`: shown in the picker.
- `PasskeyPrivateKey`: a P-256 (ES256) private key, PKCS#8, concealed.
  Ed25519 (EdDSA) too, for sites that ask for it.
- `PasskeyAlgorithm`: `-7` or `-8`.

A new passkey goes into the existing login for the same site and account
name if there is one (in a vault the person can change), otherwise into a
new login.

Like every item, it is encrypted on the device with the vault key before
it is synced, so the server never sees a private key. A passkey can sit
next to the password login for the same site; the item view links them
by RP ID.

Signature counter: always 0. Synced passkeys can't keep a counter in
step across devices, and WebAuthn allows 0 to mean "no counter".

Flags: backup-eligible and backed-up are both set, so sites know the
passkey is synced.

## Signing in

1. The system or extension asks for a passkey for an RP ID and passes the
   challenge (as `clientDataHash` on Android, or `clientDataJSON` from the
   extension).
2. If the vaults are locked, BlackBoxus shows its unlock step first.
3. The person picks a passkey for that RP ID. Only passkeys whose RP ID
   matches what the system says the caller is are listed, the same rule as
   autofill's site matching. On Android, origins from browsers are only
   trusted for browsers on an allowlist (Google publishes one we can use),
   and other apps' origins are derived from their signing certificate.
4. Person present: the device's biometric or PIN prompt, always, even if
   the vault is unlocked (user verification, `uv`).
5. The Rust core signs `authenticatorData ‖ clientDataHash` with the
   private key and returns the assertion. The private key never leaves
   Rust memory, and is erased after use.

## Creating a passkey

1. The site asks to create one; the system offers BlackBoxus.
2. The person chooses a vault (default: the first one they own), after
   user verification.
3. Rust makes the key pair, saves the item, and returns the attestation
   (format `none`; we don't attest to the authenticator's model).
4. If saving fails (offline), the item is kept in the offline queue like
   any other change and the site still gets its passkey.

## Sharing, export and other managers

- Shared vaults share passkeys like other items. Removing someone from a
  vault rotates its key (spec section 7.6), but they may have copied a
  private key while they had access, so the app should suggest replacing
  shared passkeys after removing a member.
- Our encrypted export (spec section 6.9) includes passkeys.
- For moving to and from other managers, the FIDO Alliance's Credential
  Exchange Format (CXF) is the standard; Apple ships it in iOS/macOS 26.
  We read and write CXF files when it is final.

## Order of work

1. ~~Item schema version 2~~ (done in 0.3).
2. Rust, in `crates/app-core/src/passkey.rs` *(updated: the shared core
   now runs on every platform)*: key generation, signing, WebAuthn data
   (authenticatorData, attestation object, CBOR/COSE keys) with test
   vectors from the WebAuthn specification. RustCrypto `p256` and
   `ed25519-dalek` (both already used), `ciborium` for CBOR; no custom
   crypto.
3. Android provider (Credential Manager) in the native app, next to the
   autofill service; the RP ID checks reuse `app_core::matching`, which
   already decides which site's passwords autofill offers.
4. The browser extension, then the iPhone extension; the Windows plugin
   after the open question below.
5. The item page shows a login's passkey (site, account name, created)
   and can delete it; the private key is never shown or copied.

## Open questions

- iOS/macOS extensions run without the main app. They need the vault keys:
  either the person unlocks in the extension (master password or Face ID
  unlocking a key in the Keychain shared with the app), or the app leaves
  a short-lived key in the shared Keychain. The first is safer.
  *(updated)* Recommended: the first, reusing the Face ID key the app
  already keeps; new passkeys made in the extension go into the offline
  queue and sync when the app next opens.
- Windows: whether the plugin authenticator needs package identity
  (MSIX). If it does, the Windows build needs an MSIX package as well as
  the installer.
- Whether to offer "Use BlackBoxus for passwords too" in Android's
  Credential Manager (password credentials), on top of autofill.

## For review

1. Algorithms: ES256 and EdDSA (recommended), or ES256 only?
2. A new passkey joins the existing login for the same site and account
   (recommended), or always a new item?
3. Order: Android, then the browser extension, then iPhone (recommended)?
4. iPhone extension unlock: in the extension with Face ID or the master
   password (recommended), or a short-lived key left by the app?
5. Android: also offer BlackBoxus for passwords through Credential
   Manager, on top of autofill? (Recommended: yes, it's the same service.)

## Sources

- Android: [Integrate Credential Manager with your credential provider solution](https://developer.android.com/identity/sign-in/credential-provider)
- Windows: [Third-party passkey managers](https://learn.microsoft.com/en-us/windows/apps/develop/security/third-party)
- FIDO: [Credential Exchange Format](https://fidoalliance.org/specs/cx/cxf-v1.0-rd-20250313.html)
