<script lang="ts">
  /** Sharing some fields of one item by link, with someone without BlackBoxus. */
  import Icon from "./Icon.svelte";
  import Page from "./Page.svelte";
  import {
    LINK_HOURS,
    LINK_VIEWS,
    copyText,
    createShareLink,
    errorMessage,
    getItem,
    type ItemView,
    type LinkMade,
  } from "../lib/api";

  let {
    vault,
    itemId,
    onnotice,
  }: { vault: string; itemId: string; onnotice: (text: string) => void } = $props();

  const LABELS: Record<string, string> = {
    username: "Username",
    password: "Password",
    url: "Website",
    notes: "Notes",
    cardholder: "Name on card",
    card_number: "Card number",
    card_expiry: "Expiry date",
    card_code: "Security code",
    text: "Text",
    concealed: "Hidden text",
    title: "Title",
  };
  const label = (f: { kind: string; label: string }) => f.label || LABELS[f.kind] || "Field";

  let item = $state<ItemView | null>(null);
  let chosen = $state<number[]>([]);
  let hours = $state(24);
  let views = $state(1);
  let busy = $state(false);
  let error = $state("");
  let made = $state<LinkMade | null>(null);

  // The page is made for one item and closed when it changes.
  // svelte-ignore state_referenced_locally
  getItem(vault, itemId).then(
    (full) => {
      item = full;
      chosen = full.fields
        .map((f, i) => ({ f, i }))
        .filter(({ f }) => f.kind !== "totp" && f.kind !== "notes")
        .map(({ i }) => i);
    },
    (e: unknown) => (error = errorMessage(e)),
  );

  const shareable = $derived(
    item?.fields.map((f, i) => ({ f, i })).filter(({ f }) => f.kind !== "totp") ?? [],
  );

  function toggle(i: number) {
    chosen = chosen.includes(i) ? chosen.filter((c) => c !== i) : [...chosen, i].sort((a, b) => a - b);
  }

  async function make() {
    if (busy || !item || chosen.length === 0) return;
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

  const when = (ms: number) =>
    new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
</script>

<Page title="Share by link" backLabel={item?.title ?? "Back"} form>
  {#if made}
    <p class="m-lede">
      Anyone with this link can see what you chose, until {when(made.expires_ms)} or
      {made.max_views === 1 ? "it's opened once" : `it's opened ${made.max_views} times`}. It's only
      shown now: send it straight away.
    </p>
    <div class="sl-link mono">{made.url}</div>
  {:else if item}
    <p class="m-lede">
      Send <strong>{item.title}</strong> to someone without BlackBoxus. It's encrypted on this phone;
      the key is only in the link, so we can't read it.
    </p>
    <p class="m-label">What to share</p>
    <div class="sl-fields">
      {#each shareable as { f, i } (i)}
        <label class="sl-check">
          <input class="m-check" type="checkbox" checked={chosen.includes(i)} onchange={() => toggle(i)} disabled={busy} />
          <span class="sl-text">
            <span>{label(f)}</span>
            {#if f.concealed}<span class="m-small">Hidden until they tap Show</span>{/if}
          </span>
        </label>
      {/each}
    </div>
    {#if item.fields.some((f) => f.kind === "totp")}
      <p class="m-small">One-time codes can't be shared by link.</p>
    {/if}
    <p class="m-label">Works for</p>
    <div class="sl-seg" role="radiogroup" aria-label="Works for">
      {#each LINK_HOURS as [h, text] (h)}
        <button type="button" role="radio" aria-checked={hours === h} class:on={hours === h} onclick={() => (hours = h)}>{text}</button>
      {/each}
    </div>
    <p class="m-label">Opens</p>
    <div class="sl-seg" role="radiogroup" aria-label="Opens">
      {#each LINK_VIEWS as [v, text] (v)}
        <button type="button" role="radio" aria-checked={views === v} class:on={views === v} onclick={() => (views = v)}>{text}</button>
      {/each}
    </div>
  {/if}
  {#if error}<p class="m-error" role="alert">{error}</p>{/if}
  {#snippet footer()}
    {#if made}
      <button type="button" class="m-fl-btn" onclick={copy}><Icon name="copy" size={20} />Copy link</button>
    {:else}
      <button type="button" class="m-fl-btn" onclick={make} disabled={busy || !item || chosen.length === 0}>
        {busy ? "Making the link…" : "Make the link"}
      </button>
    {/if}
  {/snippet}
</Page>

<style>
  .sl-fields {
    display: flex;
    flex-direction: column;
    border-radius: 20px;
    background: #151517;
    border: 1px solid #1f1f22;
    padding: 4px 16px;
    margin-bottom: 18px;
  }
  .sl-check {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 56px;
    font-size: 16px;
  }
  .sl-check + .sl-check {
    border-top: 1px solid #1f1f22;
  }
  .sl-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sl-seg {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 18px;
  }
  .sl-seg button {
    min-height: 44px;
    padding: 0 16px;
    border-radius: 22px;
    border: 1px solid #2a2a2e;
    background: none;
    color: #d4d4d8;
    font: 500 15px "DM Sans Variable", sans-serif;
  }
  .sl-seg button.on {
    background: #f4f4f5;
    color: #111113;
    border-color: #f4f4f5;
  }
  .sl-link {
    padding: 16px;
    border-radius: 16px;
    background: #151517;
    border: 1px solid #2a2a2e;
    font-size: 14px;
    overflow-wrap: anywhere;
    user-select: all;
  }
  .mono {
    font-family: var(--font-mono);
  }
</style>
