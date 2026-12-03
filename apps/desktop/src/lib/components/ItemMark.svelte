<script lang="ts">
  // An item's tile: its site's logo when there is one, otherwise the
  // first letter of its title.
  import { siteLogo, type SiteLogo } from "../siteLogos";

  let {
    title,
    logo = null,
    size = 36,
  }: { title: string; logo?: string | null; size?: number } = $props();

  let drawn: SiteLogo | null = $state(null);

  $effect(() => {
    drawn = null;
    const name = logo;
    if (!name) return;
    let current = true;
    siteLogo(name).then((l) => {
      if (current) drawn = l;
    });
    return () => {
      current = false;
    };
  });
</script>

<span
  class="mark"
  class:logo={drawn !== null}
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{Math.round(size / 3)}px"
  style:font-size="{Math.round(size * 0.42)}px"
  style:background={drawn?.tile ?? null}
  aria-hidden="true"
>
  {#if drawn}
    <svg viewBox="0 0 24 24" width={Math.round(size * 0.52)} height={Math.round(size * 0.52)}>
      <path d={drawn.path} fill={drawn.ink} />
    </svg>
  {:else}
    {title.slice(0, 1).toUpperCase()}
  {/if}
</span>

<style>
  .mark {
    background: var(--panel-2);
    border: 1px solid var(--line);
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 500;
    flex: none;
  }
  .mark.logo {
    border-color: transparent;
  }
  svg {
    display: block;
  }
</style>
