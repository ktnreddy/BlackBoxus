<script lang="ts">
  import ItemMark from "../../components/ItemMark.svelte";
  import PictureDialog from "./PictureDialog.svelte";
  import Icon from "../../components/Icon.svelte";
  import ShareLinkDialog from "./ShareLinkDialog.svelte";
  import TotpField from "./TotpField.svelte";
  import {
    copyField,
    openWebsite,
    copyText,
    deleteItem,
    errorMessage,
    addAttachment,
    fileSize,
    isPicture,
    getItem,
    markItem,
    removeAttachment,
    saveAttachment,
    viewAttachment,
    type Picture,
    revealField,
    revealOldValue,
    copyOldValue,
    restoreOldValue,
    type ItemAction,
    type ItemView,
  } from "../../api";

  let {
    vault,
    vaultName,
    itemId,
    writable,
    onedit,
    ondeleted,
    onmoved = () => {},
    onchanged = () => {},
    onnotice,
    owner = undefined,
  }: {
    /** Whose vaults these are, when opened as a trusted contact. */
    owner?: string | undefined;
    vault: string;
    vaultName: string;
    itemId: string;
    writable: boolean;
    onedit: (item: ItemView) => void;
    /** Called after the item is deleted for good. */
    ondeleted: () => void;
    /** Called after the item is trashed, restored, archived or unarchived. */
    onmoved?: () => void;
    /** Called after a change that keeps the item shown (a favourite). */
    onchanged?: () => void;
    onnotice: (text: string) => void;
  } = $props();

  const LABELS: Record<string, string> = {
    username: "Username",
    password: "Password",
    url: "Website",
    notes: "Notes",
    totp: "One-time code",
    cardholder: "Name on card",
    card_number: "Card number",
    card_expiry: "Expiry date",
    card_code: "Security code",
    text: "Text",
    concealed: "Hidden text",
    title: "Title",
  };
  const TYPES: Record<string, string> = {
    login: "Login",
    note: "Secure note",
    card: "Card",
    identity: "Identity",
    api: "API credential",
  };

  let item = $state<ItemView | null>(null);
  let error = $state("");
  /** Revealed concealed values by field index, hidden again after a while. */
  let revealed = $state<Record<number, string>>({});
  let confirmDelete = $state(false);
  let deleting = $state(false);
  /** The current one-time codes, by field index. */
  let codes = $state<Record<number, string>>({});

  async function copyCode(index: number) {
    const code = codes[index];
    if (!code) return;
    try {
      await copyText(code);
      onnotice("Code copied. The clipboard clears in 30 seconds.");
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  $effect(() => {
    const [v, id] = [vault, itemId];
    item = null;
    error = "";
    revealed = {};
    oldShown = {};
    historyOpen = false;
    clearingHistory = false;
    confirmDelete = false;
    getItem(v, id, owner).then(
      (i) => (item = i),
      (e: unknown) => (error = errorMessage(e)),
    );
  });

  function label(f: { kind: string; label: string }): string {
    return f.label || LABELS[f.kind] || "Field";
  }

  const timers = new Map<number, ReturnType<typeof setTimeout>>();
  $effect(() => () => timers.forEach((t) => clearTimeout(t)));

  async function toggleReveal(index: number) {
    if (index in revealed) {
      const { [index]: _, ...rest } = revealed;
      revealed = rest;
      return;
    }
    try {
      const value = await revealField(vault, itemId, index, owner);
      revealed = { ...revealed, [index]: value };
      clearTimeout(timers.get(index));
      // Hide it again after 30 seconds, like the clipboard.
      timers.set(
        index,
        setTimeout(() => {
          const { [index]: _, ...rest } = revealed;
          revealed = rest;
        }, 30_000),
      );
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  async function copy(index: number, concealed: boolean) {
    try {
      await copyField(vault, itemId, index, owner);
      onnotice(concealed ? "Copied. The clipboard clears in 30 seconds." : "Copied.");
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  const MARKED: Record<ItemAction, string> = {
    favorite: "Added to favourites.",
    unfavorite: "Removed from favourites.",
    trash: "Moved to the trash. It's deleted for good after 30 days.",
    restore: "Restored.",
    archive: "Archived. It won't be offered for filling.",
    unarchive: "Moved back to your items.",
    clear_history: "History cleared.",
  };
  let marking = $state(false);
  let sharing = $state(false);
  let filing = $state(false);
  /** The attachment whose Remove was pressed once. */
  let confirmRemoveFile = $state<number | null>(null);

  async function reload() {
    try {
      item = await getItem(vault, itemId, owner);
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  async function attach() {
    if (filing) return;
    filing = true;
    try {
      if (await addAttachment(vault, itemId)) {
        onnotice("File attached.");
        await reload();
        onchanged();
      }
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      filing = false;
    }
  }

  /** The attached picture being looked at. */
  let picture = $state<Picture | null>(null);
  $effect(() => {
    // Another item: whatever was open belongs to the last one.
    void itemId;
    picture = null;
  });

  async function viewFile(index: number) {
    if (filing) return;
    filing = true;
    const from = itemId;
    try {
      const found = await viewAttachment(vault, itemId, index, owner);
      if (from === itemId) picture = found;
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      filing = false;
    }
  }

  async function saveFile(index: number) {
    if (filing) return;
    filing = true;
    try {
      if (await saveAttachment(vault, itemId, index, owner)) onnotice("File saved.");
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      filing = false;
    }
  }

  async function removeFile(index: number) {
    if (confirmRemoveFile !== index) {
      confirmRemoveFile = index;
      return;
    }
    filing = true;
    try {
      await removeAttachment(vault, itemId, index);
      confirmRemoveFile = null;
      onnotice("Attachment removed.");
      await reload();
      onchanged();
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      filing = false;
    }
  }

  async function mark(action: ItemAction) {
    if (!item || marking) return;
    marking = true;
    try {
      await markItem(vault, itemId, action);
      onnotice(MARKED[action]);
      if (action === "favorite" || action === "unfavorite") {
        item = { ...item, favorite: action === "favorite" };
        onchanged();
      } else {
        onmoved();
      }
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      marking = false;
    }
  }

  /** Earlier values shown, by their place in the history (newest first). */
  let oldShown = $state<Record<number, string>>({});
  let historyOpen = $state(false);
  let clearingHistory = $state(false);

  /** Changes the history, then shows the item as it is now. */
  async function changeHistory(change: () => Promise<void>, done: string) {
    if (marking) return;
    marking = true;
    clearingHistory = false;
    try {
      await change();
      // Shown values are kept by their place, which moves.
      oldShown = {};
      revealed = {};
      await reload();
      onchanged();
      onnotice(done);
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      marking = false;
    }
  }

  async function toggleOld(index: number) {
    if (index in oldShown) {
      const { [index]: _, ...rest } = oldShown;
      oldShown = rest;
      return;
    }
    try {
      const value = await revealOldValue(vault, itemId, index, owner);
      oldShown = { ...oldShown, [index]: value };
      setTimeout(() => {
        const { [index]: _, ...rest } = oldShown;
        oldShown = rest;
      }, 30_000);
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  async function copyOld(index: number) {
    try {
      await copyOldValue(vault, itemId, index, owner);
      onnotice("Copied. The clipboard clears in 30 seconds.");
    } catch (e) {
      onnotice(errorMessage(e));
    }
  }

  /** Today on this computer, YYYY-MM-DD. */
  function today(): string {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  }

  function day(ms: number): string {
    return new Date(ms).toLocaleDateString(undefined, {
      day: "numeric",
      month: "short",
      year: "numeric",
    });
  }

  async function remove() {
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    deleting = true;
    try {
      await deleteItem(vault, itemId);
      ondeleted();
    } catch (e) {
      onnotice(errorMessage(e));
    } finally {
      deleting = false;
      confirmDelete = false;
    }
  }

  const changed = $derived(
    item
      ? new Date(item.modified_ms).toLocaleDateString(undefined, {
          day: "numeric",
          month: "short",
          year: "numeric",
        })
      : "",
  );
  const mainFields = $derived(
    item ? item.fields.map((f, i) => ({ f, i })).filter(({ f }) => f.kind !== "notes") : [],
  );
  const notes = $derived(
    item ? item.fields.map((f, i) => ({ f, i })).filter(({ f }) => f.kind === "notes") : [],
  );
</script>

{#if error}
  <p class="note" role="alert"><Icon name="alert" />{error}</p>
{:else if item}
  <header class="head">
    <div class="who">
      <ItemMark title={item.title} logo={item.logo} size={56} />
      <div>
        <h1 class="title selectable">{item.title}</h1>
        <span class="small">{TYPES[item.type] ?? "Item"} · {vaultName}</span>
      </div>
    </div>
    {#if writable && item.trashed_ms === null}
      <div class="head-actions">
        <button
          type="button"
          class={["icon-btn", { starred: item.favorite }]}
          aria-label={item.favorite ? "Remove from favourites" : "Add to favourites"}
          aria-pressed={item.favorite}
          title={item.favorite ? "Remove from favourites" : "Add to favourites"}
          disabled={marking}
          onclick={() => mark(item?.favorite ? "unfavorite" : "favorite")}
        >
          <Icon name="star" filled={item.favorite} />
        </button>
        <button type="button" class="btn ghost sm" onclick={() => item && onedit(item)}>
          <Icon name="edit" size={15} />Edit
        </button>
      </div>
    {:else if item.favorite}
      <span class="starred" aria-label="Favourite"><Icon name="star" filled /></span>
    {/if}
  </header>

  {#if item.trashed_ms !== null}
    <p class="note state" role="status">
      <Icon name="trash" size={16} />In the trash since {day(item.trashed_ms)}. It's deleted for good
      30 days after that.
    </p>
  {:else if item.archived_ms !== null}
    <p class="note state" role="status">
      <Icon name="archive" size={16} />Archived on {day(item.archived_ms)}. It isn't offered for
      filling or counted in password health.
    </p>
  {/if}

  {#if item.expires && item.trashed_ms === null}
    {const overdue = $derived(item.expires <= today())}
    <p class={["note state", { warn: overdue }]} role="status">
      <Icon name="history" size={16} />{item.type === "login"
        ? overdue
          ? "This password was due for a change on"
          : "Change this password by"
        : overdue
          ? "Ran out on"
          : "Runs out on"}
      {day(new Date(`${item.expires}T00:00:00`).getTime())}.
    </p>
  {/if}

  {#if item.tags.length > 0}
    <ul class="tags" aria-label="Tags">
      {#each item.tags as tag (tag)}
        <li><Icon name="tag" size={13} />{tag}</li>
      {/each}
    </ul>
  {/if}

  {#if mainFields.length > 0}
    <dl class="card fields">
      {#each mainFields as { f, i } (i)}
        <div class="field-row">
          <div class="field-text">
            <dt class="small">{label(f)}</dt>
            <dd>
              {#if f.kind === "totp"}
                <TotpField {vault} {owner} item={itemId} index={i} bind:code={codes[i]} />
              {:else if f.concealed}
                {#if i in revealed}
                  <span class="mono selectable">{revealed[i]}</span>
                {:else}
                  <span class="dots" aria-label="Hidden">••••••••••••••</span>
                {/if}
              {:else if f.kind === "url"}
                <span class="link-text selectable">{f.value}</span>
              {:else}
                <span class="selectable">{f.value}</span>
              {/if}
            </dd>
          </div>
          <div class="field-actions">
            {#if f.kind === "totp"}
              <button
                type="button"
                class="btn ghost sm"
                disabled={!codes[i]}
                onclick={() => copyCode(i)}
              >
                <Icon name="copy" size={15} />Copy
              </button>
            {:else if f.concealed}
              <button
                type="button"
                class="icon-btn"
                aria-label={i in revealed ? `Hide ${label(f)}` : `Show ${label(f)}`}
                aria-pressed={i in revealed}
                onclick={() => toggleReveal(i)}
              >
                <Icon name={i in revealed ? "eyeOff" : "eye"} />
              </button>
              <button type="button" class="btn ghost sm" onclick={() => copy(i, true)}>
                <Icon name="copy" size={15} />Copy
              </button>
            {:else}
              {#if f.kind === "url" && owner === undefined}
                <button
                  type="button"
                  class="icon-btn"
                  aria-label="Open website"
                  title="Open in your browser"
                  onclick={async () => {
                    try {
                      await openWebsite(vault, itemId);
                    } catch (e) {
                      onnotice(errorMessage(e));
                    }
                  }}
                >
                  <Icon name="globe" />
                </button>
              {/if}
              <button
                type="button"
                class="icon-btn"
                aria-label={`Copy ${label(f)}`}
                onclick={() => copy(i, false)}
              >
                <Icon name="copy" />
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </dl>
  {/if}

  {#if item.history.length > 0}
    {const mayChange = $derived(writable && item.trashed_ms === null)}
    <div class="card history">
      <button
        type="button"
        class="history-head"
        aria-expanded={historyOpen}
        onclick={() => (historyOpen = !historyOpen)}
      >
        <Icon name="history" size={16} />
        <span>History</span>
        <span class="small">{item.history.length}</span>
      </button>
      {#if historyOpen}
        <ul class="history-list">
          {#each item.history as old, h (h)}
            {const name = $derived(old.kind === "title" && !old.label ? "Title" : label(old))}
            <li class="field-row">
              <div class="field-text">
                <span class="small">{name} · until {day(old.at_ms)}</span>
                {#if !old.concealed}
                  <span class="selectable">{old.value}</span>
                {:else if h in oldShown}
                  <span class="mono selectable">{oldShown[h]}</span>
                {:else}
                  <span class="dots" aria-label="Hidden">••••••••••••••</span>
                {/if}
              </div>
              <div class="field-actions">
                {#if mayChange}
                  <button
                    type="button"
                    class="btn ghost sm"
                    disabled={marking}
                    onclick={() =>
                      changeHistory(
                        () => restoreOldValue(vault, itemId, h),
                        "Put back. What it replaced is in the history.",
                      )}>Put back</button
                  >
                {/if}
                {#if old.concealed}
                  <button
                    type="button"
                    class="icon-btn"
                    aria-label={h in oldShown ? `Hide earlier ${name}` : `Show earlier ${name}`}
                    aria-pressed={h in oldShown}
                    onclick={() => toggleOld(h)}
                  >
                    <Icon name={h in oldShown ? "eyeOff" : "eye"} />
                  </button>
                {/if}
                <button type="button" class="icon-btn" aria-label={`Copy earlier ${name}`} onclick={() => copyOld(h)}>
                  <Icon name="copy" />
                </button>
              </div>
            </li>
          {/each}
        </ul>
        {#if mayChange}
          <div class="history-foot">
            {#if clearingHistory}
              <button
                type="button"
                class="btn ghost sm"
                disabled={marking}
                onclick={() =>
                  changeHistory(() => markItem(vault, itemId, "clear_history"), MARKED.clear_history)}
                >Clear for good</button
              >
              <button type="button" class="link" onclick={() => (clearingHistory = false)}>Keep it</button>
            {:else}
              <button type="button" class="link" onclick={() => (clearingHistory = true)}>Clear history</button>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}

  {#if item.attachments.length > 0 || (writable && item.trashed_ms === null)}
    <div class="card files">
      <div class="files-head">
        <span class="small">Attached files</span>
        {#if writable && item.trashed_ms === null}
          <button type="button" class="btn ghost sm" disabled={filing} onclick={attach}>
            <Icon name="upload" size={15} />{filing ? "Working…" : "Attach a file"}
          </button>
        {/if}
      </div>
      {#if item.attachments.length === 0}
        <p class="small muted">Files up to 5 MB, such as an ID scan or recovery codes. They're encrypted like the rest of the item.</p>
      {:else}
        <ul class="file-list">
          {#each item.attachments as file, n (n)}
            <li>
              <span class="file-text">
                <span class="file-name selectable">{file.name}</span>
                <span class="small">{fileSize(file.size)}</span>
              </span>
              {#if isPicture(file.name)}
                <button type="button" class="icon-btn" aria-label={`Look at ${file.name}`} title="Look at it" disabled={filing} onclick={() => viewFile(n)}>
                  <Icon name="eye" />
                </button>
              {/if}
              <button type="button" class="icon-btn" aria-label={`Save ${file.name}`} title="Save" disabled={filing} onclick={() => saveFile(n)}>
                <Icon name="download" />
              </button>
              {#if writable && item.trashed_ms === null}
                <button
                  type="button"
                  class={["btn sm", { ghost: confirmRemoveFile !== n, danger: confirmRemoveFile === n }]}
                  disabled={filing}
                  onclick={() => removeFile(n)}
                  onblur={() => confirmRemoveFile === n && (confirmRemoveFile = null)}
                >
                  {confirmRemoveFile === n ? "Remove it?" : "Remove"}
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if picture}
    <PictureDialog {picture} onclose={() => (picture = null)} />
  {/if}

  {#each notes as { f, i } (i)}
    <div class="card notes">
      <div class="small">{label(f)}</div>
      <p class="selectable">{f.value}</p>
    </div>
  {/each}

  <footer class="foot">
    <span class="small">Changed {changed}</span>
    {#if writable && item.trashed_ms !== null}
      <div class="foot-actions">
        <button type="button" class="btn ghost sm" disabled={marking} onclick={() => mark("restore")}>
          <Icon name="restore" size={15} />Restore
        </button>
        <button
          type="button"
          class={["btn sm", { ghost: !confirmDelete, danger: confirmDelete }]}
          disabled={deleting}
          onclick={remove}
          onblur={() => (confirmDelete = false)}
        >
          <Icon name="trash" size={15} />{confirmDelete
            ? "Delete for good? This can't be undone"
            : "Delete for good"}
        </button>
      </div>
    {:else if writable}
      <div class="foot-actions">
        <button
          type="button"
          class="btn ghost sm"
          disabled={marking}
          onclick={() => mark(item?.archived_ms !== null ? "unarchive" : "archive")}
        >
          <Icon name="archive" size={15} />{item.archived_ms !== null ? "Unarchive" : "Archive"}
        </button>
        <button type="button" class="btn ghost sm" onclick={() => (sharing = true)}>
          <Icon name="link" size={15} />Share by link
        </button>
        <button type="button" class="btn ghost sm" disabled={marking} onclick={() => mark("trash")}>
          <Icon name="trash" size={15} />Move to trash
        </button>
      </div>
    {/if}
  </footer>
{/if}

{#if sharing && item}
  <ShareLinkDialog {vault} {item} labelOf={label} onclose={() => (sharing = false)} {onnotice} />
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
  }
  .title {
    margin: 0;
    font-size: 36px;
    line-height: 1.1;
    font-weight: 300;
    letter-spacing: -0.03em;
    overflow-wrap: anywhere;
  }
  .fields {
    margin: 0;
  }
  .field-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 24px;
    border-top: 1px solid var(--hair);
  }
  .field-row:first-child {
    border-top: 0;
  }
  .field-text {
    min-width: 0;
  }
  dd {
    margin: 4px 0 0;
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .dots {
    font-size: 20px;
    letter-spacing: 0.18em;
  }
  .link-text {
    color: var(--accent-soft);
  }
  .field-actions {
    display: flex;
    gap: 8px;
    flex: none;
  }
  .notes {
    padding: 16px 24px;
  }
  .notes p {
    margin: 4px 0 0;
    font-size: 15px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .foot {
    margin-top: auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .foot-actions,
  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .starred {
    color: var(--accent);
  }
  .state {
    margin: 0;
  }
  .warn {
    color: var(--accent-soft);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tags li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 9px;
    border-radius: 999px;
    border: 1px solid var(--line);
    font-size: 12.5px;
    color: var(--muted);
  }
  .history {
    padding: 0;
  }
  .history-head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 12px 14px;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-align: left;
  }
  .history-head span:first-of-type {
    flex: 1;
  }
  .history-list .field-text > span {
    display: block;
    overflow-wrap: anywhere;
  }
  .history-list .field-text > span + span {
    margin-top: 4px;
  }
  .history-foot {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 20px 16px;
  }
  .history-list {
    margin: 0;
    padding: 0 0 4px;
    list-style: none;
    border-top: 1px solid var(--line);
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 20px;
  }
  .files-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .muted {
    margin: 0;
    color: var(--muted);
  }
  .file-list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .file-list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
  }
  .file-list li + li {
    border-top: 1px solid var(--line);
  }
  .file-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .file-name {
    overflow-wrap: anywhere;
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
</style>
