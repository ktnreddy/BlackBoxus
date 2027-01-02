<script lang="ts">
  import AccountSelect from "../../components/AccountSelect.svelte";
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import NewPasswordFields from "../../components/NewPasswordFields.svelte";
  import PasswordField from "../../components/PasswordField.svelte";
  import DeleteAccountSetting from "./DeleteAccountSetting.svelte";
  import DevicesSetting from "./DevicesSetting.svelte";
  import EmailSetting from "./EmailSetting.svelte";
  import SignInHistorySetting from "./SignInHistorySetting.svelte";
  import TwoStepSetting from "./TwoStepSetting.svelte";
  import FeedbackSetting from "./FeedbackSetting.svelte";
  import LinksSetting from "./LinksSetting.svelte";
  import {
    browserStatus,
    changePassword,
    createRecoveryKey,
    forgetBrowser,
    getSettings,
    newSecretKey,
    setBrowserIntegration,
    type BrowserStatus,
    errorMessage,
    helloDisable,
    helloEnable,
    openSitePage,
    recoveryKeyStatus,
    removeRecoveryKey,
    setSettings,
    showEmergencyKit,
    addAccount,
    signOut,
    saveTo,
    setSaveTo,
    type AppStatus,
    type EmergencyKit,
    type SaveTo,
  } from "../../api";
  import { unlockWords } from "../../unlockWords";

  let {
    status,
    offline,
    autoLock,
    onautolock,
    onkit,
    onchange,
    onclose,
    onnotice,
  }: {
    status: AppStatus;
    offline: boolean;
    autoLock: number;
    onautolock: (minutes: number) => void;
    onkit: (kit: EmergencyKit) => void;
    onchange: (s: AppStatus, why?: string) => void;
    onclose: () => void;
    onnotice: (text: string) => void;
  } = $props();
  const w = $derived(unlockWords(status));

  const CHOICES = [1, 5, 10, 15, 30, 60].map((m) => [m, m === 60 ? "1 hour" : m === 1 ? "1 minute" : `${m} minutes`] as const);

  const CLIPBOARD = [15, 30, 60, 90, 120].map(
    (s) => [s, s < 60 ? `${s} seconds` : s === 60 ? "1 minute" : `${s / 60} minutes`] as const,
  );
  let clipboardSeconds = $state(30);
  getSettings().then(
    (s) => {
      clipboardSeconds = s.clipboard_seconds;
      quickSearch = s.quick_search ?? false;
    },
    () => {},
  );

  /** Where new logins and passkeys from the browser go, unless another
   *  vault is chosen. Nothing to set with a single vault of one's own. */
  let newTo = $state<SaveTo>({ vaults: [], chosen: null });
  saveTo().then(
    (to) => (newTo = to),
    () => {},
  );
  async function chooseNewTo(vault: string) {
    error = "";
    try {
      newTo = await setSaveTo(vault);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  /** Whether the quick search shortcut works from any app. */
  let quickSearch = $state(false);
  const quickKeys = $derived(status.platform === "macos" ? "Cmd+Shift+K" : "Ctrl+Shift+K");
  async function toggleQuickSearch(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    error = "";
    try {
      quickSearch = (await setSettings({ quick_search: box.checked })).quick_search ?? false;
    } catch (e) {
      error = errorMessage(e);
    }
    box.checked = quickSearch;
  }

  async function chooseClipboard(seconds: number) {
    error = "";
    try {
      clipboardSeconds = (await setSettings({ clipboard_seconds: seconds })).clipboard_seconds;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  let busy = $state(false);
  let error = $state("");
  let askingPassword = $state(false);
  /** What the Emergency Kit's master password opens: the kit, or a new
   *  Secret Key. */
  let kitAction = $state<"show" | "new">("show");
  let password = $state("");
  let confirmSignOut = $state(false);

  let browser = $state<BrowserStatus | null>(null);
  browserStatus().then(
    (b) => (browser = b),
    () => {},
  );

  async function toggleBrowser() {
    if (!browser) return;
    busy = true;
    error = "";
    try {
      browser = await setBrowserIntegration(!browser.enabled);
      onnotice(browser.enabled ? "Browser extension turned on." : "Browser extension turned off.");
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function removeBrowser(id: string) {
    error = "";
    try {
      browser = await forgetBrowser(id);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  /** Whether the account has a recovery key; null until known or offline. */
  let hasRecovery = $state<boolean | null>(null);
  /** Which recovery change is waiting for the master password. */
  let recoveryAction = $state<"create" | "remove" | null>(null);
  let recoveryPassword = $state("");

  $effect(() => {
    if (offline) return;
    recoveryKeyStatus().then(
      (set) => (hasRecovery = set),
      () => (hasRecovery = null),
    );
  });

  async function changeRecovery(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !recoveryPassword || !recoveryAction) return;
    busy = true;
    error = "";
    const typed = recoveryPassword;
    recoveryPassword = "";
    try {
      if (recoveryAction === "create") {
        onkit(await createRecoveryKey(typed));
      } else {
        await removeRecoveryKey(typed);
        hasRecovery = false;
        recoveryAction = null;
        onnotice("Recovery key removed.");
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  let changing = $state(false);
  let currentPassword = $state("");
  let newPassword = $state("");
  let newConfirm = $state("");
  let newOk = $state(false);

  async function submitPasswordChange(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !currentPassword || !newOk) return;
    busy = true;
    error = "";
    const current = currentPassword;
    const next = newPassword;
    const again = newConfirm;
    currentPassword = "";
    try {
      await changePassword(current, next, again);
      newPassword = "";
      newConfirm = "";
      changing = false;
      onnotice("Master password changed. Your other devices need the new one to sign in.");
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function cancelPasswordChange() {
    changing = false;
    currentPassword = "";
    newPassword = "";
    newConfirm = "";
  }

  async function toggleHello() {
    busy = true;
    error = "";
    try {
      const next = status.hello.enabled ? await helloDisable() : await helloEnable();
      onchange(next);
      onnotice(`${w.name} unlock is ${next.hello.enabled ? "on" : "off"}.`);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function chooseAutoLock(minutes: number) {
    error = "";
    try {
      const saved = await setSettings({ auto_lock_minutes: minutes });
      onautolock(saved.auto_lock_minutes);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function openKit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !password) return;
    busy = true;
    error = "";
    const typed = password;
    password = "";
    try {
      if (kitAction === "new") {
        onkit(await newSecretKey(typed));
        onnotice("New Secret Key made. Your other devices are signed out and need it to sign in.");
      } else {
        onkit(await showEmergencyKit(typed));
      }
      askingPassword = false;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function doSignOut() {
    if (!confirmSignOut) {
      confirmSignOut = true;
      return;
    }
    busy = true;
    error = "";
    try {
      onchange(await signOut());
    } catch (e) {
      error = errorMessage(e);
      busy = false;
    }
  }

  async function doAddAccount() {
    busy = true;
    error = "";
    try {
      onchange(await addAccount());
    } catch (e) {
      error = errorMessage(e);
      busy = false;
    }
  }

  type Section = "unlocking" | "browser" | "signin" | "account" | "links" | "about";
  const SECTIONS: { id: Section; label: string; icon: IconName }[] = [
    { id: "unlocking", label: "Unlocking", icon: "lock" },
    { id: "browser", label: "Browser extension", icon: "globe" },
    { id: "signin", label: "Sign-in & devices", icon: "users" },
    { id: "account", label: "Account", icon: "key" },
    { id: "links", label: "Shared links", icon: "link" },
    { id: "about", label: "About", icon: "message" },
  ];
  let section = $state<Section>("unlocking");
  let pane = $state<HTMLElement | null>(null);

  function choose(next: Section) {
    if (next === section) return;
    section = next;
    error = "";
    confirmSignOut = false;
    pane?.scrollTo({ top: 0 });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop" role="presentation">
  <div class="card accent dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title">
    <nav class="menu" aria-label="Settings sections">
      <h1 id="settings-title" class="title">Settings</h1>
      <p class="who small">{status.account?.email ?? ""}</p>
      {#each SECTIONS as s (s.id)}
        <button
          type="button"
          class={["entry", { on: section === s.id }]}
          aria-current={section === s.id ? "page" : undefined}
          onclick={() => choose(s.id)}
        >
          <Icon name={s.icon} size={17} />{s.label}
        </button>
      {/each}
    </nav>

    <section class="pane" bind:this={pane} aria-label={SECTIONS.find((s) => s.id === section)?.label}>
    <div class="top">
      <h2 class="heading">{SECTIONS.find((s) => s.id === section)?.label}</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onclose}>
        <Icon name="x" />
      </button>
    </div>

    {#if section === "unlocking"}

    <!-- Windows Hello, or Touch ID on a Mac. Phones show their own settings;
         Linux has no such unlock yet. -->
    {#if status.platform === "windows" || status.hello.available || status.hello.setup_needed || status.hello.enabled}
    <div class="setting">
      <div class="text">
        <span class="name"><Icon name="hello" size={18} />Unlock with {w.name}</span>
        <span class="small">
          {#if status.hello.available}
            Use {w.yours} instead of typing your master password. You'll still enter the master
            password every 14 days. The key stays in this {w.device}'s security chip and never
            leaves it.
          {:else if status.platform === "macos" && !status.hello.setup_needed}
            Touch ID needs the signed BlackBoxus app from the website, on a Mac with Touch ID.
          {:else}
            {w.name} isn't set up on this {w.device}. Turn it on in {w.where}.
          {/if}
        </span>
      </div>
      <label class="switch">
        <span class="visually-hidden">Unlock with {w.name}</span>
        <input
          type="checkbox"
          role="switch"
          checked={status.hello.enabled}
          disabled={busy || offline || (!status.hello.available && !status.hello.enabled)}
          onchange={toggleHello}
        />
      </label>
    </div>
    {/if}

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="lock" size={18} />Lock after</span>
        <span class="small">Your vaults lock when you haven't used BlackBoxus for this long.</span>
      </div>
      <div class="pick">
        <Select id="lock-after" label="Lock after" value={autoLock} options={CHOICES} onchange={chooseAutoLock} />
      </div>
    </div>

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="copy" size={18} />Clear copied passwords</span>
        <span class="small">How long a copied password or code stays on the clipboard.</span>
      </div>
      <div class="pick">
        <Select id="clipboard-after" label="Clear copied passwords after" value={clipboardSeconds} options={CLIPBOARD} onchange={chooseClipboard} />
      </div>
    </div>

    {#if newTo.vaults.length > 1 || (newTo.vaults.length === 1 && !newTo.chosen)}
      <div class="setting">
        <div class="text">
          <span class="name"><Icon name="plus" size={18} />New items go to</span>
          <span class="small">Logins and passkeys saved from your browser. You can choose another vault each time.</span>
        </div>
        <div class="pick">
          <Select
            id="new-items-to"
            label="New items go to"
            value={newTo.chosen ?? ""}
            options={[...(newTo.chosen ? [] : [["", "Choose a vault"] as const]), ...newTo.vaults.map((v) => [v.id, v.name] as const)]}
            onchange={chooseNewTo}
          />
        </div>
      </div>
    {/if}

    <div class="setting">
      <div class="text">
        <span class="name"><Icon name="search" size={18} />Quick search from any app</span>
        <span class="small">
          {quickKeys} opens BlackBoxus ready to search all your vaults, whatever app you're in. In
          BlackBoxus itself, {status.platform === "macos" ? "Cmd+K" : "Ctrl+K"} always does.
        </span>
      </div>
      <label class="switch">
        <span class="visually-hidden">Quick search from any app</span>
        <input type="checkbox" role="switch" checked={quickSearch} onchange={toggleQuickSearch} />
      </label>
    </div>

    {:else if section === "account"}
    <EmailSetting {status} {offline} {onchange} {onnotice} />

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="key" size={18} />Master password</span>
        <span class="small">
          {#if offline}
            Connect to the internet to change your master password.
          {:else}
            Choose a new master password. Your vaults and Secret Key stay the same. Your other
            devices are signed out and need the new password to sign in again.
          {/if}
        </span>
      </div>
      {#if changing}
        <form class="stack" onsubmit={submitPasswordChange}>
          <PasswordField
            id="current-password"
            label="Current master password"
            bind:value={currentPassword}
            autocomplete="current-password"
            disabled={busy}
          />
          <NewPasswordFields
            email={status.account?.email ?? ""}
            label="New master password"
            bind:password={newPassword}
            bind:confirm={newConfirm}
            bind:ok={newOk}
            disabled={busy}
          />
          <div class="row">
            <button type="submit" class="btn ghost" disabled={busy || !currentPassword || !newOk}>
              {busy ? "Changing…" : "Change password"}
            </button>
            <button type="button" class="btn ghost" disabled={busy} onclick={cancelPasswordChange}>
              Cancel
            </button>
          </div>
        </form>
      {:else if !offline}
        <button type="button" class="btn ghost sm start" onclick={() => (changing = true)}>
          Change master password
        </button>
      {/if}
    </div>

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="key" size={18} />Emergency Kit</span>
        <span class="small">
          {#if askingPassword && kitAction === "new"}
            A new Secret Key replaces the old one, which then stops working. Your other devices are
            signed out and need the new kit to sign in again. Your vaults stay as they are.
          {:else}
            See your Secret Key again, to print a new kit, or make a new Secret Key if someone may
            have seen yours. Enter your master password first.
          {/if}
        </span>
      </div>
      {#if askingPassword}
        <form class="kit-form" onsubmit={openKit}>
          <PasswordField id="kit-password" label="Master password" bind:value={password} disabled={busy} />
          <button type="submit" class="btn ghost" disabled={busy || !password}>
            {#if busy}Checking…{:else if kitAction === "new"}Make new Secret Key{:else}Show kit{/if}
          </button>
          <button type="button" class="btn ghost" disabled={busy} onclick={() => ((askingPassword = false), (password = ""))}>
            Cancel
          </button>
        </form>
      {:else}
        <div class="row">
          <button type="button" class="btn ghost sm" onclick={() => ((kitAction = "show"), (askingPassword = true))}>
            Show Emergency Kit
          </button>
          {#if !offline}
            <button type="button" class="btn ghost sm" onclick={() => ((kitAction = "new"), (askingPassword = true))}>
              New Secret Key
            </button>
          {/if}
        </div>
      {/if}
    </div>


    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="shield" size={18} />Recovery key</span>
        <span class="small">
          {#if offline}
            Connect to the internet to manage your recovery key.
          {:else if hasRecovery === null}
            Checking…
          {:else if hasRecovery}
            You have a recovery key. If you forget your master password, it lets you choose a new
            one. Make a new key if you think someone else has seen yours.
          {:else}
            You don't have a recovery key. Without one, a forgotten master password means your
            vaults are lost for good. Anyone with the key and your email address can open your
            account, so keep it offline with your Emergency Kit.
          {/if}
        </span>
      </div>
      {#if recoveryAction}
        <form class="kit-form" onsubmit={changeRecovery}>
          <PasswordField
            id="recovery-password"
            label="Master password"
            bind:value={recoveryPassword}
            disabled={busy}
          />
          <button
            type="submit"
            class={["btn", { ghost: recoveryAction === "create", danger: recoveryAction === "remove" }]}
            disabled={busy || !recoveryPassword}
          >
            {#if busy}Checking…{:else if recoveryAction === "create"}Make key{:else}Remove key{/if}
          </button>
        </form>
      {:else if !offline && hasRecovery !== null}
        <div class="row">
          <button type="button" class="btn ghost sm" onclick={() => (recoveryAction = "create")}>
            {hasRecovery ? "Make a new recovery key" : "Make a recovery key"}
          </button>
          {#if hasRecovery}
            <button type="button" class="btn ghost sm" onclick={() => (recoveryAction = "remove")}>
              Remove
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="users" size={18} />Accounts on this computer</span>
        <span class="small">
          Up to 5. Switching locks the one in use, and only the one in use fills in your browser.
        </span>
      </div>
      {#if status.accounts.length > 1}
        <AccountSelect id="accounts" label="Account in use" {status} onchange={(s) => onchange(s)} onerror={(t) => (error = t)} />
      {/if}
      {#if status.accounts.length < 5}
        <button type="button" class="btn ghost sm start" disabled={busy} onclick={doAddAccount}>Add another account</button>
      {/if}
    </div>

    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="arrowLeft" size={18} />Sign out of this device</span>
        <span class="small">
          Removes your account, Secret Key and vault copies from this device. Your vaults stay safe
          on the server; sign in again with your Emergency Kit.
        </span>
      </div>
      <button
        type="button"
        class={["btn sm start", { ghost: !confirmSignOut, danger: confirmSignOut }]}
        disabled={busy}
        onclick={doSignOut}
      >
        {confirmSignOut ? "Sign out and remove everything here?" : "Sign out"}
      </button>
    </div>

    <DeleteAccountSetting {offline} ondeleted={(s, why) => onchange(s, why)} />

    {:else if section === "browser"}
    <div class="setting">
      <div class="text">
        <span class="name"><Icon name="globe" size={18} />Browser extension</span>
        <span class="small">
          Lets the BlackBoxus extension in Chrome, Edge, Brave or Firefox fill logins on this device. It
          asks this app for one login at a time, only when you click fill, and only while your
          vaults are unlocked. Turning it off disconnects every browser.
        </span>
        {#if browser?.enabled && browser.pairings.length > 0}
          <ul class="browsers">
            {#each browser.pairings as p (p.id)}
              <li>
                <span>{p.browser}</span>
                <span class="small"
                  >since {new Date(p.created_ms).toLocaleDateString(undefined, {
                    day: "numeric",
                    month: "short",
                    year: "numeric",
                  })}</span
                >
                <button type="button" class="btn ghost sm" onclick={() => removeBrowser(p.id)}>
                  Remove
                </button>
              </li>
            {/each}
          </ul>
        {:else if browser?.enabled}
          <span class="small">No browsers yet. Click the BlackBoxus button in your browser to pair.</span>
        {/if}
      </div>
      <label class="switch">
        <span class="visually-hidden">Browser extension</span>
        <input
          type="checkbox"
          role="switch"
          checked={browser?.enabled ?? false}
          disabled={busy || browser === null}
          onchange={toggleBrowser}
        />
      </label>
    </div>

    {:else if section === "signin"}
    <TwoStepSetting {offline} {onnotice} />

    <DevicesSetting {offline} {onnotice} />

    <SignInHistorySetting {offline} />

    {:else if section === "links"}
    <LinksSetting {offline} {onnotice} />

    {:else}
    <div class="setting column">
      <div class="text">
        <span class="name"><Icon name="shield" size={18} />BlackBoxus {status.version}</span>
        <span class="small">
          Your vaults are encrypted on this device before anything is sent. The server never sees
          your master password, your Secret Key or what's in your vaults.
        </span>
      </div>
      <div class="row">
        <button type="button" class="btn ghost sm" onclick={() => openSitePage("whats-new").catch(() => {})}>What's new</button>
        <button type="button" class="btn ghost sm" onclick={() => openSitePage("privacy").catch(() => {})}>Privacy</button>
        <button type="button" class="btn ghost sm" onclick={() => openSitePage("source").catch(() => {})}>Source code</button>
      </div>
    </div>

    <FeedbackSetting {offline} {onnotice} />
    {/if}

    {#if error}
      <p class="note" role="alert"><Icon name="alert" />{error}</p>
    {/if}

    </section>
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
    width: min(880px, calc(100vw - 48px));
    height: min(700px, calc(100vh - 48px));
    padding: 0;
    display: grid;
    grid-template-columns: 220px 1fr;
    overflow: hidden;
    box-shadow: 0 50px 120px -40px rgba(0, 0, 0, 0.9);
  }
  .menu {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 28px 14px;
    border-right: 1px solid var(--hair);
    overflow-y: auto;
  }
  .title {
    margin: 0 12px;
    font-size: 26px;
    font-weight: 300;
    letter-spacing: -0.02em;
  }
  .who {
    margin: 4px 12px 18px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: 0;
    border-radius: 12px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 15px;
    text-align: left;
    cursor: pointer;
  }
  .entry:hover {
    color: var(--text);
    background: rgba(255, 255, 255, 0.04);
  }
  .entry.on {
    color: var(--text);
    background: rgba(255, 255, 255, 0.07);
  }
  .entry.on :global(svg) {
    color: var(--accent);
  }
  .pane {
    overflow-y: auto;
    padding: 24px 34px 28px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 6px;
  }
  .heading {
    margin: 0;
    font-size: 20px;
    font-weight: 500;
  }
  .top + .setting,
  .top + :global(.setting) {
    border-top: 0;
  }
  .setting {
    display: flex;
    gap: 20px;
    align-items: flex-start;
    justify-content: space-between;
    padding: 16px 0;
    border-top: 1px solid var(--hair);
  }
  .setting.column {
    flex-direction: column;
    gap: 12px;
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
  .start {
    align-self: flex-start;
  }
  .kit-form {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    width: 100%;
  }
  .kit-form > :global(div) {
    flex: 1;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: 100%;
  }
  .pick {
    width: 200px;
  }
  .switch input {
    appearance: none;
    width: 40px;
    height: 24px;
    border-radius: 999px;
    background: var(--line);
    position: relative;
    margin: 2px 0 0;
    cursor: pointer;
    flex: none;
  }
  .switch input::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--muted);
    transition: left 0.12s;
  }
  .switch input:checked {
    background: var(--accent);
  }
  .switch input:checked::after {
    left: 19px;
    background: var(--accent-ink);
  }
  .switch input:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .browsers {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .browsers li {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 14px;
  }
  .browsers li button {
    margin-left: auto;
  }
  .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
</style>
