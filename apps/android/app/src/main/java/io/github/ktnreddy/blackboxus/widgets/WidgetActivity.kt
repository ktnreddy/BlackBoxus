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
import io.github.ktnreddy.blackboxus.core.ItemView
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
import kotlinx.coroutines.Job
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

    protected open suspend fun begin() {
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

/** What the lock tile, and an item on a widget, open. */
class WidgetActivity : UnlockingSheet() {
    private var item by mutableStateOf<ItemView?>(null)
    private var code by mutableStateOf<TotpCode?>(null)
    /** The code last copied; a newer one shows a button to copy it. */
    private var copied by mutableStateOf<String?>(null)
    /** The field last copied, by name. */
    private var said by mutableStateOf<String?>(null)
    private var clears by mutableStateOf(30)
    private val kind get() = if (intent.action == CODE) WidgetKind.Codes else WidgetKind.Favourites
    private lateinit var entry: WidgetEntry
    private var clearing: Job? = null

    override suspend fun opened(status: AppStatus) {
        if (intent.action != CODE && intent.action != ITEM) return finish()
        val key = intent.data?.schemeSpecificPart
        val kept = withContext(Dispatchers.IO) { WidgetStore.read(this@WidgetActivity, kind) }
        val found = kept.entries.firstOrNull { it.key == key }
        if (found == null || kept.account != Widgets.activeId(status)) return gone()
        entry = found
        // The vaults were still open: check who's holding the phone anyway,
        // since the home screen is a tap away for anyone.
        if (!unlockedHere && fingerprintOn(status) && !verify()) return finish()
        val now = try {
            Api.getItem(entry.vault, entry.item)
        } catch (e: Exception) {
            val there = runCatching { Api.listItems(entry.vault).any { it.id == entry.item } }.getOrDefault(false)
            return if (there) fail(errorMessage(e)) else gone()
        }
        if (now.trashed_ms != null || now.archived_ms != null) return gone()
        clears = runCatching { Api.settings().clipboard_seconds }.getOrDefault(30)
        item = now
        if (kind == WidgetKind.Codes) showCode(now) else showFields()
    }

    private suspend fun showCode(now: ItemView) {
        val index = now.fields.indexOfFirst { it.kind == "totp" }
        if (index < 0) return gone()
        try {
            code = Api.totpCode(entry.vault, entry.item, index)
        } catch (e: Exception) {
            return fail(errorMessage(e))
        }
        copyCode()
        show()
        while (true) {
            delay(1000)
            // Locked meanwhile (from the tile): nothing stays on screen.
            code = runCatching { Api.totpCode(entry.vault, entry.item, index) }.getOrElse { return finish() }
        }
    }

    private suspend fun showFields() {
        show()
        while (true) {
            delay(1000)
            if (runCatching { Api.status().locked }.getOrDefault(true)) return finish()
        }
    }

    private suspend fun gone() {
        withContext(Dispatchers.IO) {
            Widgets.reconcile(applicationContext, kind)
            Widgets.draw(applicationContext, kind)
        }
        fail(getString(if (kind == WidgetKind.Codes) R.string.widget_gone else R.string.widget_item_gone))
    }

    private suspend fun copyCode() {
        val now = code?.code ?: return
        runCatching { Api.copyText(now) }.onSuccess { copied = now }
    }

    private fun copyField(index: Int, name: String) {
        lifecycleScope.launch {
            runCatching { Api.copyField(entry.vault, entry.item, index) }
                .onSuccess {
                    said = name
                    clearing?.cancel()
                    clearing = lifecycleScope.launch {
                        delay(clears * 1000L)
                        said = null
                    }
                }
                .onFailure { fail(errorMessage(it)) }
        }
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
                .setTitle(getString(if (kind == WidgetKind.Codes) R.string.widget_verify else R.string.widget_verify_item))
                .setSubtitle(getString(R.string.widget_verify_sub))
                .setNegativeButtonText(getString(R.string.widget_cancel))
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build(),
        )
        done.invokeOnCancellation { runOnUiThread { prompt.cancelAuthentication() } }
    }

    @Composable
    override fun ColumnScope.Content() {
        val shown = item ?: return
        if (kind == WidgetKind.Codes) {
            val username = shown.fields.firstOrNull { it.kind == "username" }?.value.orEmpty()
            CodePart(shown.title, username, shown.logo, code, copied, clears) { lifecycleScope.launch { copyCode() } }
        } else {
            FieldsPart(shown, said, clears, ::copyField)
        }
    }

    companion object {
        /** Unlock, and nothing more (the lock tile). */
        const val UNLOCK = "io.github.ktnreddy.blackboxus.UNLOCK"
        /** Show and copy a code; which one is in the data. */
        const val CODE = "io.github.ktnreddy.blackboxus.CODE"
        /** Copy a favourite's username, password or card number. */
        const val ITEM = "io.github.ktnreddy.blackboxus.ITEM"
    }
}

/**
 * Chooses what's on a widget. The home screen opens it when the widget is
 * added or changed, and Settings does too.
 */
abstract class SetupSheet(private val kind: WidgetKind) : UnlockingSheet() {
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
        account = Widgets.activeId(status) ?: return fail(getString(R.string.widget_signed_out))
        val kept = withContext(Dispatchers.IO) { WidgetStore.read(this@SetupSheet, kind) }.takeIf { it.account == account }?.entries.orEmpty()
        try {
            val found = mutableListOf<WidgetEntry>()
            val names = HashMap<String, String>()
            val starred = HashSet<String>()
            for (vault in Api.localVaults().vaults) {
                for (item in Api.listItems(vault.id).filter { Widgets.fits(kind, it) }) {
                    val old = kept.firstOrNull { it.vault == vault.id && it.item == item.id }
                    val entry = Widgets.entry(this, vault.id, item, old?.key ?: WidgetStore.newKey())
                    found += entry
                    names[entry.key] = item.title
                    if (item.favorite) starred += entry.key
                }
            }
            titles = names
            // Starred ones first, and already ticked the first time.
            val stars = if (kind == WidgetKind.Favourites) starred else emptySet()
            choices = found.sortedWith(compareBy({ it.key !in stars }, { names[it.key]?.lowercase() }))
            chosen = if (kept.isEmpty()) {
                choices.map { it.key }.filter { it in stars }.take(kind.most)
            } else {
                kept.map { it.key }.filter { k -> found.any { it.key == k } }
            }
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
            withContext(Dispatchers.IO) { runCatching { Widgets.save(applicationContext, kind, account, picked) } }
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
        kind, choices, titles, chosen, saving,
        onToggle = { k -> chosen = if (k in chosen) chosen - k else if (chosen.size < kind.most) chosen + k else chosen },
        onSave = ::save,
        onClose = ::finish,
    )
}

/** The accounts on the one-time codes widget. */
class WidgetSetupActivity : SetupSheet(WidgetKind.Codes)

/** The items on the favourites widget. */
class FavouritesSetupActivity : SetupSheet(WidgetKind.Favourites)
