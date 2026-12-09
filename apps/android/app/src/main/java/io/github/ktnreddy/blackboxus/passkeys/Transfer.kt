package io.github.ktnreddy.blackboxus.passkeys

import android.content.Context
import android.graphics.Bitmap
import android.util.Base64
import androidx.core.graphics.drawable.toBitmap
import androidx.credentials.providerevents.ProviderEventsManager
import androidx.credentials.providerevents.transfer.ClearExportRequest
import androidx.credentials.providerevents.transfer.CredentialTypes
import androidx.credentials.providerevents.transfer.ExportEntry
import androidx.credentials.providerevents.transfer.ImportCredentialsRequest
import androidx.credentials.providerevents.transfer.KnownExtensions
import androidx.credentials.providerevents.transfer.RegisterExportRequest
import io.github.ktnreddy.blackboxus.R
import java.io.File
import java.security.SecureRandom

/**
 * Moving logins, passkeys, cards and addresses between BlackBoxus and
 * other password managers on the same phone, through Android (Credential
 * Exchange). The other app's data arrives as FIDO CXF JSON, which the
 * Rust side reads into the usual import screen; going the other way, the
 * Rust side writes it ([TransferExportActivity]).
 */
object Transfer {
  /** What BlackBoxus can take and give. */
  private val TYPES = setOf(
    CredentialTypes.CREDENTIAL_TYPE_BASIC_AUTH,
    CredentialTypes.CREDENTIAL_TYPE_PUBLIC_KEY,
    CredentialTypes.CREDENTIAL_TYPE_TOTP,
    CredentialTypes.CREDENTIAL_TYPE_CREDIT_CARD,
    CredentialTypes.CREDENTIAL_TYPE_ADDRESS,
    CredentialTypes.CREDENTIAL_TYPE_NOTE,
  )

  /** The other app's export and its name, or null if the person stopped. */
  class Received(val json: String, val from: String)

  /**
   * Asks Android to show the apps that can hand over their passwords, and
   * waits for the one the person picks. Throws when nothing came, with a
   * message for the person.
   */
  suspend fun receive(activity: Context): Received {
    val response = ProviderEventsManager.create(activity)
      .importCredentials(activity, ImportCredentialsRequest(TYPES, setOf(KnownExtensions.KNOWN_EXTENSION_SHARED)))
    val from = response.callingAppInfo.packageName
    return Received(response.response.responseJson, appName(activity, from))
  }

  private fun appName(context: Context, app: String): String = try {
    val pm = context.packageManager
    pm.getApplicationLabel(pm.getApplicationInfo(app, 0)).toString()
  } catch (e: Exception) {
    app
  }

  /** The entry's ID: random, kept on this phone, so only Android's own
   *  transfer screen, which was given it, can ask for an export. */
  internal fun entryId(context: Context): String {
    val file = File(context.noBackupFilesDir, "transfer-entry")
    runCatching { file.readText().trim() }.getOrNull()?.takeIf { it.length >= 22 }?.let { return it }
    val bytes = ByteArray(32).also { SecureRandom().nextBytes(it) }
    val id = Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    file.writeText(id)
    return id
  }

  /**
   * Offers BlackBoxus in other apps' "import from another app" lists, for
   * [email]'s account. Called once the vaults are unlocked; nothing is
   * read until the person picks it there and confirms here.
   */
  suspend fun offer(context: Context, email: String) {
    // Best effort: never worth closing the app over.
    try {
      register(context, email)
    } catch (e: Exception) {
      // Not offered this time; tried again at the next unlock.
    }
  }

  private suspend fun register(context: Context, email: String) {
    // The launcher icon is an adaptive icon, which can't be decoded as a
    // picture: drawn instead.
    val icon: Bitmap = androidx.core.content.ContextCompat.getDrawable(context, R.mipmap.ic_launcher)
      ?.toBitmap(192, 192)
      ?: Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
    val entry = ExportEntry(
      id = entryId(context),
      accountDisplayName = "BlackBoxus",
      userDisplayName = email,
      icon = icon,
      supportedCredentialTypes = TYPES,
    )
    ProviderEventsManager.create(context).registerExport(RegisterExportRequest.create(context, listOf(entry)))
  }

  /** Stops offering BlackBoxus, when the account is removed from the phone. */
  suspend fun withdraw(context: Context) {
    runCatching { ProviderEventsManager.create(context).clearExport(ClearExportRequest()) }
  }
}
