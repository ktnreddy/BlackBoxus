<script lang="ts">
  /** Settings: send feedback (spec section 12.6). It goes without the
   *  account's session, so it isn't linked to the account. */
  import Icon from "../../components/Icon.svelte";
  import { errorMessage, sendFeedback } from "../../api";

  let { offline, onnotice }: { offline: boolean; onnotice: (text: string) => void } = $props();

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
    error = "";
    busy = true;
    try {
      await sendFeedback(kind, message);
      message = "";
      onnotice("Thanks. Your feedback was sent.");
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="setting">
  <div class="text">
    <span class="name"><Icon name="message" size={18} />Send feedback</span>
    <span class="small">
      Tell us what's wrong or what you'd like. It's sent with only the app's version and platform,
      not your account. Never include a password, your Secret Key or anything from your vaults.
    </span>
  </div>
  <div class="seg" role="group" aria-label="What it's about">
    {#each KINDS as k (k.id)}
      <button type="button" aria-pressed={kind === k.id} onclick={() => (kind = k.id)}>{k.label}</button>
    {/each}
  </div>
  <label class="visually-hidden" for="feedback-text">Your feedback</label>
  <textarea
    id="feedback-text"
    rows="4"
    maxlength={MAX + 200}
    placeholder={kind === "problem" ? "What happened, and what did you expect?" : "Your feedback"}
    bind:value={message}
    disabled={busy}
  ></textarea>
  {#if error}
    <p class="note" role="alert"><Icon name="alert" />{error}</p>
  {/if}
  <div class="row">
    <span class="small count" class:over={length > MAX}>{length} / {MAX}</span>
    <button
      type="button"
      class="btn sm"
      disabled={busy || offline || length === 0 || length > MAX}
      onclick={send}
    >
      {busy ? "Sending…" : "Send"}
    </button>
  </div>
  {#if offline}
    <span class="small">Feedback needs a connection to the server.</span>
  {/if}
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
  .seg {
    align-self: flex-start;
    display: inline-flex;
    padding: 4px;
    border-radius: 999px;
    background: #111113;
    border: 1px solid var(--line);
    gap: 2px;
    flex-wrap: wrap;
  }
  .seg button {
    height: 32px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }
  .seg button[aria-pressed="true"] {
    background: var(--text);
    color: #111113;
  }
  textarea {
    width: 100%;
    min-height: 104px;
    background: #111113;
    color: inherit;
    font: inherit;
    font-size: 15px;
    line-height: 1.5;
    border: 1px solid var(--line);
    border-radius: 18px;
    padding: 14px 20px;
    resize: vertical;
    outline: none;
  }
  textarea:focus {
    border-color: var(--accent);
  }
  textarea::placeholder {
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .count.over {
    color: var(--danger, #ff6b6b);
  }
</style>
