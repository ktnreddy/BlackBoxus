package io.github.ktnreddy.blackboxus.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.BlackBoxusApp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Created
import io.github.ktnreddy.blackboxus.core.KitView
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.screens.FingerprintOffer
import io.github.ktnreddy.blackboxus.ui.screens.FirstRun
import io.github.ktnreddy.blackboxus.ui.screens.RecoverPage
import io.github.ktnreddy.blackboxus.ui.screens.Kit
import io.github.ktnreddy.blackboxus.ui.screens.Main
import io.github.ktnreddy.blackboxus.ui.screens.Unlock

/** `MobileApp.svelte`: which screen the app is on, from the Rust side's status. */
@Composable
fun BlackBoxusUi(app: BlackBoxusApp) {
    BlackBoxusTheme {
        PhoneColumn {
            if (!app.started) {
                Message("BlackBoxus couldn't start. Close it and open it again.")
            } else {
                Screens(app.platform.events)
            }
        }
    }
}

private sealed interface Screen {
    data object Loading : Screen
    data class Failed(val message: String) : Screen
    data object Kit : Screen
    data object FirstRun : Screen
    data object Offer : Screen
    data object Unlock : Screen
    data object Main : Screen
}

/** The Emergency Kit on screen: shown once after sign-up or recovery. */
private data class KitShown(val kit: KitView, val step: String?)

@Composable
private fun Screens(events: kotlinx.coroutines.flow.Flow<io.github.ktnreddy.blackboxus.core.CoreEvent>) {
    var status by remember { mutableStateOf<AppStatus?>(null) }
    var failed by remember { mutableStateOf<String?>(null) }
    /** The Emergency Kit, held only until the user confirms they wrote it down. */
    var kit by remember { mutableStateOf<KitShown?>(null) }
    var lockNotice by remember { mutableStateOf("") }
    /** Offer fingerprint unlock once, right after sign-up or sign-in. */
    var offerFingerprint by remember { mutableStateOf(false) }
    /** Whether the offer is step 4 of sign-up, or follows a sign-in. */
    var offerInSignup by remember { mutableStateOf(false) }
    /** Fingerprint unlock was turned off because the phone's fingerprints
     *  changed: offer it again, with that reason, once unlocked. */
    var fingerprintChanged by remember { mutableStateOf(false) }
    var recovering by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        runCatching { Api.status() }
            .onSuccess { status = it }
            .onFailure { failed = errorMessage(it) }
    }

    fun created(c: Created, step: String?) {
        kit = KitShown(c.kit, step)
        status = c.status
    }

    fun signedIn(s: AppStatus) {
        status = s
        offerInSignup = false
        offerFingerprint = s.hello.available && !s.hello.enabled
    }

    fun kitDone() {
        val step = kit?.step
        kit = null
        offerInSignup = step != null
        val s = status
        offerFingerprint = s != null && s.hello.available && !s.hello.enabled
    }

    val s = status
    val screen = when {
        failed != null -> Screen.Failed(failed!!)
        s == null -> Screen.Loading
        kit != null -> Screen.Kit
        s.account == null -> Screen.FirstRun
        offerFingerprint && !s.locked -> Screen.Offer
        s.locked -> Screen.Unlock
        else -> Screen.Main
    }
    Crossfade(screen::class, label = "screen") { _ ->
        when (screen) {
            Screen.Loading -> Box(Modifier.fillMaxSize())
            is Screen.Failed -> Message(screen.message)
            Screen.Kit -> kit?.let { k -> Kit(k.kit, again = false, step = k.step, onDone = ::kitDone) }
            Screen.FirstRun -> FirstRun(
                notice = lockNotice,
                onCreated = { created(it, "Step 3 of 4") },
                onSignedIn = ::signedIn,
                onRecovered = { created(it, null) },
            )
            Screen.Offer -> FingerprintOffer(offerInSignup, fingerprintChanged) { next ->
                offerFingerprint = false
                fingerprintChanged = false
                if (next != null) status = next
            }
            Screen.Unlock -> Box(Modifier.fillMaxSize()) {
                Unlock(
                    status = s!!,
                    notice = lockNotice,
                    onChange = { next ->
                        lockNotice = ""
                        status = next
                        if (!next.locked && fingerprintChanged) {
                            offerInSignup = false
                            offerFingerprint = next.hello.available && !next.hello.enabled
                            if (!offerFingerprint) fingerprintChanged = false
                        }
                    },
                    onForgot = { recovering = true },
                    onFingerprintReset = { fingerprintChanged = true },
                )
                if (recovering) {
                    BackHandler { recovering = false }
                    RecoverPage(s.account?.email ?: "", onBack = { recovering = false }) {
                        recovering = false
                        created(it, null)
                    }
                }
            }
            Screen.Main -> Main(
                status = s!!,
                onChange = { next, why ->
                    lockNotice = why ?: ""
                    status = next
                },
                events = events,
            )
        }
    }
}

@Composable
private fun Message(text: String) {
    Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        Text(text, style = Type.lede)
    }
}
