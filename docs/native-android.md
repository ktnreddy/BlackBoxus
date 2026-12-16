# Native Android app (1.0)

The Android app is rebuilt in Kotlin with Jetpack Compose, replacing the
Tauri web view. The desktop app stays on Tauri. Both run the same Rust code
for everything that touches keys, vaults or the server, so encryption and
sync are written, tested and reviewed once.

## Layers

| Layer | Where | What |
| --- | --- | --- |
| Shared core | `crates/app-core` | Account, vaults, items, sync, sharing, import and export, health, the generator. No Tauri, no UI. Talks to the platform through small traits (below). |
| Desktop | `apps/desktop/src-tauri` | Tauri commands that call the core, the browser extension bridge, Windows Hello, the system clipboard. |
| Android bridge | `apps/android/bridge` | A Rust library loaded by the app. One JNI entry, `invoke(command, json) -> json`, runs a core operation; events (sync hints, import progress) come back through a callback. |
| Android app | `apps/android/app` | Compose screens, the autofill service, the fingerprint prompt, the clipboard, the file picker and the QR scanner. |

The core reaches the platform through traits, implemented in Rust on the
desktop and in Kotlin (called back through JNI) on Android:

- `Events`: tells the screens that something changed (sync, import
  progress, the vaults locking).
- `HelloKeys` (already there): the key behind the fingerprint or Windows
  Hello.
- `SecretClipboard`: copies a secret and clears it again.

## Keeping everyone's data

The native app installs over today's app and opens its data as it is:

- Same package name (`io.github.ktnreddy.blackboxus`) and signing key.
- Same data folder: Tauri keeps files in the app's data directory
  (`Context.getDataDir()`), and the native app uses that directory too.
- Same Secret Key store: the core keeps using `android-native-keyring-store`,
  which wraps each entry with a Keystore key, so existing entries open.
- Fingerprint unlock: today's secret is wrapped by the Tauri biometric
  plugin's Keystore key (AES-GCM, user authentication required). The
  native app opens it with the same key alias and cipher, so fingerprint
  unlock keeps working. If that ever fails, the app asks for the master
  password once and sets fingerprint unlock up again.

## Design

Today's phone design, page by page: the orange-on-black colours, the same
pages and words. What changes is how it feels: Android's own transitions,
predictive back gesture, system bottom sheets and dialogs, the system
fingerprint prompt, haptics, and edge-to-edge layout.

## Building and testing

```sh
cd apps/android
./gradlew :app:testDebugUnitTest      # the bridge end to end, and the screens
./gradlew :app:assembleRelease        # needs keystore.properties to be signed
```

`ScreensTest` renders every main screen to `app/build/screens` with
Robolectric, so the design can be checked without a phone. The Rust
bridge is built by Gradle for arm64, 32-bit ARM and x86_64.

Files (attachments, imports, exports) never pass through Kotlin: the app
opens them with Android's file picker and hands the open file descriptor
to Rust (`detachFd()`), which reads or writes it directly. While a picker
or the camera permission prompt is open the app tells the core, so
leaving for it doesn't lock.

The QR scanner uses CameraX for the camera and ZXing to read the code, on
the phone, with no Google Play services.

## Autofill

The fill sheet (`AutofillPickerActivity`) runs in the app's own process,
so when the vaults are locked it unlocks them in place, with the
fingerprint (asked for once by itself) or the master password, then fills
and closes: the person never leaves the page they were signing in to.
Only when no one is signed in yet does it send them to the app, and bring
them back once they have (`BackAfterUnlock`). After a fill from a locked
start, the app's away rules apply again, as when leaving the app itself.

Beyond logins:

- **Cards and addresses.** Payment and delivery forms get "Fill a card"
  or "Fill an address", which lists the saved ones (a card shows only its
  last four digits) and fills each part into its field, drop-down lists
  included (expiry month and year, country). Fields are recognised by
  Android's autofill hints, the page's `autocomplete` attributes, then
  their names (`AutofillFields.kt`, `Options.kt`). Addresses are saved as
  named fields ("City", "Postal code"…), which the Rust side reads.
- **Look-alike sites.** A page with no logins whose address looks like a
  site that has some (a misspelling, swapped look-alike letters, the name
  used as a subdomain) gets a warning in the fill sheet instead of an
  empty list.
- **One-time codes.** After filling a login that has one, its current
  code is copied, ready for the next page, and cleared from the
  clipboard like anything else copied.
- **Apps and their websites.** An app's sign-in screen lists first the
  logins of websites it's proven to belong to: the app names its sites in
  its manifest (`asset_statements`), and the Rust side fetches each site's
  `/.well-known/assetlinks.json` to check it names the app back, signed
  with the same key (`AppLinks.kt`, `asset_links.rs`). A login saved from
  such an app gets that site's address, so it's offered there too. To see
  other apps' manifests on Android 11+, the app asks to see apps with a
  launcher icon (`<queries>`); it only ever looks at the app being filled.
- **Logins saved in apps.** A login saved from an app's sign-in screen
  is kept under the app too, as the address
  `androidapp://<package>?cert=<signing key SHA-256>`. Next time that app
  asks, its logins are offered straight in the dropdown, as a website's
  are in a browser, and listed first in the picker. The signing key has
  to match, so another app given the same package name (once the real one
  is uninstalled) gets nothing; an address typed without `cert` matches
  the package alone. The item page shows it as an "App" row that opens
  the app.
- **Browsers.** A page's domain is trusted only from known browsers
  (`AutofillFields.BROWSERS`). Most, Chrome among them, report the domain
  but not the scheme: a page that says it's `http` gets no login saved for
  `https`, and one that doesn't say is taken as `https`.
- **Two-screen sign-ins.** A username typed on its own screen is kept
  until the password screen (`SaveInfo.FLAG_DELAY_SAVE`), so the save
  offered there includes it, and the login with that username is listed
  first there (`SplitSignIn`).

## Passkeys

On Android 14 and later, BlackBoxus is a Credential Manager provider
(`passkeys/`): it makes, keeps and uses passkeys for websites and apps,
and offers passwords through the same sheet. Settings › Autofill & passkeys says
whether it's turned on and opens Android's setting. The keys are made and
used in the Rust side (`passkey.rs`), and a passkey is kept on the login
for that site, so it syncs and is shared with the vault like the rest. A
browser's page is trusted only from browsers on Google's list
(`res/raw/privileged_browsers.json`); an app only for sites that name it
in their `assetlinks.json`. Using a passkey asks for the fingerprint or
screen lock first. See `docs/design/passkeys.md`.

## Adding a device and new sign-ins

A new phone can sign in without typing the Secret Key: Sign in › "Use a
signed-in device" shows a QR code, and on a signed-in phone Settings ›
Sign-in & devices › Add a device scans it and asks before sending the email and Secret Key,
encrypted so only that code can open them (spec section 10.3). The new
phone then asks for the master password, which is never sent.

Each install keeps a random device ID, sent when signing in. When the
account signs in on a device it hadn't used before, its other devices
show "New sign-in" at the top, with "That was me" and "Sign it out".

## Shortcuts on the app's icon

Pressing and holding the icon offers New password (the generator) and
Search (the vault list, ready to type). They wait until the vaults are
unlocked (`ui/QuickActions.kt`, `res/xml/shortcuts.xml`).

## Update over the Tauri app: checking on a real phone

Before 1.0 is released, on a phone with the current Tauri release
installed, signed in, with fingerprint unlock on, a few items (one with an
attachment and a one-time code) and an item changed offline but not yet
synced:

1. Build the native APK with the release key (the Android job of the
   Desktop workflow, or `assembleRelease` with `keystore.properties`).
2. Install it over the old app: `adb install -r BlackBoxus.apk`, or open
   the APK on the phone. Android must say "update", not "install"; if it
   refuses, the signing key differs: stop.
3. Open it. It should show the unlock screen with the account's email,
   not the welcome screen.
4. Unlock with the fingerprint. If it asks for the master password
   instead, note it (the fingerprint key didn't carry over), unlock with
   the password and turn fingerprint unlock on again in Settings.
5. Check the vaults and items are there, the offline change syncs, the
   attachment opens and the one-time code matches another device.
6. Settings › Autofill & passkeys: choose BlackBoxus again if Android asks, then fill
   a login in Chrome and in an app, and save a new one.
7. Lock, leave the app for longer than "Lock after", come back: it must be
   locked.

## Order of work

1. Move the app logic from the desktop app into `crates/app-core`; the
   desktop app keeps working, with every test passing. Done.
2. The Android bridge library, tested from the JVM. Done.
3. Compose screens: sign-in and unlock first, then vaults and items,
   then settings, sharing, import and export, autofill. Done.
4. Check that an update over today's app keeps the account, vaults and
   fingerprint unlock, on a real phone, before release (above).
