package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.ConflictView
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Date

private fun whenText(ms: Long): String {
    val time = DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(ms)).lowercase()
    val date = Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).toLocalDate()
    return if (date == LocalDate.now()) "today $time" else "${date.format(DateTimeFormatter.ofPattern("d MMM"))}, $time"
}

/**
 * `ConflictPage.svelte`: items changed both on this phone while offline and
 * somewhere else, one at a time. The user picks a version, or keeps both.
 */
@Composable
fun ConflictPage(onBack: () -> Unit, onResolved: (Int) -> Unit, onNotice: (String) -> Unit, preview: List<ConflictView>? = null) {
    val scope = rememberCoroutineScope()
    var list by remember { mutableStateOf(preview ?: emptyList()) }
    var keepMine by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    /** Revealed values, keyed "mine:3" / "theirs:3", while held. */
    val shown = remember { mutableStateMapOf<String, String>() }
    val current = list.firstOrNull()

    if (preview == null) LaunchedEffect(Unit) {
        runCatching { Api.pendingChanges() }.onSuccess { list = it.conflicts }.onFailure { error = errorMessage(it) }
    }
    fun keep(choice: String) {
        val c = current ?: return
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                Api.resolveConflict(c.vault, c.item, choice)
                list = list.drop(1)
                keepMine = true
                shown.clear()
                onNotice(if (choice == "both") "Kept both as separate items." else "Saved and synced.")
                onResolved(list.size)
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen(
        if (current != null) "${current.title} was changed in two places" else "Changed in two places",
        onBack, backLabel = current?.title ?: "Back", small = true,
        footer = current?.let { c ->
            {
                BigButton(if (keepMine) "Keep this phone's version" else "Keep the other version", { keep(if (keepMine) "mine" else "theirs") }, enabled = !busy, flow = true)
                if (!c.mine.deleted) BigButton("Keep both as separate items", { keep("both") }, kind = ButtonKind.Ghost, enabled = !busy)
            }
        },
    ) {
        PageLede("You edited it on this phone while offline, and it was also changed on another device. Pick the one to keep, or keep both.")
        ErrorText(error)
        if (current != null) {
            for (mine in listOf(true, false)) {
                val v = if (mine) current.mine else current.theirs
                val on = keepMine == mine
                val shape = RoundedCornerShape(20.dp)
                Column(
                    Modifier.fillMaxWidth().clip(shape).background(if (on) Color(0x14FF6A1A) else Palette.panel)
                        .border(if (on) 2.dp else 1.dp, if (on) Palette.accent else Palette.hair, shape)
                        .clickable(role = Role.RadioButton) { keepMine = mine }.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Radio(on)
                        Column {
                            Text(if (mine) "This phone" else "Another device", style = Type.rowMain)
                            Text(
                                (if (mine) "Edited offline" else "Edited") + (if (v.changed_ms > 0) " · ${whenText(v.changed_ms)}" else ""),
                                style = Type.small,
                            )
                        }
                    }
                    if (v.deleted) {
                        Text("Deleted", style = Type.body)
                    } else {
                        for (f in v.fields) {
                            val key = "${if (mine) "mine" else "theirs"}:${f.index}"
                            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(f.label.ifEmpty { FIELD_LABELS[f.kind] ?: "Field" }, style = Type.small)
                                if (f.concealed) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(shown[key] ?: "•••••••••••••", style = Type.mono(16), modifier = Modifier.weight(1f))
                                        Text(
                                            "Hold to show", style = Type.link, textAlign = TextAlign.End,
                                            modifier = Modifier.clip(CircleShape).pointerInput(key) {
                                                detectTapGestures(onPress = {
                                                    var held = true
                                                    scope.launch {
                                                        runCatching { Api.conflictField(current.vault, current.item, mine, f.index) }
                                                            .onSuccess { if (held) shown[key] = it }
                                                            .onFailure { error = errorMessage(it) }
                                                    }
                                                    tryAwaitRelease()
                                                    held = false
                                                    shown.clear()
                                                })
                                            }.padding(8.dp),
                                        )
                                    }
                                } else {
                                    Text(f.value ?: "", style = Type.body)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
