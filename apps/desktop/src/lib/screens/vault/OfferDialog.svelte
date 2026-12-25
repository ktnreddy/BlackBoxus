<!-- A vault someone shares with this account, to accept or decline. Until
     it's accepted it isn't in the list, isn't searched and never fills
     anything (spec section 7.5). -->
<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import {
    acceptOffer,
    compareSafetyNumber,
    declineOffer,
    errorMessage,
    type VaultOffer,
    type VaultSummary,
  } from "../../api";

  let {
    offer,
    onaccepted,
    ondeclined,
    onclose,
  }: {
    offer: VaultOffer;
    onaccepted: (vaults: VaultSummary[]) => void;
    ondeclined: () => void;
    onclose: () => void;
  } = $props();

  const COULD: Record<string, string> = {
    owner: "See, change and share everything",
    editor: "See and change everything",
    viewer: "See everything, change nothing",
  };
  let sure = $state(false);
  let busy = $state(false);
  let error = $state("");
  /** The safety number with whoever shared it, once asked for. */
  let number = $state<string[] | null>(null);

  async function run(task: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await task();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  const check = () => run(async () => void (number = (await compareSafetyNumber(offer.from)).safety_number));
  const accept = () => run(async () => onaccepted(await acceptOffer(offer.vault)));
  const decline = () =>
    run(async () => {
      await declineOffer(offer.vault);
      ondeclined();
    });

  const count = (n: number, one: string, many = `${one}s`) => (n === 1 ? `1 ${one}` : `${n} ${many}`);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

<div class="backdrop" role="presentation">
  <div class="card accent dialog" role="dialog" aria-modal="true" aria-labelledby="offer-title">
    <div class="top">
      <h1 id="offer-title" class="title">{offer.name}</h1>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onclose} disabled={busy}>
        <Icon name="x" />
      </button>
    </div>
    <p class="small lead">Someone wants to share this vault with you.</p>

    <dl class="facts">
      <dt>Sharing ID</dt>
      <dd class="mono selectable">{offer.from}</dd>
      <dt>You can</dt>
      <dd>{COULD[offer.role] ?? offer.role}</dd>
      <dt>In it now</dt>
      <dd>{count(offer.items, "item")}, {count(offer.people, "other person", "other people")}</dd>
    </dl>

    {#if number}
      <div class="check">
        <div class="number mono" aria-label="Safety number">
          {#each number as group, i (i)}<span>{group}</span>{/each}
        </div>
        <p class="small">
          Call them and compare this safety number. They see the same one for you in the vault's
          members.
        </p>
      </div>
    {:else}
      <button type="button" class="btn ghost sm start" disabled={busy} onclick={check}>
        <Icon name="shield" size={15} />Check it's really them
      </button>
    {/if}

    <p class="small">
      Accept only if you were expecting it. They chose the name, and everyone in the vault sees what
      you save there.
    </p>
    {#if error}
      <p class="note" role="alert"><Icon name="alert" />{error}</p>
    {/if}
    <div class="row">
      <button type="button" class={["btn", "ghost", { sure }]} disabled={busy} onclick={() => (sure ? decline() : (sure = true))}>
        {sure ? "Decline for sure" : "Decline"}
      </button>
      <button type="button" class="btn primary" disabled={busy} onclick={accept}>Accept</button>
    </div>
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
    width: min(520px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    padding: 28px 34px;
    display: flex;
    flex-direction: column;
    gap: 18px;
    box-shadow: 0 50px 120px -40px rgba(0, 0, 0, 0.9);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .title {
    margin: 0;
    font-size: 28px;
    font-weight: 300;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
  }
  .small {
    margin: 0;
  }
  .lead {
    margin-top: -12px;
  }
  .facts {
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 12px 24px;
    padding: 16px 18px;
    border: 1px solid var(--hair);
    border-radius: 12px;
    font-size: 15px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .start {
    align-self: flex-start;
  }
  .check {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .number {
    display: grid;
    grid-template-columns: repeat(6, auto);
    justify-content: start;
    gap: 6px 16px;
    font-size: 17px;
  }
  .row {
    display: flex;
    gap: 12px;
    justify-content: flex-end;
  }
  .sure {
    color: #ff8a8a;
  }
</style>
