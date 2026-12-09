<script lang="ts">
  /** Settings: the account's email address, and moving it to a new one
   *  (spec section 4.8). */
  import Icon from "../../components/Icon.svelte";
  import PasswordField from "../../components/PasswordField.svelte";
  import { appStatus, changeEmail, errorMessage, type AppStatus } from "../../api";

  let {
    status,
    offline,
    onchange,
    onnotice,
  }: {
    status: AppStatus;
    offline: boolean;
    onchange: (s: AppStatus) => void;
    onnotice: (text: string) => void;
  } = $props();

  let open = $state(false);
  let email = $state("");
  let password = $state("");
  let busy = $state(false);
  let error = $state("");

  const current = $derived(status.account?.email ?? "");
  const emailOk = $derived(
    /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim()) &&
      email.trim().toLowerCase() !== current.toLowerCase(),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !emailOk || !password) return;
    busy = true;
    error = "";
    const typed = password;
    password = "";
    try {
      const recoveryRemoved = await changeEmail(email.trim(), typed);
      open = false;
      email = "";
      onchange(await appStatus());
      onnotice(
        recoveryRemoved
          ? "Email address changed. Your recovery key worked only with the old address, so make a new one below."
          : "Email address changed. Your other devices are signed out and sign in with the new address.",
      );
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function cancel() {
    open = false;
    email = "";
    password = "";
    error = "";
  }
</script>

<div class="setting">
  <div class="text">
    <span class="name"><Icon name="message" size={18} />Email address</span>
    <span class="small">
      {#if offline}
        {current}. Connect to the internet to change it.
      {:else}
        {current}. You sign in with it on new devices. Changing it signs out your other devices; your
        vaults, Secret Key and master password stay the same.
      {/if}
    </span>
  </div>
  {#if open}
    <form class="stack" onsubmit={submit}>
      <div>
        <label class="label" for="new-email">New email address</label>
        <div class="field">
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="new-email"
            type="email"
            placeholder="you@example.com"
            bind:value={email}
            autocomplete="email"
            spellcheck="false"
            autofocus
            disabled={busy}
          />
        </div>
      </div>
      <PasswordField id="email-password" label="Master password" bind:value={password} disabled={busy} />
      {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
      <div class="row">
        <button type="submit" class="btn ghost" disabled={busy || !emailOk || !password}>
          {busy ? "Changing…" : "Change email address"}
        </button>
        <button type="button" class="btn ghost" disabled={busy} onclick={cancel}>Cancel</button>
      </div>
    </form>
  {:else if !offline}
    <button type="button" class="btn ghost sm start" onclick={() => (open = true)}>
      Change email address
    </button>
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
  .stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: 100%;
  }
  .start {
    align-self: flex-start;
  }
  input::placeholder {
    color: var(--dim);
  }
</style>
