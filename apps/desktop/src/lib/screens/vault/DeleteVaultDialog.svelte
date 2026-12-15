<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import PasswordField from "../../components/PasswordField.svelte";
  import { deleteVault, errorMessage, type VaultSummary } from "../../api";

  /** Deletes a vault for good, after the master password. */
  let {
    vault,
    ondone,
    onclose,
  }: {
    vault: VaultSummary;
    ondone: (vaults: VaultSummary[]) => void;
    onclose: () => void;
  } = $props();

  let password = $state("");
  let busy = $state(false);
  let error = $state("");
  const items = $derived(vault.items === 1 ? "its 1 item" : `its ${vault.items} items`);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !password || vault.shared) return;
    busy = true;
    error = "";
    const typed = password;
    password = "";
    try {
      ondone(await deleteVault(vault.id, typed));
    } catch (e) {
      error = errorMessage(e);
      busy = false;
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !busy) onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop" role="presentation">
  <div class="card accent dialog" role="dialog" aria-modal="true" aria-labelledby="delete-vault-title">
    <form class="form" onsubmit={submit}>
      <div class="top">
        <h1 id="delete-vault-title" class="title">Delete {vault.name}</h1>
        <button type="button" class="icon-btn" aria-label="Close" onclick={onclose} disabled={busy}>
          <Icon name="x" />
        </button>
      </div>
      <p class="small">
        {vault.name} and {items}, with their files and history, are deleted from every device and
        from our server. This can't be undone.
      </p>
      {#if vault.shared}
        <p class="note" role="status">
          <Icon name="alert" />Others are in this vault. Remove them first, from Share this vault, so
          nobody loses what you shared with them.
        </p>
      {:else}
        <p class="small muted">Export your vaults first if you want a copy.</p>
        <PasswordField id="delete-vault-password" label="Master password" bind:value={password} disabled={busy} />
      {/if}
      {#if error}
        <p class="note" role="alert"><Icon name="alert" />{error}</p>
      {/if}
      <div class="row actions">
        <button type="button" class="btn ghost" onclick={onclose} disabled={busy}>Cancel</button>
        <button type="submit" class="btn danger" disabled={busy || !password || vault.shared}>
          {busy ? "Deleting…" : "Delete for good"}
        </button>
      </div>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 5, 6, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 10;
  }
  .dialog {
    width: min(480px, calc(100vw - 48px));
    padding: 28px 34px;
    box-shadow: 0 50px 120px -40px rgba(0, 0, 0, 0.9);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .title {
    margin: 0;
    font-size: 28px;
    font-weight: 300;
    letter-spacing: -0.02em;
  }
  .small {
    margin: 0;
  }
  .muted {
    color: var(--muted);
  }
  .actions {
    justify-content: flex-end;
    gap: 12px;
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
  .danger:disabled {
    opacity: 0.5;
  }
</style>
