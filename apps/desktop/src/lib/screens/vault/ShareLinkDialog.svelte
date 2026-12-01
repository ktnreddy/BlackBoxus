<script lang="ts">
  /** Making a share link for some fields of one item. */
  import Icon from "../../components/Icon.svelte";
  import {
    LINK_HOURS,
    LINK_VIEWS,
    copyText,
    createShareLink,
    errorMessage,
    type ItemView,
    type LinkMade,
  } from "../../api";

  let {
    vault,
    item,
    labelOf,
    onclose,
    onnotice,
  }: {
    vault: string;
    item: ItemView;
    labelOf: (f: { kind: string; label: string }) => string;
    onclose: () => void;
    onnotice: (text: string) => void;
  } = $props();

  // One-time code secrets can't be shared: they'd make codes for good.
  const shareable = $derived(
    item.fields.map((f, i) => ({ f, i })).filter(({ f }) => f.kind !== "totp"),
  );
  /** Chosen fields, by their number in the pane. All but notes to start. */
  let chosen = $state<number[]>([]);
  $effect.pre(() => {
    chosen = shareable.filter(({ f }) => f.kind !== "notes").map(({ i }) => i);
  });
  let hours = $state(24);
  let views = $state(1);
  let busy = $state(false);
  let error = $state("");
  let made = $state<LinkMade | null>(null);

  function toggle(i: number) {
    chosen = chosen.includes(i) ? chosen.filter((c) => c !== i) : [...chosen, i].sort((a, b) => a - b);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || chosen.length === 0) return;
    busy = true;
    error = "";
    try {
      made = await createShareLink(vault, item.id, chosen, hours, views);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function copy() {
    if (!made) return;
    try {
      await copyText(made.url);
      onnotice("Link copied. The clipboard clears in 30 seconds.");
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !busy) onclose();
  }
  const when = (ms: number) =>
    new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
</script>

<svelte:window {onkeydown} />

<div class="backdrop" role="presentation">
  <div class="card accent" role="dialog" aria-modal="true" aria-labelledby="link-title">
    <form class="dialog" onsubmit={submit}>
      <div class="top">
        <h1 id="link-title" class="title">Share by link</h1>
        <button type="button" class="icon-btn" aria-label="Close" onclick={onclose} disabled={busy}>
          <Icon name="x" />
        </button>
      </div>
      {#if made}
        <p class="lede">
          Anyone with this link can see what you chose, until {when(made.expires_ms)} or
          {made.max_views === 1 ? "it's opened once" : `it's opened ${made.max_views} times`}.
          This is the only time it's shown: send it now, by a different app from the one you use
          to say who it's for if you can.
        </p>
        <div class="link mono selectable">{made.url}</div>
        <div class="row actions">
          <button type="button" class="btn ghost" onclick={onclose}>Done</button>
          <button type="button" class="btn primary" onclick={copy}><Icon name="copy" size={16} />Copy link</button>
        </div>
      {:else}
        <p class="lede">
          Send <strong>{item.title}</strong> to someone without BlackBoxus. It's encrypted here; the
          key is only in the link, so we can't read it.
        </p>
        <fieldset class="group">
          <legend class="small">What to share</legend>
          {#each shareable as { f, i } (i)}
            <label class="check">
              <input type="checkbox" checked={chosen.includes(i)} onchange={() => toggle(i)} disabled={busy} />
              <span>{labelOf(f)}</span>
              {#if f.concealed}<span class="small hidden">hidden until they choose Show</span>{/if}
            </label>
          {/each}
          {#if item.fields.some((f) => f.kind === "totp")}
            <p class="small">One-time codes can't be shared by link.</p>
          {/if}
        </fieldset>
        <div class="choices">
          <div>
            <span class="small">Works for</span>
            <div class="seg" role="radiogroup" aria-label="Works for">
              {#each LINK_HOURS as [h, text] (h)}
                <button type="button" aria-pressed={hours === h} onclick={() => (hours = h)}>{text}</button>
              {/each}
            </div>
          </div>
          <div>
            <span class="small">Opens</span>
            <div class="seg" role="radiogroup" aria-label="Opens">
              {#each LINK_VIEWS as [v, text] (v)}
                <button type="button" aria-pressed={views === v} onclick={() => (views = v)}>{text}</button>
              {/each}
            </div>
          </div>
        </div>
        {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
        <div class="row actions">
          <button type="button" class="btn ghost" onclick={onclose} disabled={busy}>Cancel</button>
          <button type="submit" class="btn primary" disabled={busy || chosen.length === 0}>
            {busy ? "Making the link…" : "Make the link"}
          </button>
        </div>
      {/if}
      {#if made && error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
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
    width: min(600px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    padding: 32px 36px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    box-shadow: 0 50px 120px -40px rgba(0, 0, 0, 0.9);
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
  .actions {
    justify-content: flex-end;
  }
  .group {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .group legend {
    margin-bottom: 8px;
  }
  .check {
    display: flex;
    gap: 10px;
    align-items: center;
    font-size: 14px;
  }
  .hidden {
    color: var(--muted);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 16px 24px;
  }
  .choices > div {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .seg {
    display: inline-flex;
    align-self: flex-start;
    padding: 4px;
    border-radius: 999px;
    background: #111113;
    border: 1px solid var(--line);
    gap: 2px;
  }
  .seg button {
    height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
  }
  .seg button[aria-pressed="true"] {
    background: var(--text);
    color: #111113;
  }
  .link {
    padding: 14px 16px;
    border-radius: 14px;
    background: #111113;
    border: 1px solid var(--line);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
</style>
