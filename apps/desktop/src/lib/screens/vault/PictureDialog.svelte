<script lang="ts">
  /** An attached picture over the window. A click switches between fitting
   *  it to the window and its full size. Nothing of it is written to disk. */
  import Icon from "../../components/Icon.svelte";
  import type { Picture } from "../../api";

  let { picture, onclose }: { picture: Picture; onclose: () => void } = $props();
  let full = $state(false);
  let failed = $state(false);

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="shade" role="dialog" aria-modal="true" aria-label={picture.name}>
  <div class="bar">
    <span class="name">{picture.name}</span>
    <button type="button" class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
  </div>
  {#if failed}
    <p class="small">This picture couldn't be shown. Save it to open it in another app.</p>
  {:else}
    <div class={["view", { full }]}>
      <button type="button" class="plain" aria-label={full ? "Fit to the window" : "Show full size"} onclick={() => (full = !full)}>
        <img src={`data:${picture.mime};base64,${picture.data}`} alt={picture.name} onerror={() => (failed = true)} />
      </button>
    </div>
  {/if}
</div>

<style>
  .shade {
    position: fixed;
    inset: 0;
    z-index: 12;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 16px 20px 20px;
    background: rgba(5, 5, 6, 0.985);
  }
  .bar {
    align-self: stretch;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .view {
    flex: 1;
    min-height: 0;
    width: 100%;
    display: flex;
  }
  .view.full {
    overflow: auto;
  }
  .plain {
    margin: auto;
    padding: 0;
    border: 0;
    background: none;
    cursor: zoom-in;
    max-width: 100%;
    max-height: 100%;
    display: flex;
  }
  .full .plain {
    cursor: zoom-out;
    max-width: none;
    max-height: none;
  }
  img {
    display: block;
    min-width: 0;
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 8px;
  }
  .full img {
    max-width: none;
    max-height: none;
  }
</style>
