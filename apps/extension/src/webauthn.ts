// Runs in the page's own world (not the extension's), on secure pages,
// only after the user turns on passkeys in the popup. Spec section 14.8.
//
// It wraps `navigator.credentials.create()` and `.get()`. A request for a
// passkey (`publicKey`) is passed, as JSON, to the extension's script in
// its isolated world (webauthn-bridge.ts), which asks the extension; every
// other request, and any passkey request the user sends elsewhere ("Use
// another device"), goes to the browser exactly as before.
//
// Nothing here is trusted: the page can see and change this script, and
// could send the same events itself. That gains it nothing, as the
// extension takes the page's address from the browser, not from here, and
// asks the user before anything is made or used.
//
// No imports: the browser runs this as a classic script.

(() => {
  const marker = "__blackboxus_webauthn";
  const scope = globalThis as unknown as Record<string, boolean>;
  if (scope[marker]) return;
  scope[marker] = true;

  const credentials = navigator.credentials as CredentialsContainer | undefined;
  if (!credentials || typeof PublicKeyCredential === "undefined") return;

  const realCreate = credentials.create.bind(credentials);
  const realGet = credentials.get.bind(credentials);
  const REQUEST = "blackboxus-webauthn-request";
  const RESPONSE = "blackboxus-webauthn-response";

  /** What the extension answered. */
  interface Answer {
    id: number;
    /** ok: here is the credential; other: let the browser handle it;
     *  error: fail with `name`; abort: the page gave up. */
    outcome: "ok" | "other" | "error" | "abort";
    credential?: string;
    name?: string;
  }

  let next = 1;
  const waiting = new Map<number, (a: Answer) => void>();

  document.addEventListener(RESPONSE, (e) => {
    const detail = (e as CustomEvent).detail;
    if (typeof detail !== "string") return;
    let answer: Answer;
    try {
      answer = JSON.parse(detail) as Answer;
    } catch {
      return;
    }
    const done = waiting.get(answer.id);
    if (done) {
      waiting.delete(answer.id);
      done(answer);
    }
  });

  function post(message: object) {
    document.dispatchEvent(new CustomEvent(REQUEST, { detail: JSON.stringify(message) }));
  }

  /** Asks the extension; `cancel` withdraws the question. */
  function ask(kind: "create" | "get", options: object, mediation: string | null, signal?: AbortSignal | null) {
    const id = next++;
    const cancel = () => {
      if (!waiting.has(id)) return;
      waiting.get(id)?.({ id, outcome: "abort" });
      waiting.delete(id);
      post({ id, cancel: true });
    };
    const answer = new Promise<Answer>((resolve) => {
      waiting.set(id, resolve);
      signal?.addEventListener("abort", cancel, { once: true });
    });
    post({ id, kind, options, mediation });
    return { answer, cancel };
  }

  // ── WebAuthn JSON (base64url), as in the WebAuthn Level 3 toJSON forms ──

  function bytes(source: unknown): Uint8Array {
    if (source instanceof ArrayBuffer) return new Uint8Array(source);
    if (ArrayBuffer.isView(source)) return new Uint8Array(source.buffer, source.byteOffset, source.byteLength);
    throw new TypeError("not a buffer");
  }

  function b64url(source: unknown): string {
    let text = "";
    for (const b of bytes(source)) text += String.fromCharCode(b);
    return btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }

  function buffer(text: string): ArrayBuffer {
    const plain = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
    const out = new Uint8Array(plain.length);
    for (let i = 0; i < plain.length; i++) out[i] = plain.charCodeAt(i);
    return out.buffer;
  }

  type Described = { type?: string; id: BufferSource; transports?: string[] };
  const described = (list: readonly Described[] | undefined) =>
    (list ?? []).map((c) => ({ type: c.type ?? "public-key", id: b64url(c.id), transports: c.transports ?? [] }));

  function createJSON(o: PublicKeyCredentialCreationOptions) {
    return {
      rp: { id: o.rp.id, name: o.rp.name },
      user: { id: b64url(o.user.id), name: o.user.name, displayName: o.user.displayName },
      challenge: b64url(o.challenge),
      pubKeyCredParams: (o.pubKeyCredParams ?? []).map((p) => ({ type: p.type, alg: p.alg })),
      excludeCredentials: described(o.excludeCredentials as readonly Described[] | undefined),
      authenticatorSelection: o.authenticatorSelection ?? {},
      attestation: o.attestation ?? "none",
    };
  }

  function getJSON(o: PublicKeyCredentialRequestOptions) {
    return {
      rpId: o.rpId,
      challenge: b64url(o.challenge),
      allowCredentials: described(o.allowCredentials as readonly Described[] | undefined),
      userVerification: o.userVerification ?? "preferred",
    };
  }

  // ── The credential handed back, shaped like the browser's own ──────────

  /** Own properties on an object made from the real prototype, so
   *  `instanceof` holds and nothing calls the browser's getters on it. */
  function shaped<T extends object>(proto: object, fields: Record<string, unknown>): T {
    const out = Object.create(proto) as T;
    for (const [k, v] of Object.entries(fields)) {
      Object.defineProperty(out, k, { value: v, enumerable: true });
    }
    return out;
  }

  type ResponseJSON = {
    id: string;
    rawId: string;
    type: string;
    authenticatorAttachment?: string;
    response: Record<string, unknown>;
    clientExtensionResults?: Record<string, unknown>;
  };

  function credential(json: ResponseJSON, response: object): PublicKeyCredential {
    return shaped<PublicKeyCredential>(PublicKeyCredential.prototype, {
      id: json.id,
      rawId: buffer(json.rawId),
      type: "public-key",
      authenticatorAttachment: json.authenticatorAttachment ?? "platform",
      response,
      getClientExtensionResults: () => structuredClone(json.clientExtensionResults ?? {}),
      toJSON: () => structuredClone(json),
    });
  }

  function made(text: string): PublicKeyCredential {
    const json = JSON.parse(text) as ResponseJSON;
    const r = json.response as Record<string, string | number | string[]>;
    const response = shaped(AuthenticatorAttestationResponse.prototype, {
      clientDataJSON: buffer(String(r.clientDataJSON)),
      attestationObject: buffer(String(r.attestationObject)),
      getTransports: () => [...((r.transports as string[] | undefined) ?? [])],
      getAuthenticatorData: () => buffer(String(r.authenticatorData)),
      getPublicKey: () => (typeof r.publicKey === "string" ? buffer(r.publicKey) : null),
      getPublicKeyAlgorithm: () => Number(r.publicKeyAlgorithm),
      toJSON: () => structuredClone(json.response),
    });
    return credential(json, response);
  }

  function signed(text: string): PublicKeyCredential {
    const json = JSON.parse(text) as ResponseJSON;
    const r = json.response as Record<string, string | undefined>;
    const response = shaped(AuthenticatorAssertionResponse.prototype, {
      clientDataJSON: buffer(String(r.clientDataJSON)),
      authenticatorData: buffer(String(r.authenticatorData)),
      signature: buffer(String(r.signature)),
      userHandle: r.userHandle ? buffer(r.userHandle) : null,
      toJSON: () => structuredClone(json.response),
    });
    return credential(json, response);
  }

  function failure(answer: Answer, signal?: AbortSignal | null): unknown {
    if (answer.outcome === "abort") return signal?.reason ?? new DOMException("The operation was aborted.", "AbortError");
    return new DOMException(
      answer.name === "InvalidStateError"
        ? "A passkey for this account is already saved."
        : "The operation either timed out or was not allowed.",
      answer.name === "InvalidStateError" ? "InvalidStateError" : "NotAllowedError",
    );
  }

  // ── The wrapped methods ────────────────────────────────────────────────

  async function create(options?: CredentialCreationOptions): Promise<Credential | null> {
    if (!options?.publicKey) return realCreate(options);
    // A passkey upgrade: BlackBoxus answers right after it filled that
    // login's password, and otherwise leaves it to the browser.
    const mediation = (options as { mediation?: string }).mediation === "conditional" ? "conditional" : null;
    let json: object;
    try {
      json = createJSON(options.publicKey);
    } catch {
      return realCreate(options);
    }
    if (options.signal?.aborted) throw options.signal.reason;
    const { answer } = ask("create", json, mediation, options.signal);
    const a = await answer;
    if (a.outcome === "ok" && a.credential) return made(a.credential);
    if (a.outcome === "other") return realCreate(options);
    throw failure(a, options.signal);
  }

  async function get(options?: CredentialRequestOptions): Promise<Credential | null> {
    if (!options?.publicKey) return realGet(options);
    let json: object;
    try {
      json = getJSON(options.publicKey);
    } catch {
      return realGet(options);
    }
    if (options.signal?.aborted) throw options.signal.reason;
    if (options.mediation === "conditional") return conditional(options, json);
    const { answer } = ask("get", json, null, options.signal);
    const a = await answer;
    if (a.outcome === "ok" && a.credential) return signed(a.credential);
    if (a.outcome === "other") return realGet(options);
    throw failure(a, options.signal);
  }

  /** A sign-in field's suggestions: the browser's and BlackBoxus's at once
   *  (ours in the fill menu); whichever the user picks first wins. */
  function conditional(options: CredentialRequestOptions, json: object): Promise<Credential | null> {
    const ours = new AbortController();
    const theirs = options.signal;
    const signal = theirs ? AbortSignal.any([theirs, ours.signal]) : ours.signal;
    const mine = ask("get", json, "conditional", theirs);
    return new Promise((resolve, reject) => {
      let settled = false;
      realGet({ ...options, signal }).then(
        (c) => {
          if (settled) return;
          settled = true;
          mine.cancel();
          resolve(c);
        },
        (e) => {
          // Aborted because ours won: not an answer.
          if (settled || ours.signal.aborted) return;
          settled = true;
          mine.cancel();
          reject(e);
        },
      );
      void mine.answer.then((a) => {
        if (settled || a.outcome !== "ok" || !a.credential) return;
        settled = true;
        ours.abort();
        resolve(signed(a.credential));
      });
    });
  }

  for (const [name, fn] of [
    ["create", create],
    ["get", get],
  ] as const) {
    Object.defineProperty(credentials, name, { value: fn, writable: true, configurable: true, enumerable: true });
  }

  // Sites offer to make a passkey only where the browser says a passkey
  // provider is there; with BlackBoxus, one is, whatever the computer has.
  const pkc = PublicKeyCredential as unknown as Record<string, unknown>;
  pkc.isUserVerifyingPlatformAuthenticatorAvailable = () => Promise.resolve(true);
  const capabilities = pkc.getClientCapabilities as (() => Promise<Record<string, boolean>>) | undefined;
  if (typeof capabilities === "function") {
    pkc.getClientCapabilities = async () => ({
      ...(await capabilities.call(PublicKeyCredential)),
      passkeyPlatformAuthenticator: true,
      userVerifyingPlatformAuthenticator: true,
      conditionalGet: true,
      conditionalCreate: true,
    });
  }
})();
