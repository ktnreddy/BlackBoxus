package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.DeviceView
import io.github.ktnreddy.blackboxus.core.ShareLinkView
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.AreaField
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date

/** `PickRow.svelte`: a row showing a choice that opens a menu. */
@Composable
fun <T> PickRow(label: String, value: T, options: List<Pair<T, String>>, onPick: (T) -> Unit, enabled: Boolean = true) {
    var open by remember { mutableStateOf(false) }
    val shown = options.firstOrNull { it.first == value }?.second ?: ""
    val shape = RoundedCornerShape(18.dp)
    Box {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 54.dp).clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape)
                .clickable(enabled = enabled, role = Role.DropdownList, onClickLabel = "$label: $shown") { open = true }
                .padding(horizontal = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(label, style = Type.body.copy(fontSize = 15.sp, color = Palette.soft))
            Text(shown, style = Type.rowMain, modifier = Modifier.weight(1f), textAlign = TextAlign.End)
            AppIconView(AppIcon.Down, size = 16.dp, tint = Palette.muted)
        }
        DropdownMenu(open, { open = false }, containerColor = Palette.panel2, shape = RoundedCornerShape(16.dp)) {
            for ((id, text) in options) {
                val current = id == value
                DropdownMenuItem(
                    text = { Text(text, style = Type.body.copy(color = if (current) Palette.accent else Palette.text)) },
                    onClick = {
                        open = false
                        onPick(id)
                    },
                    trailingIcon = if (current) {
                        { AppIconView(AppIcon.Check, size = 18.dp, tint = Palette.accent) }
                    } else {
                        null
                    },
                )
            }
        }
    }
}

/** `.dv-list`: rows with an icon, lines of text and an action. */
@Composable
private fun DeviceRow(icon: AppIcon, here: Boolean, name: String, lines: List<String>, action: (@Composable () -> Unit)?) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 72.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            Modifier.size(40.dp).clip(CircleShape).background(if (here) Color(0x1FFF6A1A) else Palette.panel2),
            contentAlignment = Alignment.Center,
        ) { AppIconView(icon, size = 20.dp, tint = if (here) Palette.accent else Palette.muted) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, style = Type.rowMain)
            for (l in lines) Text(l, style = Type.small)
        }
        action?.invoke()
    }
}

/** A "Sign out" or "Stop" pill that needs a second tap. */
@Composable
private fun SurePill(text: String, sure: Boolean, enabled: Boolean, onClick: () -> Unit) =
    Pill(
        if (sure) "Tap again" else text, enabled = enabled,
        color = if (sure) Colors.errorText else Palette.soft, line = if (sure) Color(0xFF6B2A2A) else Palette.line, onClick = onClick,
    )

internal fun deviceName(d: DeviceView): String {
    if (d.read_only) return "Trusted contact (read-only)"
    val parts = d.label.split(" · ")
    return if (parts.size > 1) parts[0] else parts[0].ifEmpty { "An older BlackBoxus app" }
}

internal fun deviceApp(d: DeviceView) = d.label.split(" · ").last()

internal fun deviceLastUsed(ms: Long, now: Long = System.currentTimeMillis()): String {
    val hours = (now - ms) / 3_600_000
    if (hours < 1) return "Active in the last hour"
    if (hours < 24) return "Used $hours ${if (hours == 1L) "hour" else "hours"} ago"
    val days = hours / 24
    if (days < 14) return "Used $days ${if (days == 1L) "day" else "days"} ago"
    return "Last used ${day(ms)}"
}

/** Settings › Signed-in devices. */
@Composable
fun DevicesPage(onBack: () -> Unit, onNotice: (String) -> Unit, preview: List<DeviceView>? = null) {
    val scope = rememberCoroutineScope()
    var devices by remember { mutableStateOf(preview) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var confirming by remember { mutableStateOf<String?>(null) }

    suspend fun load() {
        runCatching { Api.listDevices() }.onSuccess { devices = it }.onFailure { error = errorMessage(it) }
    }
    if (preview == null) LaunchedEffect(Unit) { load() }

    fun lockOthers() {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            runCatching { Api.lockOtherDevices() }
                .onSuccess { onNotice("Your other devices are locking. One that's offline locks once it's back online.") }
                .onFailure { error = errorMessage(it) }
            busy = false
        }
    }

    fun signOut(id: String) {
        if (busy) return
        if (confirming != id) {
            confirming = id
            return
        }
        busy = true
        error = ""
        scope.launch {
            try {
                if (id == "others") {
                    val n = Api.signOutOtherDevices()
                    onNotice(if (n == 1L) "Signed out 1 other device." else "Signed out $n other devices.")
                } else {
                    Api.signOutDevice(id)
                    onNotice("Signed out. It needs your master password to open again.")
                }
                confirming = null
                load()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen("Signed-in devices", onBack, backLabel = "Settings") {
        PageLede("Where your account is signed in. Sign out anything you don't recognise, then change your master password.")
        ErrorText(error)
        val list = devices
        when {
            list != null -> {
                BoxCard {
                    list.forEachIndexed { i, d ->
                        if (i > 0) Hair()
                        DeviceRow(
                            if (d.read_only) AppIcon.Users else AppIcon.Shield, d.current, deviceName(d),
                            listOf(
                                if (d.current) "This phone · active now" else deviceLastUsed(d.last_used_ms),
                                (if (!d.read_only && deviceApp(d).isNotEmpty() && d.label.contains(" · ")) "${deviceApp(d)} · " else "") + "signed in ${day(d.signed_in_ms)}",
                            ),
                            if (d.current) null else { { SurePill("Sign out", confirming == d.id, !busy) { signOut(d.id) } } },
                        )
                    }
                }
                val others = list.count { !it.current }
                if (list.any { !it.current && !it.read_only }) {
                    BigButton("Lock my other devices", ::lockOthers, Modifier.fillMaxWidth(), enabled = !busy, kind = ButtonKind.Ghost, icon = AppIcon.Lock)
                    Note("They stay signed in. Handy if you left one open.")
                }
                if (others > 1) {
                    Box(
                        Modifier.fillMaxWidth().heightIn(min = 50.dp).clip(CircleShape).border(1.dp, Palette.line, CircleShape)
                            .clickable(enabled = !busy, role = Role.Button) { signOut("others") },
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            if (confirming == "others") "Tap again to sign out all $others" else "Sign out all other devices",
                            style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Colors.errorText),
                        )
                    }
                } else if (others == 0) {
                    Note("Only this phone is signed in.")
                }
            }
            error.isEmpty() -> Text("Checking…", style = Type.small, modifier = Modifier.padding(horizontal = 8.dp))
        }
    }
}

/** Settings › Shared links. */
@Composable
fun LinksPage(onBack: () -> Unit, onNotice: (String) -> Unit, preview: List<ShareLinkView>? = null) {
    val scope = rememberCoroutineScope()
    var links by remember { mutableStateOf(preview) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var confirming by remember { mutableStateOf<String?>(null) }

    suspend fun load() {
        runCatching { Api.listShareLinks() }.onSuccess { links = it }.onFailure { error = errorMessage(it) }
    }
    if (preview == null) LaunchedEffect(Unit) { load() }
    val fmt = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT)
    fun stop(id: String) {
        if (busy) return
        if (confirming != id) {
            confirming = id
            return
        }
        busy = true
        error = ""
        scope.launch {
            try {
                Api.deleteShareLink(id)
                onNotice("Link stopped. It no longer opens.")
                confirming = null
                load()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen("Shared links", onBack, backLabel = "Settings") {
        PageLede("Links you made that still work. What they hold and their keys aren't kept, so they're listed by date.")
        ErrorText(error)
        val list = links
        when {
            list != null && list.isNotEmpty() -> BoxCard {
                list.forEachIndexed { i, l ->
                    if (i > 0) Hair()
                    DeviceRow(
                        AppIcon.Link, false, "Made ${fmt.format(Date(l.created_ms))}",
                        listOf("Opened ${l.views} of ${l.max_views}", "Works until ${fmt.format(Date(l.expires_ms))}"),
                    ) { SurePill("Stop", confirming == l.id, !busy) { stop(l.id) } }
                }
            }
            list != null -> Note("No share links work right now. Make one from an item's menu.")
            error.isEmpty() -> Text("Checking…", style = Type.small, modifier = Modifier.padding(horizontal = 8.dp))
        }
    }
}

/** Settings › Send feedback: sent without the account's session. */
@Composable
fun FeedbackPage(onBack: () -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var kind by remember { mutableStateOf("problem") }
    var message by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val max = 4000
    val length = message.trim().codePointCount(0, message.trim().length)

    PageScreen("Send feedback", onBack, backLabel = "Settings") {
        PageLede(
            "Tell us what's wrong or what you'd like. It's sent with only the app's version and platform, not your account. " +
                "Never include a password, your Secret Key or anything from your vaults.",
        )
        PickRow("About", kind, listOf("problem" to "Something's wrong", "idea" to "An idea", "other" to "Something else"), { kind = it }, enabled = !busy)
        AreaField(
            message, { message = it }, label = "Your feedback", minLines = 6, mono = false,
            placeholder = if (kind == "problem") "What happened, and what did you expect?" else null,
        )
        Text(
            "$length / $max", style = Type.small.copy(color = if (length > max) Colors.errorText else Palette.muted),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp), textAlign = TextAlign.End,
        )
        ErrorText(error)
        BigButton(if (busy) "Sending…" else "Send", {
            busy = true
            error = ""
            scope.launch {
                try {
                    Api.sendFeedback(kind, message)
                    onNotice("Thanks. Your feedback was sent.")
                    onBack()
                } catch (e: Exception) {
                    error = errorMessage(e)
                } finally {
                    busy = false
                }
            }
        }, enabled = !busy && length in 1..max)
    }
}

/** Settings › Delete your account: deleted 7 days later unless signed in. */
@Composable
fun DeleteAccountPage(onBack: () -> Unit, onDeleted: (AppStatus, String) -> Unit) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    PageScreen("Delete your account", onBack, backLabel = "Settings") {
        PageLede(
            "Your account and every vault only you are in are deleted 7 days from now. Every device is signed out straight away; " +
                "signing in again before then cancels it.",
        )
        Note(
            "You'll leave the vaults others shared with you. If you're the only owner of a vault you've shared, make someone else an owner first. " +
                "Export your vaults first if you want a copy.",
            warn = true, icon = AppIcon.Info,
        )
        Field(password, { password = it }, label = "Master password", password = true, enabled = !busy)
        ErrorText(error)
        BigButton(
            if (busy) "Deleting…" else "Delete my account in 7 days",
            {
                busy = true
                error = ""
                val typed = password
                scope.launch {
                    try {
                        val after = Api.deleteAccount(typed)
                        password = ""
                        val when_ = DateFormat.getDateInstance(DateFormat.LONG).format(Date(after))
                        onDeleted(Api.status(), "Your account will be deleted on $when_. Signing in before then cancels it.")
                    } catch (e: Exception) {
                        error = errorMessage(e)
                        busy = false
                    }
                }
            },
            kind = ButtonKind.Danger, enabled = !busy && password.isNotEmpty(),
        )
    }
}
