<script lang="ts">
  /** Under the two-step code: signing in with a security key instead, when
   *  the account has one (spec section 4.9). */
  import { onDestroy } from "svelte";
  import Icon from "./Icon.svelte";
  import { errorMessage, isAppError, securityKeyCancel, signInHasKey, signInKey } from "../api";

  let {
    disabled,
    onanswer,
    onerror,
  }: {
    disabled: boolean;
    /** The key's answer, to give in place of the code. */
    onanswer: (answer: string) => void;
    onerror: (text: string) => void;
  } = $props();

  let has = $state(false);
  let waiting = $state(false);
  let asksPin = $state(false);
  let pin = $state("");

  signInHasKey()
    .then((h) => (has = h))
    .catch(() => {});

  onDestroy(() => {
    if (waiting) securityKeyCancel().catch(() => {});
  });

  async function use() {
    if (waiting || disabled || (asksPin && !pin)) return;
    waiting = true;
    onerror("");
    const typed = pin || undefined;
    pin = "";
    try {
      const answer = await signInKey(typed);
      asksPin = false;
      onanswer(answer);
    } catch (e) {
      if (isAppError(e) && e.code === "key_pin_needed") asksPin = true;
      else if (waiting) onerror(errorMessage(e));
    } finally {
      waiting = false;
    }
  }

  function stop() {
    waiting = false;
    securityKeyCancel().catch(() => {});
  }
</script>

{#if has}
  <div class="key">
    {#if waiting}
      <p class="small" role="status">Plug in your security key and touch it when it blinks.</p>
      <button type="button" class="btn ghost sm" onclick={stop}>Stop</button>
    {:else}
      {#if asksPin}
        <div class="field">
          <!-- svelte-ignore a11y_autofocus -->
          <input
            type="password"
            aria-label="Your security key's PIN"
            placeholder="Your security key's PIN"
            autocomplete="off"
            autofocus
            bind:value={pin}
            {disabled}
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                use();
              }
            }}
          />
        </div>
      {/if}
      <button type="button" class="btn ghost" {disabled} onclick={use}>
        <Icon name="key" size={16} />{asksPin ? "Continue" : "Use a security key"}
      </button>
    {/if}
  </div>
{/if}

<style>
  .key {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    margin-top: 16px;
  }
  .key p {
    margin: 0;
  }
  .field {
    width: 100%;
  }
  input::placeholder {
    color: var(--dim);
  }
</style>
