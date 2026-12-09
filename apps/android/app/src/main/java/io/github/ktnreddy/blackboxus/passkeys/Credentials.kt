package io.github.ktnreddy.blackboxus.passkeys

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.util.Base64
import androidx.annotation.RequiresApi
import androidx.credentials.provider.AuthenticationAction
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.BeginGetPasswordOption
import androidx.credentials.provider.BeginGetPublicKeyCredentialOption
import androidx.credentials.provider.CallingAppInfo
import androidx.credentials.provider.PasswordCredentialEntry
import androidx.credentials.provider.PublicKeyCredentialEntry
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.autofill.AutofillBroker
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONArray
import org.json.JSONObject

/**
 * What the passkey service and its sheet share: who is asking, the
 * questions to the Rust side, and the entries Android lists.
 *
 * Passkeys and passwords are offered through Android's Credential Manager
 * (Android 14 and later), next to autofill. The Rust side decides which
 * passkeys a caller may use (`crates/app-core/src/passkey.rs`): a page on
 * the passkey's own site, as a browser Google trusts reports it, or an app
 * the site lists as its own.
 */
object Credentials {
    const val UNLOCK = "io.github.ktnreddy.blackboxus.passkeys.UNLOCK"
    const val CREATE = "io.github.ktnreddy.blackboxus.passkeys.CREATE"
    /** A site's silent request to add a passkey just after a password was filled. */
    const val UPGRADE = "io.github.ktnreddy.blackboxus.passkeys.UPGRADE"
    /** Set by Credential Manager on a conditional ("silent") create request. */
    const val CONDITIONAL = "androidx.credentials.BUNDLE_KEY_IS_CONDITIONAL_REQUEST"
    const val GET_PASSKEY = "io.github.ktnreddy.blackboxus.passkeys.GET_PASSKEY"
    const val GET_PASSWORD = "io.github.ktnreddy.blackboxus.passkeys.GET_PASSWORD"
    const val EXTRA_VAULT = "vault"
    const val EXTRA_ITEM = "item"

    /** Different request codes, so each entry keeps its own extras. */
    private val codes = AtomicInteger(1)

    @Volatile private var browsers: String? = null

    /**
     * The browsers trusted to say which web page is asking: Google's
     * published list (res/raw/privileged_browsers.json), with each
     * browser's package and signing key.
     */
    fun trustedBrowsers(context: Context): String =
        browsers ?: context.resources.openRawResource(R.raw.privileged_browsers)
            .bufferedReader().use { it.readText() }.also { browsers = it }

    /**
     * Who is asking, for the Rust side: a web page's origin when a trusted
     * browser reports one, otherwise the app itself by its signing key.
     * `null` when it can't be told (several signers, none at all).
     */
    fun caller(context: Context, info: CallingAppInfo?): JSONObject? {
        info ?: return null
        val signing = info.signingInfoCompat
        if (signing.hasMultipleSigners) return null
        val cert = signing.apkContentsSigners.firstOrNull()?.toByteArray() ?: return null
        val digest = MessageDigest.getInstance("SHA-256").digest(cert)
        // A browser not on the list that names an origin isn't believed:
        // it's treated as the app it is.
        val origin = runCatching { info.getOrigin(trustedBrowsers(context)) }.getOrNull()?.trimEnd('/')
        return JSONObject()
            .put("origin", origin ?: "android:apk-key-hash:" + b64url(digest))
            .put("package", info.packageName)
            .put("fingerprint", digest.joinToString(":") { "%02X".format(it) })
    }

    /** A web page's origin, when [caller] is one. */
    fun page(caller: JSONObject?): String? =
        caller?.optString("origin")?.takeIf { it.startsWith("https://") }

    fun b64url(bytes: ByteArray): String =
        Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)

    /** Asks the Rust side; never on the main thread. */
    fun ask(question: JSONObject): JSONObject =
        AutofillBroker.ask(question, 0) ?: JSONObject().put("error", "locked")

    /** Whether the vaults are open to answer. */
    fun unlocked(): Boolean = ask(JSONObject().put("kind", "status")).optBoolean("unlocked")

    /** An intent for the sheet, with its own request code. */
    fun pending(context: Context, action: String, extras: Map<String, String> = emptyMap()): PendingIntent {
        val intent = Intent(action).setClass(context, CredentialActivity::class.java)
        extras.forEach { (k, v) -> intent.putExtra(k, v) }
        return PendingIntent.getActivity(
            context,
            codes.getAndIncrement(),
            intent,
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    /** While locked: one "Unlock BlackBoxus" entry, which opens the sheet. */
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    fun lockedResponse(context: Context): BeginGetCredentialResponse =
        BeginGetCredentialResponse.Builder()
            .addAuthenticationAction(
                AuthenticationAction(context.getString(R.string.passkeys_unlock_entry), pending(context, UNLOCK)),
            )
            .build()

    /**
     * The entries for a sign-in: the caller's passkeys for the site it
     * asks about, and, on a web page, the site's passwords.
     */
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    fun entries(context: Context, request: BeginGetCredentialRequest): BeginGetCredentialResponse {
        val builder = BeginGetCredentialResponse.Builder()
        val caller = caller(context, request.callingAppInfo) ?: return builder.build()
        val icon = Icon.createWithResource(context, R.drawable.ic_autofill_chip)
        for (option in request.beginGetCredentialOptions) {
            when (option) {
                is BeginGetPublicKeyCredentialOption -> {
                    val answer = ask(
                        JSONObject().put("kind", "passkey_list").put("request", option.requestJson).put("caller", caller),
                    )
                    val passkeys = answer.optJSONArray("passkeys") ?: JSONArray()
                    for (i in 0 until passkeys.length()) {
                        val p = passkeys.getJSONObject(i)
                        val name = p.optString("user_name").ifEmpty { p.optString("display_name") }.ifEmpty { p.optString("title") }
                        val entry = PublicKeyCredentialEntry.Builder(
                            context,
                            name,
                            pending(context, GET_PASSKEY, mapOf(EXTRA_VAULT to p.getString("vault"), EXTRA_ITEM to p.getString("item"))),
                            option,
                        )
                            .setDisplayName(p.optString("title").ifEmpty { answer.optString("rp_id") })
                            .setIcon(icon)
                            .build()
                        builder.addCredentialEntry(entry)
                    }
                }
                is BeginGetPasswordOption -> {
                    // Passwords only for a web page, matched to its site, as
                    // autofill does; apps pick a login through autofill.
                    val page = page(caller) ?: continue
                    val logins = ask(JSONObject().put("kind", "logins").put("page", page)).optJSONArray("logins") ?: JSONArray()
                    for (i in 0 until logins.length()) {
                        val l = logins.getJSONObject(i)
                        val entry = PasswordCredentialEntry.Builder(
                            context,
                            l.optString("username").ifEmpty { l.optString("title") },
                            pending(context, GET_PASSWORD, mapOf(EXTRA_VAULT to l.getString("vault"), EXTRA_ITEM to l.getString("item"))),
                            option,
                        )
                            .setDisplayName(l.optString("title"))
                            .setIcon(icon)
                            .build()
                        builder.addCredentialEntry(entry)
                    }
                }
                else -> {}
            }
        }
        return builder.build()
    }
}
