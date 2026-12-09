package io.github.ktnreddy.blackboxus.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.ParcelFileDescriptor
import io.github.ktnreddy.blackboxus.core.Api
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Installs an update: the shared Rust code checks the signed feed and
 * writes the APK, checking its hash ([Api.updateDownload]); then Android
 * installs it, after asking the person, and only if it's signed with the
 * same key as this app.
 */
object Updater {
    private const val FILE = "update.apk"

    /**
     * Downloads and checks the update, then hands it to Android's
     * installer, which shows its own confirmation. Throws if anything
     * fails; the downloaded file is deleted either way.
     */
    suspend fun install(context: Context) = withContext(Dispatchers.IO) {
        val apk = File(context.cacheDir, FILE)
        apk.delete()
        try {
            val fd = ParcelFileDescriptor.open(
                apk,
                ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE or ParcelFileDescriptor.MODE_WRITE_ONLY,
            ).detachFd()
            Api.updateDownload(fd)
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(context.packageName)
            }
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                session.openWrite("BlackBoxus.apk", 0, apk.length()).use { out ->
                    apk.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                val intent = Intent(context, InstallResult::class.java)
                val pending = PendingIntent.getBroadcast(
                    context, id, intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                )
                session.commit(pending.intentSender)
            }
        } finally {
            apk.delete()
        }
    }
}

/** Android's answer about an install: shows its confirmation when asked to. */
class InstallResult : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE) ==
            PackageInstaller.STATUS_PENDING_USER_ACTION
        ) {
            @Suppress("DEPRECATION")
            val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
            context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}
