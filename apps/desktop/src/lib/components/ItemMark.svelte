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
  class:light={drawn?.tile === "light"}
  class:dark={drawn?.tile === "dark"}
  class:full={drawn?.tile === "full"}
  style:background={drawn?.tile === "full" ? (drawn.fill ?? "#fff") : undefined}
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{Math.round(size * 0.3)}px"
  style:font-size="{Math.round(size * 0.42)}px"
  aria-hidden="true"
>
  {#if drawn}
    <!-- A logo that is itself a square (Netflix's) fills the tile, like an
         app icon, rather than sitting small inside a white one. -->
    {#if drawn.tile === "full"}
      <img class="whole" src={drawn.src} alt="" />
    {:else}
      {@const side = Math.round(size * 0.62)}
      <img src={drawn.src} alt="" width={side} height={side} />
    {/if}
  {:else}
    {title.slice(0, 1).toUpperCase()}
  {/if}
</span>

<style>
  .mark {
    overflow: hidden;
    background: var(--panel-2);
    border: 1px solid var(--line);
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 500;
    flex: none;
  }
  .mark.light {
    background: #fff;
    border-color: transparent;
  }
  .mark.dark {
    background: #2a2a2e;
    border-color: transparent;
  }
  .mark.full {
    border: 0;
  }
  img {
    display: block;
  }
  img.whole {
    width: 100%;
    height: 100%;
  }
</style>
