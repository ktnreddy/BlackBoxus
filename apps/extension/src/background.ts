// The extension's service worker: pairs with the app, asks it for logins,
// and fills them when the user asks. It keeps no passwords: each one is
// requested at the moment of filling and dropped straight after, and a
// login submitted on a page goes straight to the app, which holds it until
// the user saves it or not.

import { b64, unb64, utf8 } from "./codec.js";
import { derivePairing, ephemeralKey, importKey, open, seal, sharedSecret } from "./crypto.js";
import { fillForm, fillLogin, fillNew, probeFields, type FillResult, type Probe } from "./fill.js";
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
      /** The page has a field for a new password. */
      fresh: boolean;
    }
  | {
      /** The form is in frames of other sites: fill those too? */
      view: "other_sites";
      site: string;
      kind: "card" | "address";
      vault: string;
      item: string;
      /** Their origins. */
      sites: string[];
      /** Whether the page has the form itself, too. */
      own: boolean;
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
      // Only where the page script runs, which offers to save it: a new
      // password nobody kept would lock its owner out.
      fresh: forms.some((f) => f.probe.fresh && f.url.origin === page.origin) && (await chrome.permissions.contains(SITES)),
      site: page.hostname,
      insecure: page.protocol === "http:",
      logins: (answer.logins as LoginChoice[] | undefined) ?? [],
      lookalike: typeof answer.lookalike === "string" ? answer.lookalike : null,
    };
  });
}

function browserName(): string {
  if (navigator.userAgent.includes("Firefox/")) return "Firefox";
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

/** What the user said about frames of other sites that have the form. */
interface OtherSites {
  /** Fill these too. */
  agreed: string[];
  /** Leave these out. */
  skipped: string[];
}

/** Fills a card or an address into every frame of the active tab that has
 *  that form: card forms are often split over several frames of a payment
 *  provider. Cards only on secure pages, in secure frames. When a frame is
 *  another site's, the app names it and hands nothing over until the user
 *  agreed to that site, since any frame could show such a form. */
async function fillDetails(kind: "card" | "address", vault: string, item: string, others: OtherSites): Promise<Filled | View> {
  const tab = await activeTab();
  const page = webPage(tab?.url);
  if (!tab?.id || !page) return "failed";
  const tabId = tab.id;
  if (kind === "card" && page.protocol !== "https:") {
    return { view: "error", message: "Cards are filled only on secure pages (https)." };
  }
  const frames = (await probe(tabId)).filter(
    (f) => f.probe[kind] && (kind === "address" || f.url.protocol === "https:") && !others.skipped.includes(f.url.origin),
  );
  if (frames.length === 0) return "failed";
  let filled = false;
  const view = await withApp(async (conn, p) => {
    const details = await ask(conn, p, {
      op: kind === "card" ? "fill_card" : "fill_address",
      url: page.origin,
      frames: [...new Set(frames.map((f) => f.url.origin))],
      agreed: others.agreed,
      vault,
      item,
    });
    if (details.error === "locked") return { view: "locked" };
    if (details.error === "other_sites") {
      const sites = strings(details.sites) ?? [];
      return {
        view: "other_sites",
        site: page.hostname,
        kind,
        vault,
        item,
        sites,
        own: frames.some((f) => !sites.includes(f.url.origin)),
      };
    }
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

/** Makes a password that fits the site's rules and fills it into the
 *  active tab's form for a new one: the page itself, or a frame of the same
 *  origin. Saving it is offered once the form is sent (spec 14.7). */
async function fillFresh(): Promise<Filled | View> {
  const tab = await activeTab();
  const page = webPage(tab?.url);
  if (!tab?.id || !page) return "failed";
  const tabId = tab.id;
  const form = (await probe(tabId)).find((f) => f.probe.fresh && f.url.origin === page.origin);
  if (!form) return "failed";
  let filled = false;
  const view = await withApp(async (conn, p) => {
    const made = await ask(conn, p, { op: "new_password", url: form.url.href, field: form.probe.fresh });
    if (made.error === "locked") return { view: "locked" };
    if (typeof made.password !== "string" || made.origin !== form.url.origin) {
      return { view: "error", message: "A password couldn't be made. Try again." };
    }
    const [injected] = await chrome.scripting
      .executeScript({ target: { tabId, frameIds: [form.frameId] }, func: fillNew, args: [form.url.origin, made.password] })
      .catch(() => []);
    filled = injected?.result === "filled";
    return { view: "no_page" };
  });
  if (filled) return "filled";
  return view.view === "no_page" ? "failed" : view;
}

/** `value` if it is a list of strings. */
function strings(value: unknown): string[] | null {
  return Array.isArray(value) && value.every((v) => typeof v === "string") ? (value as string[]) : null;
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
    if (outcome.result === "filled" && target.frameId === 0) await rememberFilled(tabId, answer.origin, answer.username);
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

/** The keyboard shortcut and the right-click menu: fill the only login for
 *  the page, or show the choices. */
async function fillOnlyLogin() {
  const view = await state();
  if (view.view === "logins" && view.logins.length === 1 && view.logins[0]) {
    const only = view.logins[0];
    const result = await fill(only.vault, only.item);
    if (result === "filled" || result === "copied") return;
  }
  await chrome.action.openPopup().catch(() => {});
}

chrome.commands.onCommand.addListener((command) => {
  if (command === "fill-login") void fillOnlyLogin();
});

/** "Fill with BlackBoxus" when right-clicking a text field on a web page.
 *  It never says whether there is a login: that would show on screen
 *  before anyone asked for it. */
const RIGHT_CLICK_ID = "fill-login";
function addRightClick() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: RIGHT_CLICK_ID,
      title: "Fill with BlackBoxus",
      // Firefox counts password fields apart from other editable ones.
      contexts: (browserName() === "Firefox" ? ["editable", "password"] : ["editable"]) as [chrome.contextMenus.ContextType],
      documentUrlPatterns: ["https://*/*", "http://*/*"],
    });
  });
}
chrome.contextMenus.onClicked.addListener((info) => {
  if (info.menuItemId === RIGHT_CLICK_ID) void fillOnlyLogin();
});

// ── Website features: the fill menu and save offers (spec 14.6, 14.7) ──

/** The access the user grants in the popup to turn them on. */
export const SITES: chrome.permissions.Permissions = { origins: ["https://*/*", "http://*/*"] };
const SCRIPT_ID = "blackboxus-pages";

/** Registers the page script while the user allows it, and removes it
 *  otherwise. */
async function syncPageScript(): Promise<boolean> {
  const allowed = await chrome.permissions.contains(SITES);
  await syncPasskeyScripts(allowed && (await passkeysOn()));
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
  addRightClick();
  await chrome.scripting.unregisterContentScripts({ ids: [SCRIPT_ID] }).catch(() => {});
  await chrome.scripting.unregisterContentScripts({ ids: PASSKEY_SCRIPT_IDS }).catch(() => {});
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

/** A vault something new can be saved in. */
export interface SaveTarget {
  id: string;
  name: string;
  /** Others are in it too. */
  shared: boolean;
}

/** The vaults in an app's answer; none from an app that doesn't say. */
function targets(answer: Record<string, unknown> | null): { vaults: SaveTarget[]; chosen: string } {
  const vaults = Array.isArray(answer?.vaults) ? (answer.vaults as SaveTarget[]) : [];
  return { vaults, chosen: typeof answer?.chosen === "string" ? answer.chosen : "" };
}

/** A save offer the app holds for a tab. No password: only the app has it. */
export interface Offer {
  offer: string;
  site: string;
  username: string;
  update: boolean;
  /** Where a new login can go, and the one to start with. */
  vaults: SaveTarget[];
  chosen: string;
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
  (tabId) =>
    void session.remove([`offer:${tabId}`, `frame:${tabId}`, `username:${tabId}`, `filled:${tabId}`, `upgraded:${tabId}`]),
);

/** The login BlackBoxus last filled in a tab: a site may add a passkey to
 *  it soon after (spec 14.8). Its username only. */
async function rememberFilled(tabId: number, origin: string, username: unknown) {
  if (typeof username !== "string" || !username.trim()) return;
  await session.set({ [`filled:${tabId}`]: { origin, username: username.trim(), at: Date.now() } satisfies Typed });
}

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
  // Passkeys the page is waiting for, in its sign-in field's suggestions.
  const passkeys = suggestedPasskeys(tabId, page)?.passkeys.length ?? 0;
  const count = (Array.isArray(answer?.logins) ? answer.logins.length : 0) + passkeys;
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
    ...targets(answer),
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
async function answerOffer(tabId: number, keep: boolean, vault?: string): Promise<Record<string, unknown>> {
  const offer = await offerFor(tabId);
  if (!offer) return { error: "expired" };
  // Only a vault the app listed for it. An older app lists none, and
  // doesn't know the field.
  const into = offer.vaults.some((v) => v.id === vault) ? { vault } : {};
  const answer = await quietly(keep ? { op: "save", offer: offer.offer, ...into } : { op: "discard", offer: offer.offer });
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
  id?: string;
  agreed?: string[];
  skipped?: string[];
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
    case "fill_new":
      return fillFresh();
    case "fill_details":
      return (message.kind === "card" || message.kind === "address") && message.vault && message.item
        ? fillDetails(message.kind, message.vault, message.item, {
            agreed: strings(message.agreed) ?? [],
            skipped: strings(message.skipped) ?? [],
          })
        : null;
    case "sites":
      return syncPageScript().then((on) => ({ on, menu: !("browser_specific_settings" in chrome.runtime.getManifest()) }));
    case "passkeys":
      return Promise.all([passkeysOn(), chrome.permissions.contains(SITES)]).then(([on, sites]) => ({ on: on && sites }));
    case "passkeys_set":
      return chrome.storage.local
        .set({ [PASSKEYS_KEY]: message.keep === true })
        .then(() => syncPageScript())
        .then(() => passkeysOn().then((on) => ({ on })));
    case "upgraded":
      return activeTab().then((t) => (t?.id ? takeUpgraded(t.id) : null));
    case "pending_save":
      return activeTab().then((t) => (t?.id ? offerFor(t.id) : null));
    case "save_answer":
      return activeTab().then((t) => (t?.id ? answerOffer(t.id, message.keep === true, message.vault) : { error: "expired" }));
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
      return {
        site: page.hostname,
        logins: (answer.logins as LoginChoice[] | undefined) ?? [],
        passkeys: suggestedPasskeys(tabId, page)?.passkeys ?? [],
      };
    }
    case "menu_passkey": {
      if (opened.kind !== "fill" || !message.vault || !message.item) return "failed";
      const waiting = suggestedPasskeys(tabId, page);
      if (!waiting) return "failed";
      const result = await usePasskey(waiting, message.vault, message.item);
      if (result.done) await closeFrame(tabId);
      return result.done ? "filled" : "failed";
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
      return { site: offer.site, username: offer.username, update: offer.update, vaults: offer.vaults, chosen: offer.chosen };
    }
    case "save_answer":
      return opened.kind === "save" ? answerOffer(tabId, message.keep === true, message.vault) : { error: "expired" };
    case "menu_close":
      await closeFrame(tabId);
      return null;
    default:
      return null;
  }
}

// ── Passkeys (spec 14.8) ────────────────────────────────────────────────

/** Whether the user turned passkeys on in the popup. Off until then. */
const PASSKEYS_KEY = "passkeys";
const PASSKEY_SCRIPT_IDS = ["blackboxus-passkeys", "blackboxus-passkeys-bridge"];

async function passkeysOn(): Promise<boolean> {
  return ((await chrome.storage.local.get(PASSKEYS_KEY))[PASSKEYS_KEY] as boolean | undefined) === true;
}

/** Registers the two passkey scripts on secure pages while passkeys are
 *  on: one in the page's own world, where `navigator.credentials` is, and
 *  its bridge to the extension. From the start of each page, so they are
 *  there before the page asks. */
async function syncPasskeyScripts(on: boolean) {
  const registered = (await chrome.scripting.getRegisteredContentScripts({ ids: PASSKEY_SCRIPT_IDS })).length;
  if (on && registered < PASSKEY_SCRIPT_IDS.length) {
    await chrome.scripting.unregisterContentScripts({ ids: PASSKEY_SCRIPT_IDS }).catch(() => {});
    const common = {
      matches: ["https://*/*"],
      runAt: "document_start" as const,
      allFrames: true,
      persistAcrossSessions: true,
    };
    await chrome.scripting.registerContentScripts([
      { ...common, id: "blackboxus-passkeys", js: ["webauthn.js"], world: "MAIN" as chrome.scripting.ExecutionWorld },
      { ...common, id: "blackboxus-passkeys-bridge", js: ["webauthn-bridge.js"] },
    ]);
  } else if (!on && registered > 0) {
    await chrome.scripting.unregisterContentScripts({ ids: PASSKEY_SCRIPT_IDS });
  }
}

/** A passkey the page may sign in with. No key: the app keeps it. */
export interface PasskeyChoice {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  user_name: string;
  display_name: string;
}

/** How long after a fill a site may add a passkey to that login. */
const UPGRADE_MS = 5 * 60_000;

/**
 * A passkey upgrade (WebAuthn's conditional create): the site asks for a
 * passkey without interrupting, right after a sign-in with a password. Made
 * without a question only for the very login BlackBoxus just filled in this
 * tab, on the same site and for the same account; the popup then says so.
 * Anything else is the browser's to answer.
 */
async function upgrade(tabId: number, origin: string, user: string, request: string): Promise<string | null> {
  const filled = await get<Typed>(`filled:${tabId}`);
  if (!filled || filled.origin !== origin || Date.now() - filled.at > UPGRADE_MS) return null;
  if (user.trim().toLowerCase() !== filled.username.toLowerCase()) return null;
  // Once per fill, however often the page asks.
  await session.remove(`filled:${tabId}`);
  const status = await quietly({ op: "status" });
  if (status?.unlocked !== true) return null;
  const made = await quietly({ op: "passkey_upgrade", origin, request });
  if (typeof made?.response !== "string") return null;
  await session.set({ [`upgraded:${tabId}`]: { site: new URL(origin).hostname, user: filled.username } satisfies Upgraded });
  await chrome.action.setBadgeBackgroundColor({ tabId, color: "#ff6a1a" }).catch(() => {});
  await chrome.action.setBadgeText({ tabId, text: "1" }).catch(() => {});
  return made.response;
}

/** A passkey added to a login just filled, for the popup to say so. */
export interface Upgraded {
  site: string;
  user: string;
}

/** What was added in this tab, told once. */
async function takeUpgraded(tabId: number): Promise<Upgraded | null> {
  const added = await get<Upgraded>(`upgraded:${tabId}`);
  if (!added) return null;
  await session.remove(`upgraded:${tabId}`);
  if (!(await offerFor(tabId))) await chrome.action.setBadgeText({ tabId, text: "" }).catch(() => {});
  return added;
}

/** A page's passkey request, waiting for the user. */
interface PasskeyAsk {
  id: string;
  port: chrome.runtime.Port;
  tabId: number;
  /** The origin of the frame that asked, read off the browser's record of
   *  it; the app builds the answer for this origin, which sites check. */
  origin: string;
  /** The site the passkey is for (its RP ID), as the page named it. */
  site: string;
  kind: "create" | "get";
  /** The page's options, as WebAuthn JSON. */
  request: string;
  /** The account a new passkey is for. */
  user: string;
  /** Asked from a sign-in field's suggestions: shown in the fill menu,
   *  not in a window. */
  conditional: boolean;
  passkeys: PasskeyChoice[];
  /** Where a new passkey can go, and the vault to start with. */
  vaults: SaveTarget[];
  chosen: string;
  locked: boolean;
  windowId: number | null;
  done: boolean;
}

type PasskeyAnswer = { outcome: "ok"; credential: string } | { outcome: "other" } | { outcome: "error"; name?: string };

const asks = new Map<string, PasskeyAsk>();

/** Answers the page and closes the window, once. */
function finishPasskey(a: PasskeyAsk, answer: PasskeyAnswer) {
  if (a.done) return;
  a.done = true;
  asks.delete(a.id);
  try {
    a.port.postMessage(answer);
  } catch {
    // The page went away.
  }
  if (a.windowId !== null) void chrome.windows.remove(a.windowId).catch(() => {});
}

/** The passkeys a page's sign-in field is waiting for, for the fill menu. */
function suggestedPasskeys(tabId: number, page: URL): PasskeyAsk | null {
  for (const a of asks.values()) {
    if (a.tabId === tabId && a.conditional && !a.done && a.origin === page.origin && a.passkeys.length > 0) return a;
  }
  return null;
}

/** Reads the site and account from the page's options, which are only
 *  shown to the user; the app checks the site against the origin itself. */
function describe(kind: "create" | "get", options: Record<string, unknown>, page: URL): { site: string; user: string } {
  if (kind === "create") {
    const rp = options.rp as { id?: unknown } | undefined;
    const user = options.user as { name?: unknown; displayName?: unknown } | undefined;
    return {
      site: typeof rp?.id === "string" && rp.id ? rp.id : page.hostname,
      user: typeof user?.name === "string" ? user.name : typeof user?.displayName === "string" ? user.displayName : "",
    };
  }
  return { site: typeof options.rpId === "string" && options.rpId ? options.rpId : page.hostname, user: "" };
}

/** Looks again: whether the app is unlocked, and the page's passkeys. */
async function refreshPasskeys(a: PasskeyAsk): Promise<boolean> {
  const status = await quietly({ op: "status" });
  if (!status?.account) return false;
  a.locked = status.unlocked !== true;
  if (a.kind === "get" && !a.locked) {
    const list = await quietly({ op: "passkey_list", origin: a.origin, request: a.request });
    a.passkeys = Array.isArray(list?.passkeys) ? (list.passkeys as PasskeyChoice[]) : [];
  }
  if (a.kind === "create" && !a.locked) {
    Object.assign(a, targets(await quietly({ op: "passkey_vaults", origin: a.origin, username: a.user })));
  }
  return true;
}

async function beginPasskey(port: chrome.runtime.Port, message: unknown): Promise<PasskeyAsk | null> {
  const other = (): null => {
    try {
      port.postMessage({ outcome: "other" } satisfies PasskeyAnswer);
    } catch {
      // Gone already.
    }
    return null;
  };
  const sender = port.sender;
  const tabId = sender?.tab?.id;
  const m = message as { kind?: unknown; options?: unknown; mediation?: unknown } | null;
  if (tabId === undefined || !m || (m.kind !== "create" && m.kind !== "get")) return other();
  if (typeof m.options !== "object" || m.options === null) return other();
  if (!(await passkeysOn())) return other();
  // The frame's address as the browser knows it; secure pages only.
  const frame = webPage(sender?.url);
  if (!frame || frame.protocol !== "https:") return other();
  const origin = sender?.origin && sender.origin !== "null" ? sender.origin : frame.origin;
  if (origin !== frame.origin) return other();
  // A frame from another site inside the page goes to the browser, which
  // knows whether the page allowed it to ask (WebAuthn's permissions).
  if ((sender?.frameId ?? 0) !== 0 && webPage(sender?.tab?.url)?.origin !== origin) return other();
  const kind = m.kind;
  const conditional = m.mediation === "conditional";
  const request = JSON.stringify(m.options);
  if (request.length > 32_000) return other();
  const { site, user } = describe(kind, m.options as Record<string, unknown>, frame);
  if (kind === "create" && conditional) {
    const credential = await upgrade(tabId, origin, user, request);
    if (credential === null) return other();
    try {
      port.postMessage({ outcome: "ok", credential } satisfies PasskeyAnswer);
    } catch {
      // The page went away; the passkey is saved all the same.
    }
    return null;
  }
  const a: PasskeyAsk = {
    id: newToken(),
    port,
    tabId,
    origin,
    site,
    kind,
    request,
    user,
    conditional,
    passkeys: [],
    vaults: [],
    chosen: "",
    locked: false,
    windowId: null,
    done: false,
  };
  if (!(await refreshPasskeys(a))) return other();
  // Signing in: nothing of ours to offer, so the browser asks as usual. A
  // suggestion needs the app unlocked; a window can ask to unlock it.
  if (kind === "get" && (conditional ? a.locked || a.passkeys.length === 0 : !a.locked && a.passkeys.length === 0)) {
    return other();
  }
  // One request per tab: a newer one replaces it.
  for (const old of asks.values()) {
    if (old.tabId === tabId) finishPasskey(old, { outcome: "error" });
  }
  asks.set(a.id, a);
  if (!conditional) {
    const win = await chrome.windows
      .create({ url: chrome.runtime.getURL(`passkey.html#${a.id}`), type: "popup", width: 400, height: 500, focused: true })
      .catch(() => null);
    if (!win?.id) {
      asks.delete(a.id);
      return other();
    }
    a.windowId = win.id;
  }
  return a;
}

chrome.runtime.onConnect.addListener((port) => {
  if (port.name !== "passkey") return;
  // Only this extension's page scripts, in a tab.
  if (port.sender?.id !== chrome.runtime.id || port.sender.tab?.id === undefined || !webPage(port.sender.url)) {
    port.disconnect();
    return;
  }
  let ask: PasskeyAsk | null = null;
  let gone = false;
  let started = false;
  port.onMessage.addListener((message) => {
    if (started) return;
    started = true;
    void beginPasskey(port, message).then((a) => {
      ask = a;
      // The page gave up while we were looking.
      if (a && gone) finishPasskey(a, { outcome: "other" });
    });
  });
  port.onDisconnect.addListener(() => {
    gone = true;
    if (ask && !ask.done) finishPasskey(ask, { outcome: "other" });
  });
});

// Closing the window is saying no.
chrome.windows.onRemoved.addListener((windowId) => {
  for (const a of auths.values()) {
    if (a.windowId === windowId) {
      a.windowId = null;
      finishAuth(a, { cancel: true });
    }
  }
  for (const a of asks.values()) {
    if (a.windowId === windowId) {
      a.windowId = null;
      finishPasskey(a, { outcome: "error" });
    }
  }
});

/** Makes the passkey, or signs in with the one chosen, through the app. */
async function usePasskey(a: PasskeyAsk, vault?: string, item?: string): Promise<{ done?: true; locked?: true; error?: string }> {
  if (a.done) return { done: true };
  if (a.kind === "get") {
    // Only one the app listed for this page.
    if (!a.passkeys.some((p) => p.vault === vault && p.item === item)) return { error: "That passkey is no longer offered here." };
    const signed = await quietly({ op: "passkey_get", origin: a.origin, request: a.request, vault, item });
    if (!signed) return { error: "Couldn't reach the BlackBoxus app. Make sure it's open, then try again." };
    if (signed.error === "locked") return { locked: true };
    if (typeof signed.response !== "string") return { error: "That passkey couldn't sign in here." };
    finishPasskey(a, { outcome: "ok", credential: signed.response });
    return { done: true };
  }
  const into = a.vaults.some((v) => v.id === vault) ? { vault } : {};
  const made = await quietly({ op: "passkey_create", origin: a.origin, request: a.request, ...into });
  if (!made) return { error: "Couldn't reach the BlackBoxus app. Make sure it's open, then try again." };
  if (made.error === "locked") return { locked: true };
  if (typeof made.response === "string") {
    finishPasskey(a, { outcome: "ok", credential: made.response });
    return { done: true };
  }
  if (made.error === "exists") {
    finishPasskey(a, { outcome: "error", name: "InvalidStateError" });
    return { done: true };
  }
  if (made.error === "read_only") return { error: "No vault you can change. Make a vault of your own in the app first." };
  // A kind of passkey we can't make, or a site name that isn't this
  // page's: the browser may still handle it.
  if (made.error === "unsupported" || made.error === "invalid" || made.error === "no_match") {
    finishPasskey(a, { outcome: "other" });
    return { done: true };
  }
  return { error: "The passkey couldn't be saved. Try again." };
}

// ── The browser's own sign-in box (spec 14.6.4) ─────────────────────────

/** A page that asks for a name and password before it loads (HTTP
 *  authentication), waiting for the user to choose. */
interface AuthAsk {
  id: string;
  /** The browser's number for the request. */
  request: string;
  tabId: number;
  url: URL;
  logins: LoginChoice[];
  locked: boolean;
  windowId: number | null;
  answer: (response: chrome.webRequest.BlockingResponse) => void;
}

const auths = new Map<string, AuthAsk>();
/** Requests already answered with a login: asked again, it was wrong, and
 *  the browser asks instead. */
const authTried = new Set<string>();

function finishAuth(a: AuthAsk, response: chrome.webRequest.BlockingResponse) {
  if (!auths.delete(a.id)) return;
  a.answer(response);
  if (a.windowId !== null) void chrome.windows.remove(a.windowId).catch(() => {});
}

/** Looks up the page's logins; false if there is nothing to ask about. */
async function refreshAuth(a: AuthAsk): Promise<boolean> {
  const status = await quietly({ op: "status" });
  if (!status?.account) return false;
  a.locked = status.unlocked !== true;
  if (a.locked) return true;
  const answer = await quietly({ op: "logins", url: a.url.href });
  a.logins = Array.isArray(answer?.logins) ? (answer.logins as LoginChoice[]) : [];
  return a.logins.length > 0;
}

async function beginAuth(
  details: chrome.webRequest.OnAuthRequiredDetails,
  answer: (response: chrome.webRequest.BlockingResponse) => void,
) {
  // An empty answer leaves it to the browser's own box.
  const url = webPage(details.url);
  // Only the page itself: a picture or frame inside it could be anyone's,
  // and only a site's own sign-in, never a proxy's.
  if (!url || details.isProxy || details.tabId < 0 || details.type !== "main_frame" || authTried.has(details.requestId)) {
    return answer({});
  }
  const a: AuthAsk = {
    id: newToken(),
    request: details.requestId,
    tabId: details.tabId,
    // Without a name or password in the address itself.
    url: new URL(url.pathname, url.origin),
    logins: [],
    locked: false,
    windowId: null,
    answer,
  };
  if (!(await refreshAuth(a))) return answer({});
  for (const old of auths.values()) if (old.tabId === a.tabId) finishAuth(old, { cancel: true });
  auths.set(a.id, a);
  const win = await chrome.windows
    .create({ url: chrome.runtime.getURL(`passkey.html#${a.id}`), type: "popup", width: 400, height: 500, focused: true })
    .catch(() => null);
  if (!win?.id) return finishAuth(a, {});
  a.windowId = win.id;
  // Answered or closed while the window was opening.
  if (!auths.has(a.id)) void chrome.windows.remove(win.id).catch(() => {});
}

chrome.webRequest.onAuthRequired.addListener(
  (details, answer) => {
    void beginAuth(details, answer ?? (() => {})).catch(() => answer?.({}));
    return undefined;
  },
  { urls: ["https://*/*", "http://*/*"], types: ["main_frame"] },
  ["asyncBlocking"],
);
for (const event of [chrome.webRequest.onCompleted, chrome.webRequest.onErrorOccurred]) {
  event.addListener(
    (details: { requestId: string }) => {
      authTried.delete(details.requestId);
      for (const a of auths.values()) if (a.request === details.requestId) finishAuth(a, { cancel: true });
    },
    { urls: ["https://*/*", "http://*/*"], types: ["main_frame"] },
  );
}

/** Requests from the window, for a page's own sign-in box. */
async function fromAuthWindow(a: AuthAsk, message: Message): Promise<unknown> {
  const view = (): PasskeyView => ({
    kind: "basic",
    site: a.url.host,
    user: "",
    passkeys: [],
    logins: a.logins,
    insecure: a.url.protocol === "http:",
    locked: a.locked,
  });
  switch (message.cmd) {
    case "passkey_view":
      return view();
    case "passkey_retry":
      if (await refreshAuth(a)) return view();
      finishAuth(a, {});
      return { done: true };
    case "passkey_use": {
      // Only one the app listed for this page.
      if (!a.logins.some((l) => l.vault === message.vault && l.item === message.item)) return { error: "That login is no longer offered here." };
      const login = await quietly({ op: "fill", url: a.url.href, vault: message.vault, item: message.item });
      if (!login) return { error: "Couldn't reach the BlackBoxus app. Make sure it's open, then try again." };
      if (login.error === "locked") return { locked: true };
      if (login.origin !== a.url.origin) return { error: "That login isn't for this site." };
      authTried.add(a.request);
      finishAuth(a, { authCredentials: { username: String(login.username ?? ""), password: String(login.password ?? "") } });
      return { done: true };
    }
    case "passkey_other":
      finishAuth(a, {});
      return { done: true };
    case "passkey_cancel":
      finishAuth(a, { cancel: true });
      return { done: true };
    case "passkey_ping":
      return { waiting: true };
    default:
      return null;
  }
}

/** What the window shows. */
export interface PasskeyView {
  kind: "create" | "get" | "basic";
  /** For a page's own sign-in box: its logins, and whether it's http. */
  logins?: LoginChoice[];
  insecure?: boolean;
  site: string;
  user: string;
  passkeys: PasskeyChoice[];
  /** Where a new passkey can go, and the vault to start with. */
  vaults?: SaveTarget[];
  chosen?: string;
  locked: boolean;
}

function viewOf(a: PasskeyAsk): PasskeyView {
  return { kind: a.kind, site: a.site, user: a.user, passkeys: a.passkeys, vaults: a.vaults, chosen: a.chosen, locked: a.locked };
}

/** Requests from the passkey window (passkey.html), by the request's
 *  one-time ID, which only that window was given. */
async function fromPasskeyWindow(message: Message): Promise<unknown> {
  const auth = typeof message.id === "string" ? auths.get(message.id) : undefined;
  if (auth) return fromAuthWindow(auth, message);
  const a = typeof message.id === "string" ? asks.get(message.id) : undefined;
  if (!a || a.done) return { done: true };
  switch (message.cmd) {
    case "passkey_view":
      return viewOf(a);
    case "passkey_retry": {
      if (!(await refreshPasskeys(a))) return { error: "Couldn't reach the BlackBoxus app. Make sure it's open, then try again." };
      if (a.kind === "get" && !a.locked && a.passkeys.length === 0) {
        finishPasskey(a, { outcome: "other" });
        return { done: true };
      }
      return viewOf(a);
    }
    case "passkey_use":
      return usePasskey(a, message.vault, message.item);
    case "passkey_other":
      finishPasskey(a, { outcome: "other" });
      return { done: true };
    case "passkey_cancel":
      finishPasskey(a, { outcome: "error" });
      return { done: true };
    case "passkey_ping":
      return { waiting: true };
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

/** Whether a message comes from one of this extension's own pages, opened
 *  in a tab or window (not in a web page's frame). */
function isPage(url: string | undefined, path: string): boolean {
  try {
    const u = new URL(url ?? "");
    return u.origin === new URL(chrome.runtime.getURL("/")).origin && u.pathname === path;
  } catch {
    return false;
  }
}

chrome.runtime.onMessage.addListener((message: Message, sender, reply) => {
  // Only this extension: never a web page or another extension.
  if (sender.id !== chrome.runtime.id) return false;
  let work: Promise<unknown> | null;
  if (isPage(sender.url, "/passkey.html")) {
    work = fromPasskeyWindow(message);
  } else if (!sender.tab || isPage(sender.url, "/popup.html")) {
    // The toolbar popup, or the same page opened in a tab.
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
