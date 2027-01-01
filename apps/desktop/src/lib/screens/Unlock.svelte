<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import AccountSelect from "../components/AccountSelect.svelte";
  import KeyStep from "../components/KeyStep.svelte";
  import PasswordField from "../components/PasswordField.svelte";
  import TopNav from "../components/TopNav.svelte";
  import { cleanCode, errorMessage, needsCode, unlock, unlockWithHello, type AppStatus } from "../api";
  import { unlockWords } from "../unlockWords";

  let {
    status,
    notice = "",
    onchange,
    onforgot,
  }: {
    status: AppStatus;
    notice?: string;
    onchange: (s: AppStatus) => void;
    onforgot: () => void;
  } = $props();

  const w = $derived(unlockWords(status));
  const helloReady = $derived(
    status.hello.available && status.hello.enabled && !status.hello.needs_password,
  );

  async function hello() {
    if (busy) return;
    busy = true;
    error = "";
    try {
      onchange(await unlockWithHello());
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  let password = $state("");
  let busy = $state(false);
  let error = $state("");
  // Two-step login: the password is held only while the code is asked for.
  let held = $state<string | null>(null);
  let code = $state("");
  const ready = $derived(
    !busy && (held !== null ? cleanCode(code).length >= 6 : password.length > 0),
  );

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (ready) go();
  }

  /** `answer`: a security key's, in place of the code. */
  async function go(answer?: string) {
    if (busy) return;
    busy = true;
    error = "";
    const typed = held ?? password;
    const typedCode = answer ?? (held !== null ? cleanCode(code) : undefined);
    // Clear the field straight away so the password does not linger in
    // the page; the Rust side wipes its copy after use.
    password = "";
    try {
      onchange(await unlock(typed, typedCode));
      held = null;
      code = "";
    } catch (e) {
      if (needsCode(e) && held === null) {
        held = typed;
      } else {
        error = errorMessage(e);
        code = "";
      }
    } finally {
      busy = false;
    }
  }
</script>

<TopNav>
  <span class="small server"><Icon name="globe" size={16} />{status.server}</span>
</TopNav>

<main class="glow page">
  <section class="stack hero" aria-label="Unlock">
    <h1 class="display">Welcome back.<br />Your vaults are <span class="hi">sealed.</span></h1>
    <p class="lede">Enter your master password to open them on this device.</p>
    <form class="form" onsubmit={submit}>
      {#if status.accounts.length > 1}
        <div>
          <label class="label" for="account">Account</label>
          <AccountSelect id="account" {status} {onchange} onerror={(t) => (error = t)} />
        </div>
      {/if}
      {#if held === null}
        <PasswordField
          id="master-password"
          label={`Master password for ${status.account?.email ?? "your account"}`}
          bind:value={password}
          disabled={busy}
        />
      {:else}
        <div>
          <label class="label" for="two-step-code">Two-step login code</label>
          <div class="field">
            <!-- svelte-ignore a11y_autofocus -->
            <input
              id="two-step-code"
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
      {#if error || notice}
        <p class="note error" role="alert"><Icon name="alert" />{error || notice}</p>
      {:else if status.hello.enabled && status.hello.needs_password}
        <p class="small">
          It's been 14 days, so enter your master password this time. {w.name} works again after
          that.
        </p>
      {/if}
      <div class="actions">
        <button type="submit" class="btn primary" disabled={!ready}>
          {busy ? "Unlocking…" : held !== null ? "Confirm code" : "Unlock"}
        </button>
        {#if held !== null}
          <button type="button" class="btn ghost" disabled={busy} onclick={() => ((held = null), (code = ""), (error = ""))}>
            Start again
          </button>
        {/if}
        {#if helloReady}
          <button type="button" class="btn ghost" disabled={busy} onclick={hello}>
            <Icon name="hello" />{w.name}
          </button>
        {/if}
      </div>
      <button type="button" class="link start" onclick={onforgot} disabled={busy}>
        Forgot your master password?
      </button>
    </form>
  </section>
</main>

<style>
  .hero {
    width: min(100%, 560px);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 460px;
  }
  .actions {
    display: flex;
    gap: 12px;
  }
  .hint {
    margin-top: 8px;
  }
  .start {
    align-self: flex-start;
  }
</style>
