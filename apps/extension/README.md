# BlackBoxus browser extension

Fills logins from the BlackBoxus desktop app in Chrome, Edge, Brave and
Firefox. It holds no keys and no vault: it asks the app for one login at a
time, when you click Fill, and the app answers only while unlocked and only with
logins saved for the page's site. See `docs/spec/14-browser-extension.md`
for the protocol and `docs/desktop.md` for how to load it.

```sh
npm ci
npm run check   # type-checks
npm test        # checks the crypto against docs/spec/vectors/14-browser.json
npm run build   # writes dist/ (Chrome, Edge, Brave) and dist-firefox/ (Firefox)
```

Permissions: `nativeMessaging` (to reach the app), `activeTab` and
`scripting` (to fill the current tab, only after you click or use the
shortcut), `contextMenus` ("Fill with BlackBoxus" on a right-click), and
`storage` (session storage, in memory, for save offers and
the fill menu's one-time tokens; never passwords). Out of the box it has no
content scripts and no access to any site.

Turning on "a fill menu on login fields, and offers to save logins" in the
popup asks for the optional host permissions `https://*/*` and
`http://*/*`, and registers `content.js` in pages' top frames. The menu is
`menu.html` in a frame, and acts only on clicks the browser confirms it
was fully visible for (spec section 14.6.2). Firefox has no Intersection
Observer v2 yet, so its build shows save offers in the popup and no menu
in pages.
