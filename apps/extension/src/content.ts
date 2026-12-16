// Runs in web pages, in the extension's isolated world, only after the user
// turns on "Fill menu and save offers" in the popup (which grants the
// extension access to websites). Spec section 14.6 and 14.7. In frames
// inside a page it only passes on logins typed there; the menu and save
// offers show in the page itself.
//
// It never sees usernames or saved passwords: the fill menu is a separate
// extension page in a frame, which asks the extension directly. This script
// only places that frame next to a login field the user clicked, and,
// when a login form is submitted, passes what was typed to the extension
// so the app can offer to save it.
//
// No imports: the browser runs this as a classic script, not a module.

(() => {
  // A second injection into the same page (an update, say) does nothing.
  const marker = "__blackboxus_content";
  const scope = globalThis as unknown as Record<string, boolean>;
  if (scope[marker]) return;
  scope[marker] = true;

  type Kind = "fill" | "save" | "warn";
  type Frame = { host: HTMLElement; frame: HTMLIFrameElement; kind: Kind; field: HTMLInputElement | null };

  /** Whether this is the page itself, not a frame inside it. */
  const topFrame = window.top === window;

  /** Intersection Observer v2, which the menu needs to know it can be
   *  seen. Chrome, Edge and Brave have it; Firefox doesn't yet, so there
   *  the fill menu isn't shown and save offers wait in the toolbar. */
  const inPageMenus = topFrame && "isVisible" in IntersectionObserverEntry.prototype;

  let open: Frame | null = null;
  let lastTab = 0;

  const send = <T>(message: object): Promise<T | null> =>
    (chrome.runtime.sendMessage(message) as Promise<T>).catch(() => null);

  const textual = (el: HTMLInputElement) => ["text", "email", "tel", ""].includes(el.type);

  const visible = (el: HTMLInputElement): boolean => {
    if (el.disabled || el.readOnly) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    const style = getComputedStyle(el);
    return style.visibility !== "hidden" && style.display !== "none";
  };

  const passwordFields = (root: ParentNode = document) =>
    [...root.querySelectorAll<HTMLInputElement>("input[type=password]")].filter(visible);

  /** Whether a field is part of a sign-in: a password field, or a text
   *  field in a form (or page) that has one, or one marked as a username. */
  const loginField = (el: HTMLInputElement): boolean => {
    if (!visible(el)) return false;
    if (el.type === "password") return el.autocomplete !== "new-password";
    if (!textual(el)) return false;
    if (/\b(username|email)\b/.test(el.autocomplete)) return true;
    const scope = el.form ?? document;
    return passwordFields(scope).length > 0;
  };

  // ── The frame ───────────────────────────────────────────────────────────

  function close() {
    if (!open) return;
    const { host, kind } = open;
    open = null;
    try {
      host.hidePopover();
    } catch {
      // Already hidden.
    }
    host.remove();
    void send({ cmd: "frame_closed", kind });
  }

  function place(f: Frame) {
    const width = f.kind === "save" ? 340 : Math.min(360, Math.max(280, f.field?.offsetWidth ?? 0));
    const height = Number(f.frame.dataset.height ?? 120);
    let left: number;
    let top: number;
    if (f.kind === "save" || !f.field) {
      left = innerWidth - width - 16;
      top = 16;
    } else {
      const box = f.field.getBoundingClientRect();
      left = Math.min(Math.max(8, box.left), innerWidth - width - 8);
      top = box.bottom + 6;
      // Above the field if there's no room below.
      if (top + height > innerHeight - 8 && box.top - height - 6 > 8) top = box.top - height - 6;
    }
    f.host.style.setProperty("left", `${Math.round(left)}px`, "important");
    f.host.style.setProperty("top", `${Math.round(top)}px`, "important");
    f.frame.style.setProperty("width", `${width}px`, "important");
    f.frame.style.setProperty("height", `${height}px`, "important");
  }

  /** Shows the menu or the save offer in an extension page, in the top
   *  layer, inside a closed shadow root. The page can still hide or cover
   *  it; the frame itself then refuses clicks (see menu.ts). */
  function show(kind: Kind, token: string, height: number, field: HTMLInputElement | null) {
    close();
    const host = document.createElement("blackboxus-frame");
    host.setAttribute("popover", "manual");
    for (const [k, v] of Object.entries({
      position: "fixed",
      inset: "auto",
      margin: "0",
      padding: "0",
      border: "0",
      background: "transparent",
      overflow: "visible",
      opacity: "1",
      transform: "none",
      filter: "none",
      "z-index": "2147483647",
    })) {
      host.style.setProperty(k, v, "important");
    }
    const shadow = host.attachShadow({ mode: "closed" });
    const frame = document.createElement("iframe");
    // The token is in the fragment, which is never sent anywhere and isn't
    // listed in the page's resource timings.
    frame.src = `${chrome.runtime.getURL("menu.html")}#${kind}.${token}`;
    frame.title =
      kind === "save" ? "BlackBoxus: save this login?" : kind === "warn" ? "BlackBoxus: check this site" : "BlackBoxus logins";
    frame.dataset.height = String(height);
    for (const [k, v] of Object.entries({
      display: "block",
      border: "0",
      "border-radius": "14px",
      "color-scheme": "dark",
      background: "#141416",
      "box-shadow": "0 12px 32px rgba(0,0,0,.45)",
    })) {
      frame.style.setProperty(k, v, "important");
    }
    shadow.append(frame);
    document.documentElement.append(host);
    open = { host, frame, kind, field };
    place(open);
    try {
      host.showPopover();
    } catch {
      // No popover support: it stays an ordinary fixed element.
    }
  }

  async function offerMenu(field: HTMLInputElement) {
    if (!inPageMenus || !loginField(field)) return;
    if (open?.kind === "fill" && open.field === field) return;
    const answer = await send<{ token: string; count: number; warn?: true } | { none: true }>({ cmd: "menu_open" });
    // The field must still be the one in use.
    if (!answer || !("token" in answer) || document.activeElement !== field) return;
    // A page that looks like a saved site: the warning, not logins.
    if (answer.warn) return show("warn", answer.token, 168, field);
    const rows = Math.min(answer.count, 4);
    // Header, rows and room for a one-line note.
    show("fill", answer.token, 66 + rows * 50, field);
  }

  // The menu opens only for a real click on a login field, or when the
  // user tabs into one: never because the page moved focus by itself, so
  // a page can't make it appear under the pointer.
  addEventListener(
    "pointerup",
    (e) => {
      if (e.isTrusted && e.target instanceof HTMLInputElement) void offerMenu(e.target);
    },
    true,
  );
  addEventListener(
    "keydown",
    (e) => {
      if (!e.isTrusted) return;
      if (e.key === "Tab") lastTab = performance.now();
      if (e.key === "Escape") close();
    },
    true,
  );
  addEventListener(
    "focusin",
    (e) => {
      if (e.target instanceof HTMLInputElement && performance.now() - lastTab < 300) void offerMenu(e.target);
    },
    true,
  );
  addEventListener(
    "focusout",
    () => {
      // Clicking into the menu moves focus to its frame; anything else
      // closes it.
      setTimeout(() => {
        if (open?.kind === "fill" && document.activeElement !== open.host && document.activeElement !== open.field) {
          close();
        }
      }, 150);
    },
    true,
  );
  addEventListener("scroll", () => open && place(open), { capture: true, passive: true });
  addEventListener("resize", () => open && place(open), { passive: true });

  chrome.runtime.onMessage.addListener((message: { cmd?: string }, sender) => {
    if (!topFrame || sender.id !== chrome.runtime.id || sender.tab) return;
    if (message.cmd === "close_frame") close();
    if (message.cmd === "show_save") void offerSave();
  });

  // ── Saving what was typed ───────────────────────────────────────────────

  let lastSent = "";

  /** Reads a submitted login: the new password on a sign-up or change
   *  form, otherwise the password, and the username typed before it. */
  function submitted(root: ParentNode): { username: string; password: string } | null {
    const pws = passwordFields(root).filter((p) => p.value);
    if (pws.length === 0) return null;
    const marked = pws.filter((p) => p.autocomplete === "new-password");
    // current, new, confirm: the new one; new, confirm: the first.
    const pw = marked[0] ?? (pws.length >= 3 ? pws[1] : pws[0]);
    if (!pw) return null;
    const inputs = [...(root.querySelectorAll<HTMLInputElement>("input") ?? [])].filter(
      (i) => visible(i) && textual(i) && i.value.trim(),
    );
    const first = pws[0] as HTMLInputElement;
    const before = inputs.filter((i) => i.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING);
    const user =
      before.find((i) => /\b(username|email)\b/.test(i.autocomplete)) ??
      before.at(-1) ??
      inputs.find((i) => /\b(username|email)\b/.test(i.autocomplete));
    return { username: user?.value.trim() ?? "", password: pw.value };
  }

  /** On the first screen of a sign-in that asks for the password next:
   *  the username typed, if the field is plainly one. */
  function usernameOnly(root: ParentNode): string | null {
    if (passwordFields(root).length > 0) return null;
    const typed = [...root.querySelectorAll<HTMLInputElement>("input")].filter(
      (i) => visible(i) && textual(i) && i.value.trim(),
    );
    const named = typed.filter(
      (i) =>
        /\b(username|email)\b/.test(i.autocomplete) ||
        i.type === "email" ||
        /user|email|login|account/i.test(`${i.name} ${i.id}`),
    );
    // One plain username field, not a search box or a longer form.
    return named.length === 1 && typed.length <= 2 ? (named[0]?.value.trim() ?? null) : null;
  }

  function capture(root: ParentNode) {
    const login = submitted(root);
    if (!login) {
      const username = usernameOnly(root);
      if (username) void send({ cmd: "remember_username", username });
      return;
    }
    // Pressing Enter and clicking the button both count once.
    const key = `${login.username}\u0000${login.password}`;
    if (key === lastSent) return;
    lastSent = key;
    setTimeout(() => (lastSent = ""), 5000);
    void send({ cmd: "offer_save", username: login.username, password: login.password });
  }

  addEventListener(
    "submit",
    (e) => {
      if (e.isTrusted && e.target instanceof HTMLFormElement) capture(e.target);
    },
    true,
  );
  /** Words on buttons that send a sign-in, outside forms. */
  const sends = /\b(log ?in|sign ?in|sign ?up|register|continue|next|submit|save|create|change|reset|update)\b/i;

  /** Whether clicking a button sends the login: a submit button in a
   *  form, or, for pages that send fields from a click handler without a
   *  form, a button named like it. Not, say, a "show password" toggle. */
  const submits = (button: Element): boolean => {
    const form = button.closest("form");
    if (button instanceof HTMLButtonElement) {
      if (form) return button.type === "submit";
    } else if (button instanceof HTMLInputElement) {
      if (button.type === "submit") return true;
      if (form) return false;
    }
    const name = `${button.textContent ?? ""} ${button.getAttribute("aria-label") ?? ""} ${
      button instanceof HTMLInputElement ? button.value : ""
    }`;
    return sends.test(name);
  };

  // Many sign-in pages never submit a form: they send the fields from a
  // button's click handler. Clicking such a button with a filled password
  // field, or Enter in one, counts as submitting it.
  addEventListener(
    "click",
    (e) => {
      if (!e.isTrusted || !(e.target instanceof Element)) return;
      const button = e.target.closest("button, input[type=submit], input[type=button], [role=button]");
      if (!button || !submits(button)) return;
      capture(button.closest("form") ?? document);
    },
    true,
  );
  addEventListener(
    "keydown",
    (e) => {
      if (e.isTrusted && e.key === "Enter" && e.target instanceof HTMLInputElement && loginField(e.target)) {
        capture(e.target.form ?? document);
      } else if (e.isTrusted && e.key === "Enter" && e.target instanceof HTMLInputElement && textual(e.target)) {
        // Enter in a username-only field: remembered for the next screen.
        const username = usernameOnly(e.target.form ?? document);
        if (username) void send({ cmd: "remember_username", username });
      }
    },
    true,
  );

  /** Shows a waiting save offer, after the page that took the login has
   *  moved on (most sign-ins load a new page). */
  async function offerSave() {
    if (!inPageMenus) return;
    const answer = await send<{ token: string } | { none: true }>({ cmd: "save_open" });
    if (answer && "token" in answer) show("save", answer.token, 150, null);
  }

  void offerSave();
})();
