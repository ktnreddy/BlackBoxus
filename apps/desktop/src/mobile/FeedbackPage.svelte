<script lang="ts">
  /** Settings › Send feedback (spec section 12.6). Sent without the
   *  account's session, so it isn't linked to the account. */
  import Page from "./Page.svelte";
  import { errorMessage, sendFeedback } from "../lib/api";

  let { onnotice, ondone }: { onnotice: (text: string) => void; ondone: () => void } = $props();

  const KINDS = [
    { id: "problem", label: "Something's wrong" },
    { id: "idea", label: "An idea" },
    { id: "other", label: "Something else" },
  ] as const;
  const MAX = 4000;

  let kind = $state<(typeof KINDS)[number]["id"]>("problem");
  let message = $state("");
  let error = $state("");
  let busy = $state(false);
  const length = $derived([...message.trim()].length);

  async function send() {
    if (busy) return;
    error = "";
    busy = true;
    try {
      await sendFeedback(kind, message);
      onnotice("Thanks. Your feedback was sent.");
      ondone();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Page title="Send feedback" backLabel="Settings">
  <p class="m-lede">
    Tell us what's wrong or what you'd like. It's sent with only the app's version and platform, not
    your account. Never include a password, your Secret Key or anything from your vaults.
  </p>
  <div class="fb-kinds" role="group" aria-label="What it's about">
    {#each KINDS as k (k.id)}
      <button type="button" class="m-chip" aria-pressed={kind === k.id} onclick={() => (kind = k.id)}>{k.label}</button>
    {/each}
  </div>
  <label class="m-label" for="fb-text">Your feedback</label>
  <textarea
    id="fb-text"
    class="fb-text"
    rows="6"
    placeholder={kind === "problem" ? "What happened, and what did you expect?" : ""}
    bind:value={message}
    disabled={busy}
  ></textarea>
  <p class="m-small fb-count" class:over={length > MAX}>{length} / {MAX}</p>
  {#if error}<p class="m-error" role="alert">{error}</p>{/if}
  <button type="button" class="m-btn" disabled={busy || length === 0 || length > MAX} onclick={send}>
    {busy ? "Sending…" : "Send"}
  </button>
</Page>

<style>
  .fb-kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 4px 0 20px;
  }
  .fb-kinds .m-chip {
    padding: 0 16px;
  }
  .fb-text {
    width: 100%;
    min-height: 160px;
    padding: 14px 16px;
    border-radius: 16px;
    border: 1px solid #2a2a2e;
    background: #151517;
    color: #f4f4f5;
    font: 400 17px/1.45 "DM Sans Variable", sans-serif;
    resize: none;
    outline: none;
  }
  .fb-text:focus {
    border: 2px solid #ff6a1a;
  }
  .fb-count {
    text-align: right;
    margin: 6px 4px 16px;
  }
  .fb-count.over {
    color: #fca5a5;
  }
</style>
