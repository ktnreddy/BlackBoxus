package io.github.ktnreddy.blackboxus.widgets

import android.app.PendingIntent
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import io.github.ktnreddy.blackboxus.MainActivity
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Core
import java.util.concurrent.Executors
import kotlinx.coroutines.runBlocking

/**
 * The Quick Settings tile: says whether the vaults are open or locked. Open,
 * a tap locks them at once, also from the phone's lock screen. Locked, it
 * asks for the fingerprint in a sheet ([WidgetActivity]).
 */
class LockTile : TileService() {
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    // Each time the panel opens. Asking also locks first if the time away
    // is up, so it never says "Open" for longer than it should.
    override fun onStartListening() = look { show(it) }

    override fun onClick() = look { status ->
        when {
            status?.account == null -> openWith(Intent(this, MainActivity::class.java))
            !status.locked -> worker.execute {
                Core.invoke("lock_now", "{}")
                val now = ask()
                main.post { show(now) }
            }
            // The phone itself is unlocked first.
            else -> worker.execute {
                val minutes = runBlocking { runCatching { Api.settings().auto_lock_minutes }.getOrDefault(1) }
                main.post {
                    // Set to lock straight away, unlocking here would be
                    // undone as the sheet closes: open the app instead.
                    val target = if (minutes == 0) MainActivity::class.java else WidgetActivity::class.java
                    unlockAndRun { openWith(Intent(this, target).setAction(if (minutes == 0) Intent.ACTION_MAIN else WidgetActivity.UNLOCK)) }
                }
            }
        }
    }

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }

    private fun ask(): AppStatus? = if (!Core.started) null else runBlocking { runCatching { Api.status() }.getOrNull() }

    private fun look(then: (AppStatus?) -> Unit) = worker.execute {
        val status = ask()
        main.post { then(status) }
    }

    private fun show(status: AppStatus?) {
        val tile = qsTile ?: return
        val open = status?.account != null && !status.locked
        val words = getString(
            if (status?.account == null) R.string.tile_signed_out else if (open) R.string.tile_open else R.string.tile_locked,
        )
        tile.state = if (open) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.icon = Icon.createWithResource(this, if (open) R.drawable.ic_lock_open else R.drawable.ic_lock)
        tile.label = getString(R.string.app_name)
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = words
        if (Build.VERSION.SDK_INT >= 30) tile.stateDescription = words
        tile.contentDescription = "${getString(R.string.app_name)}, $words"
        tile.updateTile()
    }

    @Suppress("DEPRECATION")
    @android.annotation.SuppressLint("StartActivityAndCollapseDeprecated")
    private fun openWith(intent: Intent) {
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        } else {
            startActivityAndCollapse(intent)
        }
    }

    companion object {
        /** Android's own question to add the tile (Android 13 and later). */
        fun offer(context: Context, answered: (Boolean) -> Unit): Boolean {
            if (Build.VERSION.SDK_INT < 33) return false
            val bar = context.getSystemService(StatusBarManager::class.java) ?: return false
            bar.requestAddTileService(
                ComponentName(context, LockTile::class.java), context.getString(R.string.app_name),
                Icon.createWithResource(context, R.drawable.ic_lock), context.mainExecutor,
            ) { code ->
                answered(code == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED || code == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED)
            }
            return true
        }
    }
}
