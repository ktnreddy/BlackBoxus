package io.github.ktnreddy.blackboxus.core

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import androidx.core.app.ServiceCompat
import io.github.ktnreddy.blackboxus.BlackBoxusApp
import io.github.ktnreddy.blackboxus.R

/**
 * Counts down until what was copied is cleared. A timer inside the app
 * isn't enough: Android freezes an app about ten seconds after it was left
 * (Android 14 and later), and the copy would stay until it was opened
 * again. A short service keeps the app running for just this long.
 *
 * It never knows what was copied, only when to clear it.
 */
class CopiedTimer : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val platform get() = (application as BlackBoxusApp).platform
    /** Set for the main thread; the alarm also counts while the phone sleeps. */
    private val alarm = AlarmManager.OnAlarmListener { due() }
    private val timer = Runnable { due() }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        running = this
        val at = intent?.getLongExtra(AT, 0L) ?: 0L
        val left = at - SystemClock.elapsedRealtime()
        // Android wants the notification first, even if there's nothing to do.
        ServiceCompat.startForeground(
            this, NOTE_ID, note(at),
            if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE else 0,
        )
        forget()
        if (intent?.action == CLEAR_NOW || left <= 0 || !platform.copied) {
            due()
        } else {
            main.postDelayed(timer, left)
            getSystemService(AlarmManager::class.java)
                .setExact(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, "copied", alarm, main)
        }
        return START_NOT_STICKY
    }

    /** Android's limit for a short service; ours are shorter, so just in case. */
    override fun onTimeout(startId: Int) = due()

    override fun onDestroy() {
        forget()
        if (running === this) running = null
        super.onDestroy()
    }

    private fun forget() {
        main.removeCallbacks(timer)
        getSystemService(AlarmManager::class.java).cancel(alarm)
    }

    private fun due() {
        platform.clearClipboard()
        end()
    }

    private fun end() {
        forget()
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** Shown on Android 12 and earlier; later ones hide it unless allowed. */
    private fun note(at: Long): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.copied_channel), NotificationManager.IMPORTANCE_LOW)
                .apply { setShowBadge(false) },
        )
        val clear = PendingIntent.getService(
            this, 0, Intent(this, CopiedTimer::class.java).setAction(CLEAR_NOW),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_lock)
            .setContentTitle(getString(R.string.copied_title))
            .setContentText(getString(R.string.copied_text))
            .setWhen(System.currentTimeMillis() + (at - SystemClock.elapsedRealtime()))
            .setUsesChronometer(true)
            .setChronometerCountDown(true)
            .setColor(0xFFFF6A1A.toInt())
            .setOngoing(true)
            .setVisibility(Notification.VISIBILITY_SECRET)
            .addAction(Notification.Action.Builder(null, getString(R.string.copied_clear), clear).build())
            .build()
    }

    companion object {
        private const val CHANNEL = "copied"
        private const val NOTE_ID = 1
        private const val AT = "at"
        private const val CLEAR_NOW = "io.github.ktnreddy.blackboxus.CLEAR_NOW"
        @Volatile private var running: CopiedTimer? = null

        /** Starts the countdown to [at] (elapsed real time). */
        fun start(context: Context, at: Long) {
            context.startForegroundService(Intent(context, CopiedTimer::class.java).putExtra(AT, at))
        }

        /**
         * Nothing is left to clear. Only a service that has shown its
         * notification may be stopped; one still starting sees for itself.
         */
        fun stop() {
            val service = running ?: return
            service.main.post { service.end() }
        }
    }
}
