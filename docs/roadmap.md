# Roadmap

What BlackBoxus has, what similar apps have that it doesn't, and when each
gap is planned. Updated 24 December 2026.

## What BlackBoxus already has

- Logins, cards, notes, identities and API credentials, with custom fields
- One-time codes (TOTP), password generator, password health and breach check
- Vaults shared with other people, a trusted contact for emergencies, a
  recovery key and an Emergency Kit
- Fingerprint and Windows Hello unlock, auto-lock, clipboard clearing
- Works offline: changes are kept and synced later, with conflict handling
- Trash, password history, favourites, tags, archive and password expiry
  reminders; attached files; one item shared by an expiring link
- Import from Bitwarden, 1Password, KeePass, CSV and BlackBoxus exports;
  encrypted and CSV export
- Signed-in devices, with signing out of others
- Native Android and iPhone apps on the same Rust core as the desktop
- Passkeys on Android, iPhone and in the browser extension, moved between
  apps with Credential Exchange
- Autofill on Android, iPhone and in the browser: logins, one-time codes,
  cards and addresses, saving new logins, two-screen sign-ins and forms
  inside embedded frames, with a warning on look-alike sites
- Two-step login, adding a device by QR code, sign-in history, and
  notices of new versions
- Post-quantum encryption (ML-KEM, ML-DSA) and key transparency, which few
  password managers have

## Compared with others

| Feature | BlackBoxus | Bitwarden | 1Password | Proton Pass | Google |
| --- | --- | --- | --- | --- | --- |
| Logins listed under the field, fill in one tap | 0.2.1 | Yes | Yes | Yes | Yes |
| Unlock inside the fill sheet with a fingerprint | 1.0 | Yes | Yes | Yes | Yes |
| Trash / recently deleted | 0.3 | Yes | Yes | Yes | No |
| Password history per login | 0.3 (every field in 1.0) | Yes | Yes | Yes | No |
| Favourites | 0.3 | Yes | Yes | Yes | No |
| Folders or tags | 0.3 | Folders | Tags | Vaults | No |
| Sort and filter the list | 0.3 | Yes | Yes | Yes | Partly |
| Archive items (hidden from fill) | 0.3 | Yes | Yes | No | No |
| File attachments | 0.3 (up to 5 MB) | Yes | Yes | Yes | No |
| Share one item by link, with expiry | 0.3 | Yes (Send) | Yes | Yes | No |
| Password expiry reminders | 0.3 | No | Yes | No | No |
| Signed-in devices list, sign out others | 0.3 | Yes | Yes | Yes | Yes |
| Passkeys | 1.0 | Yes | Yes | Yes | Yes |
| Move passwords and passkeys between apps (Credential Exchange) | 1.0 | Yes | Yes | No | Yes |
| Import KeePass, 1Password, Bitwarden files directly | 0.3 | Yes | Yes | Yes | CSV |
| Inline fill menu and auto-save in the browser extension | 0.3 | Yes | Yes | Yes | Yes |
| Email aliases | Not planned | Via partners | Yes | Yes | No |
| Travel mode | Later | No | Yes | No | No |
| SSH keys | Later | Yes | Yes | No | No |

## Releases

### 0.2.1: autofill that works, and speed

- Fixed: choosing a login didn't fill anything. Android expects a whole
  set of choices back from the picker; BlackBoxus sent back one login.
- Logins saved for the site are listed under the field and fill in one
  tap, like Google's; "Fill with BlackBoxus" opens the full list.
- When BlackBoxus is locked, "Unlock BlackBoxus" opens it and brings the
  person straight back to the form, which fills or saves by itself.
- The fill and save screens are sheets over the app being filled.
- "Sync now" on the phone (vault screen and Settings).
- Server (done 26 November): the database moved from Western North
  America to Asia-Pacific (Singapore), so requests from India no longer
  cross the Pacific, and the server runs next to it.

### 0.3: everyday basics (new item format, schema version 2)

Needs every device on 0.2.0 or later first (they keep items saved in the
new format instead of failing the vault).

- Trash, kept for 30 days; password history per login; favourites
- Tags (folders from other apps become tags), sorting and filters
- Archive, hidden from filling and password health
- Password expiry reminders ("Change the password by"), listed in
  password health
- One request per sync instead of one per vault and member
- Direct import from Bitwarden (JSON), 1Password (.1pux) and KeePass
  (.kdbx 3.1 and 4, and XML)
- Signed-in devices, with "sign out" and "sign out all other devices"
- Share one item's chosen fields by link, opened in a browser, with an
  expiry and a view limit
- Attached files, up to 5 MB each and 50 MB per account, stored in the
  database in encrypted pieces (larger files later, if needed)
- Exports are named `.blackboxus` (files named `.bbx` still import)
- A notice when a newer version is out, checked once a day through our
  server (`GET /v1/version`), with a link to the download page
- Browser extension: a fill menu next to login fields (Chrome, Edge,
  Brave), protected against pages hiding or covering it, and offers to
  save new or changed logins after signing in; both off until turned on

### 1.0: native apps, passkeys and autofill everywhere

All done, except what's marked as moved below.

- Android in Kotlin with Jetpack Compose, iPhone and iPad in SwiftUI,
  using the same Rust core for all encryption and sync
- Passkeys (see `docs/design/passkeys.md`), fingerprint unlock inside the
  fill sheet, Credential Exchange import and export
- The gaps people notice most next to other password managers (checked
  6 December 2026 against Bitwarden, 1Password, Proton Pass, Apple
  Passwords and Dashlane):
  - iPhone and iPad: a strong password suggested at sign-up, and new or
    changed logins saved, through the iOS 26.2 AutoFill APIs
  - Cards and addresses filled on Android, iPhone and in the browser
    extension, not only logins
  - Android: a login saved in an app is offered on the same company's
    website and the other way round, through the links apps publish
    (Digital Asset Links)
  - A clear warning before filling on a site that only looks like a saved
    one, instead of silently offering nothing
  - The browser extension fills forms inside embedded frames (banks and
    payment pages), checked against the page's own address
  - Sign-ins split across two screens (username, then password) saved as
    one login on Android and in the browser
  - The one-time code copied by itself after a login is filled, ready to
    paste on the next page
  - An in-app notice when the account signs in on a new device. The
    email has to wait: it needs a domain of our own set up for
    Cloudflare's email sending, since the server runs on workers.dev
  - A new device added by approving it from a signed-in phone (a QR
    code), instead of typing the Secret Key
  - Account settings: change the email address, a new Secret Key,
    two-step login with an authenticator app and backup codes (asked of
    new devices only), the sign-in history, how long copied passwords
    stay on the clipboard, apps and sites never to offer saving on,
    and whether screenshots are allowed
  - Passkey upgrades: a site may add a passkey by itself to the login
    whose password BlackBoxus just filled
- In-app updates: signed updates installed from the app on Windows,
  AppImage and Android (a notice and download link elsewhere). Built,
  and switched on once the update key is set; until then every app shows
  the notice and link. The native
  Android app keeps today's package name and signing key, so it installs
  over the current one and keeps everyone's data
- The rest of what was once planned for 1.1: the browser's own sign-in
  box, passkey upgrades and new passwords in the extension; looking at
  attached pictures in the app; generated passwords that fit a site's own
  rules; a "Runs out on" date for passports, warranties and the like
- Locking all your other devices from any of them
- Security keys as a second step, next to the authenticator app, on
  Android and computers
- Full history of each item, and acting on many items at once
- Several accounts on one device, one open at a time
- Quick search on computers, with an optional shortcut from any app
- Expiring cards and plain-http sites in Password health; a right-click
  menu in the browser extension
- Android: a lock tile in Quick Settings, and home screen widgets for
  quick picks (logins, codes and cards), form details, new passwords,
  what runs out next, dropping something in without unlocking, and
  locking every device. None ever shows a secret
- Toolchain: builds on Node 26 (the current long-term support version)
  with matching `@types/node`; the browser
  extension and the desktop app on TypeScript 7 (the desktop's Svelte
  files checked through Svelte's TypeScript 7 content mapper); every open
  Dependabot update applied or closed (jni 0.22 waits until the Android
  keyring store, which uses 0.21, moves to it)
- Our own site instead of GitHub for people using the app: downloads
  through links on blackboxus.pages.dev (`/get/android` and so on) that
  forward to the release files, so they can move later without changing
  any link; a "What's new" page built from the release notes; feedback and account deletion from
  inside the app. GitHub stays the home of the source code and of the
  checksums and build attestations, with one "Source code" link in the
  site's footer and the app's About screen

### Waiting for something outside the code

- An email when the account signs in on a new device: needs a domain for
  sending it
- Passkeys for Windows apps: needs the app packaged and signed as MSIX.
  Websites on Windows are covered by the browser extension
- Security keys on iPhone and iPad: needs Apple signing
- Passkey upgrades on iPhone: not possible while the AutoFill extension
  keeps no key of its own and has to ask before each use, which we prefer

### Next: reach

- Languages, starting with Hindi and other Indian languages
- One-time codes on Wear OS and Apple Watch

### Later, or decided first

- Before a wide public launch: an independent security audit and a bug
  bounty
- After Apple signing: the Safari extension
- Later: SSH keys, travel mode, self-hosting
- A web vault: needs a decision first, since the page's code would come
  from a server each time
- Not planned: filling through Android's accessibility service (too much
  access for a password manager), email aliases
