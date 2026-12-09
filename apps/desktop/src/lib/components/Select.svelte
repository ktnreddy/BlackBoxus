<script lang="ts" generics="T extends string | number">
  /** A dropdown for choosing one of several values, in the look of the
   *  other fields. The list itself is the system's own. */
  let {
    id,
    label,
    value = $bindable(),
    options,
    disabled = false,
    onchange,
  }: {
    id: string;
    /** Read by screen readers when there's no visible label for `id`. */
    label?: string;
    value: T;
    options: readonly (readonly [T, string])[];
    disabled?: boolean;
    onchange?: (value: T) => void;
  } = $props();

  function pick(event: Event) {
    const index = (event.currentTarget as HTMLSelectElement).selectedIndex;
    const chosen = options[index];
    if (!chosen) return;
    value = chosen[0];
    onchange?.(chosen[0]);
  }
</script>

<div class="field select">
  <select {id} aria-label={label} {disabled} onchange={pick}>
    {#each options as [v, text] (v)}
      <option value={String(v)} selected={v === value}>{text}</option>
    {/each}
  </select>
  <svg class="chevron" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
    <path d="m6 9 6 6 6-6" />
  </svg>
</div>

<style>
  .select {
    position: relative;
    height: 44px;
    padding: 0;
  }
  select {
    appearance: none;
    width: 100%;
    height: 100%;
    padding: 0 44px 0 18px;
    background: transparent;
    color: inherit;
    border: 0;
    outline: none;
    font: inherit;
    font-size: 15px;
    cursor: pointer;
    color-scheme: dark;
  }
  select:disabled {
    cursor: default;
    opacity: 0.5;
  }
  option {
    background: #18181b;
    color: #f4f4f5;
  }
  .chevron {
    position: absolute;
    right: 16px;
    pointer-events: none;
    fill: none;
    stroke: var(--dim);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
