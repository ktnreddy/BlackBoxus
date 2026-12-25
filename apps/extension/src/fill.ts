// The functions injected into the page to fill a login. They run in the
// extension's isolated world, only when the user asked from the toolbar,
// the fill menu or the shortcut, never on their own. They fill only fields
// a person can see, and only in a frame still on the origin the app
// approved: the page itself, or a sign-in frame of the same site in it.

/** "filled_code" when the one-time code went into the page too. */
export type FillResult = "filled" | "filled_code" | "wrong_origin" | "no_fields";

/** What a frame holds: where it is, and whether it has sign-in, card
 *  or address fields a person can see, to choose which frames of a page
 *  to fill and what to offer. Reads no values. */
export interface Probe {
  url: string;
  fields: boolean;
  card: boolean;
  address: boolean;
  /** It has a field for a new password, and what it says about it. */
  fresh: NewField | null;
}

/** A new password field's own rules: its attributes. */
export interface NewField {
  rules: string | null;
  min: number | null;
  max: number | null;
}

export function probeFields(): Probe {
  const shown = (el: HTMLInputElement): boolean => {
    if (el.disabled || el.readOnly) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    const style = getComputedStyle(el);
    return style.visibility !== "hidden" && style.display !== "none";
  };
  const parts = [...document.querySelectorAll<HTMLInputElement | HTMLSelectElement>("input, select")]
    .filter((el) => !(el instanceof HTMLInputElement) || shown(el))
    .map((el) => {
      const words = `${el.autocomplete} ${el.name} ${el.id} ${el.getAttribute("aria-label") ?? ""} ${
        el instanceof HTMLInputElement ? el.placeholder : ""
      }`.toLowerCase();
      return words;
    });
  const card = parts.some((w) =>
    /\bcc-(number|csc|exp)|card.?num|cardnumber|ccnum|\bcvc|\bcvv|\bcsc\b|exp.?month|exp.?year/.test(w),
  );
  const address = parts.filter((w) => /street-address|address-line1|postal-code|\bzip|address-level2|\bcity\b/.test(w)).length >= 2;
  // An email box in an address or card form is a contact detail, not a
  // sign-in: it only counts on its own.
  const inputs = [...document.querySelectorAll("input")].filter(shown);
  const fields =
    inputs.some((i) => i.type === "password" || /\b(username|one-time-code)\b/.test(i.autocomplete)) ||
    (!address && !card && inputs.some((i) => i.type === "email" || /\bemail\b/.test(i.autocomplete)));
  // A field for a new password says so, or comes with one to repeat it in.
  const passwords = inputs.filter((i) => i.type === "password");
  const marked = passwords.filter((i) => /\bnew-password\b/.test(i.autocomplete));
  const plain = passwords.filter((i) => !/\bcurrent-password\b/.test(i.autocomplete));
  const made = marked[0] ?? (plain.length >= 2 ? plain.at(-1) : undefined);
  const fresh = made
    ? {
        rules: made.getAttribute("passwordrules")?.slice(0, 2000) ?? null,
        min: made.minLength > 0 ? made.minLength : null,
        max: made.maxLength > 0 ? made.maxLength : null,
      }
    : null;
  return { url: location.href, fields, card, address, fresh };
}

/** Fills a new password into this frame's field for one, and the field to
 *  repeat it in; the current one, on a change form, is left alone. */
export function fillNew(origin: string, password: string): FillResult {
  if (location.origin !== origin) return "wrong_origin";
  const visible = (el: HTMLInputElement): boolean => {
    if (el.disabled || el.readOnly) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    for (let node: Element | null = el; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.visibility === "hidden" || style.display === "none" || Number(style.opacity) < 0.1) return false;
    }
    return true;
  };
  const passwords = [...document.querySelectorAll("input")].filter((i) => i.type === "password" && visible(i));
  const marked = passwords.filter((i) => /\bnew-password\b/.test(i.autocomplete));
  const plain = passwords.filter((i) => !/\bcurrent-password\b/.test(i.autocomplete));
  const into = marked.length > 0 ? marked : plain.length >= 2 ? plain.slice(-2) : [];
  for (const el of into) {
    el.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(el, password);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }
  return into.length > 0 ? "filled" : "no_fields";
}

/** One part of a card or address, and how to tell its field: the
 *  `autocomplete` token pages are meant to use, then words in the field's
 *  name, ID or label that pages use instead. */
type Part = [key: string, token: RegExp, words: RegExp];

/** Fills a card or address form in this frame, with `values` by part.
 *  Only fields a person can see; only if the frame is still on `origin`. */
export function fillForm(origin: string, kind: "card" | "address", values: Record<string, string>): FillResult {
  if (location.origin !== origin) return "wrong_origin";
  const parts = kind === "card" ? CARD_PARTS_IN_PAGE() : ADDRESS_PARTS_IN_PAGE();
  const visible = (el: HTMLElement): boolean => {
    if ((el as HTMLInputElement).disabled || (el as HTMLInputElement).readOnly) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    for (let node: Element | null = el; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.visibility === "hidden" || style.display === "none" || Number(style.opacity) < 0.1) return false;
    }
    return true;
  };
  const words = (el: HTMLInputElement | HTMLSelectElement) => {
    const label = el.id ? (document.querySelector(`label[for="${CSS.escape(el.id)}"]`)?.textContent ?? "") : "";
    return `${el.name} ${el.id} ${el.getAttribute("aria-label") ?? ""} ${
      el instanceof HTMLInputElement ? el.placeholder : ""
    } ${label}`.toLowerCase();
  };
  const set = (el: HTMLInputElement | HTMLSelectElement, value: string) => {
    if (el instanceof HTMLSelectElement) {
      const want = value.toLowerCase();
      const plain = (t: string) => t.trim().toLowerCase();
      const option = [...el.options].find(
        (o) =>
          plain(o.value) === want ||
          plain(o.text) === want ||
          // A month as 1 or 01, a year as 27 or 2027.
          (/^\d+$/.test(want) && /^\d+$/.test(plain(o.value)) && Number(o.value) === Number(want)) ||
          (want.length === 4 && plain(o.value) === want.slice(2)),
      );
      if (!option) return false;
      el.value = option.value;
    } else {
      el.focus();
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  };
  const fields = [...document.querySelectorAll<HTMLInputElement | HTMLSelectElement>("input, select")].filter(
    (el) => visible(el) && !(el instanceof HTMLInputElement && ["hidden", "password", "checkbox", "radio", "submit", "button"].includes(el.type)),
  );
  const used = new Set<Element>();
  let filled = false;
  // Fields marked with the standard tokens first, then by their words.
  for (const pass of [0, 1] as const) {
    for (const [key, token, wordsLike] of parts) {
      const value = values[key];
      if (!value) continue;
      for (const el of fields) {
        if (used.has(el)) continue;
        const match = pass === 0 ? token.test(el.autocomplete) : !el.autocomplete.trim() && wordsLike.test(words(el));
        if (!match) continue;
        used.add(el);
        if (set(el, value)) filled = true;
      }
    }
  }
  return filled ? "filled" : "no_fields";

  // Injected functions carry no outer variables: the tables are rebuilt
  // here from their source.
  function CARD_PARTS_IN_PAGE(): Part[] {
    return [
      ["number", /\bcc-number\b/, /card.?num|cardnumber|ccnum|\bpan\b/],
      ["name", /\bcc-name\b/, /name.?on.?card|card.?holder|cc.?name|holder.?name/],
      ["month", /\bcc-exp-month\b/, /exp.*m(on)?th|\bmm\b|month/],
      ["year", /\bcc-exp-year\b/, /exp.*y(ea)?r|\byy(yy)?\b|year/],
      ["expiry", /\bcc-exp\b/, /expir|exp.?date|mm.?.?yy|valid.?thru/],
      ["code", /\bcc-csc\b/, /\bcvc|\bcvv|\bcsc|security.?code|card.?code|\bcid\b/],
    ];
  }
  function ADDRESS_PARTS_IN_PAGE(): Part[] {
    return [
      ["given_name", /\bgiven-name\b/, /first.?name|given.?name|\bfname/],
      ["family_name", /\bfamily-name\b/, /last.?name|family.?name|surname|\blname/],
      ["name", /(^|\s)name\b/, /full.?name|^\s*name\b|\byour.?name/],
      ["email", /\bemail\b/, /e.?mail/],
      ["phone", /\btel\b/, /phone|mobile|\btel\b/],
      ["company", /\borganization\b/, /company|organi[sz]ation/],
      ["street", /\b(street-address|address-line1)\b/, /address.?(line)?.?1|street|^\s*address\b/],
      ["line2", /\baddress-line2\b/, /address.?(line)?.?2|apartment|suite|\bapt\b|\bflat\b/],
      ["city", /\baddress-level2\b/, /\bcity\b|\btown\b|locality/],
      ["region", /\baddress-level1\b/, /\bstate\b|province|region|county/],
      ["postal_code", /\bpostal-code\b/, /postal|post.?code|\bzip|pin.?code/],
      ["country", /\bcountry(-name)?\b/, /country/],
    ];
  }
}

export function fillLogin(
  origin: string,
  username: string,
  password: string,
  totp: string | null,
): FillResult {
  if (location.origin !== origin) return "wrong_origin";

  const visible = (el: HTMLInputElement): boolean => {
    if (el.disabled || el.readOnly) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    for (let node: Element | null = el; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.visibility === "hidden" || style.display === "none" || Number(style.opacity) < 0.1) {
        return false;
      }
    }
    return true;
  };
  const set = (el: HTMLInputElement, value: string) => {
    el.focus();
    // The native setter, so pages that track input with frameworks notice.
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const textual = (el: HTMLInputElement) => ["text", "email", "tel", ""].includes(el.type);

  const inputs = [...document.querySelectorAll("input")].filter(visible);
  const pw = inputs.find((i) => i.type === "password" && i.autocomplete !== "new-password") ??
    inputs.find((i) => i.type === "password");
  let filled = false;

  if (pw) {
    if (password) {
      set(pw, password);
      filled = true;
    }
    // The username is the nearest text field before the password field.
    const before = inputs.filter(
      (i) => textual(i) && i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING,
    );
    const scoped = pw.form ? before.filter((i) => i.form === pw.form) : before;
    const user = scoped.at(-1) ?? before.at(-1);
    if (user && username) {
      set(user, username);
      filled = true;
    }
    return filled ? "filled" : "no_fields";
  }

  // A one-time code step.
  const otp = inputs.find(
    (i) => i.autocomplete === "one-time-code" || /otp|totp|2fa|mfa/i.test(`${i.name} ${i.id}`),
  );
  if (otp && totp) {
    set(otp, totp);
    return "filled_code";
  }

  // A username step before the password is asked for.
  const user =
    inputs.find((i) => textual(i) && /username|email/.test(i.autocomplete)) ??
    inputs.find((i) => i.type === "email");
  if (user && username) {
    set(user, username);
    return "filled";
  }
  return "no_fields";
}
