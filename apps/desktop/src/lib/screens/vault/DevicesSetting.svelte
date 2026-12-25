<script lang="ts">
  /** Settings: the devices signed in to the account, and signing them out. */
  import Icon from "../../components/Icon.svelte";
  import {
    deviceApp,
    deviceLastUsed,
    deviceName,
    errorMessage,
    listDevices,
    lockOtherDevices,
    signOutDevice,
    signOutOtherDevices,
    type Device,
  } from "../../api";

  let { offline, onnotice }: { offline: boolean; onnotice: (text: string) => void } = $props();

  let devices = $state<Device[] | null>(null);
  let error = $state("");
  let busy = $state(false);
  /** The device whose "Sign out" was pressed once, or "others". */
  let confirming = $state<string | null>(null);

  async function load() {
    error = "";
    try {
      devices = await listDevices();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  $effect(() => {
    if (!offline) load();
  });

  const others = $derived(devices?.filter((d) => !d.current) ?? []);

  async function lockOthers() {
    busy = true;
    error = "";
    try {
      await lockOtherDevices();
      onnotice("Your other devices are locking. One that's offline locks once it's back online.");
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function signOut(id: string) {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    busy = true;
    try {
      if (id === "others") {
        const n = await signOutOtherDevices();
        onnotice(n === 1 ? "Signed out 1 other device." : `Signed out ${n} other devices.`);
      } else {
        await signOutDevice(id);
        onnotice("Signed out. That device needs your master password to open again.");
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

<div class="setting column">
  <div class="text">
    <span class="name"><Icon name="users" size={18} />Signed-in devices</span>
    <span class="small">
      {#if offline}
        Connect to the internet to see where you're signed in.
      {:else}
        Where your account is signed in. Sign out anything you don't recognise, then change your
        master password.
      {/if}
    </span>
  </div>
  {#if !offline && devices}
    <ul class="devices">
      {#each devices as d (d.id)}
        <li>
          <span class="dtext">
            <span class="dname">{deviceName(d)}{#if d.current}<span class="here">This device</span>{/if}</span>
            <span class="small">
              {#if !d.read_only && deviceApp(d)}{deviceApp(d)} · {/if}{d.current
                ? "Active now"
                : deviceLastUsed(d.last_used_ms)} · signed in
              {new Date(d.signed_in_ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}
            </span>
          </span>
          {#if !d.current}
            <button
              type="button"
              class={["btn sm", { ghost: confirming !== d.id, danger: confirming === d.id }]}
              disabled={busy}
              onclick={() => signOut(d.id)}
              onblur={() => confirming === d.id && (confirming = null)}
            >
              {confirming === d.id ? "Sign it out?" : "Sign out"}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if others.some((d) => !d.read_only)}
      <div class="all">
        <button type="button" class="btn ghost sm" disabled={busy} onclick={lockOthers}>
          <Icon name="lock" size={15} />Lock my other devices
        </button>
        <span class="small">They stay signed in. Handy if you left one open.</span>
      </div>
    {/if}
    {#if others.length > 1}
      <button
        type="button"
        class={["btn sm start", { ghost: confirming !== "others", danger: confirming === "others" }]}
        disabled={busy}
        onclick={() => signOut("others")}
        onblur={() => confirming === "others" && (confirming = null)}
      >
        {confirming === "others" ? `Sign out all ${others.length}?` : "Sign out all other devices"}
      </button>
    {/if}
  {:else if !offline && !error}
    <span class="small">Checking…</span>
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
  .devices {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--hair);
    border-radius: 16px;
  }
  .devices li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
  }
  .devices li + li {
    border-top: 1px solid var(--hair);
  }
  .dtext {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dname {
    font-size: 14px;
    color: var(--text);
  }
  .here {
    margin-left: 8px;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--panel-2);
    color: var(--accent-soft);
    font-size: 12px;
  }
  .all {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .start {
    align-self: flex-start;
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
</style>
