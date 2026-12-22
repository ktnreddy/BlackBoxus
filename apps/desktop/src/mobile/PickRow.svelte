<script lang="ts" generics="T extends string | number">
  /** A row that shows a choice and opens the phone's own picker when
   *  tapped, instead of a row of buttons. */
  import Icon from "./Icon.svelte";

  let {
    label,
    value = $bindable(),
    options,
    disabled = false,
  }: {
    label: string;
    value: T;
    options: readonly (readonly [T, string])[];
    disabled?: boolean;
  } = $props();

  const shown = $derived(options.find(([v]) => v === value)?.[1] ?? "");

  function pick(event: Event) {
    const chosen = options[(event.currentTarget as HTMLSelectElement).selectedIndex];
    if (chosen) value = chosen[0];
  }
</script>

<label class={["pick", { disabled }]}>
  <span class="pick-label">{label}</span>
  <span class="pick-value">{shown}<Icon name="down" size={16} /></span>
  <select aria-label={label} {disabled} onchange={pick}>
    {#each options as [v, text] (v)}
      <option value={String(v)} selected={v === value}>{text}</option>
    {/each}
  </select>
</label>

<style>
  .pick {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    min-height: 54px;
    padding: 0 18px;
    border-radius: 18px;
    background: var(--panel);
    border: 1px solid var(--hair);
  }
  .pick:active {
    background: var(--panel-2);
  }
  .pick.disabled {
    opacity: 0.5;
  }
  .pick-label {
    flex: none;
    font-size: 15px;
    color: #d4d4d8;
  }
  .pick-value {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 16px;
    font-weight: 500;
  }
  .pick-value :global(svg) {
    color: #a1a1aa;
  }
  select {
    position: absolute;
    inset: 0;
    width: 100%;
    opacity: 0;
  }
</style>
