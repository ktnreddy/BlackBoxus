<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import KeyStep from "../components/KeyStep.svelte";
  import PasswordField from "../components/PasswordField.svelte";
  import PhoneSignIn from "./PhoneSignIn.svelte";
  import TopNav from "../components/TopNav.svelte";
  import { cleanCode, errorMessage, needsCode, signIn, type AppStatus } from "../api";

  let {
    onsignedin,
    onback,
    onforgot,
  }: {
    onsignedin: (status: AppStatus) => void;
    onback: () => void;
    onforgot: () => void;
  } = $props();

  let email = $state("");
  let secretKey = $state("");
  let password = $state("");
  let busy = $state(false);
  /** Approving this computer from a signed-in phone, instead of typing. */
  let byPhone = $state(false);
  let error = $state("");
  // Two-step login: the password is held only while the code is asked for.
  let held = $state<string | null>(null);
  let code = $state("");

  const ready = $derived(
    !busy &&
      (held !== null
        ? cleanCode(code).length >= 6
        : email.includes("@") && secretKey.trim().length > 0 && password.length > 0),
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
    const [key, pw] = [secretKey, held ?? password];
    const typedCode = answer ?? (held !== null ? cleanCode(code) : undefined);
    password = "";
    try {
      onsignedin(await signIn(email.trim(), key, pw, typedCode));
      secretKey = "";
      held = null;
      code = "";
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

<TopNav>
  <button type="button" class="btn ghost sm" onclick={onback} disabled={busy}>
    <Icon name="arrowLeft" size={15} />Back
  </button>
</TopNav>

<main class="glow page split">
  <section class="stack">
    <h1 class="display">Sign in on<br /><span class="hi">this device.</span></h1>
    <p class="lede">
      You'll need your Emergency Kit. The Secret Key in it is stored on this device, so you only
      type it once.
    </p>
  </section>

  {#if byPhone}
  <div class="card accent form-card">
    <PhoneSignIn {onsignedin} />
    <button type="button" class="link start" onclick={() => (byPhone = false)}>
      Type my Secret Key instead
    </button>
  </div>
  {:else}
  <form class="card accent form-card" aria-label="Sign in" onsubmit={submit}>
    <h2 class="h2">Sign in</h2>

    <div>
      <label class="label" for="email">Email address</label>
      <div class="field">
        <input
          id="email"
          type="email"
          bind:value={email}
          placeholder="you@example.com"
          autocomplete="email"
          spellcheck="false"
          disabled={busy}
        />
      </div>
    </div>

    <div>
      <label class="label" for="secret-key">Secret Key</label>
      <div class="field">
        <input
          id="secret-key"
          class="mono"
          type="text"
          bind:value={secretKey}
          placeholder="B1-XXXXXXX-XXXXXXX-XXXXXXX-XXXXXXX"
          autocomplete="off"
          spellcheck="false"
          autocapitalize="characters"
          disabled={busy}
        />
      </div>
    </div>

    {#if held === null}
      <PasswordField id="password" label="Master password" bind:value={password} disabled={busy} />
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
        <p class="small hint">
          From your authenticator app, or one of your backup codes.
          <button type="button" class="link" onclick={() => ((held = null), (code = ""), (error = ""))} disabled={busy}>
            Start again
          </button>
        </p>
        <KeyStep disabled={busy} onanswer={go} onerror={(t) => (error = t)} />
      </div>
    {/if}

    {#if error}
      <p class="note error" role="alert"><Icon name="alert" />{error}</p>
    {/if}

    <div class="row actions">
      <button type="submit" class="btn primary" disabled={!ready}>
        {busy ? "Signing in…" : held !== null ? "Confirm code" : "Sign in"}
      </button>
      <button type="button" class="link" onclick={onforgot} disabled={busy}>
        Forgot your master password?
      </button>
    </div>
    {#if held === null}
      <div class="or" aria-hidden="true"><span>or</span></div>
      <button type="button" class="btn ghost phone" onclick={() => (byPhone = true)} disabled={busy}>
        <Icon name="phone" size={16} />Use my phone instead
      </button>
      <p class="small hint">Signed in on your phone? Scan a code with it instead of typing your Secret Key.</p>
    {/if}
  </form>
  {/if}
</main>

<style>
  .actions {
    gap: 20px;
  }
  .start {
    align-self: flex-start;
  }
  .or {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--muted);
    font-size: 13px;
  }
  .or::before,
  .or::after {
    content: "";
    flex: 1;
    height: 1px;
    background: var(--hair);
  }
  .phone {
    align-self: stretch;
  }
  .hint {
    margin: -6px 0 0;
    color: var(--muted);
    text-align: center;
  }
  .hint {
    margin-top: 8px;
  }
  input::placeholder {
    color: var(--dim);
  }
</style>
