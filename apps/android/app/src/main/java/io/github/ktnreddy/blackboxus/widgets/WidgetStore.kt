package io.github.ktnreddy.blackboxus.widgets

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.github.ktnreddy.blackboxus.core.ItemView
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** One account on the widget: where it is in the vaults, and what shows. */
@Serializable
data class WidgetEntry(
    /** A random name for this entry, so a tap says nothing about the item. */
    val key: String,
    val vault: String,
    val item: String,
    val name: String,
    val logo: String? = null,
    /** A card: shown as one, whatever it's called. */
    val card: Boolean = false,
    /** Opens straight at the login's one-time code. */
    val code: Boolean = false,
    /** My details: which field it copies ([DETAILS]). */
    val field: String? = null,
    /** My details: whose, when there's more than one person. */
    val who: String? = null,
    /** Coming up: the last day it's good for, `YYYY-MM-DD`. */
    val date: String? = null,
    /** Coming up: a password to change by that day, rather than the last day. */
    val change: Boolean = false,
)

/** The widgets that show chosen items; each keeps a list of its own. */
enum class WidgetKind(val file: String, val most: Int) {
    /** Quick picks: logins, one-time codes and cards. */
    Picks("widget-picks", 8),
    /** My details: an address, a passport number and the like. */
    Details("widget-details", 6),
    /** Coming up: what runs out, and when. */
    Coming("widget-coming", 6),
}

/** The accounts on the widget, and whose they are. */
@Serializable
data class WidgetEntries(val account: String = "", val entries: List<WidgetEntry> = emptyList())

/**
 * What a widget needs while the vaults are locked: names, logos and item
 * IDs of the items chosen for it. Never a code, its secret, a password, a
 * username or a card number. It's encrypted with a Keystore key of its own, isn't backed
 * up, and is deleted on signing out or switching to another account.
 */
object WidgetStore {
    private const val ALIAS = "blackboxus-widget"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12

    private fun file(context: Context, kind: WidgetKind) = File(context.noBackupFilesDir, kind.file)

    @Synchronized
    fun read(context: Context, kind: WidgetKind): WidgetEntries = runCatching {
        val sealed = file(context, kind).readBytes()
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 0, IV_BYTES))
        Json.decodeFromString<WidgetEntries>(String(cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES), Charsets.UTF_8))
    }.getOrDefault(WidgetEntries())

    @Synchronized
    fun write(context: Context, kind: WidgetKind, entries: WidgetEntries) {
        if (entries.entries.isEmpty()) {
            file(context, kind).delete()
            return
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val data = cipher.doFinal(Json.encodeToString(entries).toByteArray(Charsets.UTF_8))
        // Whole or not at all: written beside the old one, then swapped in.
        val next = File(context.noBackupFilesDir, "${kind.file}.new")
        next.writeBytes(cipher.iv + data)
        if (!next.renameTo(file(context, kind))) next.delete()
    }

    fun newKey(): String = ByteArray(16).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build(),
            )
        }.generateKey()
    }
}

/**
 * The name shown on the home screen, where anyone holding the phone can
 * read it. A login's own title can hold a username, an email address or
 * even a card number, so the website is shown instead ("github.com"),
 * keeping the title only when it's that same name written properly
 * ("GitHub"). [fallback] when nothing is safe to show.
 */
fun widgetName(title: String, username: String, site: String?, fallback: String): String {
    val host = shortHost(site)
    val same = title.lowercase().filter(Char::isLetterOrDigit)
    if (same.isNotEmpty() && host.split('.').dropLast(1).any { it.filter(Char::isLetterOrDigit) == same } && safeToShow(title, username)) {
        return title.trim()
    }
    if (host.isNotEmpty()) return if (safeToShow(host, username)) host else fallback
    return if (safeToShow(title, username)) title.trim() else fallback
}

/** "github.com" for "www.github.com", "google.com" for "accounts.google.com". */
private fun shortHost(site: String?): String {
    val host = site?.trim()?.lowercase().orEmpty()
    val first = host.substringBefore('.')
    return if (host.count { it == '.' } >= 2 && first in SIGN_IN_HOSTS) host.substringAfter('.') else host
}

/** What sites put in front of their name for signing in; it says nothing. */
private val SIGN_IN_HOSTS = setOf("www", "m", "app", "account", "accounts", "login", "signin", "auth", "id", "sso", "my", "secure")

private fun safeToShow(text: String, username: String): Boolean {
    if (text.isBlank() || '@' in text) return false
    // Four digits in a row, spaced or not, could be a card, phone or PIN.
    if (Regex("""\d([ .-]?\d){3}""").containsMatchIn(text)) return false
    val shown = text.lowercase()
    val user = username.trim().lowercase()
    return listOf(user, user.substringBefore('@')).none { it.length >= 3 && it in shown }
}

/** Tells two entries with the same name apart: "github.com", "github.com 2". */
fun numbered(entries: List<WidgetEntry>): List<WidgetEntry> {
    val seen = HashMap<String, Int>()
    return entries.map { e ->
        if (e.field != null) return@map e
        // A login and its code share a name; the code has a clock on it.
        val n = (seen[e.name + e.code] ?: 0) + 1
        seen[e.name + e.code] = n
        if (n == 1) e else e.copy(name = "${e.name} $n")
    }
}

/**
 * The details that can go on a widget, by the name their field has in an
 * address. A closed list: a name someone made up could hold the number
 * itself.
 */
val DETAILS = listOf(
    "Full name", "Address", "Phone", "Email", "Passport number", "PAN number", "Licence number",
)

/** Which of [DETAILS] an address has. */
fun detailsOf(item: ItemView): List<String> = DETAILS.filter { name -> detailField(item, name) >= 0 }

/** Where the detail [name] is in [item]'s fields, or -1. */
fun detailField(item: ItemView, name: String): Int =
    item.fields.indexOfFirst { it.label == name && (it.concealed || !it.value.isNullOrBlank()) }

/** The address on one line, as a form or a parcel label takes it. */
fun addressLine(item: ItemView): String {
    fun part(name: String) = item.fields.firstOrNull { it.label == name && !it.concealed }?.value?.trim().orEmpty()
    val region = listOf(part("State or region"), part("Postal code")).filter { it.isNotEmpty() }.joinToString(" ")
    return listOf(part("Address"), part("Address line 2"), part("City"), region, part("Country")).filter { it.isNotEmpty() }.joinToString(", ")
}
