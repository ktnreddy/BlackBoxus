package io.github.ktnreddy.blackboxus.core

import android.app.Activity
import android.app.AlarmManager
import android.app.Application
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import java.util.concurrent.Executors
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull

/**
 * Tells the Rust side when BlackBoxus leaves the screen and comes back, for
 * "Lock after" (crates/app-core/src/away.rs). All its screens count as one:
 * the app itself, and the sheets it opens over other apps.
 *
 * Android may freeze an app that isn't showing, so its own clock can't be
 * trusted: an alarm wakes it once the time is up, and the Rust side checks
 * the time again before it answers anything.
 */
class Away(private val app: Application) : Application.ActivityLifecycleCallbacks {
    // In order: leaving and coming back mustn't overtake each other.
    private val worker = Executors.newSingleThreadExecutor()
    private var showing = 0

    /** Runs before the vaults may lock, while they can still be read. */
    var beforeLeaving: () -> Unit = {}

    override fun onActivityStarted(activity: Activity) {
        showing += 1
        if (showing != 1) return
        worker.execute {
            alarm(app).cancel(intent(app, LOCK))
            Core.invoke("app_back", "{}")
        }
    }

    override fun onActivityStopped(activity: Activity) {
        showing = maxOf(0, showing - 1)
        // Turning the phone rebuilds the screen: that isn't leaving.
        if (showing != 0 || activity.isChangingConfigurations) return
        worker.execute {
            runCatching(beforeLeaving)
            val ms = runCatching { call("app_left").jsonPrimitive.longOrNull }.getOrNull() ?: return@execute
            // A second later, so the time has surely passed when it's asked.
            wake(app, LOCK, ms + 1000)
        }
    }

    override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) = Unit
    override fun onActivityResumed(activity: Activity) = Unit
    override fun onActivityPaused(activity: Activity) = Unit
    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit
    override fun onActivityDestroyed(activity: Activity) = Unit

    companion object {
        /** The time away is up: lock. */
        const val LOCK = "io.github.ktnreddy.blackboxus.LOCK_DUE"
        /** The time of what was copied is up: clear it. */
        const val CLEAR = "io.github.ktnreddy.blackboxus.CLEAR_DUE"
        /** The shortest window Android takes for an alarm like these. */
        private const val WINDOW_MS = 10 * 60_000L

        private fun alarm(context: Context) = context.getSystemService(AlarmManager::class.java)

        private fun intent(context: Context, action: String): PendingIntent = PendingIntent.getBroadcast(
            context, 0, Intent(context, TimeUp::class.java).setAction(action),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** Wakes the app for [action] in [ms], or a little later. */
        fun wake(context: Context, action: String, ms: Long) = alarm(context).setWindow(
            AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + ms, WINDOW_MS, intent(context, action),
        )

        fun cancelWake(context: Context, action: String) = alarm(context).cancel(intent(context, action))
    }
}

/** An alarm set with [Away.wake] went off. */
class TimeUp : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as? io.github.ktnreddy.blackboxus.BlackBoxusApp ?: return
        when (intent.action) {
            Away.CLEAR -> app.platform.clearClipboard()
            Away.LOCK -> if (app.started) {
                val pending = goAsync()
                Thread {
                    try {
                        // Every question locks first when the time is up.
                        Core.invoke("away_check", "{}")
                    } finally {
                        pending.finish()
                    }
                }.start()
            }
        }
    }
}
