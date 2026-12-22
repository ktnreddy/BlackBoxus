<script lang="ts">
  /** Settings: the account's recent sign-ins and failed attempts (spec
   *  section 4.10). Loaded only when opened. */
  import Icon from "../../components/Icon.svelte";
  import { errorMessage, signInHistory, type SignInEntry } from "../../api";

  let { offline }: { offline: boolean } = $props();

  let entries = $state<SignInEntry[] | null>(null);
  let open = $state(false);
  let error = $state("");

  const OUTCOMES: Record<SignInEntry["outcome"], string> = {
    signed_in: "Signed in",
    new_device: "Signed in on a new device",
    wrong_password: "Wrong password or Secret Key",
    wrong_code: "Wrong two-step code",
  };

  async function show() {
    open = true;
    error = "";
    try {
      entries = await signInHistory();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  const when = (ms: number) =>
    new Date(ms).toLocaleString(undefined, {
      day: "numeric",
      month: "short",
      hour: "numeric",
      minute: "2-digit",
    });
</script>

<div class="setting">
  <div class="text">
    <span class="name"><Icon name="history" size={18} />Sign-in history</span>
    <span class="small">
      {#if offline}
        Connect to the internet to see your sign-ins.
      {:else}
        The last 100 sign-ins and failed attempts of the last 90 days, from any device. No
        locations or IP addresses are kept.
      {/if}
    </span>
  </div>
  {#if open && entries}
    {#if entries.length === 0}
      <span class="small">Nothing yet.</span>
    {:else}
      <ul class="list">
        {#each entries as e, i (i)}
          <li>
            <span class={["what", { bad: e.outcome === "wrong_password" || e.outcome === "wrong_code" }]}>
              {OUTCOMES[e.outcome] ?? e.outcome}
            </span>
            <span class="small">{e.device || "Unknown app"} · {when(e.at_ms)}</span>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if open && !error}
    <span class="small">Loading…</span>
  {:else if !offline}
    <button type="button" class="btn ghost sm start" onclick={show}>Show sign-in history</button>
  {/if}
  {#if error}<p class="note" role="alert"><Icon name="alert" />{error}</p>{/if}
</div>

<style>
  .setting {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 0;
    border-top: 1px solid var(--hair);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 16px;
    font-weight: 500;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 280px;
    overflow-y: auto;
    border: 1px solid var(--hair);
    border-radius: 16px;
  }
  .list li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 14px;
  }
  .list li + li {
    border-top: 1px solid var(--hair);
  }
  .what {
    font-size: 14px;
    color: var(--text);
  }
  .what.bad {
    color: var(--accent-soft);
  }
  .start {
    align-self: flex-start;
  }
</style>
