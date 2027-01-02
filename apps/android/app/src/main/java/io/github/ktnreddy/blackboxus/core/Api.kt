package io.github.ktnreddy.blackboxus.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.serializer

// Typed calls into the shared Rust code, as the desktop's lib/api.ts. The
// shapes mirror app_core's; fields the screens don't need are left out
// and ignored.

internal val json = Json { ignoreUnknownKeys = true; explicitNulls = false }

/** Builds a command's arguments: strings, numbers, booleans, null or JSON. */
fun args(vararg pairs: Pair<String, Any?>): JsonObject = JsonObject(
    pairs.associate { (k, v) ->
        k to when (v) {
            null -> JsonNull
            is JsonElement -> v
            is String -> JsonPrimitive(v)
            is Number -> JsonPrimitive(v)
            is Boolean -> JsonPrimitive(v)
            else -> error("can't send $v")
        }
    },
)

/** Runs [command] off the main thread and reads its answer as [T]. */
suspend fun <T> request(command: String, args: JsonObject, reader: KSerializer<T>): T =
    withContext(Dispatchers.IO) { json.decodeFromJsonElement(reader, call(command, args)) }

/** Runs [command] off the main thread and reads its answer as [T]. */
suspend inline fun <reified T> request(command: String, args: JsonObject = JsonObject(emptyMap())): T =
    request(command, args, serializer<T>())

/** Runs [command] off the main thread, for commands that answer nothing. */
suspend fun perform(command: String, args: JsonObject = JsonObject(emptyMap())) {
    withContext(Dispatchers.IO) { call(command, args) }
}

@Serializable
data class AccountView(val email: String)

/**
 * A site's logo as the core draws it (crates/app-core/src/logos.rs): a
 * square PNG, base64, and its tile, "light" (white), "dark", or "full"
 * (the logo fills the tile).
 */
@Serializable
data class SiteLogo(val png: String, val tile: String = "light", val fill: String? = null)

@Serializable
data class HelloStatus(
    val available: Boolean = false,
    val enabled: Boolean = false,
    val needs_password: Boolean = false,
    val setup_needed: Boolean = false,
    val kind: String = "fingerprint",
)

/** One of the accounts on this phone. */
@Serializable
data class AccountChoice(val id: String, val email: String, val active: Boolean = false)

@Serializable
data class AppStatus(
    val version: String = "",
    val server: String = "",
    val account: AccountView? = null,
    /** Every account on this phone; none is in use while one is being added. */
    val accounts: List<AccountChoice> = emptyList(),
    val locked: Boolean = true,
    val offline: Boolean = false,
    val hello: HelloStatus = HelloStatus(),
    val deletion_cancelled: Boolean = false,
)

@Serializable
data class Rating(
    val score: Int,
    val label: String,
    val acceptable: Boolean,
    val chars: Int,
    val min_chars: Int,
    val hint: String? = null,
    val guess_time: String = "",
)

@Serializable
data class KitView(
    val email: String,
    val server: String,
    val secret_key: String,
    val recovery_key: String? = null,
)

@Serializable
data class Created(val status: AppStatus, val kit: KitView)

@Serializable
data class VaultSummary(
    val id: String,
    val name: String,
    val items: Int = 0,
    val writable: Boolean = false,
    val owner: Boolean = false,
    /** This account created it, rather than being made an owner later. */
    val mine: Boolean = false,
    val shared: Boolean = false,
    val newer: Int = 0,
)

/** What moving items did: how many went, and how many stayed for their files. */
@Serializable
data class Moved(val moved: Int = 0, val with_files: Int = 0)

@Serializable
data class ItemSummary(
    val id: String,
    @kotlinx.serialization.SerialName("type") val type: String,
    val title: String,
    val subtitle: String = "",
    val modified_ms: Long = 0,
    val has_code: Boolean = false,
    val attachments: Int = 0,
    val site: String? = null,
    /** The name of the site's logo, if there's one (ui/SiteLogos.kt). */
    val logo: String? = null,
    /** `new`, `edited` or `conflict`, for changes not yet synced. */
    val pending: String? = null,
    val favorite: Boolean = false,
    val tags: List<String> = emptyList(),
    val expires: String? = null,
    /** The last day it's good for: a card's month's end, or the date above. */
    val due: String? = null,
    val trashed_ms: Long? = null,
    val archived_ms: Long? = null,
)

@Serializable
data class FieldView(
    val kind: String,
    val label: String = "",
    val value: String? = null,
    val concealed: Boolean = false,
)

/** What a field held before it was changed or removed. */
@Serializable
data class OldValue(val at_ms: Long, val kind: String, val label: String = "", val value: String? = null, val concealed: Boolean = false)

@Serializable
data class ItemView(
    val id: String,
    @kotlinx.serialization.SerialName("type") val type: String,
    val title: String,
    /** The name of the site's logo, if there's one (ui/SiteLogos.kt). */
    val logo: String? = null,
    val fields: List<FieldView> = emptyList(),
    val created_ms: Long = 0,
    val modified_ms: Long = 0,
    val favorite: Boolean = false,
    val tags: List<String> = emptyList(),
    val expires: String? = null,
    val trashed_ms: Long? = null,
    val archived_ms: Long? = null,
    /** When old passwords were replaced, newest first. */
    val history: List<OldValue> = emptyList(),
    val attachments: List<AttachmentView> = emptyList(),
    /** The login's passkey: its site and account, never its key. */
    val passkey: PasskeyView? = null,
)

@Serializable
data class AttachmentView(val name: String, val size: Long = 0)

@Serializable
data class PasskeyView(val site: String, val user_name: String = "", val display_name: String = "")

@Serializable
data class TotpCode(val code: String, val period: Int = 30, val remaining: Int = 0)

@Serializable
data class Generated(
    val password: String, val bits: Int = 0, val label: String = "",
    /** Made to fit the site's own rules. */
    val fits_site: Boolean = false,
)

/** An attached picture. */
@Serializable
class Picture(val name: String, val mime: String, val data: String)

/** A field as typed into the edit form. */
@Serializable
data class FieldInput(val kind: String, val label: String = "", val value: String)

/** An item as typed into the edit form. */
@Serializable
data class ItemInput(
    @kotlinx.serialization.SerialName("type") val type: String,
    val title: String,
    val fields: List<FieldInput>,
    val tags: List<String>? = null,
    val expires: String? = null,
)

@Serializable
data class Finding(
    val vault: String,
    val vault_name: String = "",
    val item: String,
    val title: String,
    val subtitle: String = "",
    val weak: Boolean = false,
    val reused: Int = 0,
    val leaked: Long? = null,
    val due: String? = null,
    val overdue: Boolean = false,
)

@Serializable
data class SiteAdvice(val vault: String, val vault_name: String = "", val item: String, val title: String, val subtitle: String = "", val site: String = "")

/** A card that has expired or soon will; [month] is the last it works, YYYY-MM. */
@Serializable
data class CardDue(
    val vault: String, val vault_name: String = "", val item: String, val title: String,
    val month: String = "",
    /** The day it runs out, for anything but a card. */
    val date: String? = null,
    val expired: Boolean = false,
)

/** A vault something new can be saved in. */
@Serializable
data class SaveTarget(val id: String, val name: String, val shared: Boolean = false)

/**
 * Where something new can go, and the vault to start with. With [update],
 * that vault has the login already, and it gets the new password there.
 */
@Serializable
data class SaveTo(val vaults: List<SaveTarget> = emptyList(), val chosen: String? = null, val update: String? = null)

/** What was dropped in and still waits, and whether more can be. */
@Serializable
data class DropsWaiting(val count: Int = 0, val ready: Boolean = false)

/** What became items after unlocking. */
@Serializable
data class DropsFiled(val count: Int = 0, val vault: String = "", val waiting: Int = 0)

@Serializable
data class Health(
    val logins: Int = 0,
    val findings: List<Finding> = emptyList(),
    val leaks_checked: Boolean = false,
    val score: Int = 0,
    val two_step: List<SiteAdvice> = emptyList(),
    val insecure: List<SiteAdvice> = emptyList(),
    val cards: List<CardDue> = emptyList(),
)

@Serializable
data class DeviceView(
    val id: String,
    val label: String = "",
    val signed_in_ms: Long = 0,
    val last_used_ms: Long = 0,
    val current: Boolean = false,
    val read_only: Boolean = false,
)

/** A sign-in from a device the account hadn't used before. */
@Serializable
data class SignInNotice(val id: String, val label: String = "", val signed_in_ms: Long = 0)

/** The QR code a new device shows, to be added by a signed-in one. */
@Serializable
data class DeviceCode(val code: String, val seconds: Long = 300)

/** Where adding this device has got to: waiting, ready (with the email) or expired. */
@Serializable
data class DeviceCodeProgress(val status: String, val email: String = "")

@Serializable
data class TwoStepStatus(
    val enabled: Boolean = false,
    val backup_codes_left: Int = 0,
    /** Security keys, oldest first. */
    val keys: List<SecurityKey> = emptyList(),
)

@Serializable
data class SecurityKey(val id: String, val added_ms: Long)

/** What a security key is asked; every value but [rp_id] is base64url. */
@Serializable
data class KeyAsk(val rp_id: String, val client_data: String, val client_data_hash: String, val keys: List<String> = emptyList())

@Serializable
data class TwoStepSetup(val secret: String, val link: String)

@Serializable
data class SignInEntry(val at_ms: Long, val device: String = "", val outcome: String = "")

@Serializable
data class EmailChanged(val had_recovery_key: Boolean = false)

@Serializable
data class TransferExport(val json: String, val items: Int = 0)

@Serializable
data class ShareLinkView(val id: String, val created_ms: Long = 0, val expires_ms: Long = 0, val views: Int = 0, val max_views: Int = 0)

@Serializable
data class ImportPreview(
    val source: String = "",
    val logins: Int = 0,
    val notes: Int = 0,
    val others: Int = 0,
    val skipped: Int = 0,
    val folders: Int = 0,
)

@Serializable
data class ImportChosen(
    val file_name: String = "",
    val preview: ImportPreview = ImportPreview(),
    val needs_password: Boolean = false,
    val password_for: String = "",
)

@Serializable
data class ImportProgress(
    val running: Boolean = false,
    val done: Int = 0,
    val total: Int = 0,
    val waiting_seconds: Long? = null,
    val error: String? = null,
    val finished: Boolean = false,
)

@Serializable
data class ExportDone(val vaults: Int = 0, val items: Int = 0, val left_out: Int = 0)

@Serializable
data class UpdateOffer(val version: String, val name: String = "", val size: Long = 0)

@Serializable
data class MemberView(val sharing_id: String, val role: String = "viewer", val you: Boolean = false)

@Serializable
data class NewVault(val id: String, val vaults: List<VaultSummary> = emptyList())

@Serializable
data class LinkMade(val url: String, val expires_ms: Long = 0, val max_views: Int = 1)

@Serializable
data class LookedUp(val sharing_id: String, val safety_number: List<String> = emptyList())

@Serializable
data class EmergencyView(val contact: GrantView? = null, val received: List<GrantView> = emptyList())

@Serializable
data class GrantView(
    val sharing_id: String,
    val wait_days: Int = 0,
    val stage: String = "",
    val release_at_ms: Long? = null,
)

@Serializable
data class Synced(
    val vaults: List<VaultSummary> = emptyList(),
    val offline: Boolean = false,
    val unknown_keys: Boolean = false,
    val emergency_request: GrantView? = null,
    val waiting: Int = 0,
    val conflicts: Int = 0,
    /** Vaults that couldn't be checked, so are missing or out of date here. */
    val unchecked: Int = 0,
    /** Vaults others share with this account, not accepted yet. */
    val offers: List<VaultOffer> = emptyList(),
)

/** A vault someone shares with this account, to accept or decline. */
@Serializable
data class VaultOffer(
    val vault: String,
    /** The name they gave it. */
    val name: String,
    /** The sharing ID of who shared it. */
    val from: String,
    val role: String,
    val items: Int = 0,
    /** How many others are in it. */
    val people: Int = 1,
)

@Serializable
data class VersionField(
    val index: Int,
    val kind: String,
    val label: String = "",
    val value: String? = null,
    val concealed: Boolean = false,
)

@Serializable
data class Version(val deleted: Boolean = false, val changed_ms: Long = 0, val fields: List<VersionField> = emptyList())

@Serializable
data class ConflictView(val vault: String, val item: String, val title: String = "", val mine: Version = Version(), val theirs: Version = Version())

@Serializable
data class PendingView(val waiting: Int = 0, val conflicts: List<ConflictView> = emptyList())

@Serializable
data class Settings(
    val auto_lock_minutes: Int = 10,
    val clipboard_seconds: Int = 30,
    val allow_screenshots: Boolean = false,
    val never_save: List<String> = emptyList(),
    val passkey_upgrades: Boolean = true,
)

/** The calls the screens make. */
object Api {
    suspend fun status(): AppStatus = request("app_status")

    suspend fun ratePassword(password: String, email: String): Rating =
        request("rate_password", args("password" to password, "email" to email))

    suspend fun createAccount(email: String, password: String, confirm: String): Created =
        request("create_account", args("email" to email, "password" to password, "confirm" to confirm))

    suspend fun signIn(email: String, secretKey: String, password: String, code: String? = null): AppStatus =
        request("sign_in", args("email" to email, "secret_key" to secretKey, "password" to password, "code" to code))

    suspend fun recoverAccount(email: String, recoveryKey: String, password: String, confirm: String): Created =
        request(
            "recover_account",
            args("email" to email, "recovery_key" to recoveryKey, "password" to password, "confirm" to confirm),
        )

    /** [code]: the two-step code, when the last try said one is needed. */
    suspend fun unlock(password: String, code: String? = null): AppStatus =
        request("unlock", args("password" to password, "code" to code))

    suspend fun unlockWithFingerprint(): AppStatus = request("unlock_with_hello")

    suspend fun lock(): AppStatus = request("lock")

    /** Locks, and uses another account on this phone. */
    suspend fun switchAccount(id: String): AppStatus = request("switch_account", args("id" to id))
    /** Locks, and gets ready for another account to be signed in to or made. */
    suspend fun addAccount(): AppStatus = request("add_account")
    suspend fun signOut(): AppStatus = request("sign_out")

    suspend fun sync(): Synced = request("sync_vaults")

    suspend fun localVaults(): Synced = request("local_vaults")

    suspend fun listItems(vault: String): List<ItemSummary> = request("list_items", args("vault" to vault))

    suspend fun getItem(vault: String, item: String): ItemView =
        request("get_item", args("vault" to vault, "item" to item))

    suspend fun copyField(vault: String, item: String, index: Int) =
        perform("copy_field", args("vault" to vault, "item" to item, "index" to index))

    /** `favorite`, `unfavorite`, `trash`, `restore`, `archive` or `unarchive`. */
    suspend fun revealField(vault: String, item: String, index: Int, owner: String? = null): String =
        request("reveal_field", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun revealOldValue(vault: String, item: String, index: Int, owner: String? = null): String =
        request("reveal_old_value", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun copyOldValue(vault: String, item: String, index: Int, owner: String? = null) =
        perform("copy_old_value", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    /** Puts an earlier value back in its field; what it holds now joins the history. */
    suspend fun restoreOldValue(vault: String, item: String, index: Int) =
        perform("restore_old_value", args("vault" to vault, "item" to item, "index" to index))

    suspend fun totpCode(vault: String, item: String, index: Int, owner: String? = null): TotpCode =
        request("totp_code", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun copyText(text: String) = perform("copy_text", args("text" to text))

    /** The item's website, to open in the browser: only http and https. */
    suspend fun website(vault: String, item: String): String =
        request("website", args("vault" to vault, "item" to item))

    /** Attaches the file open on [fd], handed over with `detachFd()`. */
    suspend fun addAttachment(vault: String, item: String, name: String, fd: Int) =
        perform("add_attachment", args("vault" to vault, "item" to item, "name" to name, "fd" to fd))

    /** An attached picture, to look at. Only ever in memory. */
    suspend fun viewAttachment(vault: String, item: String, index: Int): Picture =
        request("view_attachment", args("vault" to vault, "item" to item, "index" to index))

    /** Writes an attached file, decrypted, to [fd] (opened "wt"). */
    suspend fun openAttachment(vault: String, item: String, index: Int, fd: Int, owner: String? = null) =
        perform("open_attachment", args("vault" to vault, "item" to item, "index" to index, "fd" to fd, "owner" to owner))

    suspend fun removeAttachment(vault: String, item: String, index: Int) =
        perform("remove_attachment", args("vault" to vault, "item" to item, "index" to index))

    /** Saves a new item ([item] null) or changes one; returns its ID. */
    suspend fun saveItem(vault: String, item: String?, input: ItemInput): String =
        request("save_item", args("vault" to vault, "item" to item, "input" to json.encodeToJsonElement(ItemInput.serializer(), input)))

    /** Random characters. */
    suspend fun randomPassword(length: Int, digits: Boolean, symbols: Boolean): Generated = request(
        "generate_password",
        args(
            "options" to JsonObject(
                mapOf(
                    "kind" to JsonPrimitive("random"),
                    "length" to JsonPrimitive(length),
                    "digits" to JsonPrimitive(digits),
                    "symbols" to JsonPrimitive(symbols),
                ),
            ),
        ),
    )

    /** Words from the EFF list. */
    suspend fun passphrase(words: Int, separator: String, number: Boolean): Generated = request(
        "generate_password",
        args(
            "options" to JsonObject(
                mapOf(
                    "kind" to JsonPrimitive("passphrase"),
                    "words" to JsonPrimitive(words),
                    "separator" to JsonPrimitive(separator),
                    "capitalise" to JsonPrimitive(false),
                    "number" to JsonPrimitive(number),
                ),
            ),
        ),
    )

    /** The named site logos, drawn [size] pixels square; unknown names are left out. */
    suspend fun siteLogos(names: List<String>, size: Int): Map<String, SiteLogo> =
        request("site_logos", args("names" to kotlinx.serialization.json.JsonArray(names.map { JsonPrimitive(it) }), "size" to size))

    /** What the site at [url] accepts, or a four-word passphrase. */
    suspend fun passwordFor(url: String): Generated = request(
        "generate_password",
        args("options" to JsonObject(mapOf("kind" to JsonPrimitive("site"), "url" to JsonPrimitive(url)))),
    )

    /** A four-word passphrase, as the edit form offers. */
    suspend fun passphrase(): Generated = request(
        "generate_password",
        args(
            "options" to JsonObject(
                mapOf(
                    "kind" to JsonPrimitive("passphrase"),
                    "words" to JsonPrimitive(4),
                    "separator" to JsonPrimitive("-"),
                    "capitalise" to JsonPrimitive(false),
                    "number" to JsonPrimitive(true),
                ),
            ),
        ),
    )

    suspend fun passwordHealth(checkLeaks: Boolean): Health =
        request("password_health", args("check_leaks" to checkLeaks))

    suspend fun setAutoLock(minutes: Int): Settings = updateSettings("auto_lock_minutes" to JsonPrimitive(minutes))

    /** Changes only the settings named; the others stay as they are. */
    suspend fun updateSettings(vararg changes: Pair<String, kotlinx.serialization.json.JsonElement>): Settings =
        request("set_settings", args("settings" to JsonObject(changes.toMap())))

    suspend fun helloEnable(): AppStatus = request("hello_enable")
    suspend fun helloDisable(): AppStatus = request("hello_disable")

    suspend fun mySharingId(): String = request("my_sharing_id")

    suspend fun recoveryKeyStatus(): Boolean = request("recovery_key_status")
    suspend fun createRecoveryKey(password: String): KitView = request("create_recovery_key", args("password" to password))
    suspend fun removeRecoveryKey(password: String) = perform("remove_recovery_key", args("password" to password))
    /** Moves the account to [email]; true if a recovery key stopped working. */
    suspend fun changeEmail(password: String, email: String): Boolean =
        request<EmailChanged>("change_email", args("password" to password, "email" to email)).had_recovery_key

    /** Replaces the Secret Key and returns the new Emergency Kit. */
    suspend fun newSecretKey(password: String): KitView = request("new_secret_key", args("password" to password))

    suspend fun showEmergencyKit(password: String): KitView = request("show_emergency_kit", args("password" to password))
    suspend fun changePassword(current: String, password: String, confirm: String) =
        perform("change_password", args("current" to current, "password" to password, "confirm" to confirm))

    suspend fun emergencyStatus(): EmergencyView = request("emergency_status")

    suspend fun checkForUpdate(): String? = request("check_for_update")

    suspend fun listDevices(): List<DeviceView> = request("list_devices")
    suspend fun signOutDevice(id: String) = perform("sign_out_device", args("id" to id))
    /** Locks every other device: now, or once it's online. */
    suspend fun lockOtherDevices() = perform("lock_other_devices")
    suspend fun signOutOtherDevices(): Long = request("sign_out_other_devices")

    // Drop in (spec 6.12): these work while locked. Each answers with what
    // [putDropAway] knows it by.
    suspend fun dropIn(kind: String, text: String, name: String): String =
        request("drop_in", args("kind" to kind, "text" to text, "name" to name))
    /** Drops in the file open on [fd], handed over with `detachFd()`. */
    suspend fun dropInFile(name: String, fd: Int): String = request("drop_in_file", args("name" to name, "fd" to fd))
    suspend fun dropsWaiting(): DropsWaiting = request("drops_waiting")
    /** Turns them into items; after unlocking. */
    suspend fun putDropsAway(): DropsFiled = request("put_drops_away")
    /** Turns one into an item now, in [vault]. */
    suspend fun putDropAway(id: String, vault: String) = perform("put_drop_away", args("id" to id, "vault" to vault))
    /** The vaults new things can go to, and the usual one. */
    suspend fun saveTo(): SaveTo = request("save_to")
    suspend fun setSaveTo(vault: String): SaveTo = request("set_save_to", args("vault" to vault))

    suspend fun signInNotices(): List<SignInNotice> = request("sign_in_notices")
    suspend fun signInNoticesSeen(untilMs: Long) = perform("sign_in_notices_seen", args("until_ms" to untilMs))

    /** On a new device: a code to show, then asked about until approved. */
    suspend fun deviceCode(): DeviceCode = request("device_code")
    suspend fun deviceCodeCheck(): DeviceCodeProgress = request("device_code_check")
    suspend fun deviceCodeSignIn(password: String, code: String? = null): AppStatus =
        request("device_code_sign_in", args("password" to password, "code" to code))

    // Two-step login and the sign-in history.
    suspend fun twoStepStatus(): TwoStepStatus = request("two_step_status")
    suspend fun twoStepSetup(): TwoStepSetup = request("two_step_setup")
    suspend fun twoStepTurnOn(password: String, code: String): List<String> =
        request("two_step_turn_on", args("password" to password, "code" to code))
    suspend fun twoStepTurnOff(password: String) = perform("two_step_turn_off", args("password" to password))
    suspend fun twoStepNewCodes(password: String): List<String> = request("two_step_new_codes", args("password" to password))
    /** What to ask a security key for the waiting sign-in; null when the account has none. */
    suspend fun signInKeyAsk(): KeyAsk? = request("sign_in_key_ask")
    suspend fun securityKeyStart(): KeyAsk = request("security_key_start")
    suspend fun securityKeyAdd(password: String, clientData: String, authData: String) =
        perform("security_key_add", args("password" to password, "client_data" to clientData, "auth_data" to authData))
    suspend fun securityKeyRemove(password: String, id: String) =
        perform("security_key_remove", args("password" to password, "id" to id))
    suspend fun signInHistory(): List<SignInEntry> = request("sign_in_history")
    suspend fun deviceCodeCancel() = perform("device_code_cancel")

    /** On a signed-in device: approves the new device whose code was scanned. */
    suspend fun approveDevice(code: String) = perform("approve_device", args("code" to code))

    suspend fun listShareLinks(): List<ShareLinkView> = request("list_share_links")
    suspend fun deleteShareLink(id: String) = perform("delete_share_link", args("id" to id))

    suspend fun sendFeedback(kind: String, message: String) =
        perform("send_feedback", args("kind" to kind, "message" to message))

    /** Returns when the account will be deleted, Unix milliseconds. */
    suspend fun deleteAccount(password: String): Long = request("delete_account", args("password" to password))

    /** Reads what another app handed over through the system (Credential Exchange). */
    suspend fun importTransfer(from: String, json: String): ImportChosen =
        request("import_transfer", args("from" to from, "json" to json))

    /** Every vault as Credential Exchange JSON, for another app. */
    suspend fun exportTransfer(): TransferExport = request("export_transfer")

    /** Reads the export open on [fd] (handed over with `detachFd()`). */
    suspend fun importChosen(name: String, fd: Int): ImportChosen =
        request("import_chosen", args("name" to name, "fd" to fd))

    suspend fun importOpenExport(password: String): ImportPreview =
        request("import_open_export", args("password" to password))

    suspend fun importDuplicates(vault: String): Int = request("import_duplicates", args("vault" to vault))
    suspend fun importStart(vault: String) = perform("import_start", args("vault" to vault))
    suspend fun importProgress(): ImportProgress = request("import_progress")
    suspend fun importFinish(deleteFile: Boolean) = perform("import_finish", args("delete_file" to deleteFile))

    /** Writes an export of every vault to [fd] (opened "wt"). */
    suspend fun exportFile(fd: Int, format: String, master: String, password: String?, confirm: String?, day: String): ExportDone =
        request(
            "export_file",
            args(
                "fd" to fd,
                "request" to JsonObject(
                    buildMap {
                        put("format", JsonPrimitive(format))
                        put("master", JsonPrimitive(master))
                        if (password != null) put("password", JsonPrimitive(password))
                        if (confirm != null) put("confirm", JsonPrimitive(confirm))
                        put("day", JsonPrimitive(day))
                    },
                ),
            ),
        )

    suspend fun createVault(name: String): NewVault = request("create_vault", args("name" to name))
    suspend fun renameVault(vault: String, name: String): List<VaultSummary> =
        request("rename_vault", args("vault" to vault, "name" to name))

    suspend fun createShareLink(vault: String, item: String, fields: List<Int>, hours: Int, maxViews: Int): LinkMade =
        request(
            "create_share_link",
            args(
                "vault" to vault, "item" to item,
                "fields" to kotlinx.serialization.json.JsonArray(fields.map { JsonPrimitive(it) }),
                "hours" to hours, "max_views" to maxViews,
            ),
        )

    suspend fun vaultMembers(vault: String): List<MemberView> = request("vault_members", args("vault" to vault))
    suspend fun lookUpMember(vault: String, sharingId: String): LookedUp =
        request("look_up_member", args("vault" to vault, "sharing_id" to sharingId))
    suspend fun shareVault(vault: String, sharingId: String, role: String): List<MemberView> =
        request("share_vault", args("vault" to vault, "sharing_id" to sharingId, "role" to role))
    suspend fun compareSafetyNumber(sharingId: String): LookedUp =
        request("compare_safety_number", args("sharing_id" to sharingId))
    suspend fun changeMemberRole(vault: String, sharingId: String, role: String): List<MemberView> =
        request("change_member_role", args("vault" to vault, "sharing_id" to sharingId, "role" to role))
    suspend fun removeMember(vault: String, sharingId: String): List<MemberView> =
        request("remove_member", args("vault" to vault, "sharing_id" to sharingId))
    /** Accepts a vault someone shares; the vaults with it. */
    suspend fun acceptOffer(vault: String): List<VaultSummary> = request("accept_offer", args("vault" to vault))

    suspend fun declineOffer(vault: String) = perform("decline_offer", args("vault" to vault))

    suspend fun leaveVault(vault: String) = perform("leave_vault", args("vault" to vault))

    /** Whether an account can be made with [email] (sign-up, step 1). */
    suspend fun emailAvailable(email: String): Boolean = request("email_available", args("email" to email))

    /** Deletes a vault for good, after the master password; the vaults left. */
    suspend fun deleteVault(vault: String, password: String): List<VaultSummary> =
        request("delete_vault", args("vault" to vault, "password" to password))

    suspend fun conflictField(vault: String, item: String, mine: Boolean, index: Int): String =
        request("conflict_field", args("vault" to vault, "item" to item, "mine" to mine, "index" to index))

    /** `mine`, `theirs` or `both`. */
    suspend fun resolveConflict(vault: String, item: String, keep: String) =
        perform("resolve_conflict", args("vault" to vault, "item" to item, "keep" to keep))

    /** The signed update for this app, if a newer one is published. */
    suspend fun updateCheck(): UpdateOffer? = request("update_check")

    /** Downloads the update into [fd] (opened to write) and checks it. */
    suspend fun updateDownload(fd: Int): UpdateOffer = request("update_download", args("fd" to fd))

    /** Android's own screens (file pickers) open over the app: not "away". */
    suspend fun systemScreenOpened() = perform("system_screen_opened")
    suspend fun systemScreenClosed() = perform("system_screen_closed")

    suspend fun markItem(vault: String, item: String, action: String) =
        perform("mark_item", args("vault" to vault, "item" to item, "action" to action))

    private fun ids(items: List<String>) = kotlinx.serialization.json.JsonArray(items.map { JsonPrimitive(it) })

    /** [markItem] for several items. */
    suspend fun markItems(vault: String, items: List<String>, action: String) =
        perform("mark_items", args("vault" to vault, "items" to ids(items), "action" to action))

    /** Adds a tag to several items. */
    suspend fun tagItems(vault: String, items: List<String>, tag: String) =
        perform("tag_items", args("vault" to vault, "items" to ids(items), "tag" to tag, "remove" to false))

    /** Moves items to another vault; ones with files stay. */
    suspend fun moveItems(vault: String, items: List<String>, to: String): Moved =
        request("move_items", args("vault" to vault, "items" to ids(items), "to" to to))

    suspend fun deleteItem(vault: String, item: String) =
        perform("delete_item", args("vault" to vault, "item" to item))

    suspend fun emptyTrash(vault: String): Int = request("empty_trash", args("vault" to vault))

    suspend fun purgeOldTrash(): Int = request("purge_old_trash")

    suspend fun pendingChanges(): PendingView = request("pending_changes")

    suspend fun settings(): Settings = request("get_settings")

    suspend fun denyEmergency(sharingId: String): EmergencyView =
        request("deny_emergency", args("sharing_id" to sharingId))

    suspend fun requestEmergency(sharingId: String): EmergencyView =
        request("request_emergency", args("sharing_id" to sharingId))

    suspend fun lookUpContact(sharingId: String): LookedUp = request("look_up_contact", args("sharing_id" to sharingId))

    suspend fun setTrustedContact(sharingId: String, waitDays: Int, password: String): EmergencyView =
        request("set_trusted_contact", args("sharing_id" to sharingId, "wait_days" to waitDays, "password" to password))

    suspend fun removeTrustedContact(): EmergencyView = request("remove_trusted_contact")
}

/** The words to show for a failure. */
fun errorMessage(e: Throwable): String = when (e) {
    is CoreException -> e.message
    // The screen asking was closed: nothing went wrong, and nobody's there to tell.
    is kotlinx.coroutines.CancellationException -> ""
    else -> "Something went wrong. Please try again."
}
