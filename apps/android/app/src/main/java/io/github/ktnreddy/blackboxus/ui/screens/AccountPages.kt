package io.github.ktnreddy.blackboxus.ui.screens

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.KitView
import io.github.ktnreddy.blackboxus.core.SecurityKeys
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Settings › Email address: moves the account to a new address. The
 * master password and Secret Key stay the same; the recovery key stops
 * working, because it's tied to the address, so the page says so first.
 */
@Composable
internal fun ChangeEmailPage(
    email: String,
    hasRecoveryKey: Boolean?,
    onBack: () -> Unit,
    onChanged: (AppStatus, String) -> Unit,
    onNewRecoveryKey: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var next by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    /** Changed, and there was a recovery key: offer a new one. */
    var recoveryGone by remember { mutableStateOf(false) }

    fun change() {
        if (busy || password.isEmpty() || next.isBlank()) return
        busy = true
        error = ""
        val (p, n) = password to next
        password = ""
        scope.launch {
            try {
                val had = Api.changeEmail(p, n.trim())
                val status = Api.status()
                onChanged(status, "Your email address is now ${status.account?.email ?: n.trim()}. Use it to sign in on your other devices.")
                if (had) recoveryGone = true else onBack()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    if (recoveryGone) {
        PageScreen(
            "Make a new recovery key", onBack, backLabel = "Settings", form = true,
            footer = {
                BigButton("Make a new recovery key", onNewRecoveryKey, flow = true)
                BigButton("Not now", onBack, kind = io.github.ktnreddy.blackboxus.ui.ButtonKind.Ghost)
            },
        ) {
            PageLede("Your old recovery key stopped working, because it was tied to your old email address.", form = true)
            Note("Without one, a forgotten master password can't be undone. Make a new one now and keep it with your Emergency Kit.", warn = true)
        }
        return
    }

    PageScreen(
        "Email address", onBack, backLabel = "Settings", form = true,
        footer = {
            Text(
                "Your master password and Secret Key stay the same.",
                style = Type.small, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth(),
            )
            BigButton(if (busy) "Changing…" else "Change email address", ::change, enabled = !busy && password.isNotEmpty() && next.isNotBlank(), flow = true)
        },
    ) {
        PageLede("You sign in with $email now. Your other devices are signed out and sign in again with the new address.", form = true)
        if (hasRecoveryKey == true) {
            Note("Your recovery key is tied to your email address, so it stops working. You can make a new one straight after.", warn = true)
        }
        Field(next, { next = it }, label = "New email address", placeholder = "you@example.com", keyboard = KeyboardType.Email, enabled = !busy)
        Field(password, { password = it }, label = "Master password", password = true, enabled = !busy, imeAction = ImeAction.Go, onDone = ::change)
        ErrorText(error)
    }
}

/**
 * Settings › Emergency Kit › New Secret Key: for when the kit was lost or
 * seen by someone. The old kit stops working; the new one is shown next.
 */
@Composable
internal fun NewSecretKeyPage(onBack: () -> Unit, onKit: (KitView) -> Unit) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }

    fun replace() {
        if (busy || password.isEmpty()) return
        busy = true
        error = ""
        val p = password
        password = ""
        scope.launch {
            try {
                onKit(Api.newSecretKey(p))
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen(
        "New Secret Key", onBack, backLabel = "Settings", form = true,
        footer = {
            BigButton(if (busy) "Replacing…" else "Replace my Secret Key", ::replace, enabled = !busy && password.isNotEmpty(), flow = true)
        },
    ) {
        PageLede("If your Emergency Kit was lost, or someone may have seen it, replace the Secret Key so the old kit is useless.", form = true)
        Note(
            "Your other devices are signed out and need to be added again, with the new Emergency Kit or a signed-in phone. " +
                "Your master password, vaults and recovery key stay the same.",
            warn = true,
        )
        Field(password, { password = it }, label = "Master password", password = true, enabled = !busy, imeAction = ImeAction.Go, onDone = ::replace)
        ErrorText(error)
    }
}

/** Whether [e] says the account wants a two-step code on this device. */
internal fun needsCode(e: Throwable) = (e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "two_step_needed"

/**
 * The two-step code, asked for after the master password on a device that
 * hasn't passed it for 30 days. Six digits from the authenticator app, or
 * a backup code.
 */
@Composable
internal fun CodeField(code: String, onCode: (String) -> Unit, enabled: Boolean, onKey: (String) -> Unit, onDone: () -> Unit) {
    Note("Your account has two-step login on. Enter the code your authenticator app shows for BlackBoxus, or one of your backup codes.")
    Field(
        // A full keyboard: backup codes have letters, and a number pad
        // couldn't type them.
        code, { onCode(it.take(16)) }, label = "Code", placeholder = "123456", mono = true, enabled = enabled,
        keyboard = KeyboardType.Ascii, capitalization = KeyboardCapitalization.Characters,
        imeAction = ImeAction.Go, onDone = onDone,
    )
    KeyStep(enabled, onKey)
}

/**
 * Under the code: signing in with a security key instead, when the account
 * has one. [onKey] gets its answer, to give in place of the code.
 */
@Composable
private fun KeyStep(enabled: Boolean, onKey: (String) -> Unit) {
    val activity = LocalActivity.current ?: return
    val scope = rememberCoroutineScope()
    var has by remember { mutableStateOf(false) }
    var waiting by remember { mutableStateOf<Job?>(null) }
    var asksPin by remember { mutableStateOf(false) }
    var pin by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { has = runCatching { Api.signInKeyAsk() }.getOrNull() != null }
    if (!has) return

    fun use() {
        if (waiting != null || (asksPin && pin.isEmpty())) return
        error = ""
        val typed = pin.ifEmpty { null }
        pin = ""
        waiting = scope.launch {
            try {
                // Asked for afresh: each one works once.
                val ask = Api.signInKeyAsk() ?: return@launch
                val answer = SecurityKeys.sign(activity, ask, typed)
                asksPin = false
                onKey(answer)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "key_pin_needed") asksPin = true
                else error = errorMessage(e)
            } finally {
                waiting = null
            }
        }
    }
    if (waiting != null) {
        Note(KEY_HINT)
        BigButton("Stop", { waiting?.cancel() }, kind = ButtonKind.Ghost)
    } else {
        if (asksPin) Field(pin, { pin = it }, label = "Your security key's PIN", password = true, enabled = enabled, imeAction = ImeAction.Go, onDone = ::use)
        BigButton(if (asksPin) "Continue" else "Use a security key", ::use, kind = ButtonKind.Ghost, enabled = enabled, icon = AppIcon.Key)
    }
    ErrorText(error)
}

/** How to use a security key with a phone. */
internal const val KEY_HINT = "Hold your security key flat against the back of your phone, or plug it in and touch it when it blinks."
