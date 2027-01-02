// The toolbar popup, in the browser's own window, which pages cannot cover
// or restyle. It fills logins, answers save offers, and turns the fill
// menu and save offers on websites on or off.

import type { AddressChoice, CardChoice, LoginChoice, Offer, PairingState, Upgraded, View } from "./background.js";
import { saveTo, unpicked } from "./save-to.js";

/** The access the website features need; see background.ts. */
const SITES: chrome.permissions.Permissions = { origins: ["https://*/*", "http://*/*"] };

const main = document.getElementById("main") as HTMLElement;
const site = document.getElementById("site") as HTMLElement;
const offerBox = document.getElementById("offer") as HTMLElement;
const sitesBox = document.getElementById("sites") as HTMLElement;

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  text?: string,
  cls?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (cls) node.className = cls;
  return node;
}

function show(...nodes: Node[]) {
  main.replaceChildren(...nodes);
}

function send<T>(message: object): Promise<T> {
  return chrome.runtime.sendMessage(message) as Promise<T>;
}

function message(title: string, body: string, action?: [string, () => void]) {
  const nodes: Node[] = [el("h1", title), el("p", body)];
  if (action) {
    const button = el("button", action[0], "primary");
    button.addEventListener("click", action[1]);
    nodes.push(button);
  }
  show(...nodes);
}

async function refresh() {
  render(await send<View>({ cmd: "state" }));
}

function render(view: View) {
  site.textContent = view.view === "logins" ? view.site : "";
  if (view.view === "logins" || view.view === "no_page") {
    void renderSites();
    void renderOffer();
  } else {
    sitesBox.replaceChildren();
    offerBox.replaceChildren();
  }
  switch (view.view) {
    case "unpaired":
      return renderPairing(view.pairing);
    case "app_closed":
      return message(
        "Open BlackBoxus",
        "Make sure the BlackBoxus app is open on this computer, with Browser extension turned on in its Settings.",
        ["Try again", refresh],
      );
    case "disabled":
      return message(
        "Turn on the browser extension",
        "In the BlackBoxus app, open Settings and turn on Browser extension.",
        ["Try again", refresh],
      );
    case "no_account":
      return message("Set up BlackBoxus first", "Sign in to the BlackBoxus app on this computer.");
    case "locked":
      return message("BlackBoxus is locked", "Unlock the app on this computer, then try again.", [
        "Try again",
        refresh,
      ]);
    case "no_page":
      return message("Nothing to fill here", "BlackBoxus fills logins on web pages.");
    case "error":
      return message("Something went wrong", view.message, ["Try again", refresh]);
    case "other_sites":
      return renderOtherSites(view);
    case "logins":
      return renderLogins(view.logins, view.insecure, view.site, view.lookalike, view.cards, view.addresses, view.fresh);
  }
}

/** A row with a mark, two lines and a Fill button. */
function row(mark: string, title: string, sub: string, label: string, act: (button: HTMLButtonElement) => void) {
  const item = el("li");
  const avatar = el("span", (mark.trim()[0] ?? "?").toUpperCase(), "avatar");
  const who = el("span", undefined, "who");
  who.append(el("span", title), el("span", sub, "sub"));
  const button = el("button", "Fill", "primary");
  button.setAttribute("aria-label", label);
  button.addEventListener("click", () => act(button));
  item.append(avatar, who, button);
  return item;
}

/** Fills a card or an address; the popup closes once it's done. */
async function fillDetails(
  kind: "card" | "address",
  choice: { vault: string; item: string },
  button: HTMLButtonElement,
  others: { agreed?: string[]; skipped?: string[] } = {},
) {
  button.disabled = true;
  const result = await send<"filled" | "failed" | View>({
    cmd: "fill_details",
    kind,
    vault: choice.vault,
    item: choice.item,
    ...others,
  });
  if (result === "filled") {
    window.close();
  } else if (result === "failed") {
    button.disabled = false;
    button.textContent = "No form found";
  } else {
    render(result);
  }
}

/** The form is in frames of other sites: says whose, and asks. */
function renderOtherSites(view: Extract<View, { view: "other_sites" }>) {
  const what = view.kind === "card" ? "card" : "address";
  const names = view.sites.map((s) => s.replace(/^https:\/\//, ""));
  const nodes: Node[] = [
    el("h1", `Fill your ${what} for ${names.length === 1 ? "another site" : "other sites"}?`),
    el(
      "p",
      `The ${what} form on ${view.site} ${view.own ? "is partly" : "is"} from ${names.join(", ")}. Shops often use a payment company this way. Go on only if you recognize the name.`,
      "warn",
    ),
  ];
  const go = el("button", `Fill ${what}`, "primary");
  go.addEventListener("click", () => void fillDetails(view.kind, view, go, { agreed: view.sites }));
  nodes.push(go);
  if (view.own) {
    const only = el("button", `Only on ${view.site}`);
    only.addEventListener("click", () => void fillDetails(view.kind, view, only, { skipped: view.sites }));
    nodes.push(only);
  }
  const back = el("button", "Cancel");
  back.addEventListener("click", () => void refresh());
  nodes.push(back);
  show(...nodes);
}

/** The cards and addresses for the page's forms, when it has them. */
function detailsSections(cards: CardChoice[] | null, addresses: AddressChoice[] | null): Node[] {
  const nodes: Node[] = [];
  if (cards) {
    nodes.push(el("h2", "Cards"));
    if (cards.length === 0) {
      nodes.push(el("p", "No cards saved. Add one in the BlackBoxus app.", "small"));
    } else {
      const list = el("ul");
      for (const c of cards) {
        const sub = [c.last4 ? `•••• ${c.last4}` : "", c.expiry, c.vault_name].filter(Boolean).join(" · ");
        list.append(row(c.title, c.title, sub, `Fill card ${c.title}`, (b) => void fillDetails("card", c, b)));
      }
      nodes.push(list);
    }
  }
  if (addresses) {
    nodes.push(el("h2", "Addresses"));
    if (addresses.length === 0) {
      nodes.push(el("p", "No addresses saved. Add one in the BlackBoxus app.", "small"));
    } else {
      const list = el("ul");
      for (const a of addresses) {
        const sub = [a.line, a.vault_name].filter(Boolean).join(" · ");
        list.append(
          row(a.name || a.title, a.name || a.title, sub, `Fill address ${a.title}`, (b) => void fillDetails("address", a, b)),
        );
      }
      nodes.push(list);
    }
  }
  return nodes;
}

function renderLogins(
  logins: LoginChoice[],
  insecure: boolean,
  site: string,
  lookalike: string | null,
  cards: CardChoice[] | null,
  addresses: AddressChoice[] | null,
  fresh: boolean,
) {
  const nodes: Node[] = [];
  if (lookalike) {
    nodes.push(
      el(
        "p",
        `Careful: ${site} looks like ${lookalike}, where you have logins saved, but it isn't the same site. Fake sign-in pages work this way. Check the address before typing anything.`,
        "warn",
      ),
    );
  }
  if (insecure) {
    nodes.push(el("p", "This page isn't secure. Anyone on your network could see what you send.", "warn"));
  }
  const details = detailsSections(cards, addresses);
  // Not on a page pretending to be another site.
  if (fresh && !lookalike) {
    const make = el("button", "Make a new password", "primary");
    make.addEventListener("click", async () => {
      make.disabled = true;
      const result = await send<"filled" | "failed" | View>({ cmd: "fill_new" });
      if (result === "filled") {
        show(el("h1", "Filled"), el("p", "A new strong password is in the form. When you send it, BlackBoxus offers to save it."));
        setTimeout(() => window.close(), 3500);
      } else if (result === "failed") {
        make.disabled = false;
        make.textContent = "No form found";
      } else {
        render(result);
      }
    });
    nodes.push(el("p", "This page asks for a new password.", "small"), make);
  }
  if (logins.length === 0) {
    // A checkout or delivery form: its cards and addresses are what matter.
    if (details.length > 0) return show(...nodes, ...details);
    if (fresh && !lookalike) return show(...nodes);
    nodes.push(el("h1", "No logins for this site"), el("p", "Add one in the BlackBoxus app, with this site's address."));
    return show(...nodes);
  }
  const list = el("ul");
  for (const login of logins) {
    const item = el("li");
    const avatar = el("span", (login.title.trim()[0] ?? "?").toUpperCase(), "avatar");
    const who = el("span", undefined, "who");
    who.append(el("span", login.title || login.username), el("span", `${login.username} · ${login.vault_name}`, "sub"));
    const button = el("button", "Fill", "primary");
    button.setAttribute("aria-label", `Fill ${login.title}`);
    button.addEventListener("click", async () => {
      button.disabled = true;
      const result = await send<"filled" | "copied" | "failed" | View>({ cmd: "fill", vault: login.vault, item: login.item });
      if (result === "filled") {
        window.close();
      } else if (result === "copied") {
        // The page will ask for the code next: it's ready to paste.
        show(el("h1", "Filled"), el("p", "The one-time code is copied, ready to paste on the next screen."));
        setTimeout(() => window.close(), 2500);
      } else if (result === "failed") {
        button.disabled = false;
        button.textContent = "No form found";
      } else {
        render(result);
      }
    });
    item.append(avatar, who, button);
    list.append(item);
  }
  nodes.push(list, ...details);
  show(...nodes);
}

function renderPairing(state: PairingState | null) {
  if (!state || state.status === "denied" || state.status === "failed") {
    const body =
      state?.status === "denied"
        ? "The app didn't allow this browser. Turn on Browser extension in BlackBoxus Settings, then pair again."
        : state?.status === "failed"
          ? "Couldn't reach the BlackBoxus app. Make sure it's open, with Browser extension turned on in Settings."
          : "Connect this browser to the BlackBoxus app on this computer. Your passwords stay in the app; the extension asks for one only when you fill it.";
    return message("Pair with BlackBoxus", body, ["Pair", startPairing]);
  }
  if (state.status === "paired") return void refresh();
  const nodes: Node[] = [el("h1", "Check the code")];
  if (state.code) {
    nodes.push(
      el("p", "BlackBoxus is asking whether to allow this browser. Allow it only if the app shows this code:"),
      el("div", `${state.code.slice(0, 3)} ${state.code.slice(3)}`, "code"),
      el("p", "Waiting for you to allow it in the app…", "small"),
    );
  } else {
    nodes.push(el("p", "Asking the app…"));
  }
  show(...nodes);
  setTimeout(async () => renderPairing(await send<PairingState | null>({ cmd: "pairing" })), 800);
}

/** A login submitted on this tab, waiting to be saved or not. */
async function renderOffer() {
  const offer = await send<Offer | null>({ cmd: "pending_save" });
  if (!offer) {
    // A passkey a site added to the login just filled (spec 14.8).
    const added = await send<Upgraded | null>({ cmd: "upgraded" });
    if (!added) return offerBox.replaceChildren();
    return offerBox.replaceChildren(
      el("p", `Passkey added for ${added.site}`, "offer-title"),
      el("p", `The site added a passkey to ${added.user}. It's in your vault with the login, and your password still works.`, "small"),
    );
  }
  const save = el("button", offer.update ? "Update" : "Save", "primary");
  const later = el("button", "Not now");
  const vault = saveTo(offer.vaults, offer.chosen);
  const answer = async (keep: boolean) => {
    if (keep && unpicked(vault)) return;
    save.disabled = later.disabled = true;
    const result = await send<{ saved?: boolean; vault_name?: string; error?: string }>({
      cmd: "save_answer",
      keep,
      vault: vault?.value,
    });
    if (keep && result?.saved) {
      offerBox.replaceChildren(el("p", `Saved in ${result.vault_name ?? "BlackBoxus"}.`, "small"));
      void refresh();
    } else if (keep && result?.error === "locked") {
      save.disabled = later.disabled = false;
      render({ view: "locked" });
    } else if (keep) {
      offerBox.replaceChildren(el("p", "That login could no longer be saved. Sign in again to be offered it again.", "small"));
    } else {
      offerBox.replaceChildren();
    }
  };
  save.addEventListener("click", () => void answer(true));
  later.addEventListener("click", () => void answer(false));
  const row = el("div", undefined, "row");
  if (vault) row.append(vault);
  row.append(later, save);
  offerBox.replaceChildren(
    el("p", offer.update ? `Update the password for ${offer.site}?` : `Save this login for ${offer.site}?`, "offer-title"),
    el("p", offer.username || "No username", "small"),
    row,
  );
}

/** Turning the website features on asks the browser for access to
 *  websites, so the user sees exactly what is being allowed. */
async function renderSites() {
  const status = await send<{ on: boolean; menu: boolean }>({ cmd: "sites" });
  if (!status) return;
  const what = status.menu
    ? "a fill menu on login fields, and offers to save logins you sign in with"
    : "offers to save logins you sign in with";
  const text = status.on
    ? `On: ${what}.`
    : `Turn on ${what}. Your browser will ask to let BlackBoxus read and change pages you visit.`;
  const button = el("button", status.on ? "Turn off" : "Turn on");
  button.addEventListener("click", async () => {
    button.disabled = true;
    try {
      if (status.on) await chrome.permissions.remove(SITES);
      else await chrome.permissions.request(SITES);
    } finally {
      // The background script follows the change; show where it landed.
      setTimeout(() => void renderSites(), 300);
    }
  });
  sitesBox.replaceChildren(el("p", text, "small"), button);
  if (status.on) void renderPasskeys();
}

/** Passkeys on websites: off until turned on, and only with the website
 *  features on, as they need the same access to pages. */
async function renderPasskeys() {
  const status = await send<{ on: boolean }>({ cmd: "passkeys" });
  if (!status) return;
  const text = status.on
    ? "Passkeys: on. Sites that ask for a passkey can save one in BlackBoxus and sign in with it."
    : "Passkeys: off. Turn on to save passkeys in BlackBoxus and sign in with them.";
  const button = el("button", status.on ? "Turn off" : "Turn on");
  button.addEventListener("click", async () => {
    button.disabled = true;
    await send({ cmd: "passkeys_set", keep: !status.on });
    void renderSites();
  });
  const line = el("div", undefined, "line");
  line.append(el("p", text, "small"), button);
  sitesBox.append(line);
}

async function startPairing() {
  renderPairing(await send<PairingState>({ cmd: "pair" }));
}

refresh();
