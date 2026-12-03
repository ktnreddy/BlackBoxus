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
6. Settings › Autofill: choose BlackBoxus again if Android asks, then fill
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
