package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.FlowLede
import io.github.ktnreddy.blackboxus.ui.FlowScreen
import io.github.ktnreddy.blackboxus.ui.FlowStep
import io.github.ktnreddy.blackboxus.ui.FlowTitle
import io.github.ktnreddy.blackboxus.ui.FlowTop
import io.github.ktnreddy.blackboxus.ui.NewPassword
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.core.Created
import kotlinx.coroutines.launch

/**
 * `FingerprintOffer.svelte`: offered once after sign-up or sign-in, or
 * again after the phone's fingerprints changed.
 */
@Composable
fun FingerprintOffer(signup: Boolean, changed: Boolean, onDone: (AppStatus?) -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    FlowScreen(
        top = if (signup) FlowTop.Steps(4, null) else FlowTop.None,
        foot = {
            BigButton(if (busy) "Waiting for your fingerprint…" else "Turn on fingerprint unlock", {
                busy = true
                error = ""
                scope.launch {
                    try {
                        onDone(Api.helloEnable())
                    } catch (e: CoreException) {
                        // Closing the fingerprint prompt just leaves the choice here.
                        if (e.code != "hello_cancelled") error = e.message
                    } catch (e: Exception) {
                        error = errorMessage(e)
                    } finally {
                        busy = false
                    }
                }
            }, enabled = !busy, flow = true)
            BigButton("Not now", { onDone(null) }, kind = ButtonKind.Ghost, enabled = !busy)
        },
    ) {
        if (signup) FlowStep("Step 4 of 4")
        FlowTitle(if (changed) "Set up fingerprint unlock again?" else "Unlock with your fingerprint?")
        FlowLede(
            if (changed) "The fingerprints on this phone changed, so fingerprint unlock was turned off to keep your vault safe. Turn it back on with a quick check."
            else "Faster than typing your master password every time. The key stays in this phone's secure chip and never leaves it.",
        )
        Box(Modifier.fillMaxWidth().padding(vertical = 32.dp), contentAlignment = Alignment.Center) {
            AppIconView(AppIcon.Fingerprint, size = 64.dp, weight = 1.4f, tint = Palette.accent)
        }
        Text(
            "You'll still type your master password once every 14 days, so you don't forget it.",
            style = Type.small, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth(),
        )
        ErrorText(error)
    }
}

/** Forgot the master password on a locked phone: the recovery key, then a new password. */
@Composable
fun RecoverPage(email: String, onBack: () -> Unit, onRecovered: (Created) -> Unit) {
    val scope = rememberCoroutineScope()
    var key by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    PageScreen("Forgot your master password?", onBack, form = true, small = true) {
        PageLede(
            "Your recovery key from the Emergency Kit lets you choose a new master password. Your vaults stay as they are, and other devices are signed out.",
            form = true,
        )
        Field(key, { key = it }, label = "Recovery key", password = true, enabled = !busy)
        NewPassword(email, password, { password = it }, confirm, { confirm = it }, { ok = it }, enabled = !busy, label = "New master password", big = false)
        ErrorText(error)
        BigButton(if (busy) "Recovering…" else "Continue and set the new password", {
            busy = true
            error = ""
            val (k, p, a) = Triple(key, password, confirm)
            password = ""
            confirm = ""
            scope.launch {
                try {
                    val c = Api.recoverAccount(email, k, p, a)
                    key = ""
                    onRecovered(c)
                } catch (e: Exception) {
                    error = errorMessage(e)
                } finally {
                    busy = false
                }
            }
        }, enabled = !busy && key.isNotBlank() && ok)
    }
}
