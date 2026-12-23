<script lang="ts">
  /** Settings: two-step login with an authenticator app (spec section 4.9). */
  import Icon from "../../components/Icon.svelte";
  import PasswordField from "../../components/PasswordField.svelte";
  import {
    cleanCode,
    errorMessage,
    isAppError,
    securityKeyAdd,
    securityKeyCancel,
    securityKeyRemove,
    twoStepNewCodes,
    twoStepSetup,
    twoStepStatus,
    twoStepTurnOff,
    twoStepTurnOn,
    type SecurityKey,
    type TwoStepSetup,
    type TwoStepStatus,
  } from "../../api";

  let { offline, onnotice }: { offline: boolean; onnotice: (text: string) => void } = $props();

  let info = $state<TwoStepStatus | null>(null);
  /** What's open: setting it up, the backup codes to save, or a change
   *  waiting for the master password. */
  let step = $state<"setup" | "codes" | "off" | "renew" | "add-key" | "remove-key" | null>(null);
  let setup = $state<TwoStepSetup | null>(null);
  let codes = $state<string[]>([]);
  let code = $state("");
  let password = $state("");
  let busy = $state(false);
  /** The security key being removed. */
  let removing = $state<SecurityKey | null>(null);
  /** The key being added wants its own PIN first. */
  let asksPin = $state(false);
  let pin = $state("");
  let error = $state("");

  async function load() {
    try {
      info = await twoStepStatus();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  $effect(() => {
    if (!offline) load();
  });

  /** The secret in groups of four, easier to type. */
  const grouped = $derived(setup?.setup.secret.match(/.{1,4}/g)?.join(" ") ?? "");

  async function begin() {
    busy = true;
    error = "";
    try {
      setup = await twoStepSetup();
      step = "setup";
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function turnOn(event: SubmitEvent) {
    event.preventDefault();
    if (busy || cleanCode(code).length !== 6 || !password) return;
    busy = true;
    error = "";
    const typed = password;
    password = "";
    try {
      codes = await twoStepTurnOn(typed, cleanCode(code));
      setup = null;
      code = "";
      step = "codes";
      await load();
    } catch (e) {
      error = errorMessage(e);
      code = "";
    } finally {
      busy = false;
    }
  }

  const day = (ms: number) =>
    new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });

  async function addKey(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !password || (asksPin && !pin)) return;
    busy = true;
    error = "";
    // The password stays in its field until the key is added: the key may
    // ask for its PIN, and needs a second go then.
    try {
      await securityKeyAdd(password, pin || undefined);
      close();
      onnotice("Security key added. Keep your backup codes too, in case you lose it.");
      await load();
    } catch (e) {
      // Closed meanwhile: nothing to say.
      if (step !== "add-key") return;
      if (isAppError(e) && e.code === "key_pin_needed") asksPin = true;
      else error = errorMessage(e);
    } finally {
      pin = "";
      busy = false;
    }
  }

  async function withPassword(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !password) return;
    busy = true;
    error = "";
    const typed = password;
    password = "";
    try {
      if (step === "off") {
        await twoStepTurnOff(typed);
        step = null;
        onnotice("Two-step login is off. New devices need only your master password and Secret Key.");
      } else if (step === "remove-key" && removing) {
        await securityKeyRemove(typed, removing.id);
        step = null;
        onnotice("Security key removed.");
      } else {
        codes = await twoStepNewCodes(typed);
        step = "codes";
      }
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function close() {
    if (step === "add-key" && busy) securityKeyCancel().catch(() => {});
    asksPin = false;
    pin = "";
    removing = null;
    step = null;
    setup = null;
    codes = [];
    code = "";
    password = "";
    error = "";
  }
</script>

<div class="setting">
  <div class="text">
    <span class="name"><Icon name="shield" size={18} />Two-step login</span>
    <span class="small">
      {#if offline}
        Connect to the internet to manage two-step login.
      {:else if info === null}
        Checking…
      {:else if info.enabled}
        On. A new device asks for a code from your authenticator app{info.keys.length ? " or your security key" : ""},
        once every 30 days.
        {info.backup_codes_left === 1
          ? "1 backup code left."
          : `${info.backup_codes_left} backup codes left.`}
      {:else}
        Off. Turn it on so that a new device also needs a code from an authenticator app, not only
        your master password and Secret Key.
      {/if}
    </span>
  </div>

  {#if step === "setup" && setup}
    <div class="box">
      <p class="small">
        1. In an authenticator app (such as Google Authenticator, Microsoft Authenticator or Aegis),
        add an account and scan this code.
      </p>
      <div class="qr" aria-label="QR code for your authenticator app" role="img">{@html setup.qr}</div>
      <p class="small">Can't scan it? Type this key instead:</p>
      <p class="secret mono">{grouped}</p>
      <form class="stack" onsubmit={turnOn}>
        <div>
          <label class="label" for="two-step-new-code">2. The 6-digit code the app shows</label>
          <div class="field">
            <input
              id="two-step-new-code"
              class="mono"
              type="text"
              placeholder="123456"
              inputmode="numeric"
              autocomplete="one-time-code"
              bind:value={code}
              disabled={busy}
            />
          </div>
        </div>
        <PasswordField id="two-step-password" label="Master password" bind:value={password} disabled={busy} />
        {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
        <div class="row">
          <button type="submit" class="btn ghost" disabled={busy || cleanCode(code).length !== 6 || !password}>
            {busy ? "Turning on…" : "Turn on"}
          </button>
          <button type="button" class="btn ghost" disabled={busy} onclick={close}>Cancel</button>
        </div>
      </form>
    </div>
  {:else if step === "codes"}
    <div class="box">
      <p class="small">
        Your backup codes. Each works once, in place of a code from the app, if you lose your phone.
        Write them down or print them and keep them with your Emergency Kit. They are shown only now.
      </p>
      <ul class="codes mono">
        {#each codes as c (c)}<li>{c.slice(0, 5)}-{c.slice(5)}</li>{/each}
      </ul>
      <button type="button" class="btn ghost sm start" onclick={close}>I've saved them</button>
    </div>
  {:else if step === "add-key"}
    <form class="stack" onsubmit={addKey}>
      <p class="small">
        Any FIDO2 key works, such as a YubiKey. After your master password, plug it in and touch it
        when it blinks.
      </p>
      <PasswordField id="two-step-key-password" label="Master password" bind:value={password} disabled={busy} />
      {#if asksPin}
        <PasswordField id="two-step-key-pin" label="Your security key's PIN" bind:value={pin} disabled={busy} />
      {/if}
      {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
      <div class="row">
        <button type="submit" class="btn ghost" disabled={busy || !password || (asksPin && !pin)}>
          {busy ? "Touch your key…" : "Add this key"}
        </button>
        <button type="button" class="btn ghost" onclick={close}>Cancel</button>
      </div>
    </form>
  {:else if step === "off" || step === "renew" || step === "remove-key"}
    <form class="stack" onsubmit={withPassword}>
      <PasswordField id="two-step-confirm" label="Master password" bind:value={password} disabled={busy} />
      {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
      <div class="row">
        <button type="submit" class={["btn", { ghost: step === "renew", danger: step !== "renew" }]} disabled={busy || !password}>
          {#if busy}Checking…{:else if step === "off"}Turn off two-step login{:else if step === "remove-key"}Remove security key{:else}Make new backup codes{/if}
        </button>
        <button type="button" class="btn ghost" disabled={busy} onclick={close}>Cancel</button>
      </div>
    </form>
  {:else if !offline && info}
    {#if info.keys.length}
      <ul class="keys">
        {#each info.keys as k, i (k.id)}
          <li>
            <Icon name="key" size={16} />
            <span>Security key {i + 1}</span>
            <span class="small">Added {day(k.added_ms)}</span>
            <button
              type="button"
              class="link"
              aria-label={`Remove security key ${i + 1}`}
              onclick={() => ((removing = k), (step = "remove-key"))}>Remove</button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <div class="row">
      {#if info.enabled}
        {#if info.keys.length < 5}
          <button type="button" class="btn ghost sm" onclick={() => (step = "add-key")}>Add a security key</button>
        {/if}
        <button type="button" class="btn ghost sm" onclick={() => (step = "renew")}>New backup codes</button>
        <button type="button" class="btn ghost sm" onclick={() => (step = "off")}>Turn off</button>
      {:else}
        <button type="button" class="btn ghost sm" disabled={busy} onclick={begin}>
          {busy ? "Preparing…" : "Turn on two-step login"}
        </button>
      {/if}
    </div>
    {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
  {/if}
</div>

<style>
  .setting {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 0;
    border-top: 1px solid var(--hair);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 16px;
    font-weight: 500;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--hair);
    border-radius: 16px;
  }
  .box p {
    margin: 0;
  }
  .qr {
    width: 176px;
    height: 176px;
    padding: 8px;
    border-radius: 12px;
    background: #fff;
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .secret {
    margin: 0;
    font-size: 15px;
    letter-spacing: 0.04em;
    color: var(--text);
    user-select: all;
  }
  .codes {
    display: grid;
    grid-template-columns: repeat(2, max-content);
    gap: 8px 40px;
    margin: 0;
    padding: 4px 0;
    list-style: none;
    font-size: 15px;
    color: var(--text);
  }
  .keys {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .keys li {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .keys .small {
    flex: 1;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: 100%;
  }
  .start {
    align-self: flex-start;
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
  input::placeholder {
    color: var(--dim);
  }
</style>
