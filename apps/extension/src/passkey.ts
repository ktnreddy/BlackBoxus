// The passkey window (spec 14.8): a small browser window of its own, which
// the page that asked can't see, cover or click. It asks before making a
// passkey, or lists the page's passkeys to sign in with, and always offers
// to hand the request back to the browser ("Use another device": the
// computer's own passkeys, a phone, a security key).

import type { LoginChoice, PasskeyChoice, PasskeyView } from "./background.js";
import { saveTo, unpicked } from "./save-to.js";

const id = location.hash.slice(1);
const main = document.getElementById("main") as HTMLElement;
const siteBox = document.getElementById("site") as HTMLElement;
const other = document.getElementById("other") as HTMLElement;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (cls) node.className = cls;
  return node;
}

type Reply = PasskeyView | { done: true } | { locked: true } | { error: string } | { waiting: true } | null;

function send(message: object): Promise<Reply> {
  return (chrome.runtime.sendMessage({ ...message, id }) as Promise<Reply>).catch(() => null);
}

const hint = el("p", "", "warn");

/** Sends a step and shows what follows; the window closes when done. */
async function step(message: object, button?: HTMLButtonElement) {
  if (button) button.disabled = true;
  const reply = await send(message);
  if (button) button.disabled = false;
  if (!reply || "done" in reply) return window.close();
  // A full view first: it has a `locked` field of its own.
  if ("kind" in reply) return render(reply);
  if ("locked" in reply) return render({ ...current, locked: true });
  if ("error" in reply) {
    hint.textContent = reply.error;
  }
}

let current: PasskeyView = { kind: "get", site: "", user: "", passkeys: [], locked: false };

function footer() {
  const basic = current.kind === "basic";
  const elsewhere = el("button", basic ? "Type it myself" : "Use another device");
  elsewhere.title = basic
    ? "Let the browser ask for the name and password"
    : "Let the browser ask instead: this computer's own passkeys, a phone or a security key";
  elsewhere.addEventListener("click", () => void step({ cmd: "passkey_other" }, elsewhere));
  const cancel = el("button", "Cancel");
  cancel.addEventListener("click", () => void step({ cmd: "passkey_cancel" }, cancel));
  other.replaceChildren(elsewhere, cancel);
}

function locked(view: PasskeyView) {
  const retry = el("button", "Try again", "primary");
  retry.addEventListener("click", () => void step({ cmd: "passkey_retry" }, retry));
  const what =
    view.kind === "basic" ? `sign in to ${view.site}` : view.kind === "create" ? `save a passkey for ${view.site}` : `sign in to ${view.site} with a passkey`;
  main.replaceChildren(
    el("h1", "BlackBoxus is locked"),
    el("p", `Unlock the app on this computer to ${what}, then try again.`),
    retry,
    hint,
  );
}

function create(view: PasskeyView) {
  const save = el("button", "Save passkey", "primary");
  const vault = saveTo(view.vaults, view.chosen);
  save.addEventListener("click", () => {
    if (!unpicked(vault)) void step({ cmd: "passkey_use", vault: vault?.value }, save);
  });
  const account = el("div", undefined, "account");
  account.append(el("span", view.user || "No account name given", "name"), el("span", view.site, "small"));
  main.replaceChildren(
    el("h1", `Save a passkey for ${view.site}?`),
    el(
      "p",
      "You'll sign in with it instead of a password. BlackBoxus keeps it in your vault, with the site's login if you have one, so it works on your other devices too.",
    ),
    account,
    ...(vault ? [vault] : []),
    save,
    hint,
  );
}

function choose(view: PasskeyView) {
  const list = el("ul");
  for (const p of view.passkeys) list.append(row(p));
  main.replaceChildren(el("h1", `Sign in to ${view.site}`), el("p", "With a passkey saved in BlackBoxus:"), list, hint);
}

function row(p: PasskeyChoice): HTMLLIElement {
  return entry(p, p.user_name || p.display_name || p.title, p.title);
}

function entry(p: PasskeyChoice | LoginChoice, name: string, title: string): HTMLLIElement {
  const item = el("li");
  const avatar = el("span", (name.trim()[0] ?? "?").toUpperCase(), "avatar");
  const who = el("span", undefined, "who");
  who.append(el("span", name), el("span", `${title} · ${p.vault_name}`, "sub"));
  const use = el("button", "Use", "primary");
  use.setAttribute("aria-label", `Sign in as ${name}`);
  use.addEventListener("click", () => void step({ cmd: "passkey_use", vault: p.vault, item: p.item }, use));
  item.append(avatar, who, use);
  return item;
}

/** A page that asks for a name and password before it loads. */
function basic(view: PasskeyView) {
  const list = el("ul");
  for (const l of view.logins ?? []) list.append(entry(l, l.username || l.title, l.title));
  main.replaceChildren(el("h1", `Sign in to ${view.site}`), el("p", "This site asks for a name and password before it opens. Use a login saved in BlackBoxus:"));
  if (view.insecure) main.append(el("p", "This site isn't secure (http), so others on the network could read the password.", "warn"));
  main.append(list, hint);
}

/** Nothing is focused to start with: the window opens at the page's
 *  request, so a key pressed for the page must not act here. */
function render(view: PasskeyView) {
  current = view;
  hint.textContent = "";
  siteBox.textContent = view.site;
  footer();
  if (view.locked) return locked(view);
  if (view.kind === "basic") return basic(view);
  if (view.kind === "create") return create(view);
  return choose(view);
}

addEventListener("keydown", (e) => {
  if (e.key === "Escape") void step({ cmd: "passkey_cancel" });
});

// Chrome stops an idle extension after about 30 seconds, which would drop
// the request while the user reads this; any message keeps it going.
setInterval(() => void send({ cmd: "passkey_ping" }), 20_000);

void step({ cmd: "passkey_view" });
