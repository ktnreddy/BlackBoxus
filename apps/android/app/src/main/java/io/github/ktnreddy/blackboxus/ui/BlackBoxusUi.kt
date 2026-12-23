package io.github.ktnreddy.blackboxus.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import kotlinx.coroutines.launch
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
    // The vaults may have been unlocked from the autofill sheet while the
    // app was in the background: show them, not the unlock screen.
    val scope = rememberCoroutineScope()
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (status?.locked == true && status?.account != null && kit == null) {
            scope.launch {
                runCatching { Api.status() }.onSuccess { now -> if (!now.locked && status?.locked == true) status = now }
            }
        }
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
    // The widget belongs to one account: signed out or switched, it empties.
    val context = androidx.compose.ui.platform.LocalContext.current.applicationContext
    LaunchedEffect(s?.accounts) {
        if (s != null) {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                io.github.ktnreddy.blackboxus.widgets.CodesWidget.reconcile(context)
            }
        }
    }
    val screen = when {
        failed != null -> Screen.Failed(failed!!)
        s == null -> Screen.Loading
        kit != null -> Screen.Kit
        s.account == null -> Screen.FirstRun
        offerFingerprint && !s.locked -> Screen.Offer
        s.locked -> Screen.Unlock
        else -> Screen.Main
    }
    // Each side of the fade draws its own screen: drawing the current one in
    // both put two copies of it on screen during the fade.
    AnimatedContent(
        screen,
        contentKey = { it::class },
        transitionSpec = { fadeIn(tween(220)) togetherWith fadeOut(tween(220)) },
        label = "screen",
    ) { shown ->
        when (shown) {
            Screen.Loading -> Box(Modifier.fillMaxSize())
            is Screen.Failed -> Message(shown.message)
            Screen.Kit -> kit?.let { k -> Kit(k.kit, again = false, step = k.step, onDone = ::kitDone) }
            Screen.FirstRun -> FirstRun(
                notice = lockNotice,
                onCreated = { created(it, "Step 3 of 4") },
                onSignedIn = ::signedIn,
                onRecovered = { created(it, null) },
                accounts = s?.accounts.orEmpty(),
                onBackToAccount = {
                    lockNotice = ""
                    status = it
                },
            )
            Screen.Offer -> FingerprintOffer(offerInSignup, fingerprintChanged) { next ->
                offerFingerprint = false
                fingerprintChanged = false
                if (next != null) status = next
            }
            // Built again for each account, so nothing typed for one, such as
            // a password waiting for its code, is there for the next.
            Screen.Unlock -> key(s?.account?.email) { Box(Modifier.fillMaxSize()) {
                Unlock(
                    status = s!!,
                    notice = lockNotice,
                    onChange = { next ->
                        if (next.account != s.account) fingerprintChanged = false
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
            } }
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
