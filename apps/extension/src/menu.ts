// The fill menu and the save offer, shown in a frame on the page (spec
// sections 14.6 and 14.7). This is an extension page: the website can't
// read it or change anything inside it. It can, however, hide or cover the
// frame to trick a click onto it ("DOM-based extension clickjacking"), so
// nothing here acts on a click unless the browser confirms the frame was
// fully visible, uncovered and not made transparent for long enough first.
//
// The confirmation comes from Intersection Observer v2, which reports
// whether the element's pixels are actually shown: an ancestor's opacity,
// a filter, a transform, or anything painted on top (including popovers
// and layers that let clicks through) makes it false. The page script
// doesn't show this frame in browsers without it.

import type { LoginChoice, Offer, PasskeyChoice } from "./background.js";
import { saveTo, unpicked } from "./save-to.js";

/** How long the menu must have been fully visible before a click counts. */
const SETTLE_MS = 500;

const [kind, token] = location.hash.slice(1).split(".");
const main = document.getElementById("main") as HTMLElement;

let visibleSince: number | null = null;
let movedSince = false;

/** Tracks whether the whole menu is visible right now. */
function watchVisibility() {
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        const seen =
          e.isIntersecting &&
          e.intersectionRatio >= 0.99 &&
          (e as IntersectionObserverEntry & { isVisible?: boolean }).isVisible === true;
        if (!seen) {
          visibleSince = null;
          movedSince = false;
        } else if (visibleSince === null) {
          visibleSince = performance.now();
          movedSince = false;
        }
      }
    },
    { threshold: [1], trackVisibility: true, delay: 100 } as IntersectionObserverInit,
  );
  io.observe(document.body);
}

// A pointer resting where the menu appeared hasn't aimed at it: a click
// counts only after the pointer moves over the menu.
addEventListener("pointermove", (e) => {
  if (e.isTrusted && visibleSince !== null) movedSince = true;
});

/** Whether a click or key press may act. */
function confirmed(e: Event): boolean {
  if (!e.isTrusted || visibleSince === null) return false;
  if (performance.now() - visibleSince < SETTLE_MS) return false;
  // Keyboard use needs no pointer movement.
  return e instanceof KeyboardEvent || (e instanceof MouseEvent && e.detail === 0) || movedSince;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (cls) node.className = cls;
  return node;
}

function send<T>(message: object): Promise<T | null> {
  return (chrome.runtime.sendMessage({ ...message, token }) as Promise<T>).catch(() => null);
}

const hint = el("p", "", "hint");

function refuse() {
  hint.textContent = "This menu may be covered. Move the pointer over it and try again.";
}

/** A button that acts only on a confirmed click. */
function guarded(button: HTMLButtonElement, act: () => void) {
  button.addEventListener("click", (e) => {
    if (!confirmed(e)) return refuse();
    act();
  });
}

function header(site: string) {
  const top = el("header");
  const mark = el("img", undefined, "mark");
  mark.src = "icons/32.png";
  mark.alt = "";
  top.append(mark, el("span", "BlackBoxus", "brand"), el("span", site, "site"));
  return top;
}

async function fillMenu() {
  const answer = await send<
    { site: string; logins: LoginChoice[]; passkeys?: PasskeyChoice[] } | { locked: true } | { none: true }
  >({
    cmd: "menu_logins",
  });
  if (!answer || "none" in answer) return void send({ cmd: "menu_close" });
  if ("locked" in answer) {
    return main.replaceChildren(header(""), el("p", "BlackBoxus is locked. Unlock the app, then try again.", "note"));
  }
  const list = el("ul");
  // Passkeys first: the page asked for one (its sign-in field's suggestions).
  for (const passkey of answer.passkeys ?? []) {
    const name = passkey.user_name || passkey.display_name || passkey.title;
    const button = el("button");
    button.type = "button";
    const avatar = el("span", (name.trim()[0] ?? "?").toUpperCase(), "avatar");
    const who = el("span", undefined, "who");
    who.append(el("span", name), el("span", `Passkey · ${passkey.vault_name}`, "sub"));
    button.append(avatar, who);
    button.setAttribute("aria-label", `Sign in with the passkey for ${name}`);
    guarded(button, async () => {
      button.disabled = true;
      const result = await send<string>({ cmd: "menu_passkey", vault: passkey.vault, item: passkey.item });
      if (result !== "filled") {
        button.disabled = false;
        hint.textContent = "Couldn't sign in with this passkey.";
      }
    });
    const li = el("li");
    li.append(button);
    list.append(li);
  }
  for (const login of answer.logins) {
    const button = el("button");
    button.type = "button";
    const avatar = el("span", (login.title.trim()[0] ?? "?").toUpperCase(), "avatar");
    const who = el("span", undefined, "who");
    who.append(el("span", login.title || login.username), el("span", `${login.username} · ${login.vault_name}`, "sub"));
    button.append(avatar, who);
    button.setAttribute("aria-label", `Fill ${login.title} ${login.username}`);
    guarded(button, async () => {
      button.disabled = true;
      const result = await send<string>({ cmd: "menu_fill", vault: login.vault, item: login.item });
      if (result === "copied") {
        // The page will ask for the code next: it's ready to paste.
        main.replaceChildren(header(answer.site), el("p", "Filled. The one-time code is copied, ready to paste.", "note"));
        setTimeout(() => void send({ cmd: "menu_close" }), 2500);
      } else if (result !== "filled") {
        button.disabled = false;
        hint.textContent = "Couldn't fill this page.";
      }
    });
    const li = el("li");
    li.append(button);
    list.append(li);
  }
  main.replaceChildren(header(answer.site), list, hint);
}

async function saveOffer() {
  const answer = await send<Pick<Offer, "site" | "username" | "update" | "vaults" | "chosen"> | { none: true }>({
    cmd: "save_view",
  });
  if (!answer || "none" in answer) return void send({ cmd: "menu_close" });
  const title = answer.update ? `Update the password for ${answer.site}?` : `Save this login for ${answer.site}?`;
  const save = el("button", answer.update ? "Update" : "Save", "primary");
  const later = el("button", "Not now");
  save.type = later.type = "button";
  const vault = saveTo(answer.vaults, answer.chosen);
  const finish = async (keep: boolean) => {
    if (keep && unpicked(vault)) return;
    save.disabled = later.disabled = true;
    const result = await send<{ saved?: boolean; vault_name?: string; error?: string }>({
      cmd: "save_answer",
      keep,
      vault: vault?.value,
    });
    if (keep && result?.saved) {
      main.replaceChildren(header(answer.site), el("p", `Saved in ${result.vault_name ?? "BlackBoxus"}.`, "note"));
      setTimeout(() => void send({ cmd: "menu_close" }), 1500);
    } else if (keep) {
      save.disabled = later.disabled = false;
      hint.textContent =
        result?.error === "locked" ? "Unlock BlackBoxus, then try again." : "Couldn't save. Try again from the BlackBoxus button.";
    } else {
      void send({ cmd: "menu_close" });
    }
  };
  guarded(save, () => void finish(true));
  // Declining can't do harm, so it needs no confirmation.
  later.addEventListener("click", () => void finish(false));
  const row = el("div", undefined, "row");
  if (vault) row.append(vault);
  row.append(later, save);
  main.replaceChildren(
    header(""),
    el("p", title, "title"),
    el("p", answer.username || "No username", "sub"),
    row,
    hint,
  );
}

/** A page that looks like a saved site but isn't it: no logins offered,
 *  only the warning, as fake sign-in pages work this way (spec 14.5). */
async function warning() {
  const answer = await send<{ site: string; like: string } | { none: true }>({ cmd: "menu_warning" });
  if (!answer || "none" in answer) return void send({ cmd: "menu_close" });
  const ok = el("button", "OK", "primary");
  ok.type = "button";
  // Closing can't do harm, so it needs no confirmation.
  ok.addEventListener("click", () => void send({ cmd: "menu_close" }));
  const row = el("div", undefined, "row");
  row.append(ok);
  main.replaceChildren(
    header(answer.site),
    el(
      "p",
      `Careful: ${answer.site} looks like ${answer.like}, where you have logins saved, but it isn't the same site. Fake sign-in pages work this way. Check the address before typing anything.`,
      "warn",
    ),
    row,
  );
}

addEventListener("keydown", (e) => {
  if (e.key === "Escape") void send({ cmd: "menu_close" });
});

watchVisibility();
if (kind === "fill") void fillMenu();
else if (kind === "save") void saveOffer();
else if (kind === "warn") void warning();
