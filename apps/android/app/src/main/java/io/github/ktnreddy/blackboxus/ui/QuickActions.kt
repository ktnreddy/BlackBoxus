package io.github.ktnreddy.blackboxus.ui

import android.content.Intent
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

    /** Takes a shortcut from the intent that opened the app. */
    fun take(intent: Intent?) {
        when (intent?.action) {
            GENERATE, SEARCH -> pending.value = intent.action
        }
    }
}
