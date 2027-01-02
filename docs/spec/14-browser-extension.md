# 14. Browser Extension

## 14.1 Overview

The browser extension fills logins into web pages and offers to save logins the user signs in with. It holds no keys and no copy of any vault: it asks the desktop app on the same computer for one login at a time, when the user asks it to fill, and the app answers only while it is unlocked, only an extension the user paired, and only with logins saved for the page's site. A login submitted on a page goes to the app, which holds it until the user saves it or not.

```
page ◄── fill ── extension ── native messaging ──► host ── local socket ──► desktop app
                (service worker)                (the app's own executable,
                                                 started by the browser)
```

Chromium-based browsers (Chrome, Edge, Brave, Chromium) and Firefox 128 or later are supported. The fill menu on pages (14.6) needs Intersection Observer v2, which Firefox doesn't have yet, so Firefox fills from the toolbar and shows save offers there.

## 14.2 Transport

**Native messaging host.** The app registers a host named `com.blackboxus.desktop`. Its manifest names the app's own executable and allows only the extension's ID; the browser refuses every other extension. Chromium browsers and Firefox get separate manifests, since Chromium lists allowed extensions as `allowed_origins` (`chrome-extension://<id>/`) and Firefox as `allowed_extensions` (the add-on ID declared in the Firefox build's `browser_specific_settings`). On Windows each manifest's path is set, per user, under each browser's `NativeMessagingHosts` registry key (`Software\Mozilla\NativeMessagingHosts` for Firefox); no administrator rights are needed. Registration happens when the user turns on the browser extension in Settings, again at each start (an update may move the executable), and is removed when they turn it off.

When the browser starts the executable with an extension origin (`chrome-extension://…`) or an allowed Firefox add-on ID as an argument, it does nothing but relay messages between its standard input and output and the app's local socket. If the app is not running, it answers every message with `{"t":"error","code":"app_closed"}`.

**Local socket.** On Windows, a named pipe per Windows user, `\\.\pipe\blackboxus-browser-<user>`, whose access list allows only its owner and the system, and which refuses remote clients. Elsewhere (for development), a socket file in the user's runtime directory with mode `0600`.

**Framing.** Each message is UTF-8 JSON preceded by its length as a little-endian `u32`, as native messaging frames it. The app reads at most 64 KiB per message and writes at most 1 MiB.

## 14.3 Pairing

The extension and the app agree a 256-bit key once, when the user approves the browser in the app.

1. The extension generates a random 16-byte `id` and an ephemeral P-256 key pair, and sends `{"t":"pair","id","key","browser"}` (`key` is the uncompressed public key, 65 bytes; binary values are base64url without padding).
2. The app generates its own ephemeral key pair and answers `{"t":"pair","key"}`. Both sides compute:

```
shared     = ECDH-P256(own private key, other public key)          (32 bytes)
transcript = SHA-256("BlackBoxus v1 browser-pair" ‖ id ‖ extension_key ‖ app_key)
okm        = HKDF-SHA-256(salt = transcript, IKM = shared,
                          info = "BlackBoxus v1 browser-pair", L = 36)
key        = okm[0..32]
code       = u32be(okm[32..36]) mod 1 000 000, as six digits
```

3. Both show `code`. The app asks the user whether to allow the named browser, and to allow it only if the extension shows the same code. A program in the middle of the exchange would produce different codes on each side.
4. If the user allows it within two minutes, the app stores `id` and `key` in the operating system's credential store and answers `{"t":"paired"}`; otherwise `{"t":"error","code":"denied"}`. The extension stores `key` as a non-extractable Web Crypto key, so its bytes are never available to script again.

The app keeps one pairing per browser profile. Removing one in Settings, signing out, or turning the browser extension off forgets them.

## 14.4 Requests

Every later message is sealed with AES-256-GCM under the pairing key, with a random 96-bit nonce:

```
request  = {"t":"req","id","n":nonce,"c":AES-GCM(key, nonce, json, aad = "BlackBoxus v1 browser-request"  ‖ id)}
response = {"t":"res","n":nonce,      "c":AES-GCM(key, nonce, json, aad = "BlackBoxus v1 browser-response" ‖ id)}
```

A request the app cannot open is answered `{"t":"error","code":"unpaired"}`, and the extension forgets its pairing. The requests are:

| Request | Answer |
| --- | --- |
| `{"op":"status"}` | `{"unlocked","account"}` |
| `{"op":"logins","url"}` | `{"logins":[{"vault","vault_name","item","title","username"}],"lookalike"}`: logins whose website matches `url` (14.5), at most 50, no secrets. When there are none and the page looks like a saved site, `lookalike` is that site's domain, otherwise `null`. |
| `{"op":"fill","url","vault","item","top"?}` | `{"origin","username","password","totp"}`: the login's username, password and current one-time code, if it still matches `url`. `origin` is the page origin the extension must check before filling. For a sign-in frame inside a page, `url` is the frame's address and `top` the page's; the frame must be the same site as the page. |
| `{"op":"new_password","url","field":{"rules"?,"min"?,"max"?}}` | `{"origin","password"}`: a new password for the site (14.6.4), with what the page's field says: its `passwordrules`, `minlength` and `maxlength`. |
| `{"op":"copy_code","url","vault","item"}` | `{"copied"}`: copies the login's current one-time code to the clipboard, cleared again like any copy, if the login matches `url`; `{"error":"no_code"}` if it has none. |
| `{"op":"cards"}` | `{"cards":[{"vault","vault_name","item","title","last4","expiry"}]}`: saved cards, with no full number or security code. |
| `{"op":"fill_card","url","frames","agreed"?,"vault","item"}` | `{"name","number","expiry","month","year","code"}`: the card's details to fill into the `frames` of the page `url`, which must all be `https` (`{"error":"insecure"}` otherwise). If a frame is not the same site as the page and its origin is not in `agreed`: `{"error":"other_sites","sites":[…]}` with those origins, and no details. |
| `{"op":"addresses"}` | `{"addresses":[{"vault","vault_name","item","title","name","line"}]}`: saved addresses, `line` being the street and city. |
| `{"op":"fill_address","url","frames","agreed"?,"vault","item"}` | As `fill_card`, but `http` is allowed. The address's parts by name: `name`, `given_name`, `family_name`, `email`, `phone`, `street`, `line2`, `city`, `region`, `postal_code`, `country`, `company`. |
| `{"op":"passkey_list","origin","request"}` | `{"rp_id","passkeys":[{"vault","vault_name","item","title","user_name","display_name"}]}`: the passkeys `origin` may sign in with for its request (`PublicKeyCredentialRequestOptionsJSON`), no key (14.8). |
| `{"op":"passkey_create","origin","request"}` | `{"response","vault_name"}`: makes a passkey for the request (`PublicKeyCredentialCreationOptionsJSON`) and saves it; `response` is the answer for the page (`RegistrationResponseJSON`). `{"error":"exists"}` if the site already has one of ours for the account, `"unsupported"` for an algorithm we can't make. |
| `{"op":"passkey_upgrade","origin","request"}` | As `passkey_create`, for a passkey upgrade (14.8): only for the login the app itself last filled, within 5 minutes, for the same site and username, while it has no passkey yet and upgrades are not turned off. Otherwise an `error`, and the browser answers the page. |
| `{"op":"passkey_get","origin","request","vault","item"}` | `{"response"}`: the login's passkey signs the request (`AuthenticationResponseJSON`). |
| `{"op":"offer_save","url","username","password"}` | `{"offer","update","site","username"}`: a login just submitted on `url` (14.7), kept by the app as an offer. `offer` is `null` when the same login is already saved, and `update` is true when a login for the site and username exists with another password. |
| `{"op":"save","offer"}` | `{"saved","updated","vault_name"}`: saves an offer this pairing made. |
| `{"op":"discard","offer"}` | `{"discarded"}`: forgets an offer this pairing made. |

While the app is locked, `logins`, `fill`, `new_password`, `copy_code`, the card, address and passkey requests and `offer_save` answer `{"error":"locked"}`. A `fill` for a login that does not match the page answers `{"error":"no_match"}`: the app checks again rather than trusting the extension's choice. A `save` or `discard` for an offer that is unknown, expired, already answered or made by another pairing answers `{"error":"expired"}`.

Replaying a recorded request gains little: every answer is sealed to the pairing key, `save` and `discard` act once per offer, and a replayed `offer_save` only creates an offer the user still has to accept.

## 14.5 Which logins match a page

A login matches a page if one of its website fields names the same site:

- Only `https` and `http` pages are filled. A website saved without a scheme is read as `https`.
- Hosts with a registrable domain match if their registrable domains are equal, found with the Public Suffix List. So `accounts.example.com` matches `www.example.com`, but `alice.github.io` does not match `mallory.github.io`, and nothing matches a bare public suffix such as `co.uk`.
- IP addresses and single-label hosts such as `localhost` match only the same host and port.
- A port saved with the website must match the page's.
- A login saved for `https` is never offered to an `http` page. An `http` page is marked as not secure in the popup.

On Android, a login saved from another app's sign-in screen also has the address `androidapp://<package>?cert=<hex SHA-256 of the app's signing key>`. It is never matched to a web page. It matches a sign-in screen in that app only when the app is signed with that key; an address without `cert` (typed by hand) matches the package name alone.

## 14.6 Filling

Filling starts from one of four places:

- **The toolbar popup**, in the browser's own window, which pages can't cover or restyle.
- **The keyboard shortcut**, which fills the page's only login or opens the popup.
- **The right-click menu** on a text field, "Fill with BlackBoxus", which does the same. It is always there, so it does not show whether the page has a login.
- **The fill menu** next to a login field, if the user turned it on. It is off until then (14.6.1).

In each case, the extension first finds where the sign-in is: the page's top frame if it has visible sign-in fields, otherwise the first frame inside the page that does (many banks and shops put their sign-in in one). For a frame, the app checks that the login matches the frame's address and that the frame is the same site as the page, with the same registrable domain, and https if the page is; so another site can't embed a bank's sign-in frame and have the login filled there. The extension then runs one function in that frame, in the extension's isolated world, which:

- does nothing unless the page's origin is still the `origin` the app approved;
- fills only fields that are visible: not hidden, transparent, off-screen, disabled or read-only;
- fills the password into the first visible password field, and the username into the nearest visible text field before it; on a page with only a username field, the username; on a page with only a one-time code field, the code.

The password is requested at the moment of filling and is not kept by the extension.

When the login has a one-time code and the page didn't ask for it yet, the code usually comes on the next screen. The extension then asks the app to copy it (`copy_code`); the app puts it on the clipboard, cleared again after the time set for copies, and the popup or menu says it is ready to paste.

When a page or a frame in it has a payment card form or an address form, the popup also lists saved cards or addresses, and a click fills that form in every frame that has it, each frame checked against its own origin as above. Card forms are only filled on `https` pages and in `https` frames, so a card number never goes to a page anyone on the network can read. When such a frame is from another site, as a payment company's is, the app hands over nothing until the user has seen that site's name in the popup and agreed to it, or chosen to fill only the page itself: any site a page embeds, an advert included, could show a card form. Fields are found by their `autocomplete` token first, then by words in their name, ID or label; drop-down lists for month, year, region or country are matched by value or by the text shown. Cards and addresses are only filled from the popup, never from the in-page menu, so a page can't trigger a card fill by faking clicks.

When the page has no saved logins but looks like a site that has (14.5), the popup shows a warning, and a click on a login field opens a warning in the fill menu's place instead of logins: fake sign-in pages work this way.

### 14.6.1 Access to websites

Without the fill menu and save offers, the extension has no access to websites: it uses `activeTab`, which lets it act on the current tab only after the user's click or shortcut. Turning them on in the popup asks the browser for the optional host permissions `https://*/*` and `http://*/*`, in the browser's own prompt. The extension then registers its page script for those pages, in frames inside them too. The fill menu and save offers show only in the top frame; in other frames the script only passes on a login submitted there (14.7). Turning them off removes the permissions and the script.

### 14.6.2 The fill menu

A menu drawn inside a web page can be hidden or covered by that page to trick the user into clicking it: "DOM-based extension clickjacking", shown in 2025 against many password managers by making the menu, `<body>` or `<html>` transparent, covering it with elements that let clicks through, or covering it with popovers. Defences that check styles from page script were each bypassed in turn. The fill menu instead relies on the browser:

1. **It opens only for the user.** The page script opens it on a trusted click on a login field, or when the user moves focus into one with Tab; never when the page moves focus by itself, so a page can't make it appear under a resting pointer.
2. **It is an extension page.** The menu is `menu.html`, shown in an `<iframe>` inside a closed shadow root and in the top layer (`popover`). The page can't read or change anything inside it, so it never learns usernames; the page script itself is told only how many logins there are. `menu.html` is a web-accessible resource with `use_dynamic_url`, so pages can't probe for it by the extension's fixed ID.
3. **It is bound to the tab.** The page script gets a random one-time token for its tab from the extension and passes it to the frame in the URL fragment. The extension answers the menu only with that token, only for that tab, and only while the tab is on the site the menu was opened for. A page that frames `menu.html` itself gets nothing.
4. **It acts only when the browser confirms it is visible.** Inside the frame, an Intersection Observer v2 (`trackVisibility`) on the menu reports whether its pixels are shown unaltered: transparency of the frame or any ancestor in any document, filters, transforms, and anything painted over it (other elements, popovers, dialogs) all make it not visible. A click counts only if the menu has been fully visible for at least 500 ms, the click is trusted, and the pointer has moved over the menu since it appeared (keyboard use needs no pointer). Otherwise the menu says it may be covered and does nothing.
5. **Browsers without Intersection Observer v2 get no menu.** The page script checks for it, and Firefox's build doesn't include `menu.html`.

Even when the menu does fill, the filling function above still refuses invisible fields and other origins.

### 14.6.3 The browser's own sign-in box

Some sites, home routers among them, ask for a name and password before the page loads (HTTP authentication). With access to websites on (14.6.1), the extension answers those with `webRequest.onAuthRequired`:

1. Only for the page itself, never for a picture, script or frame inside it, and never for a proxy.
2. It asks the app for the logins of the page's address. With none, or no account, the browser's own box shows as usual.
3. Otherwise the user chooses in the same small window as for passkeys (14.8), which names the site and says when it isn't secure (`http`). Nothing is ever sent without that. "Type it myself" leaves it to the browser's box; Cancel or closing the window stops the page. While the app is locked, the window asks to unlock it first.
4. The app checks the login against the address again, and the answer is for that request alone. If the site turns it down, the browser's box shows instead of asking again.

### 14.6.4 New passwords

On a page with a field for a new password (`autocomplete="new-password"`, or two password fields), the popup offers to make one, if access to websites is on, so that saving it is offered once it's sent (14.7). The app follows the site's own rules: those Apple's list has for it (`crates/app-core/data/password-rules.txt`), or else the page's `passwordrules`, and the field's `minlength` and `maxlength` either way. Rules no password can meet are left alone. The password goes into the page itself or a frame of the same origin, into the new password fields only. It isn't offered on a page that looks like a saved site but isn't one.

## 14.7 Saving logins

When the website features are on, the page script notices a login being submitted in the page or in a frame inside it: a form submission, a click on a button in the same form as a filled password field (or anywhere on the page, for pages without forms), or Enter in a login field. It reads the password (on a sign-up or change form, the new one: the field marked `new-password`, or the second of three) and the username typed before it, and sends them to the extension, which passes them straight to the app as `offer_save`. The extension doesn't keep the password.

Some sign-ins ask for the username on one screen and the password on the next. When a form with one plain username field and no password is submitted, the page script sends the username, and the extension keeps it, in session storage, for that tab and origin for 5 minutes. If a password is then submitted on the same origin without a username, the offer uses that one, once.

The app checks the page is a web page and what is already saved for the site and username:

- the same password is saved already: no offer;
- another password is saved: an offer to update it;
- nothing is saved: an offer to save a new login, titled with the site's host (without `www.`) and with the page's origin, not its full address, as its website. The answer then lists the vaults it could go in, by ID and name, and the usual one (section 6.13); with more than one, the offer shows them in a dropdown, and `save` carries the one chosen.

The app keeps each offer in memory only, with the pairing that made it, for 5 minutes, and at most 8 at once. Locking forgets them all. The extension keeps the offer's ID, site, username and vaults' names (no password) in session storage, which is in memory and closed to page scripts, and shows a badge on its toolbar button.

Most sign-ins load a new page, so the offer is shown on the next page in the same tab, for up to 2 minutes: in a frame like the fill menu (14.6.2), with its own token, at the top right. **Save** acts only on a confirmed click, as in the fill menu; **Not now** needs none. In browsers without Intersection Observer v2, and after the 2 minutes, the offer is shown in the toolbar popup instead. Saving an update keeps the old password in the login's password history (field kind 13, spec section 6.3).

## 14.8 Passkeys

Passkeys are off until the user turns them on in the popup, which needs the same access to websites as the fill menu. Then two scripts run on secure pages, from the start of each page: one in the page's own world wraps `navigator.credentials.create()` and `.get()`, and one in the extension's world passes requests on. Only requests for a passkey (`publicKey`) come to BlackBoxus; anything else goes to the browser unchanged.

1. The page script sends the request as WebAuthn JSON. The extension takes the page's origin from the browser's record of the frame that asked, never from the page, and passes requests on only from `https` pages: from the page itself, or a frame of the same origin. A frame from another site, which the page may or may not allow to ask (WebAuthn's permissions policy), goes to the browser, which knows.
2. The app checks the site the request names (its RP ID) against that origin, as browsers do: the same host or one it is under, and a real registrable domain, never a public suffix. It builds the client data itself, with that origin and the request's challenge, so a site checking the answer sees the page it served.
3. Making a passkey, or signing in with one, asks the user in a small window of the extension's own: "Save a passkey for example.com?" with the account name and, where there is more than one, the vault to keep it in (asked for with `passkey_vaults`), or the site's passkeys to choose from. The page can't see, cover or click that window, and nothing in it is focused when it opens, so a key pressed for the page doesn't act there. "Use another device" hands the request back to the browser (the computer's own passkeys, a phone, a security key); closing the window or Cancel refuses it (`NotAllowedError`). A page that gives up (its `AbortSignal`) closes the window.
4. A sign-in with no passkey of ours for the site goes straight to the browser, with no window. While the app is locked, the window asks the user to unlock it and try again.
5. A sign-in field's suggestions (`mediation: "conditional"`): the browser's own suggestions stay, and BlackBoxus's passkeys for the site are listed first in the fill menu (14.6.2) when the user clicks the field. Whichever is chosen first answers the page.
6. A passkey upgrade (`create()` with `mediation: "conditional"`) lets a site add a passkey to a login without interrupting. BlackBoxus makes one without asking only within 5 minutes of filling that very login's password in the same tab, on the same origin, for an account of the same name, with the app unlocked, and once per fill. The popup then says so. Anything else goes to the browser.
7. To be offered, the browser has to say a passkey provider is there, so `isUserVerifyingPlatformAuthenticatorAvailable()` answers true while passkeys are on, and `getClientCapabilities()` says so too.

The passkeys are the same items as on Android and iPhone (`crates/app-core/src/passkey.rs`), so they work on the user's other devices. The answer says the user was verified: BlackBoxus has to be unlocked, with the master password or the computer's own unlock (Windows Hello, Touch ID), and the user has chosen in the window.

## 14.9 Security considerations

- **Other extensions and web pages** cannot reach the host: the browser starts it only for the allowed extension ID. The extension accepts messages only from itself: its popup for everything, its page script only to ask whether to open a frame and to pass on a submitted login, and its menu frame only with the token for its tab, and its passkey window only with the one-time ID of the request it was opened for.
- **A page that wants the user's usernames** can't read them: they are only ever in the menu frame or the popup. It learns only whether the menu opened.
- **A page that submits made-up logins** can create offers, which the user has to accept. An accepted update keeps the old password in the history.
- **Other users of the computer** cannot open the named pipe.
- **Programs running as the same user** can already read the app's memory and the browser's storage. The pairing key, kept in the credential store, does not protect against them, and nothing on the computer can.
- **Phishing.** Matching by registrable domain means a look-alike domain gets no offer, which is itself a warning sign. A user can still copy a password by hand.
- **Subdomains** of a site share its logins. A site that hosts other people's pages on its own subdomains, and is not in the Public Suffix List, could have them offered there; users can save a more specific address with a port, or keep such logins in a separate vault.
- **A page that wants a passkey** for another site can't have one: the origin comes from the browser and the app checks the site against it. A page can make the window open, one at a time per tab, but gets nothing unless the user chooses in it.
- **A page that asks for a passkey upgrade** by itself gets one only for the login the user just had filled there, for that same site, so all it gains is another way in to an account it already serves.
- **Compromised page after filling.** Whatever is filled into a page can be read by that page's script, as with any password entry.

## 14.10 Tests

`docs/spec/vectors/14-browser.json` holds a pairing exchange with fixed keys and a sealed request and answer. It is checked by the app (Rust), by the extension's own tests (Web Crypto, under Node.js), and independently by `tools/vectors/verify_browser.py` (OpenSSL). The app's tests also cover matching, framing and message parsing. The whole path has been run end to end with Chromium, the extension, the app and a local server: pairing with the code, listing and filling a login, nothing offered on another origin, and nothing while locked. The app's handling of save offers is tested against a local server with real vaults: offered, saved, updated with the old password kept, declined, refused to another pairing, and forgotten on locking. The fill menu and save offers are tested in Chromium against pages that hide or cover the menu in each way described in 14.6.2. The browser's own sign-in box and passkey upgrades are tested in Chromium with the app replaced: signing in, nothing for a picture, a wrong password not offered twice, cancelling, unlocking first, and an upgrade only for the login just filled. Passkeys are tested against a local server through the app: made for a page, refused for another site and for pages that aren't secure, refused again for an excluded account, listed and signed, and nothing while locked; the answers are checked with SimpleWebAuthn's server code as a site would. The extension's passkey path is tested in Chromium with a site using SimpleWebAuthn's browser code: making and signing in through the window, "Use another device", closing the window, an excluded account, unlocking, a frame from another site, the page giving up, and a sign-in field's suggestions in the fill menu.
