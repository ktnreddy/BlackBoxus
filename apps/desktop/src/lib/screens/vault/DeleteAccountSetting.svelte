<script lang="ts">
  /** Settings: delete the account (spec section 12.13). It's deleted 7
   *  days later; signing in before then cancels it. */
  import Icon from "../../components/Icon.svelte";
  import PasswordField from "../../components/PasswordField.svelte";
  import { appStatus, deleteAccount, errorMessage, type AppStatus } from "../../api";

  let {
    offline,
    ondeleted,
  }: { offline: boolean; ondeleted: (status: AppStatus, notice: string) => void } = $props();

  let open = $state(false);
  let password = $state("");
  let error = $state("");
  let busy = $state(false);

  async function confirm(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = "";
    try {
      const after = await deleteAccount(password);
      password = "";
      const day = new Date(after).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
      ondeleted(
        await appStatus(),
        `Your account will be deleted on ${day}. Signing in before then cancels it.`,
      );
    } catch (e) {
      error = errorMessage(e);
      busy = false;
    }
  }
</script>

<div class="setting">
  <div class="text">
    <span class="name"><Icon name="trash" size={18} />Delete your account</span>
    <span class="small">
      Deletes your account and every vault only you are in, 7 days after you ask. Every device is
      signed out now; signing in again before then cancels it. Export your vaults first if you want
      a copy.
    </span>
  </div>
  {#if !open}
    <button type="button" class="btn ghost sm start" disabled={offline} onclick={() => (open = true)}>
      Delete account…
    </button>
    {#if offline}<span class="small">Needs a connection to the server.</span>{/if}
  {:else}
    <form class="stack" onsubmit={confirm}>
      <p class="small">
        You'll leave the vaults others shared with you. If you're the only owner of a vault you've
        shared, make someone else an owner first.
      </p>
      <PasswordField id="delete-password" label="Master password" bind:value={password} disabled={busy} />
      {#if error}
        <p class="note" role="alert"><Icon name="alert" />{error}</p>
      {/if}
      <div class="row">
        <button type="button" class="btn ghost sm" disabled={busy} onclick={() => ((open = false), (error = ""), (password = ""))}>
          Cancel
        </button>
        <button type="submit" class="btn sm danger" disabled={busy || !password}>
          {busy ? "Deleting…" : "Delete my account in 7 days"}
        </button>
      </div>
    </form>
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
  .start {
    align-self: flex-start;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .row {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }
  .danger {
    border: 1px solid rgba(255, 107, 107, 0.5);
    background: none;
    color: var(--danger);
  }
</style>
