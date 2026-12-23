package io.github.ktnreddy.blackboxus.widgets

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import io.github.ktnreddy.blackboxus.BlackBoxusApp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.hideOverlays
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.BlackBoxusTheme
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.OverSheet
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.UnlockPart
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext

/** A sheet over the home screen that unlocks first, if it has to. */
abstract class UnlockingSheet : FragmentActivity() {
    protected val app get() = application as BlackBoxusApp

    private sealed interface Step {
        data object Working : Step
        data class Unlock(val email: String, val fingerprint: Boolean, val error: String? = null) : Step
        data class Failed(val message: String) : Step
        data object Open : Step
    }

    private var step by mutableStateOf<Step>(Step.Working)
    private var busy by mutableStateOf(false)

    /** Unlocked in this sheet: that already checked who's holding the phone. */
    protected var unlockedHere = false
        private set

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        hideOverlays()
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        setContent { BlackBoxusTheme { Body() } }
        lifecycleScope.launch { begin() }
    }

    override fun onResume() {
        super.onResume()
        app.platform.activity = this
    }

    override fun onPause() {
        if (app.platform.activity === this) app.platform.activity = null
        super.onPause()
    }

    /** The vaults are open. Runs once. */
    protected abstract suspend fun opened(status: AppStatus)

    /** What to show once [show] was called. */
    @Composable
    protected abstract fun ColumnScope.Content()

    protected fun show() {
        step = Step.Open
    }

    protected fun fail(message: String) {
        step = Step.Failed(message)
    }

    private suspend fun begin() {
        val now = if (app.started) runCatching { Api.status() }.getOrNull() else null
        when {
            now?.account == null -> fail(getString(R.string.widget_signed_out))
            now.locked -> step = Step.Unlock(now.account.email, fingerprintOn(now))
            else -> opened(now)
        }
    }

    protected fun fingerprintOn(s: AppStatus) = s.hello.available && s.hello.enabled && !s.hello.needs_password

    private fun unlock(how: suspend () -> AppStatus) {
        val current = step as? Step.Unlock ?: return
        if (busy) return
        busy = true
        lifecycleScope.launch {
            val result = runCatching { withContext(Dispatchers.IO) { how() } }
            busy = false
            result.onSuccess {
                unlockedHere = true
                step = Step.Working
                opened(it)
            }.onFailure { e ->
                // Closing the prompt isn't an error: the button stays.
                if ((e as? CoreException)?.code != "hello_cancelled") step = current.copy(error = errorMessage(e))
            }
        }
    }

    @Composable
    private fun Body() {
        OverSheet({ if (!busy) finish() }) {
            when (val s = step) {
                Step.Working -> {
                    Text(getString(R.string.app_name), style = Type.rowMain)
                    Text(getString(R.string.passkeys_working), style = Type.note)
                    Gap(12.dp)
                }
                is Step.Unlock -> UnlockPart(
                    s.email, s.fingerprint, s.error, busy,
                    onFingerprint = { unlock { Api.unlockWithFingerprint() } },
                    onPassword = { password -> if (password.isNotEmpty()) unlock { Api.unlock(password) } },
                )
                is Step.Failed -> {
                    Text(getString(R.string.app_name), style = Type.rowMain)
                    Text(s.message, style = Type.note)
                    Gap(8.dp)
                    BigButton(getString(R.string.passkeys_close), ::finish, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
                }
                Step.Open -> Content()
            }
        }
    }
}

/** What the lock tile and the one-time codes widget open. */
class WidgetActivity : UnlockingSheet() {
    private var name by mutableStateOf("")
    private var logo by mutableStateOf<String?>(null)
    private var username by mutableStateOf("")
    private var code by mutableStateOf<TotpCode?>(null)
    /** The code last copied; a newer one shows a button to copy it. */
    private var copied by mutableStateOf<String?>(null)
    private var clears by mutableStateOf(30)

    override suspend fun opened(status: AppStatus) {
        if (intent.action != CODE) return finish()
        val key = intent.data?.schemeSpecificPart
        val kept = withContext(Dispatchers.IO) { WidgetStore.read(this@WidgetActivity) }
        val entry = kept.entries.firstOrNull { it.key == key }
        if (entry == null || kept.account != CodesWidget.activeId(status)) return gone()
        // The vaults were still open: check who's holding the phone anyway,
        // since the home screen is a tap away for anyone.
        if (!unlockedHere && fingerprintOn(status) && !verify()) return finish()
        val item = try {
            Api.getItem(entry.vault, entry.item)
        } catch (e: Exception) {
            val there = runCatching { Api.listItems(entry.vault).any { it.id == entry.item } }.getOrDefault(false)
            return if (there) fail(errorMessage(e)) else gone()
        }
        val index = item.fields.indexOfFirst { it.kind == "totp" }
        if (index < 0 || item.trashed_ms != null || item.archived_ms != null) return gone()
        name = item.title
        logo = item.logo
        username = item.fields.firstOrNull { it.kind == "username" }?.value.orEmpty()
        clears = runCatching { Api.settings().clipboard_seconds }.getOrDefault(30)
        try {
            code = Api.totpCode(entry.vault, entry.item, index)
        } catch (e: Exception) {
            return fail(errorMessage(e))
        }
        copy()
        show()
        while (true) {
            delay(1000)
            // Locked meanwhile (from the tile): nothing stays on screen.
            code = runCatching { Api.totpCode(entry.vault, entry.item, index) }.getOrElse { return finish() }
        }
    }

    private suspend fun gone() {
        withContext(Dispatchers.IO) { CodesWidget.reconcile(applicationContext) }
        withContext(Dispatchers.IO) { CodesWidget.draw(applicationContext) }
        fail(getString(R.string.widget_gone))
    }

    private suspend fun copy() {
        val now = code?.code ?: return
        runCatching { Api.copyText(now) }.onSuccess { copied = now }
    }

    private suspend fun verify(): Boolean = suspendCancellableCoroutine { done ->
        val prompt = BiometricPrompt(
            this,
            ContextCompat.getMainExecutor(this),
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    if (done.isActive) done.resume(true)
                }
                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                    if (done.isActive) done.resume(false)
                }
            },
        )
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder()
                .setTitle(getString(R.string.widget_verify))
                .setSubtitle(getString(R.string.widget_verify_sub))
                .setNegativeButtonText(getString(R.string.widget_cancel))
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build(),
        )
        done.invokeOnCancellation { runOnUiThread { prompt.cancelAuthentication() } }
    }

    @Composable
    override fun ColumnScope.Content() = CodePart(name, username, logo, code, copied, clears) { lifecycleScope.launch { copy() } }

    companion object {
        /** Unlock, and nothing more (the lock tile). */
        const val UNLOCK = "io.github.ktnreddy.blackboxus.UNLOCK"
        /** Show and copy a code (the widget); which one is in the data. */
        const val CODE = "io.github.ktnreddy.blackboxus.CODE"
    }
}

/**
 * Chooses the accounts on the widget. The home screen opens it when the
 * widget is added or changed, and Settings does too.
 */
class WidgetSetupActivity : UnlockingSheet() {
    private var choices by mutableStateOf<List<WidgetEntry>>(emptyList())
    private var titles by mutableStateOf<Map<String, String>>(emptyMap())
    private var chosen by mutableStateOf<List<String>>(emptyList())
    private var account = ""
    private var saving by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        // Until something is saved, a home screen adding the widget hears no.
        setResult(Activity.RESULT_CANCELED, answer())
        super.onCreate(savedInstanceState)
    }

    private fun answer() = Intent().putExtra(
        AppWidgetManager.EXTRA_APPWIDGET_ID,
        intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID),
    )

    override suspend fun opened(status: AppStatus) {
        account = CodesWidget.activeId(status) ?: return fail(getString(R.string.widget_signed_out))
        val kept = withContext(Dispatchers.IO) { WidgetStore.read(this@WidgetSetupActivity) }.takeIf { it.account == account }?.entries.orEmpty()
        try {
            val found = mutableListOf<WidgetEntry>()
            val names = HashMap<String, String>()
            for (vault in Api.localVaults().vaults) {
                for (item in Api.listItems(vault.id).filter(CodesWidget::fits)) {
                    val old = kept.firstOrNull { it.vault == vault.id && it.item == item.id }
                    val entry = CodesWidget.entry(this, vault.id, item, old?.key ?: WidgetStore.newKey())
                    found += entry
                    names[entry.key] = item.title
                }
            }
            titles = names
            choices = found.sortedBy { names[it.key]?.lowercase() }
            chosen = kept.map { it.key }.filter { k -> found.any { it.key == k } }
            show()
        } catch (e: Exception) {
            fail(errorMessage(e))
        }
    }

    private fun save() {
        if (saving) return
        saving = true
        lifecycleScope.launch {
            val picked = chosen.mapNotNull { k -> choices.firstOrNull { it.key == k } }
            withContext(Dispatchers.IO) { runCatching { CodesWidget.save(applicationContext, account, picked) } }
                .onSuccess {
                    setResult(Activity.RESULT_OK, answer())
                    finish()
                }
                .onFailure {
                    saving = false
                    fail(errorMessage(it))
                }
        }
    }

    @Composable
    override fun ColumnScope.Content() = PickPart(
        choices, titles, chosen, saving,
        onToggle = { k -> chosen = if (k in chosen) chosen - k else if (chosen.size < WidgetStore.MOST) chosen + k else chosen },
        onSave = ::save,
        onClose = ::finish,
    )
}
