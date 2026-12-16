# Mac and iPhone apps

- **Mac:** the desktop app built for macOS with Tauri 2, with the desktop
  screens.
- **iPhone and iPad:** a native SwiftUI app (`apps/ios`) on iOS 26, with
  Apple's Liquid Glass look, and an AutoFill extension. Like the Android
  app, it holds no keys itself: everything with keys, vaults or the server
  happens in the shared Rust code (`crates/app-core`, through
  `apps/ios/bridge`), and the screens ask for it by command.

**State:** the **Apple** workflow builds the Mac app and the iPhone app,
runs the iPhone app in the Simulator, takes screenshots (with made-up
data: the usual few items, hundreds of them, an empty account, and with
Increase Contrast on) and records a video of a tour through the screens.
The pictures and video are made only when asked for: Actions › Apple ›
Run workflow, with "Screenshots and video" ticked: on the test branch
whenever a change adds or changes something on iPhone or iPad, otherwise
not. Pushes only build and check. Nothing is signed yet, so some parts only work once it is (below).

## What is different on Apple devices

| | Mac | iPhone and iPad |
| --- | --- | --- |
| Secret Key storage | The login keychain | The keychain, "when unlocked, this device only": never in backups or moved to a new device |
| Unlocking without the master password | Touch ID | Face ID or Touch ID |
| Clipboard | Copies are marked concealed (`org.nspasteboard.ConcealedType`), which clipboard managers skip | This device only (no Universal Clipboard), gone after 30 seconds |
| One-time code setup | Paste the setup key | Paste it, or scan the QR code (Apple's own camera code; the picture stays on the device) |
| Browser extension | Chrome, Edge, Brave, Vivaldi, Chromium and Firefox, if installed | Not on phones |
| Autofill in other apps | The browser extension | The AutoFill extension (below) |

### Touch ID and Face ID

The unlock secret is a random 32-byte keychain item in the "data
protection" keychain, with the access control `biometryCurrentSet` and
"when passcode set, this device only". The system hands it over only after
Touch ID or Face ID with the fingers or face enrolled when it was made.
Enrolling another one, or removing the passcode, makes it unreadable for
good, so unlock turns off and the master password is needed (as on
Android). The device key is an HMAC of a fixed challenge under that secret
(`crates/app-core/src/hello.rs`, `apple` module).

On a Mac, the data protection keychain is only open to signed apps, so an
unsigned build hides the Touch ID setting.

### AutoFill on iPhone and iPad

`apps/ios/AutoFill` is a Credential Provider extension: the sheet iOS opens
over Safari or an app when someone signs in.

- **It never opens the main app.** The sheet unlocks by itself, with
  Face ID (asked once, by itself) or the master password, fills, and
  closes, so the person stays on the page they were signing in to.
- **Only the site's own logins come first.** Logins are matched to the
  page by the same rules as the browser extension
  (`crates/app-core/src/autofill.rs`), so a look-alike site gets nothing
  unless the person looks through all logins themselves.
- **Passwords and one-time codes.** A one-time code field gets the logins
  that have codes.
- **Suggestions above the keyboard.** The app keeps iOS's own list of
  logins (`CredentialIdentities.swift`): each login's sites and username,
  never its password. Choosing one opens the sheet, which unlocks and fills
  that login. It is kept up to date after each sync, emptied on sign-out,
  and can be turned off in Settings › AutoFill.
- **Passkeys.** Sites and apps that ask for a passkey get BlackBoxus's,
  listed above the site's logins, and can make new ones; they're kept in
  the vault like the Android app's (`crates/app-core/src/passkey.rs`). iOS
  checks that the app or page may use the site's passkeys (its associated
  domains, or Safari's address) and hands the extension only the site's
  name and a hash of the request, so the Rust side treats the request as
  coming from that site. Passkeys are in iOS's suggestion list too, by
  site, account name and IDs only.
- **Saving logins and suggesting passwords (iOS 26.2).** When iOS catches
  a login after a sign-up or a password change, the sheet asks before
  saving it (an existing login with the same username gets the new
  password). New-password fields get a strong password, letters-and-digits
  one and a passphrase from the same generator as the app, following the
  site's password rules; made without unlocking, as nothing from the
  vaults is needed.
- **Cards and addresses.** In any field's AutoFill menu, BlackBoxus lists
  saved cards and addresses; choosing one, then a part (the card number,
  the postal code…), puts that part in the field. iOS gives other
  password managers no way to fill a whole card form at once.
- **Nothing stays behind.** The extension starts its own copy of the Rust
  side, in the folder the app shares with it, and locks it again before it
  hands anything over.

The app and the extension share the account and vault files through the
App Group `group.io.github.ktnreddy.blackboxus` (`Core.folder`; a folder
from before is moved there once), and their keychain entries through the
access group `<team>.io.github.ktnreddy.blackboxus.shared`, the first one
listed, so new entries go there. People turn it on in Settings › General ›
AutoFill & Passwords; the app's Settings say so and open that page.

Adding a device works from the phone too: Settings › Sign-in & devices ›
Add a device scans the code a new device shows (Apple's own scanner), as
on Android.

## Building

The **Apple** workflow runs on GitHub's macOS runners. They count about ten
times Linux minutes against the monthly allowance, so it runs by hand,
when its own file changes, or when the iPhone app or the Rust code under it
changes.

- **Mac app:** clippy and tests on macOS, then a `.dmg` for Apple silicon,
  ad-hoc signed. The first time, macOS refuses to open it: open System
  Settings › Privacy & Security and choose **Open Anyway**.
- **iPhone app:** clippy for iOS, `xcodegen generate` makes the Xcode
  project from `apps/ios/project.yml`, and it is built for the Simulator
  (the Rust side is built by `apps/ios/build-rust.sh`). Then, when asked
  for, the screenshots and the video, kept on the run's page.

On a Mac with Xcode: `brew install xcodegen`, then in `apps/ios`
`xcodegen generate` and open `BlackBoxus.xcodeproj`. Launch with
`-BBPreview <screen>` (and `-BBData lots` or `-BBData empty`) to see a
screen with made-up data, without an account.

## Icons

- iPhone and iPad: the app icon is the full square (iOS rounds it); the
  screens use the same icon set as desktop and Android
  (`Assets.xcassets/Icons`), and site logos come from the Rust side.
- Mac: `icons/icon.icns`, the icon's rounded tile on Apple's macOS grid
  (an 824-pixel tile in a 1024-pixel canvas), so it lines up with other
  apps in the Dock.

## Still to do

These need the Apple Developer Program (99 US dollars a year):

1. **Signing and notarizing the Mac app** with a Developer ID, so it opens
   without the warning and Touch ID unlock works. Set
   `bundle.macOS.signingIdentity` and the notarization secrets in the
   workflow.
2. **iPhone builds for real devices**, through TestFlight: set the team in
   `apps/ios/project.yml` (`DEVELOPMENT_TEAM`), and on the team's App IDs
   for the app and `io.github.ktnreddy.blackboxus.autofill` turn on App
   Groups (`group.io.github.ktnreddy.blackboxus`), AutoFill Credential
   Provider and Keychain Sharing.
3. **Safari extension.** Safari's extensions ship inside a Mac app built
   with Xcode, so this comes after signing.
4. **Intel Macs:** a second build (`x86_64-apple-darwin`) or a universal
   one.
