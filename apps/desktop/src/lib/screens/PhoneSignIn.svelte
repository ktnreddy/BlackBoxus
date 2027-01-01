<script lang="ts">
  /** Signing in on this computer by approving it from a signed-in phone
   *  (spec section 10.3): the phone scans the code shown here and sends the
   *  account's email and Secret Key, encrypted for this code. The master
   *  password is typed here and never sent. */
  import { onDestroy } from "svelte";
  import Icon from "../components/Icon.svelte";
  import KeyStep from "../components/KeyStep.svelte";
  import PasswordField from "../components/PasswordField.svelte";
  import {
    cleanCode,
    deviceCode,
    deviceCodeCancel,
    deviceCodeCheck,
    deviceCodeSignIn,
    errorMessage,
    needsCode,
    type AppStatus,
  } from "../api";

  let { onsignedin }: { onsignedin: (status: AppStatus) => void } = $props();

  const CHECK_EVERY_MS = 3000;

  let qr = $state("");
  let until = $state(0);
  let now = $state(Date.now());
  let expired = $state(false);
  let email = $state<string | null>(null);
  let password = $state("");
  let held = $state<string | null>(null);
  let code = $state("");
  let busy = $state(false);
  let error = $state("");
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const left = $derived(Math.max(0, Math.ceil((until - now) / 1000)));

  async function show() {
    clearTimeout(timer);
    expired = false;
    error = "";
    qr = "";
    try {
      const shown = await deviceCode();
      qr = shown.qr;
      until = Date.now() + shown.seconds * 1000;
      check();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function check() {
    if (stopped) return;
    now = Date.now();
    try {
      const progress = await deviceCodeCheck();
      if (progress.status === "ready") {
        email = progress.email;
        return;
      }
      if (progress.status === "expired") {
        expired = true;
        qr = "";
        return;
      }
    } catch {
      // Offline for a moment: asked again shortly.
    }
    timer = setTimeout(check, CHECK_EVERY_MS);
  }

  show();
  const tick = setInterval(() => (now = Date.now()), 1000);

  onDestroy(() => {
    stopped = true;
    clearTimeout(timer);
    clearInterval(tick);
    deviceCodeCancel().catch(() => {});
  });

  const ready = $derived(
    !busy && (held !== null ? cleanCode(code).length >= 6 : password.length > 0),
  );

  function signIn(event: SubmitEvent) {
    event.preventDefault();
    if (ready) go();
  }

  /** `answer`: a security key's, in place of the code. */
  async function go(answer?: string) {
    if (busy) return;
    busy = true;
    error = "";
    const pw = held ?? password;
    const typedCode = answer ?? (held !== null ? cleanCode(code) : undefined);
    password = "";
    try {
      onsignedin(await deviceCodeSignIn(pw, typedCode));
      held = null;
    } catch (e) {
      if (needsCode(e) && held === null) {
        held = pw;
      } else {
        error = errorMessage(e);
        code = "";
      }
    } finally {
      busy = false;
    }
  }
</script>

{#if email}
  <form class="stack" aria-label="Finish signing in" onsubmit={signIn}>
    <h2 class="h2">Approved</h2>
    <p class="small">Type the master password for {email} to finish signing in on this computer.</p>
    {#if held === null}
      <PasswordField id="phone-password" label="Master password" bind:value={password} disabled={busy} />
    {:else}
      <div>
        <label class="label" for="phone-code">Two-step login code</label>
        <div class="field">
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="phone-code"
            class="mono"
            type="text"
            bind:value={code}
            placeholder="123456"
            autocomplete="one-time-code"
            spellcheck="false"
            autofocus
            disabled={busy}
          />
        </div>
        <p class="small hint">From your authenticator app, or one of your backup codes.</p>
        <KeyStep disabled={busy} onanswer={go} onerror={(t) => (error = t)} />
      </div>
    {/if}
    {#if error}<p class="note error" role="alert"><Icon name="alert" />{error}</p>{/if}
    <button type="submit" class="btn primary start" disabled={!ready}>
      {busy ? "Signing in…" : held !== null ? "Confirm code" : "Sign in"}
    </button>
  </form>
{:else}
  <div class="stack">
    <h2 class="h2">Scan this with your phone</h2>
    <p class="small">
      On your phone, open BlackBoxus › Settings › Sign-in &amp; devices › Add a device and point
      the camera here. It sends
      your email and Secret Key to this computer, so you won't need to type them. Your master
      password is never sent.
    </p>
    <div class="qr-box">
      {#if qr}
        <div class="qr" role="img" aria-label="Code for adding this computer">{@html qr}</div>
      {:else if expired}
        <p class="small">That code ran out after five minutes.</p>
      {/if}
    </div>
    {#if qr}
      <p class="small">
        Waiting for approval{left > 0 ? ` · ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")} left` : "…"}
      </p>
    {:else if expired}
      <button type="button" class="btn ghost start" onclick={show}>Show a new code</button>
    {/if}
    {#if error}<p class="note error" role="alert"><Icon name="alert" />{error}</p>{/if}
  </div>
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .stack p {
    margin: 0;
  }
  .qr-box {
    display: flex;
    justify-content: center;
    min-height: 236px;
    align-items: center;
  }
  .qr {
    width: 220px;
    height: 220px;
    padding: 8px;
    border-radius: 16px;
    background: #fff;
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .hint {
    margin-top: 8px;
  }
  .start {
    align-self: flex-start;
  }
  input::placeholder {
    color: var(--dim);
  }
</style>
