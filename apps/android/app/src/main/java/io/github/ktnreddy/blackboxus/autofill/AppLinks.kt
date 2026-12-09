package io.github.ktnreddy.blackboxus.autofill

import android.content.Context
import android.content.pm.PackageManager
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest

/**
 * The websites an app says are its own (Digital Asset Links), so its
 * sign-in screen can be offered that site's logins.
 *
 * An app names its sites in its manifest (`asset_statements`). That claim
 * alone proves nothing, since any app can name any site; the app core
 * checks each site's own `/.well-known/assetlinks.json` lists this app,
 * signed with this key, before a login is matched to it.
 */
object AppLinks {
  /** The sites [app] names as its own, as bare host names; at most ten. */
  fun claimedSites(context: Context, app: String): List<String> {
    val pm = context.packageManager
    return try {
      @Suppress("DEPRECATION")
      val info = pm.getApplicationInfo(app, PackageManager.GET_META_DATA)
      val res = info.metaData?.getInt("asset_statements", 0)?.takeIf { it != 0 } ?: return emptyList()
      val body = pm.getResourcesForApplication(info).getString(res)
      val statements = JSONArray(body)
      (0 until statements.length())
        .mapNotNull { statements.optJSONObject(it) }
        .mapNotNull { s ->
          // Either a link to the site's file, or the site itself.
          val url = s.optString("include").ifEmpty { s.optJSONObject("target")?.optString("site").orEmpty() }
          hostOf(url)
        }
        .distinct()
        .take(10)
    } catch (e: PackageManager.NameNotFoundException) {
      emptyList()
    } catch (e: android.content.res.Resources.NotFoundException) {
      emptyList()
    } catch (e: org.json.JSONException) {
      emptyList()
    }
  }

  /**
   * The websites [app] names as its own and that name it back, signed
   * with the same key. Asked of the app core, which fetches each site's
   * `assetlinks.json`; empty when none can be checked. Call off the main
   * thread: it may wait for the network.
   */
  fun verified(context: Context, app: String): List<String> {
    val claimed = claimedSites(context, app)
    if (claimed.isEmpty()) return emptyList()
    val fingerprint = fingerprint(context, app) ?: return emptyList()
    val question = JSONObject()
      .put("kind", "app_sites")
      .put("package", app)
      .put("fingerprint", fingerprint)
      .put("sites", JSONArray(claimed))
    val sites = AutofillBroker.ask(question, TIMEOUT_MS)?.optJSONArray("sites") ?: return emptyList()
    return (0 until sites.length()).mapNotNull { sites.optString(it).takeIf(String::isNotEmpty) }
  }

  /**
   * Who [app] is, for the app core: its package name and signing key.
   * A login saved in an app is kept under both, so it's offered again
   * only to that app, signed with that key.
   */
  fun identity(context: Context, app: String): JSONObject =
    JSONObject().put("package", app).put("fingerprint", fingerprint(context, app) ?: JSONObject.NULL)

  /** Checking an app's websites fetches a file from each; allow for that. */
  private const val TIMEOUT_MS = 6000L

  /** An https address's host name, lowercase; null for anything else. */
  private fun hostOf(url: String): String? {
    if (!url.startsWith("https://")) return null
    val host = url.removePrefix("https://").substringBefore('/').substringBefore(':').lowercase()
    return host.takeIf { it.isNotEmpty() }
  }

  /**
   * The SHA-256 fingerprint of [app]'s signing key, as colon-separated
   * hex (the form `assetlinks.json` uses); null if it has several signers
   * or can't be read.
   */
  fun fingerprint(context: Context, app: String): String? {
    val pm = context.packageManager
    return try {
      val signing = pm.getPackageInfo(app, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo ?: return null
      if (signing.hasMultipleSigners()) return null
      // The key the app is signed with now, not keys it rotated away from.
      val certs = signing.apkContentsSigners?.toList()
      val cert = certs?.singleOrNull() ?: return null
      MessageDigest.getInstance("SHA-256").digest(cert.toByteArray()).joinToString(":") { "%02X".format(it) }
    } catch (e: PackageManager.NameNotFoundException) {
      null
    }
  }
}
