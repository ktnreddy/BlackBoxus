package io.github.ktnreddy.blackboxus.widgets

import android.content.Intent
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import io.github.ktnreddy.blackboxus.MainActivity
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.QuickActions
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * What the new password widget opens: a password, made and already copied.
 * Making one doesn't touch the vaults, so nothing is unlocked for it. It's
 * kept nowhere but on this sheet, unless it's saved as a login.
 */
class NewPasswordActivity : UnlockingSheet() {
    private var kind by mutableStateOf("passphrase")
    private var made by mutableStateOf<Generated?>(null)
    private var copied by mutableStateOf(false)
    private var clears by mutableStateOf(30)
    private var signedIn by mutableStateOf(false)
    private var making: Job? = null
    private var clearing: Job? = null

    override suspend fun begin() {
        if (!app.started) return fail(getString(R.string.widget_signed_out))
        signedIn = runCatching { Api.status().account != null }.getOrDefault(false)
        clears = runCatching { Api.settings().clipboard_seconds }.getOrDefault(30)
        make()
    }

    /** Never asked to unlock, so there's nothing to do once open. */
    override suspend fun opened(status: AppStatus) = Unit

    private fun make() {
        making?.cancel()
        making = lifecycleScope.launch {
            try {
                made = if (kind == "random") Api.randomPassword(LENGTH, digits = true, symbols = true) else Api.passphrase()
                copy()
                show()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                fail(errorMessage(e))
            }
        }
    }

    private suspend fun copy() {
        copied = false
        clearing?.cancel()
        val now = made ?: return
        runCatching { Api.copyText(now.password) }.onSuccess {
            copied = true
            // Its time is up: don't go on saying it's there.
            clearing = lifecycleScope.launch {
                delay(clears * 1000L)
                copied = false
            }
        }
    }

    /** The app's own form, filled in; it unlocks first if it has to. */
    private fun save() {
        val now = made ?: return
        // In memory only: an intent would pass through the system.
        QuickActions.newLogin(now.password)
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        finish()
    }

    @Composable
    override fun ColumnScope.Content() = NewPasswordPart(
        made, kind, copied, clears, signedIn,
        onKind = { if (it != kind) { kind = it; make() } },
        onNew = ::make,
        onCopy = { lifecycleScope.launch { copy() } },
        onSave = ::save,
    )

    companion object {
        /** As the generator in the app starts out. */
        const val LENGTH = 20
    }
}
