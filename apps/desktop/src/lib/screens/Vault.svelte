<script lang="ts">
  import { onMount } from "svelte";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Logo from "../components/Logo.svelte";
  import ItemMark from "../components/ItemMark.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import {
    appStatus,
    dailyUpdateCheck,
    installUpdate,
    denyEmergency,
    emptyTrash,
    errorMessage,
    getItem,
    isAppError,
    listItems,
    localVaults,
    onBrowserSaved,
    onLockedAway,
    onServerHint,
    openSitePage,
    lock,
    pendingChanges,
    purgeOldTrash,
    markItems,
    moveItems,
    tagItems,
    rememberVault,
    startVault,
    syncVaults,
    signInNotices,
    signInNoticesSeen,
    signOutDevice,
    type SignInNotice,
    type AppStatus,
    type EmergencyKit,
    type GrantView,
    getSettings,
    type ItemAction,
    type ItemSummary,
    type ItemView,
    type VaultOffer,
    type VaultSummary,
  } from "../api";
  import ItemDetail from "./vault/ItemDetail.svelte";
  import QuickSearch from "./vault/QuickSearch.svelte";
  import OrganizeDialog from "./vault/OrganizeDialog.svelte";
  import GeneratorDialog from "./vault/GeneratorDialog.svelte";
  import ImportDialog from "./vault/ImportDialog.svelte";
  import ExportDialog from "./vault/ExportDialog.svelte";
  import ItemEditor from "./vault/ItemEditor.svelte";
  import SettingsDialog from "./vault/SettingsDialog.svelte";
  import ShareVault from "./vault/ShareVault.svelte";
  import VaultNameDialog from "./vault/VaultNameDialog.svelte";
  import OfferDialog from "./vault/OfferDialog.svelte";
  import DeleteVaultDialog from "./vault/DeleteVaultDialog.svelte";
  import TrustedContactsDialog from "./vault/TrustedContactsDialog.svelte";
  import EmergencyViewer from "./vault/EmergencyViewer.svelte";
  import ConflictDialog from "./vault/ConflictDialog.svelte";
  import HealthDialog from "./vault/HealthDialog.svelte";

  let {
    status,
    onchange,
    onkit,
    quickSearch = false,
    onquicksearched = () => {},
  }: {
    status: AppStatus;
    /** The quick search shortcut was pressed: show it. */
    quickSearch?: boolean;
    onquicksearched?: () => void;
    onchange: (s: AppStatus, why?: string) => void;
    onkit: (kit: EmergencyKit) => void;
  } = $props();

  /** Lock after this many minutes without keyboard or mouse input. */
  let autoLockMinutes = $state(10);
  getSettings().then(
    (s) => (autoLockMinutes = s.auto_lock_minutes),
    () => {},
  );

  let vaults = $state<VaultSummary[]>([]);
  let vaultId = $state<string | null>(null);
  let items = $state<ItemSummary[]>([]);
  let selected = $state<string | null>(null);
  let editing = $state<ItemView | "new" | null>(null);
  type Filter = "all" | "favorite" | "login" | "card" | "note" | "archive" | "trash" | `#${string}`;
  let filter = $state<Filter>("all");
  /** How the list is ordered: recently changed first, or by title. */
  let sortBy = $state<"recent" | "title">("recent");
  let confirmEmpty = $state(false);
  let query = $state("");
  let syncing = $state(true);
  let syncError = $state("");
  let syncedAt = $state<number | null>(null);
  /** Showing this device's copy because the server can't be reached. */
  let offline = $state(false);
  let notice = $state("");
  /** The key log lists keys for this account that it did not publish. */
  let unknownKeys = $state(false);
  let unchecked = $state(0);
  let offers = $state<VaultOffer[]>([]);
  let offerOpen = $state(false);
  /** The trusted contact has asked for access. */
  let emergencyRequest = $state<GrantView | null>(null);
  /** New devices that signed in to the account, newest first. */
  let newSignIns = $state<SignInNotice[]>([]);
  let signingOut = $state(false);

  async function signInWasMe() {
    const newest = newSignIns[0];
    newSignIns = [];
    if (newest) await signInNoticesSeen(newest.signed_in_ms).catch(() => {});
  }

  async function signOutNewDevice() {
    const newest = newSignIns[0];
    if (!newest || signingOut) return;
    signingOut = true;
    try {
      await signOutDevice(newest.id);
      await signInNoticesSeen(newest.signed_in_ms).catch(() => {});
      newSignIns = newSignIns.slice(1);
      showNotice("Signed out. Change your master password if that wasn't you.", 8000);
    } catch (e) {
      notice = errorMessage(e);
    } finally {
      signingOut = false;
    }
  }
  let trustedOpen = $state(false);
  /** Warnings closed with their X. They come back at the next sync if
   *  still true, and a new emergency request always shows. */
  let dismissed = $state<{ unknownKeys: boolean; request: number | null; syncError: boolean }>({
    unknownKeys: false,
    request: null,
    syncError: false,
  });
  /** Another account opened as its trusted contact. */
  let viewing = $state<{ owner: string; vaults: VaultSummary[] } | null>(null);
  let denying = $state(false);

  async function denyRequest() {
    if (!emergencyRequest || denying) return;
    denying = true;
    try {
      await denyEmergency(emergencyRequest.sharing_id);
      emergencyRequest = null;
      showNotice("Request denied.");
    } catch (e) {
      showNotice(errorMessage(e));
    } finally {
      denying = false;
    }
  }
  let sharing = $state(false);
  let generatorOpen = $state(false);
  let healthOpen = $state(false);
  let importOpen = $state(false);
  let exportOpen = $state(false);
  let settingsOpen = $state(false);
  /** Naming a vault: a new one, or renaming the one shown. */
  let naming = $state<"new" | "rename" | null>(null);
  /** Asking for the master password to delete the vault shown. */
  let deletingVault = $state(false);
  /** The ⋯ menu beside "Vaults" is open. */
  let vaultMenu = $state(false);

  function vaultAction(action: "new" | "share" | "rename" | "delete") {
    vaultMenu = false;
    chose();
    if (action === "new") naming = "new";
    else if (action === "rename") naming = "rename";
    else if (action === "delete") deletingVault = true;
    else {
      sharing = true;
      forward();
    }
  }

  /** Closes the ⋯ menu on a click outside it or Escape. */
  function closeMenus(event: Event) {
    if (!vaultMenu) return;
    if (event instanceof KeyboardEvent ? event.key === "Escape" : !(event.target as Element)?.closest?.(".menu-wrap"))
      vaultMenu = false;
  }
  let now = $state(Date.now());

  const found = $derived(vaults.find((v) => v.id === vaultId) ?? null);
  /** Offline, changes are kept on this computer and sent once back online. */
  const vault = $derived(found);
  /** Changes made offline, still to be sent. */
  let waiting = $state(0);
  /** Items changed both here and elsewhere, for the user to settle. */
  let conflicts = $state(0);
  let conflictsOpen = $state(false);

  async function refreshPending() {
    try {
      const p = await pendingChanges();
      waiting = p.waiting;
      conflicts = p.conflicts.length;
    } catch {
      // Only a hint; the next sync counts again.
    }
  }

  // A newer published version, checked at most once a day.
  let newer = $state<string | null>(null);
  /** Downloading and checking an update before it installs. */
  let updating = $state(false);
  $effect(() => {
    dailyUpdateCheck().then((v) => (newer = v));
  });

  // While offline, try again every 30 seconds and when the network comes
  // back, so waiting changes go out by themselves.
  $effect(() => {
    if (!offline) return;
    const retry = () => {
      if (!syncing && !editing) sync();
    };
    const timer = setInterval(retry, 30_000);
    window.addEventListener("online", retry);
    return () => {
      clearInterval(timer);
      window.removeEventListener("online", retry);
    };
  });
  const activeItems = $derived(items.filter((i) => i.trashed_ms === null && i.archived_ms === null));
  const archivedCount = $derived(
    items.filter((i) => i.trashed_ms === null && i.archived_ms !== null).length,
  );
  const trashedCount = $derived(items.filter((i) => i.trashed_ms !== null).length);
  /** Every tag in this vault's active items, A to Z. */
  const allTags = $derived(
    [...new Set(activeItems.flatMap((i) => i.tags))].sort((a, b) =>
      a.localeCompare(b, undefined, { sensitivity: "base" }),
    ),
  );

  function inFilter(i: ItemSummary, f: Filter): boolean {
    if (f === "trash") return i.trashed_ms !== null;
    if (i.trashed_ms !== null) return false;
    if (f === "archive") return i.archived_ms !== null;
    if (i.archived_ms !== null) return false;
    if (f === "all") return true;
    if (f === "favorite") return i.favorite;
    if (f.startsWith("#")) {
      const tag = f.slice(1).toLowerCase();
      return i.tags.some((t) => t.toLowerCase() === tag);
    }
    return i.type === f;
  }

  const shownItems = $derived.by(() => {
    const words = query.trim().toLowerCase();
    const shown = items.filter(
      (i) =>
        inFilter(i, filter) &&
        (words === "" ||
          `${i.title} ${i.subtitle} ${i.tags.join(" ")}`.toLowerCase().includes(words)),
    );
    shown.sort((a, b) => {
      // Favourites first in the full list.
      if (filter === "all" && a.favorite !== b.favorite) return a.favorite ? -1 : 1;
      return sortBy === "title"
        ? a.title.localeCompare(b.title, undefined, { sensitivity: "base" })
        : b.modified_ms - a.modified_ms;
    });
    return shown;
  });

  /** Other vaults' items, loaded once a search starts, for matches there. */
  let otherItems = $state<Record<string, ItemSummary[]>>({});
  let otherLoaded = $state("");

  $effect(() => {
    const searching = query.trim() !== "";
    const others = vaults.filter((v) => v.id !== vaultId);
    // The vaults and their item counts: a change means something to reload.
    const key = others.map((v) => `${v.id}:${v.items}`).join(",");
    if (!searching || others.length === 0 || key === otherLoaded) return;
    otherLoaded = key;
    Promise.all(others.map((v) => listItems(v.id).then((list) => [v.id, list] as const))).then(
      (pairs) => (otherItems = Object.fromEntries(pairs)),
      () => {},
    );
  });

  /** What a search finds in the other vaults, up to 20. */
  const elsewhere = $derived.by(() => {
    const words = query.trim().toLowerCase();
    if (words === "") return [];
    const found: { vault: VaultSummary; item: ItemSummary }[] = [];
    for (const v of vaults) {
      if (v.id === vaultId) continue;
      for (const i of otherItems[v.id] ?? []) {
        if (i.trashed_ms !== null || i.archived_ms !== null) continue;
        if (`${i.title} ${i.subtitle} ${i.tags.join(" ")}`.toLowerCase().includes(words)) {
          found.push({ vault: v, item: i });
        }
      }
    }
    return found.slice(0, 20);
  });

  function openElsewhere(vault: string, item: string) {
    chooseVault(vault);
    selected = item;
    forward();
  }

  // A tag filter goes back to all items once no item has that tag.
  $effect(() => {
    if (filter.startsWith("#") && !allTags.some((t) => `#${t}` === filter)) filter = "all";
  });

  async function refreshItems() {
    if (!vaultId) return;
    try {
      items = await listItems(vaultId);
    } catch (e) {
      notice = errorMessage(e);
    }
  }

  async function sync() {
    syncing = true;
    syncError = "";
    dismissed.syncError = false;
    try {
      const synced = await syncVaults();
      vaults = synced.vaults;
      offline = synced.offline;
      unknownKeys = synced.unknown_keys;
      unchecked = synced.unchecked;
      offers = synced.offers;
      dismissed.unknownKeys = false;
      emergencyRequest = synced.emergency_request;
      waiting = synced.waiting;
      conflicts = synced.conflicts;
      if (!vaults.some((v) => v.id === vaultId)) vaultId = startVault(vaults);
      syncedAt = Date.now();
      if (!offline) {
        signInNotices().then(
          (n) => (newSignIns = n),
          () => {},
        );
        // Items in the trash for over 30 days are deleted for good.
        try {
          if ((await purgeOldTrash()) > 0) await syncVaults();
        } catch {
          // Tried again after the next sync.
        }
      }
      await refreshItems();
    } catch (e) {
      if (isAppError(e) && e.code === "signed_out") {
        // The saved session expired: the master password is needed.
        onchange(
          await lock(),
          offline
            ? "You're back online. Unlock with your master password to sync and make changes."
            : "Your session ended. Unlock with your master password.",
        );
        return;
      }
      syncError = errorMessage(e);
    } finally {
      syncing = false;
    }
  }

  async function lockNow() {
    onchange(await lock());
  }

  // Show this device's copy straight away; the sync then brings it up to
  // date in the background.
  localVaults().then(
    async (local) => {
      if (vaults.length > 0 || local.vaults.length === 0) return;
      vaults = local.vaults;
      waiting = local.waiting;
      conflicts = local.conflicts;
      if (!vaults.some((v) => v.id === vaultId)) vaultId = startVault(vaults);
      await refreshItems();
    },
    () => {},
  );
  sync();

  // Sync soon after the server says something changed, waiting for a
  // quiet moment so a burst of changes (an import elsewhere) syncs once.
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const soon = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (syncing || importOpen || editing) soon();
        else sync();
      }, 1500);
    };
    const stop = onServerHint(() => soon());
    // A login saved from the browser shows up straight away.
    const stopSaved = onBrowserSaved(() => soon());
    // Another of the account's devices asked this one to lock.
    const stopLocked = onLockedAway(async (why) => {
      const now = await appStatus();
      if (now.locked) onchange(now, why === "elsewhere" ? "Locked from another of your devices." : undefined);
    });
    return () => {
      clearTimeout(timer);
      stopLocked.then((unlisten) => unlisten()).catch(() => {});
      stop.then((unlisten) => unlisten()).catch(() => {});
      stopSaved.then((unlisten) => unlisten()).catch(() => {});
    };
  });

  // Keep "synced n minutes ago" fresh, and lock when idle.
  $effect(() => {
    const tick = setInterval(() => (now = Date.now()), 30_000);
    let last = Date.now();
    const touch = () => (last = Date.now());
    const idle = setInterval(() => {
      if (Date.now() - last > autoLockMinutes * 60_000) lockNow();
    }, 15_000);
    window.addEventListener("keydown", touch);
    window.addEventListener("pointerdown", touch);
    window.addEventListener("pointermove", touch);
    return () => {
      clearInterval(tick);
      clearInterval(idle);
      window.removeEventListener("keydown", touch);
      window.removeEventListener("pointerdown", touch);
      window.removeEventListener("pointermove", touch);
    };
  });

  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function showNotice(text: string, ms = 4000) {
    notice = text;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ""), ms);
  }

  // Unlocking signed in, which cancels an account deletion asked for
  // earlier (spec 12.13): say so.
  onMount(() => {
    if (status.deletion_cancelled) {
      showNotice("Signing in cancelled your account's deletion. Your account and vaults stay.", 12000);
    }
  });

  $effect(() => {
    if (vaultId) rememberVault(vaultId);
  });

  function chooseVault(id: string) {
    chose();
    vaultId = id;
    sharing = false;
    selected = null;
    editing = null;
    refreshItems();
  }

  async function saved(id: string, into: string) {
    editing = null;
    // A new item can go to another vault: show it there.
    if (into !== vaultId) {
      chose();
      vaultId = into;
      sharing = false;
    }
    await refreshItems();
    vaults = vaults.map((v) => (v.id === vaultId ? { ...v, items: items.length } : v));
    selected = id;
    if (offline) {
      await refreshPending();
      showNotice("Saved on this computer. It syncs when you're back online.");
    } else {
      syncedAt = Date.now();
      showNotice("Saved and synced.");
    }
  }

  /** After an item was trashed, restored, archived or unarchived. */
  async function moved() {
    selected = null;
    await refreshItems();
    vaults = vaults.map((v) => (v.id === vaultId ? { ...v, items: activeItems.length } : v));
    if (offline) await refreshPending();
    else syncedAt = Date.now();
  }

  /** Quick search: Ctrl+K here, or its shortcut from any app. */
  // svelte-ignore state_referenced_locally
  let quickOpen = $state(quickSearch);
  $effect(() => {
    if (quickSearch) {
      quickOpen = true;
      onquicksearched();
    }
  });
  function quickKey(event: KeyboardEvent) {
    const main = status.platform === "macos" ? event.metaKey : event.ctrlKey;
    if (!main || event.altKey || event.key.toLowerCase() !== "k") return;
    event.preventDefault();
    // Not over another dialog, whose form would be left half done.
    if (quickOpen || !document.querySelector('[aria-modal="true"]')) quickOpen = !quickOpen;
  }

  // Several items picked at once.
  let picking = $state(false);
  let picked = $state<string[]>([]);
  let organizing = $state(false);
  let working = $state(false);
  /** The picked items still in the list, so a filter never hides one that is acted on. */
  const chosen = $derived(shownItems.filter((i) => picked.includes(i.id)));

  function stopPicking() {
    picking = false;
    picked = [];
    organizing = false;
  }
  // Another vault or list starts afresh.
  $effect(() => {
    void vaultId;
    void filter;
    stopPicking();
  });
  function toggle(id: string) {
    picked = picked.includes(id) ? picked.filter((p) => p !== id) : [...picked, id];
  }

  /** Changes the picked items, then shows the list as it is now. */
  async function onPicked(change: (vault: string, ids: string[]) => Promise<string>) {
    if (!vaultId || working || chosen.length === 0) return;
    working = true;
    organizing = false;
    try {
      const done = await change(vaultId, chosen.map((i) => i.id));
      stopPicking();
      showNotice(done, 5000);
    } catch (e) {
      showNotice(errorMessage(e));
    } finally {
      working = false;
      await moved();
    }
  }
  const countOf = (n: number) => (n === 1 ? "1 item" : `${n} items`);
  const MARKED_MANY: Record<ItemAction, string> = {
    favorite: "added to favourites.",
    unfavorite: "removed from favourites.",
    trash: "moved to the trash.",
    restore: "restored.",
    archive: "archived.",
    unarchive: "moved back to your items.",
    clear_history: "changed.",
  };
  const markPicked = (action: ItemAction) =>
    onPicked(async (vault, ids) => {
      await markItems(vault, ids, action);
      return `${countOf(ids.length)} ${MARKED_MANY[action]}`;
    });
  const tagPicked = (tag: string) =>
    onPicked(async (vault, ids) => {
      await tagItems(vault, ids, tag);
      return `${countOf(ids.length)} tagged ${tag}.`;
    });
  const movePicked = (to: VaultSummary) =>
    onPicked(async (vault, ids) => {
      const done = await moveItems(vault, ids, to.id);
      vaults = vaults.map((v) => (v.id === to.id ? { ...v, items: v.items + done.moved } : v));
      const went = `${countOf(done.moved)} moved to ${to.name}.`;
      const stayed = `${countOf(done.with_files)} with files stayed: files can't be moved yet.`;
      return done.with_files === 0 ? went : done.moved === 0 ? stayed : `${went} ${stayed}`;
    });

  async function clearTrash() {
    if (!vaultId) return;
    if (!confirmEmpty) {
      confirmEmpty = true;
      return;
    }
    confirmEmpty = false;
    try {
      const count = await emptyTrash(vaultId);
      selected = null;
      await refreshItems();
      if (offline) await refreshPending();
      showNotice(count === 1 ? "Deleted 1 item for good." : `Deleted ${count} items for good.`);
    } catch (e) {
      notice = errorMessage(e);
    }
  }

  async function deleted() {
    selected = null;
    await refreshItems();
    vaults = vaults.map((v) => (v.id === vaultId ? { ...v, items: activeItems.length } : v));
    if (offline) {
      await refreshPending();
      showNotice("Deleted on this computer. It syncs when you're back online.");
    } else {
      syncedAt = Date.now();
      showNotice("Deleted.");
    }
  }

  function ago(at: number, current: number): string {
    const minutes = Math.floor((current - at) / 60_000);
    if (minutes < 1) return "just now";
    if (minutes === 1) return "a minute ago";
    if (minutes < 60) return `${minutes} minutes ago`;
    return "over an hour ago";
  }

  // Phones and narrow windows show one pane at a time: the item list, or
  // the item (or sharing) with a back button, and the vault menu in a
  // drawer. Each step forward adds a history entry, so Android's back
  // gesture steps back through them.
  const narrowQuery = window.matchMedia("(max-width: 760px)");
  let narrow = $state(narrowQuery.matches);
  let drawerOpen = $state(false);
  $effect(() => {
    const update = () => {
      narrow = narrowQuery.matches;
      if (!narrow) drawerOpen = false;
    };
    narrowQuery.addEventListener("change", update);
    return () => narrowQuery.removeEventListener("change", update);
  });
  /** The pane shown on a narrow screen. */
  const pane = $derived(
    sharing ? "share" : editing !== null || selected !== null ? "detail" : "list",
  );
  /** History entries added for steps forward, not yet stepped back. */
  let pushed = 0;
  function forward() {
    if (!narrow) return;
    history.pushState({ blackboxus: true }, "");
    pushed += 1;
  }
  /** One step back: the drawer, then the editor, then the item. */
  function stepBack() {
    if (drawerOpen) drawerOpen = false;
    else if (sharing) sharing = false;
    else if (editing !== null) editing = null;
    else if (selected !== null) selected = null;
  }
  /** The on-screen back button, which uses the same history entries. */
  function back() {
    if (pushed > 0) history.back();
    else stepBack();
  }
  $effect(() => {
    const popped = () => {
      pushed = Math.max(0, pushed - 1);
      stepBack();
    };
    window.addEventListener("popstate", popped);
    return () => window.removeEventListener("popstate", popped);
  });
  function openDrawer() {
    drawerOpen = true;
    forward();
  }
  /** Closes the drawer after a choice in it. */
  function chose() {
    if (drawerOpen) back();
  }

  const FILTERS: [Filter, string, IconName][] = [
    ["all", "All items", "grid"],
    ["favorite", "Favourites", "star"],
    ["login", "Logins", "login"],
    ["card", "Cards", "card"],
    ["note", "Secure notes", "note"],
  ];
</script>

<svelte:window
  onclick={closeMenus}
  onkeydown={(e) => {
    closeMenus(e);
    quickKey(e);
  }}
/>

{#if unknownKeys && !dismissed.unknownKeys}
  <StatusBar icon="alert" tone="danger" ondismiss={() => (dismissed.unknownKeys = true)}>
    Warning: the public key log lists keys for your account that you didn't make. Someone may be
    posing as you to people who share with you. Don't share vaults until this is resolved.
  </StatusBar>
{:else if emergencyRequest && dismissed.request !== emergencyRequest.release_at_ms}
  <StatusBar
    icon="alert"
    tone="danger"
    ondismiss={() => (dismissed.request = emergencyRequest?.release_at_ms ?? null)}
  >
    Your trusted contact asked to see your vaults. Access opens on
    {new Date(emergencyRequest.release_at_ms ?? 0).toLocaleString(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    })} unless you deny it.
    <button type="button" class="btn ghost sm deny" disabled={denying} onclick={denyRequest}>
      Deny
    </button>
  </StatusBar>
{:else if newSignIns[0]}
  {const newest = $derived(newSignIns[0])}
  <StatusBar icon="alert" tone="danger">
    Your account was signed in on a new device: {newest.label},
    {new Date(newest.signed_in_ms).toLocaleString(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    })}.
    <button type="button" class="btn ghost sm deny" onclick={signInWasMe}>That was me</button>
    <button type="button" class="btn ghost sm deny" disabled={signingOut} onclick={signOutNewDevice}>
      Sign it out
    </button>
  </StatusBar>
{:else if offers[0]}
  <StatusBar icon="users">
    {offers.length === 1
      ? `Someone wants to share a vault with you, called “${offers[0].name}”. It isn't added until you accept.`
      : `${offers.length} vaults are shared with you. They aren't added until you accept.`}
    <button type="button" class="btn ghost sm deny" onclick={() => (offerOpen = true)}>Take a look</button>
  </StatusBar>
{:else if conflicts > 0}
  <StatusBar icon="alert" tone="danger">
    {conflicts === 1 ? "An item was" : `${conflicts} items were`} changed both here while offline and
    on another device.
    <button type="button" class="btn ghost sm deny" onclick={() => (conflictsOpen = true)}>Review</button>
  </StatusBar>
{:else if syncError && !dismissed.syncError}
  <StatusBar icon="alert" tone="danger" ondismiss={() => (dismissed.syncError = true)}>
    {syncError}
  </StatusBar>
{:else if unchecked > 0}
  <StatusBar icon="alert" tone="danger">
    {unchecked === 1 ? "A vault" : `${unchecked} vaults`} couldn't be checked, so {unchecked === 1 ? "it's" : "they're"}
    missing or out of date here. Your other vaults are up to date.
  </StatusBar>
{:else if vault && vault.newer > 0}
  <StatusBar icon="alert">
    {vault.newer === 1 ? "1 item in this vault was" : `${vault.newer} items in this vault were`} saved by a
    newer version of BlackBoxus. They're kept safe as they are; update this app to see them.
  </StatusBar>
{/if}

<div class={["layout", { narrow }]} data-pane={pane}>
  {#if narrow}
    <header class="topbar">
      {#if pane === "list"}
        <button type="button" class="icon-btn" aria-label="Menu" onclick={openDrawer}>
          <Icon name="menu" />
        </button>
        <span class="top-title">{vault?.name ?? "BlackBoxus"}</span>
        <button
          type="button"
          class="icon-btn"
          aria-label="Sync now"
          disabled={syncing}
          onclick={sync}
        >
          <Icon name="refresh" />
        </button>
      {:else}
        <button type="button" class="icon-btn" aria-label="Back" onclick={back}>
          <Icon name="arrowLeft" />
        </button>
        <span class="top-title">{pane === "share" ? "Share this vault" : (vault?.name ?? "")}</span>
      {/if}
    </header>
    {#if drawerOpen}
      <button type="button" class="scrim" aria-label="Close menu" onclick={back}></button>
    {/if}
    {#if notice && pane === "list"}
      <div class="toast" role="status"><Icon name="check" size={16} />{notice}</div>
    {/if}
  {/if}
  <nav class={["side", { open: drawerOpen }]} aria-label="Vaults" inert={narrow && !drawerOpen}>
    <div class="brand"><Logo /></div>
    <div class="group-row">
      <span class="small group">Vaults</span>
      {#if !offline}
        <div class="menu-wrap">
          <button
            type="button"
            class="icon-btn sm"
            aria-label="Vault actions"
            aria-haspopup="menu"
            aria-expanded={vaultMenu}
            onclick={() => (vaultMenu = !vaultMenu)}
          >
            <Icon name="more" size={18} />
          </button>
          {#if vaultMenu}
            <div class="menu" role="menu" aria-label="Vault actions">
              <button type="button" role="menuitem" onclick={() => vaultAction("new")}>
                <Icon name="plus" size={16} />New vault
              </button>
              {#if vault}
                <button type="button" role="menuitem" onclick={() => vaultAction("share")}>
                  <Icon name="users" size={16} />Share {vault.name}
                </button>
                {#if vault.writable}
                  <button type="button" role="menuitem" onclick={() => vaultAction("rename")}>
                    <Icon name="edit" size={16} />Rename {vault.name}
                  </button>
                {/if}
                {#if vault.owner}
                  <button type="button" role="menuitem" class="danger-item" onclick={() => vaultAction("delete")}>
                    <Icon name="trash" size={16} />Delete {vault.name}
                  </button>
                {/if}
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
    {#each vaults as v (v.id)}
      <button
        type="button"
        class={["side-item", { on: v.id === vaultId }]}
        aria-current={v.id === vaultId ? "page" : undefined}
        onclick={() => chooseVault(v.id)}
      >
        <span class="side-name">
          <span class={["dot", { on: v.id === vaultId }]}></span>
          <span class="vault-name">{v.name}</span>
          {#if v.shared}<span class="shared" title="Shared"><Icon name="users" size={13} /></span>{/if}
        </span>
        <span class="count">{v.items}</span>
      </button>
    {/each}
    <div class="rule spacer"></div>
    <div class="small group">Show</div>
    {#each FILTERS as [value, text, icon] (value)}
      <button
        type="button"
        class={["side-item plain", { on: filter === value }]}
        aria-pressed={filter === value}
        onclick={() => {
          chose();
          filter = value;
          sharing = false;
        }}
      >
        <span class="side-name"><Icon name={icon} size={16} />{text}</span>
      </button>
    {/each}
    {#each [["archive", "Archive", "archive", archivedCount], ["trash", "Trash", "trash", trashedCount]] as const as [value, text, icon, count] (value)}
      {#if count > 0 || filter === value}
        <button
          type="button"
          class={["side-item plain", { on: filter === value }]}
          aria-pressed={filter === value}
          onclick={() => {
            chose();
            filter = value;
            sharing = false;
            confirmEmpty = false;
          }}
        >
          <span class="side-name"><Icon name={icon} size={16} />{text}</span>
          <span class="small">{count}</span>
        </button>
      {/if}
    {/each}
    {#if allTags.length > 0}
      <div class="small group tags-group">Tags</div>
      {#each allTags as tag (tag)}
        <button
          type="button"
          class={["side-item plain", { on: filter === `#${tag}` }]}
          aria-pressed={filter === `#${tag}`}
          onclick={() => {
            chose();
            filter = `#${tag}`;
            sharing = false;
          }}
        >
          <span class="side-name"><Icon name="tag" size={16} />{tag}</span>
        </button>
      {/each}
    {/if}
    <div class="rule spacer"></div>
    <button
      type="button"
      class="side-item plain"
      onclick={() => {
        chose();
        generatorOpen = true;
      }}
    >
      <span class="side-name"><Icon name="wand" size={16} />Password generator</span>
    </button>
    <button
      type="button"
      class="side-item plain"
      onclick={() => {
        chose();
        healthOpen = true;
      }}
    >
      <span class="side-name"><Icon name="shield" size={16} />Password health</span>
    </button>
    <button
      type="button"
      class="side-item plain"
      disabled={offline}
      onclick={() => {
        chose();
        importOpen = true;
      }}
    >
      <span class="side-name"><Icon name="upload" size={16} />Import passwords</span>
    </button>
    <button
      type="button"
      class="side-item plain"
      onclick={() => {
        chose();
        exportOpen = true;
      }}
    >
      <span class="side-name"><Icon name="download" size={16} />Export vaults</span>
    </button>
    <button
      type="button"
      class="side-item plain"
      disabled={offline}
      onclick={() => {
        chose();
        trustedOpen = true;
      }}
    >
      <span class="side-name"><Icon name="key" size={16} />Trusted contacts</span>
    </button>
    <div class="side-bottom">
    <div
      class={["sync-line small", { warn: offline || !!syncError }]}
      role="status"
      title={syncError || undefined}
    >
      {#if syncing}
        <Icon name="refresh" size={14} />Syncing and checking…
      {:else if offline}
        <Icon name="alert" size={14} />Offline · {waiting > 0
          ? `${waiting} ${waiting === 1 ? "change" : "changes"} waiting`
          : "changes sync later"}
      {:else if syncError}
        <Icon name="alert" size={14} />Sync failed · try again
      {:else}
        <Icon name="shield" size={14} />Verified {syncedAt ? ago(syncedAt, now) : ""}
      {/if}
    </div>
    {#if newer}
      <button
        type="button"
        class="update-line small"
        aria-label="BlackBoxus {newer} is available. Update now"
        disabled={updating}
        onclick={async () => {
          updating = true;
          // Installs itself where it can; otherwise the download page.
          const installed = await installUpdate().catch(() => false);
          if (!installed) openSitePage("download").catch(() => {});
          updating = false;
        }}
      >
        <Icon name="download" size={14} />{updating ? "Downloading…" : `Update to ${newer}`}
      </button>
    {/if}
    <div class="side-foot">
      <button
        type="button"
        class="btn ghost sm grow"
        onclick={() => {
          chose();
          lockNow();
        }}
      >
        <Icon name="lock" size={15} />Lock now
      </button>
      <button
        type="button"
        class="icon-btn"
        aria-label="Settings"
        onclick={() => {
          chose();
          settingsOpen = true;
        }}
      >
        <Icon name="gear" />
      </button>
      <button
        type="button"
        class="icon-btn"
        aria-label="Sync now"
        disabled={syncing}
        onclick={sync}
      >
        <Icon name="refresh" />
      </button>
    </div>
    </div>
  </nav>

  {#if sharing && vault}
    <main class="glow detail wide">
      <ShareVault
        {vault}
        onclose={() => (sharing = false)}
        onnotice={showNotice}
        onleft={async () => {
          sharing = false;
          vaultId = null;
          await sync();
        }}
      />
      {#if notice}
        <div class="toast" role="status"><Icon name="check" size={16} />{notice}</div>
      {/if}
    </main>
  {:else}
  <section class="list" aria-label="Items">
    <div class="list-head">
      <label class="field search">
        <Icon name="search" size={16} />
        <span class="visually-hidden">Search</span>
        <input type="search" bind:value={query} placeholder={vaults.length > 1 ? "Search all vaults" : `Search ${vault?.name ?? ""}`} />
      </label>
      <button
        type="button"
        class="btn primary add"
        aria-label="New item"
        disabled={!vault?.writable}
        onclick={() => {
          editing = "new";
          selected = null;
          forward();
        }}
      >
        <Icon name="plus" />
      </button>
    </div>
    <div class="small list-count">
      {#if picking}
        <span>{chosen.length} selected</span>
        <span class="count-actions">
          <button
            type="button"
            class="sort"
            onclick={() => (picked = chosen.length === shownItems.length ? [] : shownItems.map((i) => i.id))}
          >
            {chosen.length === shownItems.length ? "None" : "All"}
          </button>
          <button type="button" class="sort" onclick={stopPicking}>Done</button>
        </span>
      {:else}
      <span>{countOf(shownItems.length)}</span>
      <span class="count-actions">
      {#if vault?.writable && shownItems.length > 0}
        <button type="button" class="sort" onclick={() => (picking = true)}>Select</button>
      {/if}
      <button
        type="button"
        class="sort"
        title="Change the order"
        onclick={() => (sortBy = sortBy === "recent" ? "title" : "recent")}
      >
        {sortBy === "recent" ? "Recently changed" : "A to Z"}
      </button>
      </span>
      {/if}
    </div>
    {#if filter === "trash"}
      <div class="small list-note">
        Items here are deleted for good 30 days after they were moved to the trash.
        {#if vault?.writable && trashedCount > 0}
          <button
            type="button"
            class={["btn sm", { ghost: !confirmEmpty, danger: confirmEmpty }]}
            onclick={clearTrash}
            onblur={() => (confirmEmpty = false)}
          >
            {confirmEmpty ? `Delete ${trashedCount} for good?` : "Empty the trash"}
          </button>
        {/if}
      </div>
    {:else if filter === "archive"}
      <div class="small list-note">
        Archived items aren't offered for filling or counted in password health.
      </div>
    {/if}
    <ul class="items">
      {#each shownItems as i (i.id)}
        <li>
          <button
            type="button"
            class={["item", { on: picking ? picked.includes(i.id) : i.id === selected && editing === null }]}
            aria-pressed={picking ? picked.includes(i.id) : undefined}
            onclick={(event) => {
              // Ctrl or Cmd and a click starts picking, as in a file list.
              if (picking || ((event.ctrlKey || event.metaKey) && vault?.writable)) {
                picking = true;
                toggle(i.id);
                return;
              }
              selected = i.id;
              editing = null;
              forward();
            }}
          >
            {#if picking}
              <span class={["tick", { on: picked.includes(i.id) }]} aria-hidden="true">
                {#if picked.includes(i.id)}<Icon name="check" size={13} />{/if}
              </span>
            {/if}
            <ItemMark title={i.title} logo={i.logo} />
            <span class="item-text">
              <span class="item-title"
                >{i.title}{#if i.favorite}<span class="star" aria-label="Favourite"
                    ><Icon name="star" size={13} filled /></span
                  >{/if}</span
              >
              <span class="small item-sub">{i.subtitle}</span>
            </span>
            {#if i.pending}
              <span class={["pending", { bad: i.pending === "conflict" }]}>
                {i.pending === "new" ? "New" : i.pending === "edited" ? "Edited" : "Conflict"}
              </span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if elsewhere.length > 0}
      <div class="small group elsewhere-head">In other vaults</div>
      <ul class="items">
        {#each elsewhere as { vault: v, item: i } (`${v.id}/${i.id}`)}
          <li>
            <button type="button" class="item" onclick={() => openElsewhere(v.id, i.id)}>
              <ItemMark title={i.title} logo={i.logo} />
              <span class="item-text">
                <span class="item-title">{i.title}</span>
                <span class="small item-sub">{v.name} · {i.subtitle}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if !syncing && items.length > 0 && shownItems.length === 0 && elsewhere.length === 0}
      <p class="small empty">
        {filter === "trash" ? "The trash is empty." : query.trim() ? "Nothing matches." : "Nothing here."}
      </p>
    {/if}
    {#if !syncing && items.length === 0 && vault}
      <p class="small empty">Nothing here yet. Add your first password with the + button.</p>
    {/if}
    {#if picking}
      {const none = $derived(chosen.length === 0 || working)}
      <div class="pick-bar">
        {#if filter === "trash"}
          <button type="button" class="btn ghost sm" disabled={none} onclick={() => markPicked("restore")}>Restore</button>
        {:else}
          {const starred = $derived(chosen.length > 0 && chosen.every((i) => i.favorite))}
          <button
            type="button"
            class="icon-btn"
            aria-label={starred ? "Remove from favourites" : "Add to favourites"}
            title={starred ? "Remove from favourites" : "Add to favourites"}
            disabled={none}
            onclick={() => markPicked(starred ? "unfavorite" : "favorite")}><Icon name="star" filled={starred} /></button
          >
          <button
            type="button"
            class="icon-btn"
            aria-label={filter === "archive" ? "Take out of the archive" : "Archive"}
            title={filter === "archive" ? "Take out of the archive" : "Archive"}
            disabled={none}
            onclick={() => markPicked(filter === "archive" ? "unarchive" : "archive")}
            ><Icon name={filter === "archive" ? "restore" : "archive"} /></button
          >
          <button
            type="button"
            class="icon-btn"
            aria-label="Move to the trash"
            title="Move to the trash"
            disabled={none}
            onclick={() => markPicked("trash")}><Icon name="trash" /></button
          >
          <button type="button" class="btn ghost sm" disabled={none} onclick={() => (organizing = true)}>Tag or move</button>
        {/if}
      </div>
    {/if}
  </section>

  <main class="glow detail">
    {#if vault && editing !== null}
      <ItemEditor
        vault={vault.id}
        {vaults}
        existing={editing === "new" ? null : editing}
        onsaved={saved}
        oncancel={() => (editing = null)}
        onnotice={showNotice}
      />
    {:else if vault && selected}
      <ItemDetail
        vault={vault.id}
        vaultName={vault.name}
        itemId={selected}
        writable={vault.writable}
        onedit={(item) => {
          editing = item;
          forward();
        }}
        ondeleted={deleted}
        onmoved={moved}
        onchanged={refreshItems}
        onnotice={showNotice}
      />
    {:else}
      <div class="placeholder">
        <h1 class="display">Your vaults are <span class="hi">open.</span></h1>
        <p class="lede">Pick an item on the left, or add a new one.</p>
      </div>
    {/if}
    {#if notice}
      <div class="toast" role="status"><Icon name="check" size={16} />{notice}</div>
    {/if}
  </main>
  {/if}
</div>

{#if settingsOpen}
  <SettingsDialog
    {status}
    {offline}
    autoLock={autoLockMinutes}
    onautolock={(m) => (autoLockMinutes = m)}
    onkit={(k) => {
      settingsOpen = false;
      onkit(k);
    }}
    onchange={(s, why) => onchange(s, why)}
    onclose={() => (settingsOpen = false)}
    onnotice={showNotice}
  />
{/if}

{#if exportOpen}
  <ExportDialog
    email={status.account?.email ?? ""}
    onclose={() => (exportOpen = false)}
    onnotice={showNotice}
  />
{/if}

{#if importOpen}
  <ImportDialog
    {vaults}
    current={vaultId}
    onclose={() => (importOpen = false)}
    ondone={async (id) => {
      vaultId = id;
      sharing = false;
      await sync();
    }}
  />
{/if}

{#if naming}
  <VaultNameDialog
    vault={naming === "rename" ? vault : null}
    onclose={() => (naming = null)}
    ondone={(list, id) => {
      showNotice(naming === "rename" ? "Vault renamed." : "Vault created.");
      naming = null;
      vaults = list;
      chooseVault(id);
    }}
  />
{/if}

{#if deletingVault && vault}
  {const name = $derived(vault.name)}
  <DeleteVaultDialog
    {vault}
    onclose={() => (deletingVault = false)}
    ondone={(list) => {
      deletingVault = false;
      vaults = list;
      const next = list.find((v) => v.owner) ?? list[0];
      if (next) chooseVault(next.id);
      showNotice(`${name} deleted.`);
    }}
  />
{/if}

{#if trustedOpen}
  <TrustedContactsDialog
    onclose={() => {
      trustedOpen = false;
      sync();
    }}
    onopen={(owner, list) => {
      trustedOpen = false;
      viewing = { owner, vaults: list };
    }}
    onnotice={showNotice}
  />
{/if}

{#if viewing}
  <EmergencyViewer
    owner={viewing.owner}
    vaults={viewing.vaults}
    onclose={() => (viewing = null)}
    onnotice={showNotice}
  />
{/if}

{#if healthOpen}
  <HealthDialog
    onclose={() => (healthOpen = false)}
    onfix={async (v, id) => {
      // Fixing a password means editing it.
      healthOpen = false;
      chooseVault(v);
      try {
        editing = await getItem(v, id);
        selected = id;
        forward();
      } catch (e) {
        showNotice(errorMessage(e));
      }
    }}
  />
{/if}

{#if quickOpen}
  <QuickSearch
    {vaults}
    onopen={(v, id) => {
      quickOpen = false;
      openElsewhere(v, id);
    }}
    onclose={() => (quickOpen = false)}
    onnotice={showNotice}
  />
{/if}

{#if organizing}
  <OrganizeDialog
    count={chosen.length}
    tags={allTags}
    vaults={vaults.filter((v) => v.id !== vaultId && v.writable)}
    {offline}
    ontag={tagPicked}
    onmove={movePicked}
    onclose={() => (organizing = false)}
  />
{/if}

{#if offerOpen && offers[0]}
  {const offer = $derived(offers[0])}
  <OfferDialog
    {offer}
    onaccepted={(list) => {
      const { vault: id, name } = offer;
      offerOpen = false;
      offers = offers.slice(1);
      vaults = list;
      chooseVault(id);
      showNotice(`“${name}” is in your vaults now.`);
    }}
    ondeclined={() => {
      offerOpen = false;
      offers = offers.slice(1);
      showNotice("Declined. You're not in that vault.");
    }}
    onclose={() => (offerOpen = false)}
  />
{/if}
{#if conflictsOpen}
  <ConflictDialog
    onclose={() => (conflictsOpen = false)}
    onnotice={showNotice}
    onresolved={async (left) => {
      conflicts = left;
      await refreshItems();
    }}
  />
{/if}

{#if generatorOpen}
  <GeneratorDialog onclose={() => (generatorOpen = false)} onnotice={showNotice} />
{/if}

<style>
  .deny {
    margin-left: 12px;
    padding: 2px 12px;
  }
  .layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 232px 320px minmax(0, 1fr);
  }
  .side {
    background: var(--side);
    border-right: 1px solid var(--hair);
    padding: 20px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
    overflow-y: auto;
  }
  .brand {
    padding: 0 6px 18px;
  }
  .group {
    padding: 0 14px 6px;
  }
  .side > * {
    flex-shrink: 0;
  }
  .tags-group {
    padding-top: 10px;
  }
  .side-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 40px;
    padding: 0 14px;
    border-radius: 999px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    cursor: pointer;
    text-align: left;
  }
  .side-item:hover:not(:disabled) {
    color: var(--text);
  }
  .side-item:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .side-item.on {
    background: var(--panel-2);
    color: var(--text);
  }
  .side-item.plain.on {
    background: transparent;
  }
  .side-name {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .vault-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .shared {
    display: flex;
    color: var(--dim);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #3f3f46;
  }
  .dot.on {
    background: var(--accent);
  }
  .count {
    font-size: 13px;
    color: var(--dim);
  }
  .spacer {
    margin: 12px 6px;
  }
  .sync-line {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px 10px;
    color: var(--accent-soft);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sync-line.warn {
    color: #ffb4a0;
  }
  .update-line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 6px 10px;
    padding: 8px 10px;
    border: 1px solid var(--hair);
    border-radius: 10px;
    background: none;
    color: var(--accent-soft);
    text-align: left;
    cursor: pointer;
  }
  .update-line:hover {
    color: var(--text);
  }
  .elsewhere-head {
    padding: 16px 16px 6px;
  }
  .side-bottom {
    margin-top: auto;
    /* Stays in view while the list above it scrolls. */
    position: sticky;
    bottom: -20px;
    margin-bottom: -20px;
    padding: 12px 0 20px;
    background: var(--side);
  }
  .group-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-right: 6px;
  }
  .group-row .group {
    padding-bottom: 0;
  }
  .icon-btn.sm {
    width: 32px;
    height: 32px;
  }
  .menu-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 5;
    width: 200px;
    padding: 6px;
    border-radius: 16px;
    background: var(--panel-2, #1b1b1e);
    border: 1px solid var(--line);
    box-shadow: 0 24px 60px -20px rgba(0, 0, 0, 0.8);
    display: flex;
    flex-direction: column;
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 14px;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: rgba(255, 255, 255, 0.06);
  }
  .menu .danger-item {
    color: #ffb4a0;
  }
  .side-foot {
    display: flex;
    gap: 8px;
    padding: 0 6px;
  }
  .grow {
    flex: 1;
  }

  .list {
    border-right: 1px solid var(--hair);
    padding: 20px 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
  }
  .list-head {
    display: flex;
    gap: 8px;
  }
  .search {
    height: 44px;
    flex: 1;
    min-width: 0;
    padding-left: 16px;
    color: var(--dim);
  }
  .search input {
    font-size: 14px;
    color: var(--text);
  }
  .search input::placeholder {
    color: var(--dim);
  }
  .add {
    height: 44px;
    width: 44px;
    padding: 0;
    flex: none;
  }
  .list-count {
    padding: 4px 8px 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .sort {
    background: none;
    border: 0;
    padding: 2px 0;
    color: var(--muted);
    font: inherit;
    cursor: pointer;
  }
  .sort:hover {
    color: var(--text);
  }
  .list-note {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin: 4px 8px 0;
    padding: 10px 12px;
    border: 1px solid var(--hair);
    border-radius: 14px;
  }
  .list-note .danger {
    background: #3a1414;
    border: 1px solid #6b2a2a;
    color: #ffc9c9;
  }
  .star {
    display: inline-flex;
    margin-left: 6px;
    color: var(--accent);
    vertical-align: -1px;
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-y: auto;
    min-height: 0;
  }
  .item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 16px;
    border: 1px solid transparent;
    background: transparent;
    cursor: pointer;
    text-align: left;
  }
  .item:hover {
    background: var(--panel);
  }
  .item.on {
    background: var(--panel);
    border-color: var(--accent-line);
  }
  .tick {
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: 6px;
    border: 1.5px solid var(--dim);
    display: grid;
    place-items: center;
    color: var(--accent-ink);
  }
  .tick.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .count-actions {
    display: flex;
    gap: 14px;
  }
  .pick-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid var(--hair);
  }
  .item-text {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .item-title {
    font-size: 15px;
    font-weight: 500;
  }
  .item-sub,
  .item-title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    padding: 0 8px;
  }
  .pending {
    margin-left: auto;
    flex: none;
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--panel-2);
    color: var(--accent-soft);
    font-size: 12px;
  }
  .pending.bad {
    color: #fca5a5;
  }

  .detail {
    position: relative;
    padding: 36px 48px;
    display: flex;
    flex-direction: column;
    gap: 22px;
    min-height: 0;
    overflow-y: auto;
  }
  .wide {
    grid-column: 2 / 4;
  }
  .placeholder {
    margin: auto 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .topbar {
    display: none;
  }
  .scrim {
    display: none;
  }

  /* One pane at a time on phones and narrow windows. */
  .layout.narrow {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    position: relative;
  }
  .narrow .topbar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 56px;
    padding: 0 8px;
    border-bottom: 1px solid var(--hair);
    background: var(--bg);
  }
  .top-title {
    flex: 1;
    min-width: 0;
    font-size: 17px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .narrow .icon-btn {
    width: 44px;
    height: 44px;
  }
  .narrow .side {
    position: absolute;
    inset: 0 auto 0 0;
    z-index: 20;
    width: min(300px, 84vw);
    padding: 20px 14px calc(20px + env(safe-area-inset-bottom));
    border-right: 1px solid var(--line);
    transform: translateX(-102%);
    transition: transform 0.18s ease-out;
    visibility: hidden;
  }
  .narrow .side.open {
    transform: none;
    visibility: visible;
  }
  .narrow .side-item {
    height: 46px;
  }
  .narrow .scrim {
    display: block;
    position: absolute;
    inset: 0;
    z-index: 19;
    border: 0;
    padding: 0;
    background: rgba(5, 5, 6, 0.6);
  }
  .narrow .list,
  .narrow .detail {
    grid-column: 1;
    grid-row: 2;
    border-right: 0;
  }
  .narrow[data-pane="list"] .detail,
  .narrow[data-pane="detail"] .list {
    display: none;
  }
  .narrow .list {
    padding: 14px 14px 0;
  }
  .narrow .items {
    padding-bottom: calc(16px + env(safe-area-inset-bottom));
  }
  .narrow .item {
    padding: 12px;
  }
  .narrow .detail {
    padding: 20px 18px calc(28px + env(safe-area-inset-bottom));
  }
  .narrow .toast {
    left: 16px;
    right: 16px;
    top: auto;
    bottom: calc(16px + env(safe-area-inset-bottom));
    justify-content: center;
  }

  .toast {
    position: absolute;
    right: 48px;
    top: 24px;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 18px;
    border-radius: 999px;
    background: #24150b;
    color: var(--accent-soft);
    font-size: 14px;
  }
</style>
