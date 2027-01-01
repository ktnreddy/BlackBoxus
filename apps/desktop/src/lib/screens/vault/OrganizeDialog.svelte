<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import type { VaultSummary } from "../../api";

  /** Tags the picked items, or moves them to another vault. */
  let {
    count,
    tags,
    vaults,
    offline,
    ontag,
    onmove,
    onclose,
  }: {
    count: number;
    /** The tags in use in this vault. */
    tags: string[];
    /** The other vaults this account can add to. */
    vaults: VaultSummary[];
    offline: boolean;
    ontag: (tag: string) => void;
    onmove: (vault: VaultSummary) => void;
    onclose: () => void;
  } = $props();

  let typed = $state("");

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (typed.trim()) ontag(typed.trim());
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop" role="presentation">
  <div class="card accent dialog" role="dialog" aria-modal="true" aria-labelledby="organize-title">
    <div class="form">
      <div class="top">
        <h1 id="organize-title" class="title">{count === 1 ? "1 item" : `${count} items`}</h1>
        <button type="button" class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
      </div>

      <form onsubmit={submit}>
        <label class="label" for="organize-tag">Add a tag</label>
        <div class="field">
          <input
            id="organize-tag"
            bind:value={typed}
            list="organize-tags"
            placeholder="Work, Bank"
            maxlength={64}
            autocomplete="off"
          />
          <button type="submit" class="btn ghost sm" disabled={!typed.trim()}>Add</button>
        </div>
        <datalist id="organize-tags">
          {#each tags as tag (tag)}<option value={tag}></option>{/each}
        </datalist>
      </form>

      <div>
        <span class="label">Move to another vault</span>
        {#if offline}
          <p class="small">Moving needs a connection.</p>
        {:else if vaults.length === 0}
          <p class="small">You have no other vault you can add to.</p>
        {:else}
          <ul class="targets">
            {#each vaults as v (v.id)}
              <li>
                <button type="button" class="target" onclick={() => onmove(v)}>
                  <Icon name="lock" size={16} />
                  <span>{v.name}</span>
                  {#if v.shared}<span class="small">Shared</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
          {#if vaults.some((v) => v.shared)}
            <p class="small">
              People in a shared vault see what you move there. An item's history doesn't go along.
            </p>
          {/if}
        {/if}
      </div>
    </div>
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
  .targets {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 260px;
    overflow-y: auto;
  }
  .target {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: transparent;
    cursor: pointer;
    text-align: left;
  }
  .target:hover {
    background: var(--panel-2);
  }
  .target span:first-of-type {
    flex: 1;
  }
</style>
