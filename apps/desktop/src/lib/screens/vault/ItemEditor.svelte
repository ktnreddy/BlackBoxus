<script lang="ts">
  import { tick } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import GeneratorDialog from "./GeneratorDialog.svelte";
  import {
    errorMessage,
    revealField,
    saveItem,
    type ItemType,
    type ItemView,
    type VaultSummary,
  } from "../../api";

  let {
    vault,
    vaults,
    existing,
    onsaved,
    oncancel,
    onnotice,
  }: {
    vault: string;
    /** Every vault, for choosing where a new item goes. */
    vaults: VaultSummary[];
    /** The item being edited, or null for a new one. */
    existing: ItemView | null;
    onsaved: (id: string, vault: string) => void;
    oncancel: () => void;
    onnotice: (text: string) => void;
  } = $props();

  const writable = $derived(vaults.filter((v) => v.writable).map((v) => [v.id, v.name] as const));
  /** Where a new item goes: the vault being looked at, unless changed. */
  let target = $state((() => vault)());

  /** The field the generator fills, while it is open. */
  let generating = $state<string | null>(null);

  interface Spec {
    kind: string;
    label: string;
    concealed?: boolean;
    multiline?: boolean;
    placeholder?: string;
  }

  const FORMS: Record<"login" | "note" | "card", Spec[]> = {
    login: [
      { kind: "username", label: "Username or email" },
      { kind: "password", label: "Password", concealed: true },
      { kind: "url", label: "Website", placeholder: "https://" },
      {
        kind: "totp",
        label: "One-time code secret",
        concealed: true,
        placeholder: "Setup key or otpauth:// link",
      },
      { kind: "notes", label: "Notes", multiline: true },
    ],
    note: [{ kind: "notes", label: "Note", multiline: true }],
    card: [
      { kind: "cardholder", label: "Name on card" },
      { kind: "card_number", label: "Card number", concealed: true },
      { kind: "card_expiry", label: "Expiry date", placeholder: "MM/YY" },
      { kind: "card_code", label: "Security code", concealed: true },
      { kind: "notes", label: "Notes", multiline: true },
    ],
  };

  let type = $state<"login" | "note" | "card">("login");
  const NAME_HINT: Record<string, string> = {
    login: "GitHub, Netflix…",
    card: "Travel card, Personal Visa…",
    note: "Wi-Fi password, Locker code…",
  };
  let title = $state("");
  /** Tags, separated by commas. */
  let tagText = $state("");
  /** Change-by date for a login's password, YYYY-MM-DD, or empty. */
  let expires = $state("");
  let values = $state<Record<string, string>>({});
  /** Custom fields, and others of the item this form has no box of its own for. */
  let extra = $state<{ id: number; kind: string; label: string; value: string }[]>([]);
  let nextId = 0;
  /** Saving was tried while a custom field had no name. */
  let askNames = $state(false);

  /** The names of kinds that have one, for a second password or website. */
  const KIND_LABELS: Record<string, string> = Object.fromEntries(
    [...FORMS.login, ...FORMS.card].map((s) => [s.kind, s.label]),
  );
  const HIDDEN_KINDS = ["concealed", "password", "card_number", "card_code", "totp"];

  type Extra = (typeof extra)[number];
  /** Custom fields can be renamed and hidden; others keep their kind. */
  const custom = (f: { kind: string }) => f.kind === "text" || f.kind === "concealed";
  const unnamed = (f: Extra) => custom(f) && !f.label.trim() && f.value !== "";
  const nameOf = (f: Extra) => f.label || (KIND_LABELS[f.kind] ?? "field");

  async function addField() {
    const id = nextId++;
    extra.push({ id, kind: "text", label: "", value: "" });
    await tick();
    document.getElementById(`extra-name-${id}`)?.focus();
  }
  let shown = $state<Record<string, boolean>>({});
  let busy = $state(false);
  let loading = $state(false);
  let error = $state("");

  // Fill the form from the item being edited, fetching concealed values.
  $effect(() => {
    const item = existing;
    if (!item) return;
    loading = true;
    type = item.type === "note" || item.type === "card" ? item.type : "login";
    title = item.title;
    tagText = item.tags.join(", ");
    expires = item.expires ?? "";
    const formKinds = new Set(FORMS[type].map((s) => s.kind));
    Promise.all(
      item.fields.map(async (f, i) => ({
        f,
        value: f.concealed ? await revealField(vault, item.id, i) : (f.value ?? ""),
      })),
    ).then(
      (all) => {
        const filled: Record<string, string> = {};
        const rest: typeof extra = [];
        for (const { f, value } of all) {
          if (formKinds.has(f.kind) && !(f.kind in filled) && !f.label) filled[f.kind] = value;
          else rest.push({ id: nextId++, kind: f.kind, label: f.label, value });
        }
        values = filled;
        extra = rest;
        loading = false;
      },
      (e: unknown) => {
        error = errorMessage(e);
        loading = false;
      },
    );
  });

  function useGenerated(kind: string, password: string) {
    values = { ...values, [kind]: password };
    shown = { ...shown, [kind]: true };
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !title.trim()) return;
    // A custom field with a value needs a name to be found by.
    const nameless = extra.find(unnamed);
    if (nameless) {
      askNames = true;
      await tick();
      document.getElementById(`extra-name-${nameless.id}`)?.focus();
      return;
    }
    busy = true;
    error = "";
    try {
      const fields = [
        ...FORMS[type].map((s) => ({ kind: s.kind, label: "", value: values[s.kind] ?? "" })),
        // A custom field left empty altogether is dropped.
        ...extra
          .filter((f) => !custom(f) || f.label.trim() || f.value)
          .map((f) => ({ kind: f.kind, label: f.label, value: f.value })),
      ];
      const into = existing ? vault : target;
      const id = await saveItem(into, existing?.id ?? null, {
        type: existing && !(existing.type in FORMS) ? existing.type : (type as ItemType),
        title,
        fields,
        tags: tagText
          .split(",")
          .map((t) => t.trim())
          .filter((t) => t !== ""),
        expires: type === "card" ? undefined : expires,
      });
      values = {};
      onsaved(id, into);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="editor" onsubmit={submit} aria-label={existing ? "Edit item" : "New item"}>
  <header class="head">
    <h1 class="title">{existing ? "Edit item" : "New item"}</h1>
    {#if !existing}
      <div class="seg" role="group" aria-label="Kind of item">
        {#each [["login", "Login"], ["note", "Secure note"], ["card", "Card"]] as [value, text] (value)}
          <button
            type="button"
            aria-pressed={type === value}
            onclick={() => (type = value as typeof type)}>{text}</button
          >
        {/each}
      </div>
    {/if}
  </header>

  <div class="card body">
    {#if !existing && writable.length > 1}
      <div>
        <label class="label" for="item-vault">Save to</label>
        <Select id="item-vault" bind:value={target} options={writable} disabled={busy} />
      </div>
    {/if}
    <div>
      <label class="label" for="item-title">Title</label>
      <div class="field">
        <input id="item-title" placeholder={NAME_HINT[type] ?? ""} bind:value={title} autocomplete="off" disabled={busy || loading} />
      </div>
    </div>

    {#each FORMS[type] as spec (spec.kind)}
      <div>
        <label class="label" for={`item-${spec.kind}`}>{spec.label}</label>
        {#if spec.multiline}
          <textarea
            id={`item-${spec.kind}`}
            class="area"
            rows="3"
            bind:value={values[spec.kind]}
            disabled={busy || loading}
          ></textarea>
        {:else}
          <div class="field">
            <input
              id={`item-${spec.kind}`}
              class={{ mono: spec.concealed && shown[spec.kind] }}
              type={spec.concealed && !shown[spec.kind] ? "password" : "text"}
              bind:value={values[spec.kind]}
              placeholder={spec.placeholder ?? ""}
              autocomplete="off"
              spellcheck="false"
              disabled={busy || loading}
            />
            {#if spec.concealed}
              <button
                type="button"
                class="icon-btn"
                aria-label={shown[spec.kind] ? `Hide ${spec.label}` : `Show ${spec.label}`}
                aria-pressed={!!shown[spec.kind]}
                onclick={() => (shown = { ...shown, [spec.kind]: !shown[spec.kind] })}
              >
                <Icon name={shown[spec.kind] ? "eyeOff" : "eye"} />
              </button>
            {/if}
            {#if spec.kind === "password"}
              <button type="button" class="btn ghost sm" onclick={() => (generating = spec.kind)}>
                <Icon name="wand" size={15} />Generate
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/each}

    {#each extra as f (f.id)}
      {const hidden = $derived(HIDDEN_KINDS.includes(f.kind))}
      {const key = $derived(`extra-${f.id}`)}
      <div>
        <div class="extra-head">
          {#if custom(f)}
            <input
              id={`extra-name-${f.id}`}
              class="extra-name"
              placeholder="Field name"
              aria-label="Field name"
              aria-invalid={askNames && unnamed(f)}
              aria-describedby={askNames && unnamed(f) ? `extra-ask-${f.id}` : undefined}
              bind:value={f.label}
              autocomplete="off"
              disabled={busy || loading}
            />
            <label class="extra-hide">
              <span>Hidden</span>
              <input
                type="checkbox"
                role="switch"
                checked={f.kind === "concealed"}
                onchange={(e) => (f.kind = e.currentTarget.checked ? "concealed" : "text")}
                disabled={busy || loading}
              />
            </label>
          {:else}
            <label class="extra-name" for={key}>{nameOf(f)}</label>
          {/if}
          <button
            type="button"
            class="icon-btn"
            aria-label={`Remove ${nameOf(f)}`}
            onclick={() => (extra = extra.filter((x) => x.id !== f.id))}
            disabled={busy || loading}
          >
            <Icon name="x" size={16} />
          </button>
        </div>
        {#if askNames && unnamed(f)}
          <p class="small ask" id={`extra-ask-${f.id}`} role="alert">Give this field a name</p>
        {/if}
        {#if !hidden && (f.kind === "notes" || f.value.includes("\n"))}
          <textarea id={key} class="area" rows="3" aria-label={nameOf(f)} bind:value={f.value} disabled={busy || loading}
          ></textarea>
        {:else}
          <div class="field">
            <input
              id={key}
              class={{ mono: hidden && shown[key] }}
              type={hidden && !shown[key] ? "password" : "text"}
              aria-label={nameOf(f)}
              bind:value={f.value}
              autocomplete="off"
              spellcheck="false"
              disabled={busy || loading}
            />
            {#if hidden}
              <button
                type="button"
                class="icon-btn"
                aria-label={shown[key] ? `Hide ${nameOf(f)}` : `Show ${nameOf(f)}`}
                aria-pressed={!!shown[key]}
                onclick={() => (shown = { ...shown, [key]: !shown[key] })}
              >
                <Icon name={shown[key] ? "eyeOff" : "eye"} />
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/each}

    <div>
      <button type="button" class="btn ghost sm" onclick={addField} disabled={busy || loading}>
        <Icon name="plus" size={15} />Add custom field
      </button>
    </div>

    <!-- A card has its own expiry date. -->
    {#if type !== "card"}
      <div>
        <label class="label" for="item-expires">{type === "login" ? "Change the password by" : "Runs out on"}</label>
        <div class="field">
          <input id="item-expires" type="date" bind:value={expires} disabled={busy || loading} />
          {#if expires}
            <button type="button" class="btn ghost sm" onclick={() => (expires = "")}>Clear</button>
          {/if}
        </div>
        <p class="small hint">
          {type === "login"
            ? "Optional. Password health reminds you 30 days before."
            : "Optional, for a passport, a warranty or the like. Password health reminds you two months before."}
        </p>
      </div>
    {/if}

    <div>
      <label class="label" for="item-tags">Tags</label>
      <div class="field">
        <input
          id="item-tags"
          bind:value={tagText}
          placeholder="Work, Bank"
          autocomplete="off"
          disabled={busy || loading}
        />
      </div>
      <p class="small hint">Separate tags with commas. They're listed in the sidebar.</p>
    </div>
  </div>

  {#if error}
    <p class="note" role="alert"><Icon name="alert" />{error}</p>
  {/if}

  <div class="row actions">
    <button type="button" class="btn ghost" onclick={oncancel} disabled={busy}>Cancel</button>
    <button type="submit" class="btn primary" disabled={busy || loading || !title.trim()}>
      {busy ? "Saving…" : "Save"}
    </button>
  </div>
</form>

{#if generating}
  {const kind = $derived(generating)}
  <GeneratorDialog
    url={type === "login" ? values.url : undefined}
    onuse={(password) => useGenerated(kind, password)}
    onclose={() => (generating = null)}
    {onnotice}
  />
{/if}

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  .hint {
    margin: 6px 0 0 16px;
  }
  .title {
    margin: 0;
    font-size: 32px;
    font-weight: 300;
    letter-spacing: -0.03em;
  }
  .seg {
    display: inline-flex;
    padding: 4px;
    border-radius: 999px;
    background: #111113;
    border: 1px solid var(--line);
    gap: 2px;
  }
  .seg button {
    height: 34px;
    padding: 0 16px;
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
  .body {
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .area {
    width: 100%;
    background: #111113;
    border: 1px solid var(--line);
    border-radius: 18px;
    padding: 14px 20px;
    font-size: 15px;
    line-height: 1.5;
    resize: vertical;
    outline: none;
  }
  .area:focus {
    border-color: var(--accent);
  }
  .extra-head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 4px;
  }
  .extra-name {
    flex: 1;
    min-width: 0;
    padding: 6px 0;
    background: transparent;
    border: 0;
    outline: none;
    color: var(--soft);
    font-size: 14px;
    font-weight: 500;
  }
  .extra-hide {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 14px;
    cursor: pointer;
  }
  .extra-hide input[type="checkbox"] {
    appearance: none;
    width: 40px;
    height: 24px;
    border-radius: 999px;
    background: var(--line);
    position: relative;
    margin: 0;
    cursor: pointer;
    flex: none;
  }
  .extra-hide input[type="checkbox"]::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--muted);
    transition: left 0.12s;
  }
  .extra-hide input[type="checkbox"]:checked {
    background: var(--accent);
  }
  .extra-hide input[type="checkbox"]:checked::after {
    left: 19px;
    background: var(--accent-ink);
  }
  .ask {
    margin: 0 0 6px;
    color: var(--danger);
  }
  .actions {
    justify-content: flex-end;
  }
</style>
