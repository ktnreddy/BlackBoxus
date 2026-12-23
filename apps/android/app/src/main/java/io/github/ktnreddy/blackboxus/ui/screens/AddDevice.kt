package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.SignInNotice
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.FlowLede
import io.github.ktnreddy.blackboxus.ui.FlowScreen
import io.github.ktnreddy.blackboxus.ui.FlowTitle
import io.github.ktnreddy.blackboxus.ui.FlowTop
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.Type
import androidx.compose.animation.togetherWith
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How often a new device asks whether its code was approved. */
private const val CHECK_EVERY_MS = 3000L

/**
 * A QR code drawn as an image: dark squares on white with a quiet margin,
 * as scanners expect whatever the app's colours.
 */
fun qrBitmap(text: String, size: Int = 360): ImageBitmap {
    val hints = mapOf(EncodeHintType.MARGIN to 2, EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M)
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size, hints)
    val pixels = IntArray(matrix.width * matrix.height) { i ->
        if (matrix.get(i % matrix.width, i / matrix.width)) android.graphics.Color.BLACK else android.graphics.Color.WHITE
    }
    return android.graphics.Bitmap.createBitmap(pixels, matrix.width, matrix.height, android.graphics.Bitmap.Config.ARGB_8888)
        .asImageBitmap()
}

/**
 * On a phone not yet signed in: shows a code for a signed-in device to
 * scan, instead of typing the Secret Key. Once approved, asks for the
 * master password, which the code never carries.
 */
@Composable
fun DeviceCodeStep(onBack: () -> Unit, onSignedIn: (AppStatus) -> Unit) {
    val scope = rememberCoroutineScope()
    var code by remember { mutableStateOf<String?>(null) }
    var left by remember { mutableLongStateOf(0L) }
    var email by remember { mutableStateOf<String?>(null) }
    var expired by remember { mutableStateOf(false) }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableStateOf(0) }
    /** The master password, kept while the two-step code is asked for. */
    var held by remember { mutableStateOf<String?>(null) }
    var code2 by remember { mutableStateOf("") }

    // A fresh code each round; asked about every few seconds until it's
    // approved or runs out.
    LaunchedEffect(round) {
        expired = false
        email = null
        error = ""
        val shown = runCatching { Api.deviceCode() }.getOrElse {
            error = errorMessage(it)
            return@LaunchedEffect
        }
        code = shown.code
        val until = System.currentTimeMillis() + shown.seconds * 1000
        while (email == null) {
            left = ((until - System.currentTimeMillis()) / 1000).coerceAtLeast(0)
            val progress = runCatching { Api.deviceCodeCheck() }.getOrNull()
            when (progress?.status) {
                "ready" -> email = progress.email
                "expired" -> {
                    expired = true
                    code = null
                    return@LaunchedEffect
                }
            }
            if (email == null) delay(CHECK_EVERY_MS.coerceAtMost(1000L * (left + 1)))
        }
    }
    // Leaving the screen forgets the code.
    DisposableEffect(Unit) { onDispose { scope.launch { runCatching { Api.deviceCodeCancel() } } } }

    /** [answer]: a security key's, in place of the code. */
    fun send(answer: String?) {
        val asking = held != null
        if (busy || (answer == null && if (asking) code2.isBlank() else password.isEmpty())) return
        busy = true
        error = ""
        val pw = held ?: password
        password = ""
        scope.launch {
            try {
                onSignedIn(Api.deviceCodeSignIn(pw, answer ?: code2.takeIf { asking }))
                held = null
            } catch (e: Exception) {
                if (needsCode(e)) {
                    held = pw
                } else {
                    error = errorMessage(e)
                    if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "wrong_code") code2 = ""
                    else if (asking) held = null
                }
            } finally {
                busy = false
            }
        }
    }
    fun signIn() = send(null)

    val ready = email
    // Approved on the other device: the code gives way to the password.
    androidx.compose.animation.AnimatedContent(
        targetState = ready,
        transitionSpec = {
            androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(220)) togetherWith
                androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(160))
        },
        contentKey = { it != null },
        label = "device code",
    ) { ready ->
    FlowScreen(
        top = FlowTop.Back(onBack),
        foot = when {
            ready != null -> { { BigButton(if (busy) "Signing in…" else "Sign in", ::signIn, enabled = !busy && (if (held != null) code2.isNotBlank() else password.isNotEmpty()), flow = true) } }
            expired -> { { BigButton("Show a new code", { round++ }, flow = true) } }
            else -> null
        },
    ) {
        if (ready != null) {
            FlowTitle("Approved")
            FlowLede("Type the master password for $ready to finish signing in on this phone.", Modifier.padding(bottom = 6.dp))
            if (held != null) {
                CodeField(code2, { code2 = it }, enabled = !busy, onKey = ::send, onDone = ::signIn)
            } else {
                Field(password, { password = it }, label = "Master password", password = true, enabled = !busy, imeAction = ImeAction.Go, onDone = ::signIn)
            }
        } else {
            FlowTitle("Scan this with a signed-in device")
            FlowLede(
                "On your phone, open BlackBoxus › Settings › Sign-in & devices › Add a device and point the camera here. It sends your " +
                    "Secret Key to this phone, so you won't need to type it. Your master password is never sent.",
                Modifier.padding(bottom = 6.dp),
            )
            val shown = code
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                if (shown != null) {
                    val image = remember(shown) { qrBitmap(shown) }
                    Image(
                        image, null, filterQuality = FilterQuality.None,
                        modifier = Modifier.widthIn(max = 260.dp).size(240.dp).clip(RoundedCornerShape(16.dp))
                            .semantics { contentDescription = "Code for adding this device" },
                    )
                } else if (expired) {
                    Note("That code ran out after five minutes. Show a new one and scan it again.")
                }
            }
            if (shown != null) {
                Text(
                    if (left > 0) "Waiting for approval · ${left / 60}:${"%02d".format(left % 60)} left" else "Waiting for approval…",
                    style = Type.small,
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                )
            }
        }
        ErrorText(error)
    }
    }
}

/**
 * Settings › Add a device, on a signed-in phone: scans the code a new
 * device shows, then asks before sending it the Secret Key.
 */
@Composable
fun AddDevicePage(onBack: () -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var scanning by remember { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }

    fun approve() {
        val code = scanned ?: return
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                Api.approveDevice(code)
                scanned = null
                onNotice("Approved. Type your master password on the new device to finish.")
                onBack()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    if (scanning) {
        ScanOverlay(
            onScanned = {
                scanning = false
                if (it.startsWith("blackboxus-enrol:")) {
                    scanned = it
                    error = ""
                } else {
                    error = "That isn't a BlackBoxus code for adding a device. Scan the code your new device shows."
                }
            },
            onClose = { why ->
                scanning = false
                why?.let { error = it }
            },
            denied = "BlackBoxus needs the camera to scan the new device's code.",
        )
        return
    }

    PageScreen("Add a device", onBack, backLabel = "Settings", form = true) {
        if (scanned == null) {
            PageLede(
                "On the new phone or computer, choose Sign in, then \"Use a signed-in device\". Scan the code it shows, " +
                    "and it signs in without typing your Secret Key.",
                form = true,
            )
            BigButton("Scan the code", { scanning = true }, icon = AppIcon.Scan)
        } else {
            PageLede("Add this device to your account?", form = true)
            Note(
                "It gets your email and Secret Key. Only approve a code on a device of your own that you're setting " +
                    "up right now, never one someone sent you or showed you.",
                warn = true,
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                SmallButton("Cancel", { scanned = null }, Modifier.weight(1f), kind = ButtonKind.Ghost, enabled = !busy)
                SmallButton(if (busy) "Adding…" else "Add it", ::approve, Modifier.weight(1f), enabled = !busy)
            }
        }
        ErrorText(error)
    }
}

/**
 * The notice shown when the account signed in on a device it hadn't used
 * before: someone who didn't can sign it out at once.
 */
@Composable
fun SignInNoticeCard(notice: SignInNotice, onDone: () -> Unit, onNotice: (String) -> Unit, modifier: Modifier = Modifier) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var sure by remember { mutableStateOf(false) }
    val what = notice.label.ifEmpty { "a new device" }
    Column(
        modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(Palette.panel).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("New sign-in", style = Type.body)
        Text(
            "Your account signed in on $what, ${day(notice.signed_in_ms)}. If that wasn't you, sign it out and change " +
                "your master password.",
            style = Type.note,
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            SmallButton(
                "That was me",
                {
                    scope.launch {
                        runCatching { Api.signInNoticesSeen(notice.signed_in_ms) }
                        onDone()
                    }
                },
                Modifier.weight(1f), kind = ButtonKind.Ghost, enabled = !busy,
            )
            SmallButton(
                if (sure) "Tap again to sign out" else "Sign it out",
                {
                    if (!sure) {
                        sure = true
                    } else {
                        busy = true
                        scope.launch {
                            try {
                                Api.signOutDevice(notice.id)
                                runCatching { Api.signInNoticesSeen(notice.signed_in_ms) }
                                onNotice("Signed out. Now change your master password in Settings.")
                                onDone()
                            } catch (e: Exception) {
                                onNotice(errorMessage(e))
                            } finally {
                                busy = false
                            }
                        }
                    }
                },
                Modifier.weight(1f), kind = ButtonKind.Danger, enabled = !busy,
            )
        }
    }
}
