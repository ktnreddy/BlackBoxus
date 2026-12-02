<script lang="ts">
  /** Settings › Delete your account (spec section 12.13). It's deleted 7
   *  days later; signing in before then cancels it. */
  import Icon from "./Icon.svelte";
  import Page from "./Page.svelte";
  import PasswordInput from "./PasswordInput.svelte";
  import { appStatus, deleteAccount, errorMessage, type AppStatus } from "../lib/api";

  let { ondeleted }: { ondeleted: (status: AppStatus, notice: string) => void } = $props();

  let password = $state("");
  let error = $state("");
  let busy = $state(false);

  async function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    error = "";
    try {
      const after = await deleteAccount(password);
      password = "";
      const day = new Date(after).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
      ondeleted(await appStatus(), `Your account will be deleted on ${day}. Signing in before then cancels it.`);
    } catch (e) {
      error = errorMessage(e);
      busy = false;
    }
  }
</script>

<Page title="Delete your account" backLabel="Settings">
  <p class="m-lede">
    Your account and every vault only you are in are deleted 7 days from now. Every device is signed
    out straight away; signing in again before then cancels it.
  </p>
  <div class="m-note warn">
    <Icon name="info" size={22} />
    <span>
      You'll leave the vaults others shared with you. If you're the only owner of a vault you've
      shared, make someone else an owner first. Export your vaults first if you want a copy.
    </span>
  </div>
  <form class="da-form" onsubmit={confirm}>
    <PasswordInput id="da-password" label="Master password" bind:value={password} disabled={busy} />
    {#if error}<p class="m-error" role="alert">{error}</p>{/if}
    <button type="submit" class="m-btn danger" disabled={busy || !password}>
      {busy ? "Deleting…" : "Delete my account in 7 days"}
    </button>
  </form>
</Page>

<style>
  .da-form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 20px;
  }
</style>
