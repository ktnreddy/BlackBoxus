package io.github.ktnreddy.blackboxus.ui.screens

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.SecurityKey
import io.github.ktnreddy.blackboxus.core.SecurityKeys
import io.github.ktnreddy.blackboxus.core.SignInEntry
import io.github.ktnreddy.blackboxus.core.TwoStepSetup
import io.github.ktnreddy.blackboxus.core.TwoStepStatus
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.LinkButton
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Settings › Two-step login: an authenticator app's code after the master
 * password and Secret Key, on a device that hasn't passed it for 30 days.
 */
@Composable
internal fun TwoStepPage(onBack: () -> Unit, onNotice: (String) -> Unit, start: TwoStepStatus? = null) {
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf(start) }
    var setup by remember { mutableStateOf<TwoStepSetup?>(null) }
    var codes by remember { mutableStateOf<List<String>?>(null) }
    /** Turning off, or new backup codes: the master password is asked first. */
    var confirming by remember { mutableStateOf<String?>(null) }
    var code by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    /** Adding a security key, or the one being removed. */
    var adding by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<SecurityKey?>(null) }
    LaunchedEffect(Unit) {
        if (start != null) return@LaunchedEffect
        runCatching { Api.twoStepStatus() }.onSuccess { status = it }.onFailure { error = errorMessage(it) }
    }

    fun run(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                work()
            } catch (e: Exception) {
                error = errorMessage(e)
                if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "wrong_code") code = ""
            } finally {
                busy = false
            }
        }
    }

    val shown = codes
    if (shown != null) {
        PageScreen(
            "Backup codes", onBack, backLabel = "Settings", form = true,
            footer = { BigButton("I've saved them", { codes = null; setup = null; onBack() }, flow = true) },
        ) {
            PageLede("Each one signs you in once, if you can't use your authenticator app. Write them down or print them, and keep them with your Emergency Kit.", form = true)
            BoxCard {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (pair in shown.chunked(2)) {
                        Row(Modifier.fillMaxWidth()) {
                            for (c in pair) {
                                Text(c, style = Type.body.copy(fontFamily = FontFamily.Monospace), modifier = Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
            Note("They won't be shown again. New ones can be made here, which replaces these.", warn = true)
        }
        return
    }

    val s = setup
    if (s != null) {
        PageScreen(
            "Turn on two-step login", { setup = null; code = ""; password = "" }, backLabel = "Back", form = true,
            footer = {
                BigButton(
                    if (busy) "Turning on…" else "Turn on",
                    {
                        val (c, p) = code to password
                        run {
                            codes = Api.twoStepTurnOn(p, c)
                            password = ""
                            code = ""
                            status = TwoStepStatus(true, codes?.size ?: 0)
                        }
                    },
                    enabled = !busy && code.length >= 6 && password.isNotEmpty(), flow = true,
                )
            },
        ) {
            PageLede("1. Scan this with your authenticator app (Google Authenticator, Microsoft Authenticator, 2FAS…) on another device, or type the key into it.", form = true)
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                val image = remember(s.link) { qrBitmap(s.link) }
                Image(
                    image, null, filterQuality = FilterQuality.None,
                    modifier = Modifier.size(220.dp).clip(RoundedCornerShape(16.dp)).semantics { contentDescription = "Code for your authenticator app" },
                )
            }
            Text(
                s.secret.chunked(4).joinToString(" "),
                style = Type.body.copy(fontFamily = FontFamily.Monospace),
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
            )
            PageLede("2. Enter the six-digit code it shows, and your master password.", form = true)
            Field(code, { code = it.filter(Char::isDigit).take(6) }, label = "Code", placeholder = "123456", mono = true, keyboard = KeyboardType.Number, enabled = !busy)
            Field(password, { password = it }, label = "Master password", password = true, enabled = !busy, imeAction = ImeAction.Done)
            Note("An authenticator on this same phone protects less: whoever has this phone has both. Another device is better.")
            ErrorText(error)
        }
        return
    }

    val action = confirming
    if (action != null) {
        val danger = action != "codes"
        PageScreen(
            when (action) {
                "off" -> "Turn off two-step login"
                "key" -> "Remove security key"
                else -> "New backup codes"
            },
            { confirming = null; password = "" }, backLabel = "Back", form = true,
            footer = {
                BigButton(
                    when {
                        busy -> "Working…"
                        action == "off" -> "Turn off"
                        action == "key" -> "Remove"
                        else -> "Make new codes"
                    },
                    {
                        val p = password
                        run {
                            if (action == "off") {
                                Api.twoStepTurnOff(p)
                                status = TwoStepStatus(false, 0)
                                onNotice("Two-step login is off.")
                            } else if (action == "key") {
                                removing?.let { Api.securityKeyRemove(p, it.id) }
                                status = Api.twoStepStatus()
                                onNotice("Security key removed.")
                            } else {
                                codes = Api.twoStepNewCodes(p)
                            }
                            password = ""
                            confirming = null
                        }
                    },
                    enabled = !busy && password.isNotEmpty(), flow = true,
                    kind = if (danger) ButtonKind.Danger else ButtonKind.Primary,
                )
            },
        ) {
            PageLede(
                when (action) {
                    "off" -> "New devices will need only your master password and Secret Key again."
                    "key" -> "It no longer signs you in. Your authenticator app and backup codes still do."
                    else -> "Your old backup codes stop working."
                },
                form = true,
            )
            Field(password, { password = it }, label = "Master password", password = true, enabled = !busy, imeAction = ImeAction.Done)
            ErrorText(error)
        }
        return
    }

    if (adding) {
        AddKeyPage({ adding = false }) {
            adding = false
            onNotice("Security key added. Keep your backup codes too, in case you lose it.")
            run { status = Api.twoStepStatus() }
        }
        return
    }

    PageScreen("Two-step login", onBack, backLabel = "Settings", form = true) {
        PageLede(
            "Asks for a code from an authenticator app when your account signs in on a new device, as well as your " +
                "master password and Secret Key. Devices you use are asked again every 30 days.",
            form = true,
        )
        when (val st = status) {
            null -> Text(if (error.isEmpty()) "Checking…" else "", style = Type.small)
            else -> if (st.enabled) {
                Note("On. ${st.backup_codes_left} backup code${if (st.backup_codes_left == 1) "" else "s"} left.")
                if (st.keys.isNotEmpty()) {
                    val format = remember { DateFormat.getDateInstance(DateFormat.MEDIUM) }
                    BoxCard {
                        st.keys.forEachIndexed { i, k ->
                            if (i > 0) Hair()
                            Row(
                                Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(Modifier.weight(1f)) {
                                    Text("Security key ${i + 1}", style = Type.body)
                                    Text("Added ${format.format(Date(k.added_ms))}", style = Type.small)
                                }
                                LinkButton("Remove", { removing = k; confirming = "key" })
                            }
                        }
                    }
                }
                if (st.keys.size < 5) BigButton("Add a security key", { adding = true }, kind = ButtonKind.Ghost, enabled = !busy, icon = AppIcon.Key)
                BigButton("New backup codes", { confirming = "codes" }, kind = ButtonKind.Ghost, enabled = !busy)
                BigButton("Turn off", { confirming = "off" }, kind = ButtonKind.Danger, enabled = !busy)
            } else {
                BigButton(if (busy) "Preparing…" else "Turn on", { run { setup = Api.twoStepSetup() } }, enabled = !busy)
                Note("If you lose your authenticator and your backup codes, your recovery key still gets you in, and turns two-step login off.")
            }
        }
        ErrorText(error)
    }
}

/** Adds a security key: the master password, then the key itself. */
@Composable
internal fun AddKeyPage(onBack: () -> Unit, onAdded: () -> Unit) {
    val activity = LocalActivity.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var pin by remember { mutableStateOf("") }
    var asksPin by remember { mutableStateOf(false) }
    var waiting by remember { mutableStateOf(false) }
    var job by remember { mutableStateOf<Job?>(null) }
    var error by remember { mutableStateOf("") }

    fun add() {
        val on = activity ?: return
        if (job != null || password.isEmpty() || (asksPin && pin.isEmpty())) return
        error = ""
        val typed = pin.ifEmpty { null }
        pin = ""
        job = scope.launch {
            try {
                val ask = Api.securityKeyStart()
                waiting = true
                val made = SecurityKeys.add(on, ask, typed)
                waiting = false
                Api.securityKeyAdd(password, ask.client_data, made)
                password = ""
                onAdded()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "key_pin_needed") asksPin = true
                else error = errorMessage(e)
            } finally {
                waiting = false
                job = null
            }
        }
    }
    PageScreen(
        "Add a security key", { job?.cancel(); onBack() }, backLabel = "Back", form = true,
        footer = {
            if (waiting) BigButton("Stop", { job?.cancel() }, kind = ButtonKind.Ghost, flow = true)
            else BigButton(
                if (job != null) "Adding…" else "Add this key", ::add,
                enabled = job == null && password.isNotEmpty() && (!asksPin || pin.isNotEmpty()), flow = true,
            )
        },
    ) {
        PageLede("Any FIDO2 key works, such as a YubiKey. It signs you in on a new device in place of the code.", form = true)
        Field(password, { password = it }, label = "Master password", password = true, enabled = job == null, imeAction = if (asksPin) ImeAction.Next else ImeAction.Done)
        if (asksPin) Field(pin, { pin = it }, label = "Your security key's PIN", password = true, enabled = job == null, imeAction = ImeAction.Done)
        if (waiting) Note(KEY_HINT)
        else Note("iPhones can't use security keys with BlackBoxus. There, sign in with the code from your authenticator app or a backup code.")
        ErrorText(error)
    }
}

/** Settings › Sign-in history: recent sign-ins and failed attempts. */
@Composable
internal fun SignInHistoryPage(onBack: () -> Unit) {
    var entries by remember { mutableStateOf<List<SignInEntry>?>(null) }
    var error by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        runCatching { Api.signInHistory() }.onSuccess { entries = it }.onFailure { error = errorMessage(it) }
    }
    PageScreen("Sign-in history", onBack, backLabel = "Settings") {
        PageLede("The last 90 days: where your account signed in, and attempts with a wrong password or code. Unlocking with your master password counts as signing in.")
        val list = entries
        when {
            list == null -> Text(if (error.isEmpty()) "Loading…" else "", style = Type.small, modifier = Modifier.padding(horizontal = 8.dp))
            list.isEmpty() -> Text("Nothing yet.", style = Type.small, modifier = Modifier.padding(horizontal = 8.dp))
            else -> BoxCard {
                val format = remember { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT) }
                list.forEachIndexed { i, e ->
                    if (i > 0) Hair()
                    val failed = e.outcome == "wrong_password" || e.outcome == "wrong_code"
                    Column(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp)) {
                        Text(
                            when (e.outcome) {
                                "new_device" -> "Signed in on a new device"
                                "wrong_password" -> "Wrong master password"
                                "wrong_code" -> "Wrong two-step code"
                                else -> "Signed in"
                            },
                            style = Type.body.copy(color = if (failed) Palette.danger else Palette.text),
                        )
                        Text(
                            listOf(e.device.ifEmpty { "Unknown device" }, format.format(Date(e.at_ms))).joinToString(" · "),
                            style = Type.small,
                        )
                    }
                }
            }
        }
        ErrorText(error)
        if (list?.any { it.outcome == "wrong_password" || it.outcome == "wrong_code" } == true) {
            Note("Attempts you don't recognise mean someone may know your email. They still need your Secret Key, but a stronger master password and two-step login keep them out.", warn = true)
        }
    }
}
