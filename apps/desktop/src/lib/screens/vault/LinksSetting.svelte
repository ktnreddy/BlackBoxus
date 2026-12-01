<script lang="ts">
  /** Settings: the account's live share links, and stopping them. */
  import Icon from "../../components/Icon.svelte";
  import { deleteShareLink, errorMessage, listShareLinks, type ShareLink } from "../../api";

  let { offline, onnotice }: { offline: boolean; onnotice: (text: string) => void } = $props();

  let links = $state<ShareLink[] | null>(null);
  let error = $state("");
  let busy = $state(false);
  let confirming = $state<string | null>(null);

  async function load() {
    error = "";
    try {
      links = await listShareLinks();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  $effect(() => {
    if (!offline) load();
  });

  async function stop(id: string) {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    busy = true;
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

  const day = (ms: number) =>
    new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
</script>

<div class="setting column">
  <div class="text">
    <span class="name"><Icon name="link" size={18} />Shared links</span>
    <span class="small">
      {#if offline}
        Connect to the internet to see your share links.
      {:else if links && links.length === 0}
        You have no share links that still work. Make one from an item with Share by link.
      {:else}
        Links you made that still work. What they hold and their keys aren't kept, so they're
        listed by date.
      {/if}
    </span>
  </div>
  {#if !offline && links && links.length > 0}
    <ul class="devices">
      {#each links as l (l.id)}
        <li>
          <span class="dtext">
            <span class="dname">Made {day(l.created_ms)}</span>
            <span class="small">
              Opened {l.views} of {l.max_views} {l.max_views === 1 ? "time" : "times"} · works until
              {day(l.expires_ms)}
            </span>
          </span>
          <button
            type="button"
            class="btn sm"
            class:ghost={confirming !== l.id}
            class:danger={confirming === l.id}
            disabled={busy}
            onclick={() => stop(l.id)}
            onblur={() => confirming === l.id && (confirming = null)}
          >
            {confirming === l.id ? "Stop it?" : "Stop"}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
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
  .devices {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--hair);
    border-radius: 16px;
  }
  .devices li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
  }
  .devices li + li {
    border-top: 1px solid var(--hair);
  }
  .dtext {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dname {
    font-size: 14px;
    color: var(--text);
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
</style>
