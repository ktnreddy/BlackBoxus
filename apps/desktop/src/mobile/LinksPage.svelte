<script lang="ts">
  /** Settings › Shared links: live share links, and stopping them. */
  import Icon from "./Icon.svelte";
  import Page from "./Page.svelte";
  import { deleteShareLink, errorMessage, listShareLinks, type ShareLink } from "../lib/api";

  let { onnotice }: { onnotice: (text: string) => void } = $props();

  let links = $state<ShareLink[] | null>(null);
  let busy = $state(false);
  let error = $state("");
  let confirming = $state<string | null>(null);

  async function load() {
    try {
      links = await listShareLinks();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  load();

  const day = (ms: number) =>
    new Date(ms).toLocaleString(undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });

  async function stop(id: string) {
    if (busy) return;
    if (confirming !== id) {
      confirming = id;
      return;
    }
    busy = true;
    error = "";
    try {
      await deleteShareLink(id);
      onnotice("Link stopped. It no longer opens.");
      confirming = null;
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Page title="Shared links" backLabel="Settings">
  <p class="m-lede">
    Links you made that still work. What they hold and their keys aren't kept, so they're listed by
    date.
  </p>

  {#if error}<p class="m-error" role="alert">{error}</p>{/if}

  {#if links && links.length > 0}
    <ul class="dv-list">
      {#each links as l (l.id)}
        <li class="dv-row">
          <span class="dv-icon"><Icon name="link" size={20} /></span>
          <span class="dv-text">
            <span class="dv-name">Made {day(l.created_ms)}</span>
            <span class="dv-sub">Opened {l.views} of {l.max_views}</span>
            <span class="dv-sub">Works until {day(l.expires_ms)}</span>
          </span>
          <button
            type="button"
            class="dv-out"
            class:sure={confirming === l.id}
            disabled={busy}
            onclick={() => stop(l.id)}
            onblur={() => confirming === l.id && (confirming = null)}
          >
            {confirming === l.id ? "Tap again" : "Stop"}
          </button>
        </li>
      {/each}
    </ul>
  {:else if links}
    <div class="m-note"><Icon name="info" size={22} /><span>No share links work right now. Make one from an item's menu.</span></div>
  {:else if !error}
    <p class="m-small">Checking…</p>
  {/if}
</Page>

<style>
  .dv-list {
    list-style: none;
    margin: 0;
    padding: 0 16px;
    border-radius: 20px;
    background: #151517;
    border: 1px solid #1f1f22;
  }
  .dv-row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 72px;
    padding: 12px 0;
  }
  .dv-row + .dv-row {
    border-top: 1px solid #1f1f22;
  }
  .dv-icon {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 20px;
    background: #1c1c1f;
    display: grid;
    place-items: center;
    color: #a1a1aa;
  }
  .dv-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dv-name {
    font-size: 16px;
    font-weight: 500;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .dv-sub {
    font-size: 13px;
    color: #a1a1aa;
  }
  .dv-out {
    flex: none;
    min-height: 40px;
    padding: 0 14px;
    border-radius: 20px;
    border: 1px solid #2a2a2e;
    background: none;
    color: #d4d4d8;
    font: 500 14px "DM Sans Variable", sans-serif;
  }
  .dv-out.sure {
    color: #fca5a5;
    border-color: #6b2a2a;
  }
</style>
