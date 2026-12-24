package io.github.ktnreddy.blackboxus.ui

import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * The shortcuts on the app's icon (press and hold it): "New password" opens
 * the generator, "Search" the vault list with the search ready. They wait
 * here until the vaults are unlocked, so nothing shows before that.
 */
object QuickActions {
    const val GENERATE = "io.github.ktnreddy.blackboxus.GENERATE"
    const val SEARCH = "io.github.ktnreddy.blackboxus.SEARCH"

    /** The shortcut waiting to be handled, if any. */
    val pending = MutableStateFlow<String?>(null)

    /**
     * A password made from the home screen, to save as a new login. Only
     * ever in memory, and dropped if the app isn't unlocked soon after.
     */
    val newLogin = MutableStateFlow<Waiting?>(null)

    class Waiting(val password: String, private val until: Long) {
        fun fresh() = SystemClock.elapsedRealtime() < until
    }

    fun newLogin(password: String) {
        val waiting = Waiting(password, SystemClock.elapsedRealtime() + KEPT_MS)
        newLogin.value = waiting
        Handler(Looper.getMainLooper()).postDelayed({ newLogin.compareAndSet(waiting, null) }, KEPT_MS)
    }

    private const val KEPT_MS = 5 * 60_000L

    /** Takes a shortcut from the intent that opened the app. */
    fun take(intent: Intent?) {
        when (intent?.action) {
            GENERATE, SEARCH -> pending.value = intent.action
        }
    }
}
