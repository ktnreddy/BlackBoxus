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
 * square PNG, base64, and its tile, "light" (white) or "dark".
 */
@Serializable
data class SiteLogo(val png: String, val tile: String = "light")

@Serializable
data class HelloStatus(
    val available: Boolean = false,
    val enabled: Boolean = false,
    val needs_password: Boolean = false,
    val setup_needed: Boolean = false,
    val kind: String = "fingerprint",
)

@Serializable
data class AppStatus(
    val version: String = "",
    val server: String = "",
    val account: AccountView? = null,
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
    val shared: Boolean = false,
    val newer: Int = 0,
)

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
    val password_history: List<Long> = emptyList(),
    val attachments: List<AttachmentView> = emptyList(),
)

@Serializable
data class AttachmentView(val name: String, val size: Long = 0)

@Serializable
data class TotpCode(val code: String, val period: Int = 30, val remaining: Int = 0)

@Serializable
data class Generated(val password: String, val bits: Int = 0, val label: String = "")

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
data class TwoStep(val vault: String, val vault_name: String = "", val item: String, val title: String, val subtitle: String = "", val site: String = "")

@Serializable
data class Health(
    val logins: Int = 0,
    val findings: List<Finding> = emptyList(),
    val leaks_checked: Boolean = false,
    val score: Int = 0,
    val two_step: List<TwoStep> = emptyList(),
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
data class Settings(val auto_lock_minutes: Int = 10)

/** The calls the screens make. */
object Api {
    suspend fun status(): AppStatus = request("app_status")

    suspend fun ratePassword(password: String, email: String): Rating =
        request("rate_password", args("password" to password, "email" to email))

    suspend fun createAccount(email: String, password: String, confirm: String): Created =
        request("create_account", args("email" to email, "password" to password, "confirm" to confirm))

    suspend fun signIn(email: String, secretKey: String, password: String): AppStatus =
        request("sign_in", args("email" to email, "secret_key" to secretKey, "password" to password))

    suspend fun recoverAccount(email: String, recoveryKey: String, password: String, confirm: String): Created =
        request(
            "recover_account",
            args("email" to email, "recovery_key" to recoveryKey, "password" to password, "confirm" to confirm),
        )

    suspend fun unlock(password: String): AppStatus = request("unlock", args("password" to password))

    suspend fun unlockWithFingerprint(): AppStatus = request("unlock_with_hello")

    suspend fun lock(): AppStatus = request("lock")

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

    suspend fun revealOldPassword(vault: String, item: String, index: Int, owner: String? = null): String =
        request("reveal_old_password", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun copyOldPassword(vault: String, item: String, index: Int, owner: String? = null) =
        perform("copy_old_password", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun totpCode(vault: String, item: String, index: Int, owner: String? = null): TotpCode =
        request("totp_code", args("vault" to vault, "item" to item, "index" to index, "owner" to owner))

    suspend fun copyText(text: String) = perform("copy_text", args("text" to text))

    /** The item's website, to open in the browser: only http and https. */
    suspend fun website(vault: String, item: String): String =
        request("website", args("vault" to vault, "item" to item))

    /** Attaches the file open on [fd], handed over with `detachFd()`. */
    suspend fun addAttachment(vault: String, item: String, name: String, fd: Int) =
        perform("add_attachment", args("vault" to vault, "item" to item, "name" to name, "fd" to fd))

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

    suspend fun setAutoLock(minutes: Int): Settings =
        request("set_settings", args("settings" to JsonObject(mapOf("auto_lock_minutes" to JsonPrimitive(minutes)))))

    suspend fun helloEnable(): AppStatus = request("hello_enable")
    suspend fun helloDisable(): AppStatus = request("hello_disable")

    suspend fun mySharingId(): String = request("my_sharing_id")

    suspend fun recoveryKeyStatus(): Boolean = request("recovery_key_status")
    suspend fun createRecoveryKey(password: String): KitView = request("create_recovery_key", args("password" to password))
    suspend fun removeRecoveryKey(password: String) = perform("remove_recovery_key", args("password" to password))
    suspend fun showEmergencyKit(password: String): KitView = request("show_emergency_kit", args("password" to password))
    suspend fun changePassword(current: String, password: String, confirm: String) =
        perform("change_password", args("current" to current, "password" to password, "confirm" to confirm))

    suspend fun emergencyStatus(): EmergencyView = request("emergency_status")

    suspend fun checkForUpdate(): String? = request("check_for_update")

    suspend fun listDevices(): List<DeviceView> = request("list_devices")
    suspend fun signOutDevice(id: String) = perform("sign_out_device", args("id" to id))
    suspend fun signOutOtherDevices(): Long = request("sign_out_other_devices")

    suspend fun listShareLinks(): List<ShareLinkView> = request("list_share_links")
    suspend fun deleteShareLink(id: String) = perform("delete_share_link", args("id" to id))

    suspend fun sendFeedback(kind: String, message: String) =
        perform("send_feedback", args("kind" to kind, "message" to message))

    /** Returns when the account will be deleted, Unix milliseconds. */
    suspend fun deleteAccount(password: String): Long = request("delete_account", args("password" to password))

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
    suspend fun leaveVault(vault: String) = perform("leave_vault", args("vault" to vault))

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
    else -> "Something went wrong. Please try again."
}
