package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.EmergencyView
import io.github.ktnreddy.blackboxus.core.GrantView
import io.github.ktnreddy.blackboxus.core.LookedUp
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.tintFor
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date

private val WAITS = listOf(1, 3, 7, 14, 30)

private fun days(n: Int) = if (n == 1) "1 day" else "$n days"

/** Time until access opens, such as "5 days, 14 hours". */
private fun left(ms: Long?): String {
    if (ms == null) return ""
    val hours = maxOf(0L, (ms - System.currentTimeMillis() + 3_599_999) / 3_600_000)
    val d = hours / 24
    val h = hours % 24
    fun part(n: Long, w: String) = "$n $w${if (n == 1L) "" else "s"}"
    return when {
        d == 0L -> part(h, "hour")
        h == 0L -> part(d, "day")
        else -> "${part(d, "day")}, ${part(h, "hour")}"
    }
}

private fun progress(g: GrantView): Float {
    val at = g.release_at_ms ?: return 0f
    val total = g.wait_days * 86_400_000f
    val left = maxOf(0L, at - System.currentTimeMillis())
    return ((total - left) / total).coerceIn(0f, 1f)
}

/** The safety number check, shared with vault sharing. */
@Composable
internal fun SafetyNumber(found: LookedUp, matched: Boolean, onMismatch: () -> Unit, onMatch: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("Check the safety number with them", style = Type.rowMain)
        Text(found.safety_number.joinToString(" "), style = Type.mono(20).copy(letterSpacing = 1.sp, lineHeight = 1.5.em))
        Text("Compare it in person or on a call. If it matches, nobody slipped in their own key.", style = Type.small)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BigButton("Doesn't match", onMismatch, kind = ButtonKind.Ghost, modifier = Modifier.weight(1f))
            BigButton(if (matched) "Matched" else "It matches", onMatch, kind = if (matched) ButtonKind.Primary else ButtonKind.Ghost, modifier = Modifier.weight(1f))
        }
    }
}

/** Settings › Trusted contact. */
@Composable
fun TrustedPage(onBack: () -> Unit, onNotice: (String) -> Unit, preview: EmergencyView? = null) {
    val scope = rememberCoroutineScope()
    var view by remember { mutableStateOf(preview) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var adding by remember { mutableStateOf(false) }
    var sharingId by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<LookedUp?>(null) }
    var matched by remember { mutableStateOf(false) }
    var waitDays by remember { mutableIntStateOf(7) }
    var password by remember { mutableStateOf("") }
    var confirmRemove by remember { mutableStateOf(false) }

    if (preview == null) LaunchedEffect(Unit) {
        runCatching { Api.emergencyStatus() }.onSuccess { view = it }.onFailure { error = errorMessage(it) }
    }
    fun run(task: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                task()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen("Trusted contact", onBack, backLabel = "Settings") {
        PageLede("Someone who can ask for access if you lose your password or can't be reached. You get time to say no.")
        ErrorText(error)
        val v = view
        if (v == null) {
            if (error.isEmpty()) Text("Loading…", style = Type.small, modifier = Modifier.padding(horizontal = 8.dp))
            return@PageScreen
        }
        val c = v.contact
        when {
            c != null -> {
                val shape = RoundedCornerShape(20.dp)
                Column(Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape)) {
                    Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        val letter = c.sharing_id.split("-").getOrNull(1)?.firstOrNull()?.uppercase() ?: "?"
                        Box(Modifier.size(44.dp).clip(CircleShape).background(Palette.panel2), contentAlignment = Alignment.Center) {
                            Text(letter, style = Type.rowMain.copy(color = tintFor(c.sharing_id), fontWeight = FontWeight.SemiBold))
                        }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(c.sharing_id, style = Type.mono(15))
                            Text("Your trusted contact", style = Type.small)
                        }
                    }
                    Hair()
                    Row(Modifier.fillMaxWidth().padding(16.dp)) {
                        Text("Waiting period", style = Type.body.copy(color = Palette.soft), modifier = Modifier.weight(1f))
                        Text(days(c.wait_days), style = Type.rowMain)
                    }
                }
                if (c.stage == "requested") {
                    val s = RoundedCornerShape(20.dp)
                    Column(
                        Modifier.fillMaxWidth().clip(s).background(Colors.warnFill).border(1.dp, Colors.accentLine, s).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text("They asked for access", style = Type.rowMain)
                        Text(
                            buildAnnotatedString {
                                append("If you do nothing, they can read your vaults in ")
                                withStyle(SpanStyle(color = Palette.accentSoft, fontWeight = FontWeight.SemiBold)) { append(left(c.release_at_ms)) }
                                append(".")
                            },
                            style = Type.note,
                        )
                        Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(Palette.line)) {
                            Box(Modifier.fillMaxWidth(progress(c)).height(6.dp).background(Palette.accent))
                        }
                        BigButton("Deny", {
                            run {
                                view = Api.denyEmergency(c.sharing_id)
                                onNotice("Request denied.")
                            }
                        }, enabled = !busy)
                    }
                } else if (c.stage == "released") {
                    Note("They can read your vaults now. Remove them to stop that.", warn = true)
                }
                Box(
                    Modifier.fillMaxWidth().heightIn(min = 50.dp).clip(CircleShape).border(1.dp, Palette.line, CircleShape)
                        .clickable(enabled = !busy, role = Role.Button) {
                            if (!confirmRemove) {
                                confirmRemove = true
                            } else {
                                run {
                                    view = Api.removeTrustedContact()
                                    confirmRemove = false
                                    onNotice("Trusted contact removed.")
                                }
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        if (confirmRemove) "Tap again to remove" else "Remove trusted contact",
                        style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Colors.errorText),
                    )
                }
            }
            !adding -> {
                Note("You haven't named a trusted contact.")
                BigButton("Name a trusted contact", { adding = true })
            }
            found == null -> {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Field(sharingId, { sharingId = it }, label = "Their sharing ID", mono = true, enabled = !busy)
                    Text("They'll find it in their BlackBoxus Settings.", style = Type.small, modifier = Modifier.padding(horizontal = 4.dp))
                }
                BigButton("Look up", {
                    run {
                        found = Api.lookUpContact(sharingId.trim())
                        matched = false
                    }
                }, enabled = !busy && sharingId.isNotBlank())
            }
            else -> {
                SafetyNumber(found!!, matched, onMismatch = {
                    found = null
                    sharingId = ""
                }, onMatch = { matched = true })
                PickRow("Waiting period", waitDays, WAITS.map { it to days(it) }, { waitDays = it }, enabled = !busy)
                Field(password, { password = it }, label = "Master password, to confirm", password = true, enabled = !busy)
                BigButton("Save trusted contact", {
                    val typed = password
                    password = ""
                    val id = found?.sharing_id ?: return@BigButton
                    run {
                        view = Api.setTrustedContact(id, waitDays, typed)
                        adding = false
                        sharingId = ""
                        found = null
                        matched = false
                        onNotice("Trusted contact saved.")
                    }
                }, enabled = !busy && matched && password.isNotEmpty())
            }
        }
        if (v.received.isNotEmpty()) {
            GroupLabel("People who trust you")
            BoxCard {
                v.received.forEachIndexed { i, g ->
                    if (i > 0) Hair()
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(g.sharing_id, style = Type.mono(15))
                            Text(
                                when (g.stage) {
                                    "idle" -> "You can ask for access. They have ${days(g.wait_days)} to say no."
                                    "requested" -> "Asked. Opens ${g.release_at_ms?.let { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(it)) } ?: ""}."
                                    else -> "Open it on your computer."
                                },
                                style = Type.small,
                            )
                        }
                        if (g.stage == "idle") {
                            SmallButton("Ask", { run { view = Api.requestEmergency(g.sharing_id) } }, kind = ButtonKind.Ghost, enabled = !busy)
                        }
                    }
                }
            }
        }
    }
}
