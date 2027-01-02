# Android app

The Android app is native: Kotlin with Jetpack Compose, since 1.0 (up to
0.3 it was the desktop app built for phones). The desktop app is built
with Tauri. Both run the same Rust code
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

## What is different on a phone

| | Desktop | Android |
| --- | --- | --- |
| Secret Key storage | Windows Credential Manager or the Secret Service | Encrypted with a key held in the Android Keystore (in the phone's secure hardware where it has one), stored in the app's private preferences |
| Clipboard | Kept out of clipboard history and cloud sync | Marked sensitive, so Android shows dots instead of the text in its clipboard preview |
| Screenshots | Allowed | Blocked: the app sets `FLAG_SECURE`, which also hides it in the recent-apps view and from screen recording and casting |
| Backups | Not applicable | Turned off: Android's cloud backup and device-to-device transfer skip the app entirely. The vault copies on the phone are sealed with keys that never leave it, so a restored copy would be useless anyway; vaults come back from the server when you sign in |
| Emergency Kit | Print it or save it as a PDF | Write it down: screenshots are blocked |
| Unlocking without the master password | Windows Hello | Fingerprint, with a Keystore key that only works after a strong biometric check. Adding a fingerprint in the phone's settings invalidates the key, so fingerprint unlock turns off until you turn it on again |
| Filling logins | The browser extension | Android's autofill service, in browsers and other apps (below) |
| One-time code setup | Paste the setup key | Paste it, or scan the site's QR code with the camera |

Clearing the clipboard after its time (30 seconds unless changed) can't
rely on a timer inside the app: Android 14 and later freezes an app about
ten seconds after it was left. So copying starts a short service
(`core/CopiedTimer.kt`), which keeps the app running until the copy is
cleared and never knows what was copied. An alarm backs it up in case
Android closes the app altogether; that one can be some minutes late.

"Lock after" has the same problem, so it isn't left to a timer either
(`core/Away.kt`, `away.rs`): the time is checked before anything is
answered, whoever asks (autofill, passkeys, the tile, the widget), and an
alarm wakes the app soon after it to erase the keys from memory. Locking
because the app was left "straight away" keeps what was just copied until
its own time is up.

The app's own system screens, such as the file picker, take it off the
screen too. "Straight away" then waits five minutes, so a file can be
chosen, but a phone put down with the picker open still locks.

Apps can only read the clipboard while they are on
screen. If BlackBoxus is in the background when the 30 seconds are up, it
clears the clipboard without checking whether you copied something else
since, because leaving a password there is worse than losing a later copy.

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
- **Frames.** Fields in a frame from another site, such as an advert or a
  payment form, are kept apart from the page's own: a login is matched to,
  filled into and saved for the site its field belongs to.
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

## The lock tile and the widgets

All are in `widgets/`, and offered in Settings › Widgets.

- **The lock tile** (`LockTile.kt`) in Quick Settings says Open or Locked.
  Open, a tap locks at once, also from the phone's lock screen. Locked, it
  opens a sheet that unlocks with the fingerprint or master password. With
  "Lock after" set to straight away it opens the app instead, because the
  vaults would lock again as the sheet closes.
- **Quick picks** shows up to eight logins, one-time codes and cards. It
  shows four with a search (4 by 2), or all eight with a new login and a
  new password too (4 by 4). A tap asks for the fingerprint,
  then opens a sheet that copies the username, password, code or card
  number; a pick that is a code (with a clock on its logo) is already
  copied. Starred items are ticked the first time. A card is only ever
  called "Card", because its name may hold its number.
- **My details** copies one detail of an address at a time into forms: the
  address on one line, a phone number, a passport, PAN or licence number.
  It shows only what a detail is, from a closed list (`DETAILS`), because a
  field someone named may hold the number itself. With more than one
  person, each card adds the address's label. The details are cards in a
  pocket, three to a column. After the fingerprint the tapped card slides
  out from where it stands and opens (`WalletCard.kt`). To know where that
  is, its intent is the one on the widgets the home screen may add to;
  everything the app acts on is already set in it, and the place is used
  only for drawing.
- **The new password widget** is one button. It makes a password in a sheet
  and copies it, without unlocking, since the vaults aren't touched. "Save
  as a login" opens the app's own form with it filled in. The password is
  handed over in memory, never in an intent, and dropped after five minutes
  if the app isn't unlocked.
- **Coming up** counts down to when chosen cards, passports, warranties and
  passwords run out, soonest first, with a bar for the last year. It is
  drawn again just after midnight by an alarm that doesn't wake the phone.
  A tap opens the item in the app, after unlocking; the intent carries only
  the entry's random key.
- **Drop in** (`DropInActivity.kt`) takes a note, a password, a QR code or a
  file, even while locked, and shows how many wait. The Rust side seals each
  at once to the account's own public key (`docs/spec/06-items.md`, 6.12).
  Then the sheet offers to unlock and add it to a vault now, or to leave it
  for later. `Main` puts away what was left after the first sync of the next
  unlock, in the vault set under Autofill & passkeys, **New items go to**.
- **Lock everywhere** (`LockAllActivity.kt`) tells the account's other
  devices to lock, then locks this one. Telling them takes the account's
  session, so a locked phone asks for the fingerprint first. It never shows
  which devices are open, because the server isn't told.

The home screen draws a widget, so `FLAG_SECURE` can't hide it, and anyone
holding the phone can read it. No password, code, username, card or
document number is ever on one. A login's title may hold any of those, so the widget shows
the website's name, and keeps the title only when it's the same name
written properly ("GitHub" for github.com); `widgetName` decides, with
tests. The names, logos and item IDs are kept outside the vault, encrypted
with a Keystore key of their own (`WidgetStore.kt`), and deleted on signing
out or switching account. Items deleted or without a code are taken off
the next time the app is left. Quick picks, My details, Coming up and
Drop in have two sizes, each a layout of its own; the two buttons have one.
Android 12 and later switch between them, and the app does it on older ones. The widgets stay off Android 16's lock
screen (`not_keyguard`).

To check on a real phone, because no test here can:

1. Copy a password, go to another app, wait past the time: pasting must
   give nothing. Again with the screen off meanwhile.
2. Set "Lock after" to 1 minute, leave the app for two, then tap a
   sign-in field elsewhere: autofill must ask to unlock.
3. Add the tile. Lock from another app and from the lock screen; unlock.
4. Add Quick picks and My details, resize both, copy from each locked and
   unlocked, then sign out: both must be empty. A tapped detail must slide
   out from its own card, and back in when closed.
5. Add the new password widget. While locked, make one, save it as a
   login, unlock: the form must open with the password in it.
6. Add Drop in. While locked, put in one of each kind and choose Later,
   then unlock the app: all four must be in the vault, tagged "Dropped in",
   and the count gone. Put in another and choose to add it now: after the
   fingerprint it must ask which vault, and be there when the app opens.
7. Add Lock everywhere, with BlackBoxus open on a computer: the computer
   must lock within a few seconds, and the phone too.
8. Add Coming up with a card on it. The next day it must say one day less.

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

## Signing

Android only installs signed apps, and only installs an update signed with
the same key as the app already on the phone. Make the key once and keep it
safe; losing it means users must uninstall and reinstall to get updates.

```sh
keytool -genkeypair -keystore blackboxus-upload.jks -storetype PKCS12 -alias upload \
  -keyalg RSA -keysize 3072 -validity 10000
```

Keep `blackboxus-upload.jks` outside the repository (`.gitignore` refuses
`*.jks` and `keystore.properties` anyway). To sign local builds, create
`apps/android/keystore.properties`:

```properties
storeFile=/full/path/to/blackboxus-upload.jks
keyAlias=upload
password=<the password you chose>
```

To have GitHub sign the APKs it builds, add two repository secrets under
**Settings → Secrets and variables → Actions**:

- `ANDROID_KEY_BASE64`: the key file in base64 (`base64 -w0 blackboxus-upload.jks`
  on Linux, `[Convert]::ToBase64String([IO.File]::ReadAllBytes("blackboxus-upload.jks"))`
  in PowerShell).
- `ANDROID_KEY_PASSWORD`: its password.

## Publishing

For Google Play: a developer account costs a one-off 25 US dollars. New
personal accounts must run a closed test with at least 12 testers for 14
days before the app can go public. Upload the `.aab`, and let Play App
Signing hold the final signing key; your key then only proves uploads come
from you. The store listing needs a privacy policy link (the website's
`/privacy` page) and the Data safety form: BlackBoxus collects an email
address for the account, and everything else it sends is end-to-end
encrypted.

Without Play, the APK from GitHub can be shared directly, or listed in
F-Droid, which builds from source and needs the app to be free software
with no proprietary dependencies.
