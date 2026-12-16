// The extension's service worker: pairs with the app, asks it for logins,
// and fills them when the user asks. It keeps no passwords: each one is
// requested at the moment of filling and dropped straight after, and a
// login submitted on a page goes straight to the app, which holds it until
// the user saves it or not.

import { b64, unb64, utf8 } from "./codec.js";
import { derivePairing, ephemeralKey, importKey, open, seal, sharedSecret } from "./crypto.js";
import { fillForm, fillLogin, probeFields, type FillResult, type Probe } from "./fill.js";
import { AppUnavailable, Connection } from "./native.js";
import { forgetPairing, loadPairing, savePairing, type Paired } from "./store.js";

/** A login offered for the current page. Carries no secrets. */
export interface LoginChoice {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  username: string;
}

/** A card offered for a card form: the last four digits only. */
export interface CardChoice {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  last4: string;
  expiry: string;
}

/** An address offered for an address form: who and where, briefly. */
export interface AddressChoice {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  name: string;
  line: string;
}

/** What the popup should show. */
export type View =
  | { view: "unpaired"; pairing: PairingState | null }
  | { view: "app_closed" | "disabled" | "locked" | "no_account" }
  | { view: "no_page" }
  | {
      view: "logins";
      site: string;
      insecure: boolean;
      logins: LoginChoice[];
      lookalike: string | null;
      /** Offered when the page has a card form, or an address form. */
      cards: CardChoice[] | null;
      addresses: AddressChoice[] | null;
    }
  | { view: "error"; message: string };

export interface PairingState {
  code: string | null;
  status: "starting" | "waiting" | "paired" | "denied" | "failed";
}

let pairing: PairingState | null = null;

/** Sends one sealed request and returns the app's answer. */
async function ask(conn: Connection, p: Paired, body: object): Promise<Record<string, unknown>> {
  const { nonce, sealed } = await seal(p.key, p.id, "request", utf8(JSON.stringify(body)));
  conn.send({ t: "req", id: b64(p.id), n: b64(nonce), c: b64(sealed) });
  const reply = await conn.next(15_000);
  if (reply.t === "error") throw new AppUnavailable(reply.code);
  if (reply.t !== "res") throw new AppUnavailable("malformed");
  const plain = await open(p.key, p.id, "response", unb64(reply.n), unb64(reply.c));
  return JSON.parse(new TextDecoder().decode(plain)) as Record<string, unknown>;
}

/** Runs `job` with a connection and the pairing, turning failures into a view. */
async function withApp(job: (conn: Connection, p: Paired) => Promise<View>): Promise<View> {
  const p = await loadPairing();
  if (!p) return { view: "unpaired", pairing };
  const conn = new Connection();
  try {
    return await job(conn, p);
  } catch (e) {
    if (e instanceof AppUnavailable) {
      switch (e.code) {
        case "unpaired":
          // The app forgot this browser (removed in Settings, or turned off).
          await forgetPairing();
          return { view: "unpaired", pairing: null };
        case "disabled":
          return { view: "disabled" };
        case "app_closed":
        case "not_installed":
        case "timeout":
          return { view: "app_closed" };
      }
    }
    return { view: "error", message: "Something went wrong. Try again." };
  } finally {
    conn.close();
  }
}

async function activeTab(): Promise<chrome.tabs.Tab | undefined> {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  return tab;
}

function webPage(url: string | undefined): URL | null {
  if (!url) return null;
  try {
    const u = new URL(url);
    return u.protocol === "https:" || u.protocol === "http:" ? u : null;
  } catch {
    return null;
  }
}

async function state(): Promise<View> {
  const tab = await activeTab();
  return withApp(async (conn, p) => {
    const status = await ask(conn, p, { op: "status" });
    if (!status.account) return { view: "no_account" };
    if (!status.unlocked) return { view: "locked" };
    const page = webPage(tab?.url);
    if (!page) return { view: "no_page" };
    const answer = await ask(conn, p, { op: "logins", url: page.href });
    if (answer.error === "locked") return { view: "locked" };
    const forms = tab?.id ? await probe(tab.id) : [];
    const has = (part: "card" | "address") => forms.some((f) => f.probe[part]);
    const cards = has("card") ? ((await ask(conn, p, { op: "cards" })).cards as CardChoice[] | undefined) ?? [] : null;
    const addresses = has("address")
      ? ((await ask(conn, p, { op: "addresses" })).addresses as AddressChoice[] | undefined) ?? []
      : null;
    return {
      view: "logins",
      cards,
      addresses,
      site: page.hostname,
      insecure: page.protocol === "http:",
      logins: (answer.logins as LoginChoice[] | undefined) ?? [],
      lookalike: typeof answer.lookalike === "string" ? answer.lookalike : null,
    };
  });
}

function browserName(): string {
  const brands = (navigator as Navigator & { userAgentData?: { brands: { brand: string }[] } })
    .userAgentData?.brands.map((b) => b.brand) ?? [];
  if (brands.includes("Microsoft Edge")) return "Microsoft Edge";
  if (brands.includes("Brave")) return "Brave";
  if (brands.includes("Google Chrome")) return "Google Chrome";
  return "Chromium";
}

/** Starts pairing. Resolves once the code is known; the user then approves
 *  in the app, and `pairing.status` follows. */
async function pair(): Promise<PairingState> {
  if (pairing && (pairing.status === "starting" || pairing.status === "waiting")) return pairing;
  pairing = { code: null, status: "starting" };
  const current = pairing;
  const conn = new Connection();
  try {
    const id = crypto.getRandomValues(new Uint8Array(16));
    const mine = await ephemeralKey();
    conn.send({ t: "pair", id: b64(id), key: b64(mine.public), browser: browserName() });
    const offer = await conn.next(10_000);
    if (offer.t !== "pair") throw new AppUnavailable(offer.t === "error" ? offer.code : "malformed");
    const appKey = unb64(offer.key);
    const shared = await sharedSecret(mine.pair.privateKey, Uint8Array.from(appKey));
    const { keyBytes, code } = await derivePairing(id, mine.public, appKey, shared);
    const key = await importKey(keyBytes);
    keyBytes.fill(0);
    current.code = code;
    current.status = "waiting";
    // The user has two minutes to check the code and allow it in the app.
    void conn
      .next(125_000)
      .then(async (answer) => {
        if (answer.t === "paired") {
          await savePairing({ id, key });
          current.status = "paired";
        } else {
          current.status = "denied";
        }
      })
      .catch(() => (current.status = "failed"))
      .finally(() => conn.close());
  } catch (e) {
    conn.close();
    current.status = e instanceof AppUnavailable && e.code === "disabled" ? "denied" : "failed";
  }
  return current;
}

/** How a fill went: "copied" when it filled and the login's one-time
 *  code, which the page didn't ask for yet, went to the clipboard. */
export type Filled = "filled" | "copied" | "failed";

/** Fills one login into the active tab. */
async function fill(vault: string, item: string): Promise<Filled | View> {
  const tab = await activeTab();
  return tab?.id ? fillTab(tab.id, tab.url, vault, item) : "failed";
}

/** What each frame of a tab holds, for the frames the extension can
 *  reach; web pages only. */
async function probe(tabId: number): Promise<{ frameId: number; url: URL; probe: Probe }[]> {
  const probes = await chrome.scripting
    .executeScript({ target: { tabId, allFrames: true }, func: probeFields })
    .catch(() => []);
  const found: { frameId: number; url: URL; probe: Probe }[] = [];
  for (const p of probes) {
    const result = p.result as Probe | undefined;
    const url = webPage(result?.url);
    if (result && url) found.push({ frameId: p.frameId, url, probe: result });
  }
  return found;
}

/** The frame of a tab to fill: the page itself if it has sign-in fields,
 *  otherwise the first frame in it that does (many banks and shops put
 *  their sign-in in one). Frames the extension can't reach are skipped. */
async function frameToFill(tabId: number, page: URL): Promise<{ frameId: number; url: string }> {
  const withFields = (await probe(tabId)).filter((p) => p.probe.fields);
  const top = withFields.find((p) => p.frameId === 0);
  const frame = top ?? withFields[0];
  return frame ? { frameId: frame.frameId, url: frame.url.href } : { frameId: 0, url: page.href };
}

/** Fills a card or an address into every frame of the active tab that has
 *  that form: card forms are often split over several frames of a payment
 *  provider. Cards only on secure pages, in secure frames. */
async function fillDetails(kind: "card" | "address", vault: string, item: string): Promise<Filled | View> {
  const tab = await activeTab();
  const page = webPage(tab?.url);
  if (!tab?.id || !page) return "failed";
  const tabId = tab.id;
  if (kind === "card" && page.protocol !== "https:") {
    return { view: "error", message: "Cards are filled only on secure pages (https)." };
  }
  const frames = (await probe(tabId)).filter(
    (f) => f.probe[kind] && (kind === "address" || f.url.protocol === "https:"),
  );
  if (frames.length === 0) return "failed";
  let filled = false;
  const view = await withApp(async (conn, p) => {
    const details =
      kind === "card"
        ? await ask(conn, p, { op: "fill_card", url: page.href, vault, item })
        : await ask(conn, p, { op: "fill_address", vault, item });
    if (details.error === "locked") return { view: "locked" };
    if (details.error) return { view: "error", message: "That item couldn't be filled. Try again." };
    const values: Record<string, string> = {};
    for (const [k, v] of Object.entries(details)) if (typeof v === "string" && v) values[k] = v;
    for (const f of frames) {
      const [injected] = await chrome.scripting
        .executeScript({ target: { tabId, frameIds: [f.frameId] }, func: fillForm, args: [f.url.origin, kind, values] })
        .catch(() => []);
      if (injected?.result === "filled") filled = true;
    }
    return { view: "no_page" };
  });
  if (filled) return "filled";
  return view.view === "no_page" ? "failed" : view;
}

/** Fills one login into a tab, if it is still on `url`'s site: into the
 *  page, or into a sign-in frame of the same site, which the app checks. */
async function fillTab(tabId: number, url: string | undefined, vault: string, item: string): Promise<Filled | View> {
  const page = webPage(url);
  if (!page) return "failed";
  const target = await frameToFill(tabId, page);
  const outcome: { result: FillResult | "failed"; copied: boolean } = { result: "failed", copied: false };
  const view = await withApp(async (conn, p) => {
    const request: Record<string, string> = { op: "fill", url: target.url, vault, item };
    if (target.frameId !== 0) request.top = page.href;
    const answer = await ask(conn, p, request);
    if (answer.error === "locked") return { view: "locked" };
    if (typeof answer.origin !== "string") return { view: "error", message: "That login isn't for this site." };
    const totp = typeof answer.totp === "string" ? answer.totp : null;
    const [injected] = await chrome.scripting.executeScript({
      target: { tabId, frameIds: [target.frameId] },
      func: fillLogin,
      args: [answer.origin, String(answer.username ?? ""), String(answer.password ?? ""), totp],
    });
    outcome.result = (injected?.result as FillResult | undefined) ?? "failed";
    // The login has a code the page didn't ask for yet: it usually does on
    // the next screen, so the app puts it on the clipboard (cleared again
    // as any copy is).
    if (outcome.result === "filled" && totp) {
      const copied = await ask(conn, p, { op: "copy_code", url: target.url, vault, item });
      outcome.copied = copied.copied === true;
    }
    return { view: "no_page" };
  });
  if (outcome.result === "filled" || outcome.result === "filled_code") return outcome.copied ? "copied" : "filled";
  if (view.view === "no_page") return "failed";
  return view;
}

/** The keyboard shortcut: fill the only login for the page, or show the choices. */
chrome.commands.onCommand.addListener(async (command) => {
  if (command !== "fill-login") return;
  const view = await state();
  if (view.view === "logins" && view.logins.length === 1 && view.logins[0]) {
    const only = view.logins[0];
    const result = await fill(only.vault, only.item);
    if (result === "filled" || result === "copied") return;
  }
  await chrome.action.openPopup().catch(() => {});
});

// ── Website features: the fill menu and save offers (spec 14.6, 14.7) ──

/** The access the user grants in the popup to turn them on. */
export const SITES: chrome.permissions.Permissions = { origins: ["https://*/*", "http://*/*"] };
const SCRIPT_ID = "blackboxus-pages";

/** Registers the page script while the user allows it, and removes it
 *  otherwise. */
async function syncPageScript(): Promise<boolean> {
  const allowed = await chrome.permissions.contains(SITES);
  const registered = (await chrome.scripting.getRegisteredContentScripts({ ids: [SCRIPT_ID] })).length > 0;
  if (allowed && !registered) {
    await chrome.scripting.registerContentScripts([
      {
        id: SCRIPT_ID,
        js: ["content.js"],
        matches: ["https://*/*", "http://*/*"],
        runAt: "document_idle",
        // In frames too, to offer saving logins typed into sign-in frames;
        // the menu and offers still show only in the page itself.
        allFrames: true,
        persistAcrossSessions: true,
      },
    ]);
  } else if (!allowed && registered) {
    await chrome.scripting.unregisterContentScripts({ ids: [SCRIPT_ID] });
  }
  return allowed;
}
chrome.permissions.onAdded.addListener(() => void syncPageScript());
chrome.permissions.onRemoved.addListener(() => void syncPageScript());
// After an update, registered again, as the way it's registered may change.
chrome.runtime.onInstalled.addListener(async () => {
  await chrome.scripting.unregisterContentScripts({ ids: [SCRIPT_ID] }).catch(() => {});
  await syncPageScript();
});
chrome.runtime.onStartup.addListener(() => void syncPageScript());

/** A frame the page script opened: its kind and one-time token. Kept in
 *  session storage, which is in memory and closed to page scripts, so it
 *  survives the service worker stopping. */
interface Opened {
  kind: "fill" | "save" | "warn";
  token: string;
  url: string;
  at: number;
}

/** A save offer the app holds for a tab. No password: only the app has it. */
export interface Offer {
  offer: string;
  site: string;
  username: string;
  update: boolean;
  at: number;
}

const TOKEN_MS = 3 * 60_000;
/** The app keeps offers for five minutes. */
const OFFER_MS = 5 * 60_000;
/** After this, an offer is shown only in the toolbar popup, not on pages. */
const OFFER_ON_PAGES_MS = 2 * 60_000;

const session = chrome.storage.session;

async function get<T>(key: string): Promise<T | null> {
  return ((await session.get(key))[key] as T | undefined) ?? null;
}

async function openedFor(tabId: number, token: unknown): Promise<Opened | null> {
  const o = await get<Opened>(`frame:${tabId}`);
  if (!o || typeof token !== "string" || o.token !== token || Date.now() - o.at > TOKEN_MS) return null;
  return o;
}

async function offerFor(tabId: number): Promise<Offer | null> {
  const o = await get<Offer>(`offer:${tabId}`);
  if (o && Date.now() - o.at > OFFER_MS) {
    await dropOffer(tabId);
    return null;
  }
  return o;
}

async function dropOffer(tabId: number) {
  await session.remove(`offer:${tabId}`);
  await chrome.action.setBadgeText({ tabId, text: "" }).catch(() => {});
}

chrome.tabs.onRemoved.addListener(
  (tabId) => void session.remove([`offer:${tabId}`, `frame:${tabId}`, `username:${tabId}`]),
);

/** A username typed on the first screen of a sign-in that asks for the
 *  password on the next one. Kept in memory for a few minutes only, for
 *  the save offer when the password follows on the same site. */
interface Typed {
  origin: string;
  username: string;
  at: number;
}
const USERNAME_MS = 5 * 60_000;

async function rememberUsername(tabId: number, url: string, username: unknown) {
  const page = webPage(url);
  if (!page || typeof username !== "string" || !username.trim() || username.length > 512) return;
  await session.set({ [`username:${tabId}`]: { origin: page.origin, username: username.trim(), at: Date.now() } satisfies Typed });
}

/** The username from an earlier screen of this sign-in, used once. */
async function earlierUsername(tabId: number, page: URL): Promise<string> {
  const typed = await get<Typed>(`username:${tabId}`);
  await session.remove(`username:${tabId}`);
  if (!typed || typed.origin !== page.origin || Date.now() - typed.at > USERNAME_MS) return "";
  return typed.username;
}

function newToken(): string {
  return b64(crypto.getRandomValues(new Uint8Array(16)));
}

/** Asks the app, quietly: any failure is just no answer. */
async function quietly(body: object): Promise<Record<string, unknown> | null> {
  const p = await loadPairing();
  if (!p) return null;
  const conn = new Connection();
  try {
    return await ask(conn, p, body);
  } catch {
    return null;
  } finally {
    conn.close();
  }
}

/** The page script asks whether to show the fill menu. It learns only how
 *  many logins there are; the menu frame gets the details itself. */
async function menuOpen(
  tabId: number,
  url: string,
): Promise<{ token: string; count: number; warn?: true } | { none: true }> {
  const page = webPage(url);
  if (!page) return { none: true };
  const answer = await quietly({ op: "logins", url: page.href });
  const count = Array.isArray(answer?.logins) ? answer.logins.length : 0;
  // Nothing saved here, but the page looks like a site that has logins:
  // the warning opens instead, as on a fake sign-in page (spec 14.5).
  const warn = count === 0 && typeof answer?.lookalike === "string";
  if (count === 0 && !warn) return { none: true };
  const token = newToken();
  const kind = warn ? "warn" : "fill";
  await session.set({ [`frame:${tabId}`]: { kind, token, url: page.href, at: Date.now() } satisfies Opened });
  return warn ? { token, count, warn } : { token, count };
}

/** A login was submitted on a page: the app keeps it as an offer. */
async function offerSave(tabId: number, url: string, username: unknown, password: unknown) {
  const page = webPage(url);
  if (!page || typeof username !== "string" || typeof password !== "string" || !password) return;
  // A password screen after a username screen: the username typed there.
  if (!username.trim()) username = await earlierUsername(tabId, page);
  const answer = await quietly({ op: "offer_save", url: page.href, username, password });
  if (!answer || typeof answer.offer !== "string") return;
  const offer: Offer = {
    offer: answer.offer,
    site: String(answer.site ?? page.hostname),
    username: String(answer.username ?? ""),
    update: answer.update === true,
    at: Date.now(),
  };
  // Only the newest offer per tab; the app forgets the one it replaces.
  const old = await offerFor(tabId);
  if (old && old.offer !== offer.offer) void quietly({ op: "discard", offer: old.offer });
  await session.set({ [`offer:${tabId}`]: offer });
  await chrome.action.setBadgeBackgroundColor({ tabId, color: "#ff6a1a" }).catch(() => {});
  await chrome.action.setBadgeText({ tabId, text: "1" }).catch(() => {});
  // If the page stayed (no new page loaded), show the offer now.
  await chrome.tabs.sendMessage(tabId, { cmd: "show_save" }, { frameId: 0 }).catch(() => {});
}

/** The page script asks whether there is an offer to show on this page. */
async function saveOpen(tabId: number, url: string): Promise<{ token: string } | { none: true }> {
  const offer = await offerFor(tabId);
  if (!offer || Date.now() - offer.at > OFFER_ON_PAGES_MS || !webPage(url)) return { none: true };
  const current = await get<Opened>(`frame:${tabId}`);
  if (current?.kind === "save" && Date.now() - current.at < TOKEN_MS) return { token: current.token };
  const token = newToken();
  await session.set({ [`frame:${tabId}`]: { kind: "save", token, url, at: Date.now() } satisfies Opened });
  return { token };
}

/** Saves or declines a tab's offer, from the page or the popup. */
async function answerOffer(tabId: number, keep: boolean): Promise<Record<string, unknown>> {
  const offer = await offerFor(tabId);
  if (!offer) return { error: "expired" };
  const answer = await quietly({ op: keep ? "save" : "discard", offer: offer.offer });
  if (!answer) return { error: "app_closed" };
  if (answer.error === "locked") return answer;
  // Saved, declined or expired in the app: either way it's done.
  await dropOffer(tabId);
  return answer;
}

async function closeFrame(tabId: number) {
  await session.remove(`frame:${tabId}`);
  await chrome.tabs.sendMessage(tabId, { cmd: "close_frame" }, { frameId: 0 }).catch(() => {});
}

type Message = {
  cmd?: string;
  vault?: string;
  item?: string;
  token?: string;
  keep?: boolean;
  username?: string;
  password?: string;
  kind?: string;
};

/** Requests from the toolbar popup: no tab, our own page. */
function fromPopup(message: Message): Promise<unknown> | null {
  switch (message.cmd) {
    case "state":
      return state();
    case "pair":
      return pair();
    case "pairing":
      return Promise.resolve(pairing);
    case "fill":
      return message.vault && message.item ? fill(message.vault, message.item) : null;
    case "fill_details":
      return (message.kind === "card" || message.kind === "address") && message.vault && message.item
        ? fillDetails(message.kind, message.vault, message.item)
        : null;
    case "sites":
      return syncPageScript().then((on) => ({ on, menu: !("browser_specific_settings" in chrome.runtime.getManifest()) }));
    case "pending_save":
      return activeTab().then((t) => (t?.id ? offerFor(t.id) : null));
    case "save_answer":
      return activeTab().then((t) => (t?.id ? answerOffer(t.id, message.keep === true) : { error: "expired" }));
    default:
      return null;
  }
}

/** Requests from the page script in a frame inside the page: it may only
 *  pass on what was typed into a sign-in there. */
function fromFrame(message: Message, tabId: number, url: string): Promise<unknown> | null {
  switch (message.cmd) {
    case "offer_save":
      return offerSave(tabId, url, message.username, message.password).then(() => null);
    case "remember_username":
      return rememberUsername(tabId, url, message.username).then(() => null);
    default:
      return null;
  }
}

/** Requests from the page script, in a tab's top frame. It may only ask
 *  whether to open a frame and pass on a submitted login. */
function fromPage(message: Message, tabId: number, url: string): Promise<unknown> | null {
  switch (message.cmd) {
    case "remember_username":
      return rememberUsername(tabId, url, message.username).then(() => null);
    case "menu_open":
      return menuOpen(tabId, url);
    case "save_open":
      return saveOpen(tabId, url);
    case "offer_save":
      return offerSave(tabId, url, message.username, message.password).then(() => null);
    case "frame_closed":
      return session.remove(`frame:${tabId}`).then(() => null);
    default:
      return null;
  }
}

/** Requests from the menu frame, which must hold the token the page
 *  script was given for this tab. */
async function fromMenu(message: Message, tabId: number): Promise<unknown> {
  const opened = await openedFor(tabId, message.token);
  if (!opened) return { none: true };
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  const page = webPage(tab?.url);
  // The page must still be on the site the frame was opened for.
  if (!page || !webPage(opened.url) || page.origin !== new URL(opened.url).origin) {
    await closeFrame(tabId);
    return { none: true };
  }
  switch (message.cmd) {
    case "menu_logins": {
      if (opened.kind !== "fill") return { none: true };
      const answer = await quietly({ op: "logins", url: page.href });
      if (!answer) return { none: true };
      if (answer.error === "locked") return { locked: true };
      return { site: page.hostname, logins: (answer.logins as LoginChoice[] | undefined) ?? [] };
    }
    case "menu_fill": {
      if (opened.kind !== "fill" || !message.vault || !message.item) return "failed";
      const result = await fillTab(tabId, page.href, message.vault, message.item);
      // When the code was copied, the menu says so before closing itself.
      if (result === "filled") await closeFrame(tabId);
      return typeof result === "string" ? result : "failed";
    }
    case "menu_warning": {
      if (opened.kind !== "warn") return { none: true };
      const answer = await quietly({ op: "logins", url: page.href });
      const like = typeof answer?.lookalike === "string" ? answer.lookalike : null;
      return like ? { site: page.hostname, like } : { none: true };
    }
    case "save_view": {
      const offer = await offerFor(tabId);
      if (opened.kind !== "save" || !offer) return { none: true };
      return { site: offer.site, username: offer.username, update: offer.update };
    }
    case "save_answer":
      return opened.kind === "save" ? answerOffer(tabId, message.keep === true) : { error: "expired" };
    case "menu_close":
      await closeFrame(tabId);
      return null;
    default:
      return null;
  }
}

/** Whether a message comes from the menu page. Chrome reports it under a
 *  per-session ID rather than the extension's own (the menu is listed with
 *  `use_dynamic_url`, so websites can't probe for it), so the path is
 *  checked; `sender.id` already proved it is this extension's page. */
function isMenu(url: string | undefined): boolean {
  try {
    const u = new URL(url ?? "");
    return u.protocol === new URL(chrome.runtime.getURL("/")).protocol && u.pathname === "/menu.html";
  } catch {
    return false;
  }
}

chrome.runtime.onMessage.addListener((message: Message, sender, reply) => {
  // Only this extension: never a web page or another extension.
  if (sender.id !== chrome.runtime.id) return false;
  let work: Promise<unknown> | null;
  if (!sender.tab) {
    work = fromPopup(message);
  } else if (sender.tab.id === undefined) {
    work = null;
  } else if (isMenu(sender.url)) {
    work = fromMenu(message, sender.tab.id);
  } else if (sender.frameId === 0 && webPage(sender.url)) {
    work = fromPage(message, sender.tab.id, sender.url as string);
  } else if (webPage(sender.url)) {
    work = fromFrame(message, sender.tab.id, sender.url as string);
  } else {
    work = null;
  }
  if (!work) return false;
  work.then(reply, () => reply({ view: "error", message: "Something went wrong. Try again." }));
  return true;
});
