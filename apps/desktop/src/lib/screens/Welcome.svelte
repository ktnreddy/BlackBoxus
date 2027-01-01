<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import TopNav from "../components/TopNav.svelte";
  import { errorMessage, switchAccount, type AppStatus } from "../api";

  let {
    status,
    onsignup,
    onsignin,
    onback,
    notice = "",
  }: {
    status: AppStatus;
    onsignup: () => void;
    onsignin: () => void;
    /** Went back to an account already on this computer. */
    onback: (status: AppStatus) => void;
    notice?: string;
  } = $props();

  let error = $state("");

  async function back() {
    const first = status.accounts[0];
    if (!first) return;
    try {
      onback(await switchAccount(first.id));
    } catch (e) {
      error = errorMessage(e);
    }
  }
</script>

<TopNav>
  <span class="small server"><Icon name="globe" size={16} />{status.server}</span>
</TopNav>

<main class="glow page">
  <section class="stack hero">
    <h1 class="display">Only you can<br />open <span class="hi">your vaults.</span></h1>
    <p class="lede">
      Everything is encrypted on this device before it is synced. Nobody else can read it, not
      even us.
    </p>
    {#if notice}
      <p class="note" role="status"><Icon name="alert" />{notice}</p>
    {/if}
    <div class="row">
      <button type="button" class="btn primary" onclick={onsignup}>Create an account</button>
      <button type="button" class="btn ghost" onclick={onsignin}>
        <Icon name="key" />I already have an account
      </button>
    </div>
    {#if status.accounts[0]}
      <button type="button" class="link back" onclick={back}>Back to {status.accounts[0].email}</button>
    {/if}
    {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
  </section>
</main>

<style>
  .back {
    align-self: flex-start;
  }
  .hero {
    max-width: 640px;
  }
</style>
