package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.shakeOn
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.LinkButton
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import androidx.lifecycle.withResumed
import kotlinx.coroutines.launch

/** `Unlock.svelte`: the fingerprint straight away if it's set up, or the master password. */
@Composable
fun Unlock(
    status: AppStatus,
    notice: String,
    onChange: (AppStatus) -> Unit,
    onForgot: () -> Unit,
    onFingerprintReset: () -> Unit,
) {
    val hello = status.hello
    val fingerprintReady = hello.available && hello.enabled && !hello.needs_password
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    /** The master password, kept while the two-step code is asked for. */
    var held by remember { mutableStateOf<String?>(null) }
    var code by remember { mutableStateOf("") }
    /** Wrong passwords so far: each one shakes the field. */
    var wrong by remember { mutableStateOf(0) }
    var typing by remember { mutableStateOf(false) }
    var confirmSignOut by remember { mutableStateOf(false) }
    var asked by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = androidx.compose.ui.platform.LocalContext.current
    var choosing by remember { mutableStateOf(false) }
    if (choosing) AccountsSheet(status.accounts, onChange) { choosing = false }

    fun withFingerprint() {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                onChange(Api.unlockWithFingerprint())
            } catch (e: CoreException) {
                // Closing the prompt isn't an error: the sensor button stays.
                if (e.code != "hello_cancelled") {
                    error = e.message
                    if (e.code in setOf("hello_missing", "hello_locked_out", "password_needed")) typing = true
                    if (e.code == "hello_missing") {
                        onFingerprintReset()
                        // Unlocking with the fingerprint was turned off: show that.
                        runCatching { Api.status() }.onSuccess(onChange)
                    }
                }
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    /** [answer]: a security key's, in place of the code. */
    fun send(answer: String?) {
        val asking = held != null
        if (busy || (answer == null && if (asking) code.isBlank() else password.isEmpty())) return
        busy = true
        error = ""
        // Held while the two-step code is asked for, then dropped.
        val typed = held ?: password
        password = ""
        scope.launch {
            try {
                onChange(Api.unlock(typed, answer ?: code.takeIf { asking }))
                held = null
                code = ""
            } catch (e: Exception) {
                if (needsCode(e)) {
                    held = typed
                } else {
                    error = errorMessage(e)
                    val c = (e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code
                    if (c == "wrong_password") wrong++
                    if (c == "wrong_code") code = "" else if (asking) held = null
                }
            } finally {
                busy = false
            }
        }
    }
    fun submit() = send(null)

    fun notYou() {
        if (!confirmSignOut) {
            confirmSignOut = true
            return
        }
        busy = true
        scope.launch {
            try {
                val out = Api.signOut()
                io.github.ktnreddy.blackboxus.passkeys.Transfer.withdraw(context)
                onChange(out)
            } catch (e: Exception) {
                error = errorMessage(e)
                busy = false
            }
        }
    }

    // Ask for the fingerprint straight away when it's set up, but only once
    // the app is on screen: the vaults can lock while it's in the background,
    // and a prompt asked for then can't be shown.
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(fingerprintReady) {
        if (fingerprintReady && !asked && notice.isEmpty()) {
            lifecycle.withResumed {}
            asked = true
            withFingerprint()
        }
    }
    val usePrint = fingerprintReady && !typing
    val message = error.ifEmpty { notice }

    Column(
        Modifier
            .fillMaxSize()
            .background(Palette.bg)
            .unlockGlow()
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .imePadding(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 28.dp, end = 28.dp, top = 96.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Image(
                painterResource(R.drawable.logo), "BlackBoxus",
                Modifier.size(84.dp).clip(RoundedCornerShape(24.dp)),
            )
            Text(
                "Welcome back",
                style = Type.flowTitle.copy(fontSize = 32.sp, letterSpacing = (-0.03).em),
                modifier = Modifier.padding(top = 18.dp),
            )
            Text(status.account?.email ?: "", style = Type.body.copy(color = Palette.muted))
            if (usePrint) {
                Box(
                    Modifier
                        .padding(top = 48.dp)
                        .size(104.dp)
                        .clip(CircleShape)
                        .background(Colors.warnFill)
                        .border(1.dp, Colors.accentLine, CircleShape)
                        .clickable(enabled = !busy, role = Role.Button, onClickLabel = "Unlock with fingerprint") {
                            withFingerprint()
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    AppIconView(AppIcon.Fingerprint, size = 52.dp, weight = 1.5f, tint = Palette.accent, label = "Unlock with fingerprint")
                }
                Text("Touch the sensor to unlock", style = Type.body.copy(color = Palette.soft), modifier = Modifier.padding(top = 6.dp))
                ErrorText(message)
            } else {
                Column(
                    Modifier.fillMaxWidth().padding(top = 32.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    if (held != null) {
                        CodeField(code, { code = it }, enabled = !busy, onKey = ::send, onDone = ::submit)
                    } else {
                        Field(
                            password, { password = it }, label = "Master password", password = true,
                            enabled = !busy, imeAction = ImeAction.Go, onDone = ::submit,
                            modifier = Modifier.shakeOn(wrong),
                        )
                    }
                    if (message.isNotEmpty()) {
                        ErrorText(message)
                    } else if (hello.enabled && hello.needs_password) {
                        Text(
                            "It's been 14 days, so type your master password this time. Your fingerprint works again after that.",
                            style = Type.label.copy(lineHeight = 1.5.em),
                            modifier = Modifier.padding(horizontal = 4.dp),
                        )
                    }
                    BigButton(if (busy) "Unlocking…" else "Unlock", ::submit, enabled = !busy && (if (held != null) code.isNotBlank() else password.isNotEmpty()), flow = true)
                    LinkButton("Forgot your master password?", onForgot, Modifier.fillMaxWidth(), enabled = !busy)
                }
            }
        }
        Column(
            Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (fingerprintReady) {
                val shape = CircleShape
                Box(
                    Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(shape).background(Palette.panel)
                        .border(1.dp, Palette.line, shape)
                        .clickable(enabled = !busy, role = Role.Button) { typing = !typing },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(if (typing) "Use fingerprint" else "Use master password", style = Type.buttonQuiet)
                }
            }
            if (status.accounts.size > 1) LinkButton("Switch account", { choosing = true }, enabled = !busy)
            Box(
                Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp))
                    .clickable(enabled = !busy, role = Role.Button, onClick = ::notYou)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (confirmSignOut) "Tap again to sign out of this phone" else "Not you? Sign out",
                    style = Type.label,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

/** `radial-gradient(ellipse 90% 45% at 50% 100%, rgba(255,106,26,.14), transparent 70%)` */
private fun Modifier.unlockGlow(): Modifier = this.drawBehind {
    val center = Offset(size.width / 2, size.height)
    val radius = size.width * 0.9f
    scale(scaleX = 1f, scaleY = (size.height * 0.45f) / radius, pivot = center) {
        drawCircle(
            Brush.radialGradient(0f to Color(0x24FF6A1A), 0.7f to Color.Transparent, center = center, radius = radius),
            radius = radius,
            center = center,
        )
    }
}
