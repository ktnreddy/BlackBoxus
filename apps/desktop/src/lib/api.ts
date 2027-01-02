// Typed wrappers around the commands the Rust side exposes. The webview
// never sees keys: it sends what the user types and shows what comes back.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface AppStatus {
  version: string;
  server: string;
  /** The account set up on this computer, if any. */
  account: { email: string } | null;
  /** Every account on this computer; none is in use while one is added. */
  accounts: { id: string; email: string; active: boolean }[];
  locked: boolean;
  offline: boolean;
  hello: {
    available: boolean;
    enabled: boolean;
    needs_password: boolean;
    /** The sensor is there but no fingerprint, face or screen lock is set up yet. */
    setup_needed: boolean;
    /** Which it is. */
    kind: "windows_hello" | "touch_id";
  };
  /** Signing in to unlock cancelled the account's deletion. */
  deletion_cancelled: boolean;
  /** The system the app runs on. */
  platform: "windows" | "macos" | "linux";
}

/** An error from the Rust side, safe to show to the user. */
export interface AppError {
  code: string;
  message: string;
}

export function isAppError(value: unknown): value is AppError {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as AppError).code === "string" &&
    typeof (value as AppError).message === "string"
  );
}

/** Turns anything thrown by `invoke` into a message for the user. */
/** True when the account has two-step login on and this device must give a code. */
export function needsCode(value: unknown): boolean {
  return isAppError(value) && value.code === "two_step_needed";
}

/** Keeps only what an authenticator or backup code can contain. */
export function cleanCode(typed: string): string {
  return typed.replace(/[^0-9A-Za-z]/g, "").toUpperCase().slice(0, 12);
}

export function errorMessage(value: unknown): string {
  return isAppError(value) ? value.message : "Something went wrong. Please try again.";
}

/** Asks for the account to be deleted in 7 days (spec 12.13), and removes
 *  it from this device. Returns when it will be deleted. */
export function deleteAccount(password: string): Promise<number> {
  return invoke<number>("delete_account", { password });
}

export function appStatus(): Promise<AppStatus> {
  return invoke<AppStatus>("app_status");
}

/** `code`: the two-step code, after an attempt failed with `two_step_needed`. */
export function unlock(password: string, code?: string): Promise<AppStatus> {
  return invoke<AppStatus>("unlock", { password, code: code ?? null });
}

export function lock(): Promise<AppStatus> {
  return invoke<AppStatus>("lock");
}

export interface Rating {
  score: number;
  label: string;
  acceptable: boolean;
  chars: number;
  min_chars: number;
  /** Roughly how long a slow-hash offline attack would take, e.g. "centuries". */
  guess_time: string;
  hint: string | null;
}

export interface EmergencyKit {
  email: string;
  server: string;
  secret_key: string;
  /** A recovery key just created, shown only this once. */
  recovery_key: string | null;
}

export interface Created {
  status: AppStatus;
  kit: EmergencyKit;
}

export function ratePassword(password: string, email: string): Promise<Rating> {
  return invoke<Rating>("rate_password", { password, email });
}

export function createAccount(email: string, password: string, confirm: string): Promise<Created> {
  return invoke<Created>("create_account", { email, password, confirm });
}

export function signIn(
  email: string,
  secretKey: string,
  password: string,
  code?: string,
): Promise<AppStatus> {
  return invoke<AppStatus>("sign_in", { email, secretKey, password, code: code ?? null });
}

export interface VaultSummary {
  id: string;
  name: string;
  items: number;
  writable: boolean;
  /** This account owns it. */
  owner: boolean;
  /** This account created it, rather than being made an owner later. */
  mine: boolean;
  /** Someone else is a member too. */
  shared: boolean;
  /** Items saved by a newer version of the app, not shown here. */
  newer: number;
}

export type ItemType = "login" | "note" | "card" | "identity" | "api";

export interface ItemSummary {
  id: string;
  type: ItemType;
  title: string;
  subtitle: string;
  modified_ms: number;
  /** It has a one-time code secret. */
  has_code: boolean;
  /** The website's host name, such as "gmail.com", if it has one. */
  site: string | null;
  /** The name of the site's logo, if there's one (siteLogos.ts). */
  logo: string | null;
  /** A change made offline and not yet sent. */
  pending: "new" | "edited" | "conflict" | null;
  favorite: boolean;
  tags: string[];
  /** When the password should be changed by, YYYY-MM-DD. */
  expires: string | null;
  /** When it was moved to the trash, if it's there. */
  trashed_ms: number | null;
  /** When it was archived, if it is. */
  archived_ms: number | null;
  /** How many files are attached. */
  attachments: number;
}

export interface FieldView {
  kind: string;
  label: string;
  /** Null while the value is concealed. */
  value: string | null;
  concealed: boolean;
}

export interface ItemView {
  id: string;
  type: ItemType;
  title: string;
  /** The name of the site's logo, if there's one (siteLogos.ts). */
  logo: string | null;
  fields: FieldView[];
  created_ms: number;
  modified_ms: number;
  favorite: boolean;
  tags: string[];
  /** When the password should be changed by, YYYY-MM-DD. */
  expires: string | null;
  trashed_ms: number | null;
  archived_ms: number | null;
  /** What its fields held before, newest first. */
  history: (FieldView & { at_ms: number })[];
  /** Attached files: names and sizes only. */
  attachments: { name: string; size: number }[];
}

export interface FieldInput {
  kind: string;
  label: string;
  value: string;
}

export interface ItemInput {
  type: ItemType;
  title: string;
  fields: FieldInput[];
  /** Its tags; left as they are when not given. */
  tags?: string[];
  /** Change-by date (YYYY-MM-DD), or "" for none; left as it is when not given. */
  expires?: string | undefined;
}

export type ItemAction = "favorite" | "unfavorite" | "trash" | "restore" | "archive" | "unarchive" | "clear_history";

/** Favourites, trashes, restores or archives an item. */
export function markItem(vault: string, item: string, action: ItemAction): Promise<void> {
  return invoke<void>("mark_item", { vault, item, action });
}

/** `markItem` for several items. */
export function markItems(vault: string, items: string[], action: ItemAction): Promise<void> {
  return invoke<void>("mark_items", { vault, items, action });
}

/** Adds a tag to several items, or takes it off them. */
export function tagItems(vault: string, items: string[], tag: string, remove = false): Promise<void> {
  return invoke<void>("tag_items", { vault, items, tag, remove });
}

/** Moves items to another vault. Ones with files stay (`with_files`). */
export function moveItems(
  vault: string,
  items: string[],
  to: string,
): Promise<{ moved: number; with_files: number }> {
  return invoke<{ moved: number; with_files: number }>("move_items", { vault, items, to });
}

/** Deletes everything in a vault's trash for good. */
export function emptyTrash(vault: string): Promise<number> {
  return invoke<number>("empty_trash", { vault });
}

/** Deletes items that have been in the trash for 30 days. */
export function purgeOldTrash(): Promise<number> {
  return invoke<number>("purge_old_trash");
}

/** What a field held before, by its place in the item's history. */
export function revealOldValue(vault: string, item: string, index: number, owner?: string): Promise<string> {
  return invoke<string>("reveal_old_value", { vault, item, index, owner });
}

/** Copies what a field held before; cleared after 30 seconds. */
export function copyOldValue(vault: string, item: string, index: number, owner?: string): Promise<void> {
  return invoke<void>("copy_old_value", { vault, item, index, owner });
}

/** Puts it back in its field; what the field holds now joins the history. */
export function restoreOldValue(vault: string, item: string, index: number): Promise<void> {
  return invoke<void>("restore_old_value", { vault, item, index });
}

export interface Synced {
  vaults: VaultSummary[];
  offline: boolean;
  unknown_keys: boolean;
  emergency_request: GrantView | null;
  /** Changes made offline, still to be sent. */
  waiting: number;
  /** Items changed both here and elsewhere, for the user to settle. */
  conflicts: number;
  /** Vaults that couldn't be checked, so are missing or out of date here. */
  unchecked: number;
  /** Vaults others share with this account, not accepted yet. */
  offers: VaultOffer[];
}

/** A vault someone shares with this account, to accept or decline. */
export interface VaultOffer {
  vault: string;
  /** The name they gave it. */
  name: string;
  /** The sharing ID of who shared it. */
  from: string;
  role: "owner" | "editor" | "viewer";
  items: number;
  /** How many others are in it. */
  people: number;
}

/** Syncs with the server. The app stays usable meanwhile. */
export function syncVaults(): Promise<Synced> {
  return invoke("sync_vaults");
}

/** The vaults as this device has them, without waiting for the server. */
export function localVaults(): Promise<Synced> {
  return invoke("local_vaults");
}

/** One version of an item in a conflict. */
export interface ConflictVersion {
  deleted: boolean;
  changed_ms: number;
  /** The fields that differ from the other version. */
  fields: (FieldView & { index: number })[];
}

/** An item changed both on this device while offline and elsewhere. */
export interface Conflict {
  vault: string;
  item: string;
  title: string;
  mine: ConflictVersion;
  theirs: ConflictVersion;
}

export function pendingChanges(): Promise<{ waiting: number; conflicts: Conflict[] }> {
  return invoke("pending_changes");
}

export function conflictField(vault: string, item: string, mine: boolean, index: number): Promise<string> {
  return invoke<string>("conflict_field", { vault, item, mine, index });
}

export function resolveConflict(vault: string, item: string, keep: "mine" | "theirs" | "both"): Promise<void> {
  return invoke("resolve_conflict", { vault, item, keep });
}

// `owner` reads the vaults of an account opened as its trusted contact.

export function listItems(vault: string, owner?: string): Promise<ItemSummary[]> {
  return invoke<ItemSummary[]>("list_items", { vault, owner: owner ?? null });
}

export function getItem(vault: string, item: string, owner?: string): Promise<ItemView> {
  return invoke<ItemView>("get_item", { vault, item, owner: owner ?? null });
}

export function revealField(
  vault: string,
  item: string,
  index: number,
  owner?: string,
): Promise<string> {
  return invoke<string>("reveal_field", { vault, item, index, owner: owner ?? null });
}

export function copyField(
  vault: string,
  item: string,
  index: number,
  owner?: string,
): Promise<void> {
  return invoke<void>("copy_field", { vault, item, index, owner: owner ?? null });
}

export function saveItem(vault: string, item: string | null, input: ItemInput): Promise<string> {
  return invoke<string>("save_item", { vault, item, input });
}

export function deleteItem(vault: string, item: string): Promise<void> {
  return invoke<void>("delete_item", { vault, item });
}

export type GeneratorOptions =
  | { kind: "random"; length: number; digits: boolean; symbols: boolean }
  | { kind: "passphrase"; words: number; separator: string; capitalise: boolean; number: boolean }
  | { kind: "site"; url: string };

export interface Generated {
  password: string;
  bits: number;
  label: string;
  /** Made to fit the site's own rules. */
  fits_site: boolean;
}

export const DEFAULT_GENERATOR: GeneratorOptions = {
  kind: "random",
  length: 20,
  digits: true,
  symbols: true,
};

export function generatePassword(options: GeneratorOptions = DEFAULT_GENERATOR): Promise<Generated> {
  return invoke<Generated>("generate_password", { options });
}

export function copyText(text: string): Promise<void> {
  return invoke<void>("copy_text", { text });
}

export interface Member {
  sharing_id: string;
  role: "owner" | "editor" | "viewer";
  you: boolean;
}

export interface LookedUp {
  sharing_id: string;
  safety_number: string[];
}

export function mySharingId(): Promise<string> {
  return invoke<string>("my_sharing_id");
}

export function vaultMembers(vault: string): Promise<Member[]> {
  return invoke<Member[]>("vault_members", { vault });
}

export function lookUpMember(vault: string, sharingId: string): Promise<LookedUp> {
  return invoke<LookedUp>("look_up_member", { vault, sharingId });
}

export function shareVault(
  vault: string,
  sharingId: string,
  role: "editor" | "viewer",
): Promise<Member[]> {
  return invoke<Member[]>("share_vault", { vault, sharingId, role });
}

export function compareSafetyNumber(sharingId: string): Promise<LookedUp> {
  return invoke<LookedUp>("compare_safety_number", { sharingId });
}

export interface ImportPreview {
  source: string;
  logins: number;
  notes: number;
  /** Cards, identities and other items. */
  others: number;
  skipped: number;
  /** Different folders and tags, kept as tags. */
  folders: number;
  /** Custom fields, kept as hidden fields. */
  custom_fields: number;
  sample: string[];
}

export interface ImportProgress {
  running: boolean;
  done: number;
  total: number;
  waiting_seconds: number | null;
  error: string | null;
  finished: boolean;
}

export function importChooseFile(): Promise<{
  file_name: string;
  preview: ImportPreview;
  can_delete: boolean;
  /** A BlackBoxus export or KeePass database: open it with importOpenExport first. */
  needs_password: boolean;
  /** Which password: the export's, or the KeePass database's master password. */
  password_for: "blackboxus" | "keepass" | "";
} | null> {
  return invoke("import_choose_file");
}

/** Opens a chosen BlackBoxus export or KeePass database with its password. */
export function importOpenExport(password: string): Promise<ImportPreview> {
  return invoke<ImportPreview>("import_open_export", { password });
}

export interface ExportDone {
  vaults: number;
  items: number;
  /** Items left out because they need a newer version of the app. */
  left_out: number;
}

/** Today's date where the person is, YYYY-MM-DD. */
function today(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** Exports every vault to a file the person picks; null if they cancelled. */
export function exportVaults(request: {
  format: "encrypted" | "csv";
  master: string;
  password?: string;
  confirm?: string;
}): Promise<ExportDone | null> {
  return invoke<ExportDone | null>("export_vaults", { request: { ...request, day: today() } });
}

/** How many of the chosen file's items are already in `vault` and will be left out. */
export function importDuplicates(vault: string): Promise<number> {
  return invoke<number>("import_duplicates", { vault });
}

export function importStart(vault: string): Promise<void> {
  return invoke<void>("import_start", { vault });
}

export function importProgress(): Promise<ImportProgress> {
  return invoke<ImportProgress>("import_progress");
}

export function importFinish(deleteFile: boolean): Promise<void> {
  return invoke<void>("import_finish", { deleteFile });
}

export function helloEnable(): Promise<AppStatus> {
  return invoke<AppStatus>("hello_enable");
}

export function helloDisable(): Promise<AppStatus> {
  return invoke<AppStatus>("hello_disable");
}

export function unlockWithHello(): Promise<AppStatus> {
  return invoke<AppStatus>("unlock_with_hello");
}

export interface TotpCode {
  code: string;
  period: number;
  remaining: number;
}

export function totpCode(
  vault: string,
  item: string,
  index: number,
  owner?: string,
): Promise<TotpCode> {
  return invoke<TotpCode>("totp_code", { vault, item, index, owner: owner ?? null });
}

export interface Settings {
  /** Changed only with setBrowserIntegration. */
  browser_integration?: boolean;
  auto_lock_minutes: number;
  /** Seconds before a copied password or code is cleared: 15, 30, 60, 90 or 120. */
  clipboard_seconds: number;
  /** Whether a shortcut opens quick search from any app. */
  quick_search?: boolean;
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

/** Changes only the settings named; the rest stay as they are. */
export function setSettings(settings: Partial<Settings>): Promise<Settings> {
  return invoke<Settings>("set_settings", { settings });
}

export function showEmergencyKit(password: string): Promise<EmergencyKit> {
  return invoke<EmergencyKit>("show_emergency_kit", { password });
}

/** Locks, and uses another account on this computer. */
export function switchAccount(id: string): Promise<AppStatus> {
  return invoke<AppStatus>("switch_account", { id });
}

/** Locks, and gets ready for another account to be signed in to or made. */
export function addAccount(): Promise<AppStatus> {
  return invoke<AppStatus>("add_account");
}

export function signOut(): Promise<AppStatus> {
  return invoke<AppStatus>("sign_out");
}

export function changeMemberRole(
  vault: string,
  sharingId: string,
  role: Member["role"],
): Promise<Member[]> {
  return invoke<Member[]>("change_member_role", { vault, sharingId, role });
}

export function removeMember(vault: string, sharingId: string): Promise<Member[]> {
  return invoke<Member[]>("remove_member", { vault, sharingId });
}

/** Whether an account can be made with an address (sign-up, step 1). */
export function emailAvailable(email: string): Promise<boolean> {
  return invoke<boolean>("email_available", { email });
}

/** Deletes a vault for good, after the master password; the vaults left. */
export function deleteVault(vault: string, password: string): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("delete_vault", { vault, password });
}

/** Accepts a vault someone shares with this account; the vaults with it. */
export function acceptOffer(vault: string): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("accept_offer", { vault });
}

/** Declines a vault someone shares with this account. */
export function declineOffer(vault: string): Promise<void> {
  return invoke<void>("decline_offer", { vault });
}

export function leaveVault(vault: string): Promise<void> {
  return invoke<void>("leave_vault", { vault });
}

export function recoveryKeyStatus(): Promise<boolean> {
  return invoke<boolean>("recovery_key_status");
}

export function createRecoveryKey(password: string): Promise<EmergencyKit> {
  return invoke<EmergencyKit>("create_recovery_key", { password });
}

export function removeRecoveryKey(password: string): Promise<void> {
  return invoke<void>("remove_recovery_key", { password });
}

export function changePassword(current: string, password: string, confirm: string): Promise<void> {
  return invoke<void>("change_password", { current, password, confirm });
}

export function recoverAccount(
  email: string,
  recoveryKey: string,
  password: string,
  confirm: string,
): Promise<Created> {
  return invoke<Created>("recover_account", { email, recoveryKey, password, confirm });
}

/** Where new things can go (crates/app-core/src/save_to.rs). */
export interface SaveTo {
  vaults: { id: string; name: string; shared: boolean }[];
  chosen: string | null;
}

/** The vaults new things can go to, and the usual one. */
export function saveTo(): Promise<SaveTo> {
  return invoke<SaveTo>("save_to");
}

export function setSaveTo(vault: string): Promise<SaveTo> {
  return invoke<SaveTo>("set_save_to", { vault });
}

export function createVault(name: string): Promise<{ id: string; vaults: VaultSummary[] }> {
  return invoke<{ id: string; vaults: VaultSummary[] }>("create_vault", { name });
}

export function renameVault(vault: string, name: string): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("rename_vault", { vault, name });
}

export interface BrowserPairing {
  id: string;
  browser: string;
  created_ms: number;
}

export interface PairingRequest {
  browser: string;
  code: string;
}

export interface BrowserStatus {
  enabled: boolean;
  pairings: BrowserPairing[];
  pending: PairingRequest | null;
}

export function browserStatus(): Promise<BrowserStatus> {
  return invoke<BrowserStatus>("browser_status");
}

export function setBrowserIntegration(enabled: boolean): Promise<BrowserStatus> {
  return invoke<BrowserStatus>("set_browser_integration", { enabled });
}

export function answerBrowserPairing(allow: boolean): Promise<void> {
  return invoke<void>("answer_browser_pairing", { allow });
}

export function forgetBrowser(id: string): Promise<BrowserStatus> {
  return invoke<BrowserStatus>("forget_browser", { id });
}

/** Calls `f` whenever a browser asks to pair, or the request ends (null). */
export function onBrowserPairing(f: (request: PairingRequest | null) => void): Promise<() => void> {
  return listen<PairingRequest | null>("browser-pairing", (e) => f(e.payload));
}

/** The quick search shortcut was pressed, in whatever app. */
export function onQuickSearch(f: () => void): Promise<() => void> {
  return listen<null>("quick-search", () => f());
}

/** What the server says changed. Only a hint: syncing checks everything. */
export type ServerHint = { kind: "vault"; id: string } | { kind: "shares" } | { kind: "emergency" };

/** Calls `f` for each hint the server sends while unlocked and online. */
export function onServerHint(f: (hint: ServerHint) => void): Promise<() => void> {
  return listen<ServerHint>("server-hint", (e) => f(e.payload));
}

/** Calls `f` after the browser extension saved a login (spec 14.7). */
export function onBrowserSaved(f: () => void): Promise<() => void> {
  return listen("browser-saved", () => f());
}

/**
 * The vaults were locked from outside the window: "elsewhere" when another
 * device asked (spec 12.12).
 */
export function onLockedAway(f: (why: string | null) => void): Promise<() => void> {
  return listen<string | null>("locked-away", (e) => f(e.payload));
}

/** Phones: the app is back on the screen and still unlocked. */
export function onAppBack(f: () => void): Promise<() => void> {
  return listen("app-back", () => f());
}

/** A trusted-contact grant, from either side (spec section 11.4). */
export interface GrantView {
  /** The other person's sharing ID. */
  sharing_id: string;
  wait_days: number;
  stage: "idle" | "requested" | "released";
  /** When access opens, if requested (Unix milliseconds). */
  release_at_ms: number | null;
}

export interface EmergencyView {
  /** The trusted contact this account named. */
  contact: GrantView | null;
  /** People who named this account as their trusted contact. */
  received: GrantView[];
}

export function emergencyStatus(): Promise<EmergencyView> {
  return invoke<EmergencyView>("emergency_status");
}

export function lookUpContact(sharingId: string): Promise<LookedUp> {
  return invoke<LookedUp>("look_up_contact", { sharingId });
}

export function setTrustedContact(
  sharingId: string,
  waitDays: number,
  password: string,
): Promise<EmergencyView> {
  return invoke<EmergencyView>("set_trusted_contact", { sharingId, waitDays, password });
}

export function removeTrustedContact(): Promise<EmergencyView> {
  return invoke<EmergencyView>("remove_trusted_contact");
}

export function denyEmergency(sharingId: string): Promise<EmergencyView> {
  return invoke<EmergencyView>("deny_emergency", { sharingId });
}

export function requestEmergency(sharingId: string): Promise<EmergencyView> {
  return invoke<EmergencyView>("request_emergency", { sharingId });
}

export function openEmergency(sharingId: string): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("open_emergency", { sharingId });
}

export function closeEmergency(): Promise<void> {
  return invoke<void>("close_emergency");
}

/** A login that needs attention in the Security tab. */
export interface HealthFinding {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  subtitle: string;
  weak: boolean;
  /** How many other logins use the same password. */
  reused: number;
  /** Times seen in known breaches, if checked and found. */
  leaked: number | null;
  /** Its change-by date, if that has come or is within 30 days. */
  due: string | null;
  /** The change-by date has come. */
  overdue: boolean;
}

/** A login with advice about its website: it offers one-time codes the login
 *  doesn't have yet, or it is saved without https. */
export interface SiteAdvice {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  subtitle: string;
  site: string;
}

/** A card or document that has run out or soon will. */
export interface CardDue {
  vault: string;
  vault_name: string;
  item: string;
  title: string;
  /** The last month it works, YYYY-MM. */
  month: string;
  /** The day it runs out, for anything but a card. */
  date: string | null;
  expired: boolean;
}

export interface Health {
  logins: number;
  findings: HealthFinding[];
  leaks_checked: boolean;
  score: number;
  /** Advice, not counted in the score. */
  two_step: SiteAdvice[];
  /** Advice: websites saved without https. */
  insecure: SiteAdvice[];
  /** Advice: cards and documents that have run out or soon will. */
  cards: CardDue[];
}

/** Checks saved passwords on this device. With `checkLeaks`, also asks
 *  Have I Been Pwned using the first 5 characters of each SHA-1 hash. */
export function passwordHealth(checkLeaks: boolean): Promise<Health> {
  return invoke<Health>("password_health", { checkLeaks });
}

/** Opens an item's website in the browser (http and https only). */
export function openWebsite(vault: string, item: string): Promise<void> {
  return invoke<void>("open_website", { vault, item });
}

/** One device signed in to the account. */
export interface Device {
  id: string;
  /** Platform and app version, such as "Android · BlackBoxus 1.0.0"; empty if unknown. */
  label: string;
  signed_in_ms: number;
  last_used_ms: number;
  /** This device. */
  current: boolean;
  /** The trusted contact's read-only access. */
  read_only: boolean;
}

/** The account's signed-in devices, most recently used first. Needs a connection. */
export function listDevices(): Promise<Device[]> {
  return invoke<Device[]>("list_devices");
}

/** Signs one other device out; it asks for the master password next time. */
export function signOutDevice(id: string): Promise<void> {
  return invoke<void>("sign_out_device", { id });
}

/** Signs out every device but this one. Returns how many. */
/** Locks every other device: now, or once it's online. */
export function lockOtherDevices(): Promise<void> {
  return invoke("lock_other_devices");
}

/** Signs out every device but this one; answers how many. */
export function signOutOtherDevices(): Promise<number> {
  return invoke<number>("sign_out_other_devices");
}

/** How a device is named in the list: its platform, such as "Windows". */
export function deviceName(d: Device): string {
  if (d.read_only) return "Trusted contact (read-only)";
  const [first = "", rest] = d.label.split(" · ");
  if (rest) return first;
  return first || "An older BlackBoxus app";
}

/** The app and version a device signed in with, such as "BlackBoxus 1.0.0". */
export function deviceApp(d: Device): string {
  const parts = d.label.split(" · ");
  return parts[parts.length - 1] ?? "";
}

/** "Active now", "Used 3 hours ago", "Used 2 days ago" or a date. */
export function deviceLastUsed(ms: number, now = Date.now()): string {
  const hours = Math.floor((now - ms) / 3_600_000);
  if (hours < 1) return "Active in the last hour";
  if (hours < 24) return `Used ${hours} ${hours === 1 ? "hour" : "hours"} ago`;
  const days = Math.floor(hours / 24);
  if (days < 14) return `Used ${days} ${days === 1 ? "day" : "days"} ago`;
  return `Last used ${new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}`;
}

/** A share link just made. Shown once: its key isn't kept anywhere. */
export interface LinkMade {
  url: string;
  expires_ms: number;
  max_views: number;
}

/** One of the account's live share links. */
export interface ShareLink {
  id: string;
  created_ms: number;
  expires_ms: number;
  views: number;
  max_views: number;
}

/**
 * Makes a share link for some fields of an item, numbered as in the item
 * pane. Lasts `hours` (1 to 720) or `maxViews` openings (1 to 100).
 */
export function createShareLink(
  vault: string,
  item: string,
  fields: number[],
  hours: number,
  maxViews: number,
): Promise<LinkMade> {
  return invoke<LinkMade>("create_share_link", { vault, item, fields, hours, maxViews });
}

/** The account's live share links, newest first. */
export function listShareLinks(): Promise<ShareLink[]> {
  return invoke<ShareLink[]>("list_share_links");
}

/** Stops a share link working. */
export function deleteShareLink(id: string): Promise<void> {
  return invoke<void>("delete_share_link", { id });
}

/** Choices for how long a share link lasts, in hours. */
export const LINK_HOURS: [number, string][] = [
  [1, "1 hour"],
  [24, "1 day"],
  [168, "7 days"],
  [720, "30 days"],
];

/** Choices for how many times a share link opens. */
export const LINK_VIEWS: [number, string][] = [
  [1, "Once"],
  [5, "5 times"],
  [100, "100 times"],
];

/** Picks a file (up to 5 MB) and attaches it to an item. False if cancelled. */
export function addAttachment(vault: string, item: string): Promise<boolean> {
  return invoke<boolean>("add_attachment", { vault, item });
}

/** Saves an attached file where the user chooses. False if cancelled. */
export function saveAttachment(vault: string, item: string, index: number, owner?: string): Promise<boolean> {
  return invoke<boolean>("save_attachment", { vault, item, index, owner });
}

export interface Picture {
  name: string;
  mime: string;
  /** Standard Base64. */
  data: string;
}

/** An attached picture, to look at. Only ever in memory. */
export function viewAttachment(vault: string, item: string, index: number, owner?: string): Promise<Picture> {
  return invoke<Picture>("view_attachment", { vault, item, index, owner });
}

/** Whether a file's name is one of a picture the window can show. */
export function isPicture(name: string): boolean {
  return /\.(png|jpe?g|gif|webp)$/i.test(name);
}

/** Removes an attached file from the item and the server. */
export function removeAttachment(vault: string, item: string, index: number): Promise<void> {
  return invoke<void>("remove_attachment", { vault, item, index });
}

/** "12 KB", "3.4 MB". */
export function fileSize(bytes: number): string {
  if (bytes < 1000) return `${bytes} bytes`;
  if (bytes < 1_000_000) return `${Math.round(bytes / 1000)} KB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

/** A newer published version, such as "0.3.1", or null. */
export function checkForUpdate(): Promise<string | null> {
  return invoke<string | null>("check_for_update");
}

/** Sends feedback, not linked to the account. */
export function sendFeedback(kind: "problem" | "idea" | "other", message: string): Promise<void> {
  return invoke<void>("send_feedback", { kind, message });
}

/** A page of the website the app can open. */
export type SitePage = "download" | "whats-new" | "privacy" | "security" | "source";

/** Opens one of the website's pages in the browser. */
export function openSitePage(page: SitePage): Promise<void> {
  return invoke<void>("open_site_page", { page });
}

const UPDATE_KEY = "blackboxus.update-check";

/**
 * Checks for a newer version at most once a day, remembering the answer on
 * this device. Never throws: a failed check just finds nothing.
 */
/**
 * Downloads, checks and runs the newest version itself, where this app
 * can (Windows, the Linux AppImage); the app then closes. False when it can't, and the
 * download page should open instead.
 */
export function installUpdate(): Promise<boolean> {
  return invoke<boolean>("install_update");
}

export async function dailyUpdateCheck(): Promise<string | null> {
  let kept: { at: number; version: string | null } | null = null;
  try {
    kept = JSON.parse(localStorage.getItem(UPDATE_KEY) ?? "null");
  } catch {
    kept = null;
  }
  if (kept && Date.now() - kept.at < 86_400_000) return kept.version;
  try {
    const version = await checkForUpdate();
    try {
      localStorage.setItem(UPDATE_KEY, JSON.stringify({ at: Date.now(), version }));
    } catch {
      // Checked again next time.
    }
    return version;
  } catch {
    return null;
  }
}

// ----- Account settings (spec sections 4.8 to 4.10) ---------------------

/** Moves the account to a new email address. Resolves to whether a
 *  recovery key was removed by it (a new one should then be made). */
export function changeEmail(email: string, password: string): Promise<boolean> {
  return invoke<boolean>("change_email", { email, password });
}

/** A new Secret Key for the account: the new Emergency Kit to write down. */
export function newSecretKey(password: string): Promise<EmergencyKit> {
  return invoke<EmergencyKit>("new_secret_key", { password });
}

export interface TwoStepStatus {
  enabled: boolean;
  backup_codes_left: number;
  /** Security keys, oldest first. */
  keys: SecurityKey[];
}

export interface SecurityKey {
  id: string;
  added_ms: number;
}

/** Whether the sign-in waiting for its code can use a security key instead. */
export function signInHasKey(): Promise<boolean> {
  return invoke<boolean>("sign_in_has_key");
}

/** Waits for a security key to be touched. Resolves to its answer, given in
 *  place of the code; fails with `key_pin_needed` when it wants its PIN. */
export function signInKey(pin?: string): Promise<string> {
  return invoke<string>("sign_in_key", { pin: pin ?? null });
}

/** Adds a security key, once the password is right and the key is touched. */
export function securityKeyAdd(password: string, pin?: string): Promise<void> {
  return invoke<void>("security_key_add", { password, pin: pin ?? null });
}

export function securityKeyCancel(): Promise<void> {
  return invoke<void>("security_key_cancel");
}

export function securityKeyRemove(password: string, id: string): Promise<void> {
  return invoke<void>("security_key_remove", { password, id });
}

export function twoStepStatus(): Promise<TwoStepStatus> {
  return invoke<TwoStepStatus>("two_step_status");
}

export interface TwoStepSetup {
  setup: { secret: string; link: string };
  /** The link as a QR code, an SVG drawing. */
  qr: string;
}

/** A new authenticator secret to scan or type into an authenticator app. */
export function twoStepSetup(): Promise<TwoStepSetup> {
  return invoke<TwoStepSetup>("two_step_setup");
}

/** Turns two-step login on; resolves to the backup codes, shown once. */
export function twoStepTurnOn(password: string, code: string): Promise<string[]> {
  return invoke<string[]>("two_step_turn_on", { password, code });
}

export function twoStepTurnOff(password: string): Promise<void> {
  return invoke<void>("two_step_turn_off", { password });
}

/** New backup codes, replacing any left. */
export function twoStepNewCodes(password: string): Promise<string[]> {
  return invoke<string[]>("two_step_new_codes", { password });
}

export interface SignInEntry {
  at_ms: number;
  /** Platform and app version, such as "Android · BlackBoxus 1.0.0". */
  device: string;
  outcome: "signed_in" | "new_device" | "wrong_password" | "wrong_code";
}

export function signInHistory(): Promise<SignInEntry[]> {
  return invoke<SignInEntry[]>("sign_in_history");
}

export interface SignInNotice {
  /** The session, to sign it out with signOutDevice. */
  id: string;
  label: string;
  signed_in_ms: number;
}

/** New devices that signed in and haven't been seen on this one. */
export function signInNotices(): Promise<SignInNotice[]> {
  return invoke<SignInNotice[]>("sign_in_notices");
}

export function signInNoticesSeen(untilMs: number): Promise<void> {
  return invoke<void>("sign_in_notices_seen", { untilMs });
}

// ----- Adding this computer from a signed-in phone (spec section 10.3) --

export interface DeviceCode {
  code: string;
  seconds: number;
  /** The code as a QR code, an SVG drawing. */
  qr: string;
}

export type DeviceProgress =
  | { status: "waiting" }
  | { status: "ready"; email: string }
  | { status: "expired" };

export function deviceCode(): Promise<DeviceCode> {
  return invoke<DeviceCode>("device_code");
}

export function deviceCodeCheck(): Promise<DeviceProgress> {
  return invoke<DeviceProgress>("device_code_check");
}

export function deviceCodeSignIn(password: string, code?: string): Promise<AppStatus> {
  return invoke<AppStatus>("device_code_sign_in", { password, code: code ?? null });
}

export function deviceCodeCancel(): Promise<void> {
  return invoke<void>("device_code_cancel");
}

const LAST_VAULT_KEY = "last-vault";

/** Notes the vault last open on this computer: only its random ID. */
export function rememberVault(id: string) {
  try {
    localStorage.setItem(LAST_VAULT_KEY, id);
  } catch {
    // The next start opens "Personal".
  }
}

/** The vault to open first: the one last open here, else the account's own
 *  "Personal", else the first in the list (its own ones come first). */
export function startVault(vaults: VaultSummary[]): string | null {
  let last: string | null = null;
  try {
    last = localStorage.getItem(LAST_VAULT_KEY);
  } catch {
    // As if none was open before.
  }
  const start = vaults.find((v) => v.id === last) ?? vaults.find((v) => v.mine && v.name === "Personal") ?? vaults[0];
  return start?.id ?? null;
}
