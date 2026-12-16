// Runs in the extension's isolated world next to webauthn.ts, which runs
// in the page's own world and can't reach the extension itself. It passes
// each passkey request on to the extension over its own connection, and
// the answer back. Spec section 14.8.
//
// What the page sends is only the request: the extension reads which page
// sent it from the browser (the connection's sender), never from here.
//
// No imports: the browser runs this as a classic script.

(() => {
  const marker = "__blackboxus_webauthn_bridge";
  const scope = globalThis as unknown as Record<string, boolean>;
  if (scope[marker]) return;
  scope[marker] = true;

  const REQUEST = "blackboxus-webauthn-request";
  const RESPONSE = "blackboxus-webauthn-response";
  const open = new Map<number, chrome.runtime.Port>();

  function respond(answer: object) {
    document.dispatchEvent(new CustomEvent(RESPONSE, { detail: JSON.stringify(answer) }));
  }

  document.addEventListener(REQUEST, (e) => {
    const detail = (e as CustomEvent).detail;
    if (typeof detail !== "string" || detail.length > 64_000) return;
    let message: { id?: unknown; cancel?: unknown; kind?: unknown; options?: unknown; mediation?: unknown };
    try {
      message = JSON.parse(detail) as typeof message;
    } catch {
      return;
    }
    const id = message.id;
    if (typeof id !== "number") return;
    if (message.cancel === true) {
      open.get(id)?.disconnect();
      open.delete(id);
      return;
    }
    if ((message.kind !== "create" && message.kind !== "get") || typeof message.options !== "object" || open.has(id)) {
      return respond({ id, outcome: "other" });
    }
    let port: chrome.runtime.Port;
    try {
      port = chrome.runtime.connect({ name: "passkey" });
    } catch {
      // The extension was updated or removed: the browser takes it.
      return respond({ id, outcome: "other" });
    }
    open.set(id, port);
    let answered = false;
    port.onMessage.addListener((answer: { outcome?: unknown; credential?: unknown; name?: unknown }) => {
      if (answered) return;
      answered = true;
      open.delete(id);
      clearInterval(alive);
      respond({
        id,
        outcome: answer.outcome,
        credential: typeof answer.credential === "string" ? answer.credential : undefined,
        name: typeof answer.name === "string" ? answer.name : undefined,
      });
      port.disconnect();
    });
    // A sign-in field's suggestions can wait a long time; Chrome stops an
    // idle extension after about 30 seconds, and a message keeps it going.
    const alive = setInterval(() => {
      try {
        port.postMessage({ ping: true });
      } catch {
        clearInterval(alive);
      }
    }, 20_000);
    port.onDisconnect.addListener(() => {
      clearInterval(alive);
      open.delete(id);
      if (!answered) {
        answered = true;
        respond({ id, outcome: "other" });
      }
    });
    port.postMessage({ kind: message.kind, options: message.options, mediation: message.mediation === "conditional" ? "conditional" : null });
  });
})();
