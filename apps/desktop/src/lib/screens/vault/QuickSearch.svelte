<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import ItemMark from "../../components/ItemMark.svelte";
  import { copyField, errorMessage, getItem, listItems, type ItemSummary, type VaultSummary } from "../../api";

  /** Finds an item in any vault from the keyboard, and copies its password
   *  or opens it. */
  let {
    vaults,
    onopen,
    onclose,
    onnotice,
  }: {
    vaults: VaultSummary[];
    onopen: (vault: string, item: string) => void;
    onclose: () => void;
    onnotice: (text: string) => void;
  } = $props();

  interface Found {
    vault: VaultSummary;
    item: ItemSummary;
  }

  let all = $state<Found[]>([]);
  let query = $state("");
  let at = $state(0);
  let busy = $state(false);
  let input = $state<HTMLInputElement | null>(null);

  onMount(() => {
    input?.focus();
  });
  // Again when the vaults arrive or change, right after unlocking.
  $effect(() => {
    Promise.all(
      vaults.map(async (vault) =>
        (await listItems(vault.id))
          .filter((i) => i.trashed_ms === null && i.archived_ms === null)
          .map((item) => ({ vault, item })),
      ),
    ).then(
      (lists) => (all = lists.flat()),
      (e: unknown) => onnotice(errorMessage(e)),
    );
  });

  /** Names that start with what was typed come first, then favourites, then the latest. */
  const found = $derived.by(() => {
    const words = query.trim().toLowerCase();
    const starts = (f: Found) => words !== "" && f.item.title.toLowerCase().startsWith(words);
    return all
      .filter(({ item: i }) => `${i.title} ${i.subtitle} ${i.tags.join(" ")}`.toLowerCase().includes(words))
      .sort(
        (a, b) =>
          Number(starts(b)) - Number(starts(a)) ||
          Number(b.item.favorite) - Number(a.item.favorite) ||
          b.item.modified_ms - a.item.modified_ms,
      )
      .slice(0, 8);
  });
  $effect(() => {
    void query;
    at = 0;
  });

  /** What Enter copies, by type; other items open instead. */
  const COPIES: Record<string, [kind: string, name: string]> = {
    login: ["password", "Password"],
    card: ["card_number", "Card number"],
  };

  async function copy(f: Found) {
    const what = COPIES[f.item.type];
    if (!what) return onopen(f.vault.id, f.item.id);
    if (busy) return;
    busy = true;
    try {
      const full = await getItem(f.vault.id, f.item.id);
      const index = full.fields.findIndex((x) => x.kind === what[0]);
      if (index < 0) return onopen(f.vault.id, f.item.id);
      await copyField(f.vault.id, f.item.id, index);
      onnotice(`${what[1]} for ${f.item.title} copied.`);
      onclose();
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      busy = false;
    }
  }

  function onkeydown(event: KeyboardEvent) {
    const f = found[at];
    if (event.key === "Escape") onclose();
    else if (event.key === "ArrowDown") at = Math.min(at + 1, Math.max(found.length - 1, 0));
    else if (event.key === "ArrowUp") at = Math.max(at - 1, 0);
    else if (event.key === "Enter" && f) {
      if (event.shiftKey) onopen(f.vault.id, f.item.id);
      else copy(f);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="card accent box" role="dialog" aria-modal="true" aria-label="Quick search">
    <div class="field">
      <Icon name="search" size={18} />
      <input
        bind:this={input}
        bind:value={query}
        {onkeydown}
        placeholder="Search all vaults"
        role="combobox"
        aria-expanded={found.length > 0}
        aria-controls="quick-list"
        aria-activedescendant={found.length > 0 ? `quick-${at}` : undefined}
        aria-label="Search all vaults"
        autocomplete="off"
        spellcheck="false"
      />
    </div>
    <ul id="quick-list" role="listbox" aria-label="Items found">
      {#each found as f, i (`${f.vault.id}/${f.item.id}`)}
        <!-- The keyboard acts through the search field above. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id={`quick-${i}`}
          role="option"
          aria-selected={i === at}
          onpointermove={() => (at = i)}
          onclick={() => onopen(f.vault.id, f.item.id)}
        >
          <ItemMark title={f.item.title} logo={f.item.logo} />
          <span class="text">
            <span class="name">{f.item.title}</span>
            <span class="small sub">{f.vault.name} · {f.item.subtitle}</span>
          </span>
          {#if i === at && COPIES[f.item.type]}
            <span class="small">Enter copies the {COPIES[f.item.type]?.[1].toLowerCase()}</span>
          {/if}
        </li>
      {:else}
        <li class="small none">{query.trim() ? "Nothing matches." : "Nothing here yet."}</li>
      {/each}
    </ul>
    <p class="small keys"><kbd>↑</kbd><kbd>↓</kbd> choose · <kbd>Enter</kbd> copy · <kbd>Shift</kbd> <kbd>Enter</kbd> open · <kbd>Esc</kbd> close</p>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 5, 6, 0.6);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 14vh;
    z-index: 12;
  }
  .box {
    width: min(620px, calc(100vw - 48px));
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    box-shadow: 0 50px 120px -40px rgba(0, 0, 0, 0.9);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 12px;
    border-radius: 14px;
    cursor: pointer;
  }
  li[aria-selected="true"] {
    background: var(--panel-2);
  }
  .none {
    cursor: default;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    font-weight: 500;
  }
  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .keys {
    margin: 0;
    padding: 4px 12px 0;
  }
  kbd {
    font: inherit;
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: 6px;
    color: var(--soft);
  }
</style>
