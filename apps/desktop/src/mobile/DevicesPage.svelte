<script lang="ts">
  /** Settings › Signed-in devices: where the account is signed in. */
  import Icon from "./Icon.svelte";
  import Page from "./Page.svelte";
  import {
    deviceApp,
    deviceLastUsed,
    deviceName,
    errorMessage,
    listDevices,
    signOutDevice,
    signOutOtherDevices,
    type Device,
  } from "../lib/api";

  let { onnotice }: { onnotice: (text: string) => void } = $props();

  let devices = $state<Device[] | null>(null);
  let busy = $state(false);
  let error = $state("");
  /** The device whose "Sign out" was tapped once, or "others". */
  let confirming = $state<string | null>(null);

  async function load() {
    try {
      devices = await listDevices();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  load();

  const others = $derived(devices?.filter((d) => !d.current) ?? []);
  const day = (ms: number) =>
    new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });

  async function signOut(id: string) {
    if (busy) return;
    if (confirming !== id) {
      confirming = id;
      return;
    }
    busy = true;
    error = "";
    try {
      if (id === "others") {
        const n = await signOutOtherDevices();
        onnotice(n === 1 ? "Signed out 1 other device." : `Signed out ${n} other devices.`);
      } else {
        await signOutDevice(id);
        onnotice("Signed out. It needs your master password to open again.");
      }
      confirming = null;
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Page title="Signed-in devices" backLabel="Settings">
  <p class="m-lede">
    Where your account is signed in. Sign out anything you don't recognise, then change your master
    password.
  </p>

  {#if error}<p class="m-error" role="alert">{error}</p>{/if}

  {#if devices}
    <ul class="dv-list">
      {#each devices as d (d.id)}
        <li class="dv-row">
          <span class="dv-icon" class:here={d.current}><Icon name={d.read_only ? "users" : "shield"} size={20} /></span>
          <span class="dv-text">
            <span class="dv-name">{deviceName(d)}</span>
            <span class="dv-sub">
              {d.current ? "This phone · active now" : deviceLastUsed(d.last_used_ms)}
            </span>
            <span class="dv-sub">
              {#if !d.read_only && deviceApp(d)}{deviceApp(d)} · {/if}signed in {day(d.signed_in_ms)}
            </span>
          </span>
          {#if !d.current}
            <button
              type="button"
              class="dv-out"
              class:sure={confirming === d.id}
              disabled={busy}
              onclick={() => signOut(d.id)}
              onblur={() => confirming === d.id && (confirming = null)}
            >
              {confirming === d.id ? "Tap again" : "Sign out"}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if others.length > 1}
      <button
        type="button"
        class="dv-all"
        disabled={busy}
        onclick={() => signOut("others")}
        onblur={() => confirming === "others" && (confirming = null)}
      >
        {confirming === "others" ? `Tap again to sign out all ${others.length}` : "Sign out all other devices"}
      </button>
    {:else if others.length === 0}
      <div class="m-note"><Icon name="info" size={22} /><span>Only this phone is signed in.</span></div>
    {/if}
  {:else if !error}
    <p class="m-small">Checking…</p>
  {/if}
</Page>

<style>
  .dv-list {
    list-style: none;
    margin: 0;
    padding: 0 16px;
    border-radius: 20px;
    background: #151517;
    border: 1px solid #1f1f22;
  }
  .dv-row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 72px;
    padding: 12px 0;
  }
  .dv-row + .dv-row {
    border-top: 1px solid #1f1f22;
  }
  .dv-icon {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 20px;
    background: #1c1c1f;
    display: grid;
    place-items: center;
    color: #a1a1aa;
  }
  .dv-icon.here {
    color: #ff6a1a;
    background: rgba(255, 106, 26, 0.12);
  }
  .dv-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dv-name {
    font-size: 16px;
    font-weight: 500;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .dv-sub {
    font-size: 13px;
    color: #a1a1aa;
  }
  .dv-out {
    flex: none;
    min-height: 40px;
    padding: 0 14px;
    border-radius: 20px;
    border: 1px solid #2a2a2e;
    background: none;
    color: #d4d4d8;
    font: 500 14px "DM Sans Variable", sans-serif;
  }
  .dv-out.sure {
    color: #fca5a5;
    border-color: #6b2a2a;
  }
  .dv-all {
    min-height: 50px;
    flex: none;
    border-radius: 25px;
    border: 1px solid #2a2a2e;
    background: none;
    color: #fca5a5;
    font: 500 15px "DM Sans Variable", sans-serif;
  }
</style>
