// Opens a BlackBoxus share link (spec section 6.10) in the browser:
//
//   https://blackboxus.pages.dev/s#{id}.{key}
//
// The key never leaves this page: it is read from the part after "#",
// which browsers don't send to any server, and removed from the address
// bar straight away. The server hands over only the ciphertext, which is
// decrypted here with AES-256-GCM. Everything is shown with textContent,
// never as HTML.
"use strict";

(() => {
  const API = "https://api.blackboxus.workers.dev";
  const AAD_PREFIX = "BlackBoxus link v1";
  const $ = (id) => document.getElementById(id);

  function fromB64url(text) {
    if (!/^[A-Za-z0-9_-]*$/.test(text)) return null;
    const b64 = text.replace(/-/g, "+").replace(/_/g, "/");
    const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
    try {
      return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
    } catch {
      return null;
    }
  }

  function status(text) {
    const el = $("share-status");
    el.textContent = text;
    el.hidden = false;
  }

  // Read the link, then take the key out of the address bar and history.
  const [idText, keyText] = location.hash.slice(1).split(".");
  history.replaceState(null, "", location.pathname);
  const id = idText ? fromB64url(idText) : null;
  const key = keyText ? fromB64url(keyText) : null;
  if (!id || id.length !== 16 || !key || key.length !== 32) {
    $("share-intro").hidden = true;
    status("This link isn't complete. Ask for it to be sent again, and copy all of it.");
    return;
  }
  if (!window.crypto || !crypto.subtle) {
    $("share-intro").hidden = true;
    status("This browser can't decrypt the details. Try an up-to-date Chrome, Firefox, Safari or Edge.");
    return;
  }

  function fieldRow(list, field) {
    const label = document.createElement("dt");
    label.textContent = String(field.label ?? "");
    const row = document.createElement("dd");
    const value = document.createElement("span");
    value.className = "mono share-value";
    const text = String(field.value ?? "");
    const hidden = field.hidden === true;
    value.textContent = hidden ? "••••••••••" : text;
    row.append(value);
    if (hidden) {
      const show = document.createElement("button");
      show.type = "button";
      show.className = "btn sm";
      show.textContent = "Show";
      show.addEventListener("click", () => {
        const showing = show.textContent === "Hide";
        value.textContent = showing ? "••••••••••" : text;
        show.textContent = showing ? "Show" : "Hide";
      });
      row.append(show);
    }
    if (navigator.clipboard) {
      const copy = document.createElement("button");
      copy.type = "button";
      copy.className = "btn sm";
      copy.textContent = "Copy";
      copy.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(text);
          copy.textContent = "Copied";
          setTimeout(() => (copy.textContent = "Copy"), 2000);
        } catch {
          copy.textContent = "Couldn't copy";
        }
      });
      row.append(copy);
    }
    list.append(label, row);
  }

  async function open() {
    const button = $("share-open");
    button.disabled = true;
    button.textContent = "Opening…";
    let answer;
    try {
      const response = await fetch(`${API}/v1/links/${idText}/open`, {
        method: "POST",
        credentials: "omit",
        cache: "no-store",
        referrerPolicy: "no-referrer",
      });
      if (response.status === 404) {
        $("share-intro").hidden = true;
        status("This link has expired, has been opened as many times as allowed, or was removed. Ask for a new one.");
        return;
      }
      if (response.status === 429) {
        status("Too many tries from here. Wait a few minutes and try again.");
        button.disabled = false;
        button.textContent = "Show the details";
        return;
      }
      if (!response.ok) throw new Error(String(response.status));
      answer = await response.json();
    } catch {
      status("Couldn't reach BlackBoxus. Check your connection and try again.");
      button.disabled = false;
      button.textContent = "Show the details";
      return;
    }
    try {
      const sealed = fromB64url(String(answer.sealed));
      if (!sealed || sealed.length < 28) throw new Error("short");
      const aad = new Uint8Array([...new TextEncoder().encode(AAD_PREFIX), ...id]);
      const cryptoKey = await crypto.subtle.importKey("raw", key, "AES-GCM", false, ["decrypt"]);
      const plain = await crypto.subtle.decrypt(
        { name: "AES-GCM", iv: sealed.slice(0, 12), additionalData: aad },
        cryptoKey,
        sealed.slice(12),
      );
      const payload = JSON.parse(new TextDecoder().decode(plain));
      if (payload.v !== 1 || !Array.isArray(payload.fields)) throw new Error("format");
      $("share-intro").hidden = true;
      $("share-title").textContent = String(payload.title || "Shared details");
      const list = $("share-fields");
      for (const field of payload.fields) fieldRow(list, field);
      const expires = new Date(Number(answer.expires_ms)).toLocaleString(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      });
      const left = Number(answer.views_left);
      $("share-meta").textContent =
        left === 0
          ? "That was the last view: the link no longer works."
          : `The link works ${left} more ${left === 1 ? "time" : "times"}, until ${expires}.`;
      $("share-result").hidden = false;
    } catch {
      $("share-intro").hidden = true;
      status("This link couldn't be decrypted. It may have been copied incompletely, or changed.");
    }
  }

  const button = $("share-open");
  button.disabled = false;
  button.addEventListener("click", open, { once: false });
})();
