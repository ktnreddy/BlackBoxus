package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

/**
 * A sheet of choices with one picked: the choice is marked at once, then
 * [onPick] runs and the sheet slides away.
 */
@Composable
internal fun ChoiceSheet(
    title: String,
    note: String,
    choices: List<Int>,
    current: Int,
    label: (Int) -> String,
    recommended: Int?,
    onClose: () -> Unit,
    onPick: suspend (Int) -> Unit,
) {
    val scope = rememberCoroutineScope()
    Sheet(onClose, gap = 4.dp) {
        Text(title, style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 4.dp))
        Text(note, style = Type.label, modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 10.dp))
        var picked by remember { mutableStateOf<Int?>(null) }
        for (m in choices) {
            val on = (picked ?: current) == m
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp))
                    .background(if (on) Color(0x14FF6A1A) else Color.Transparent)
                    .clickable(enabled = picked == null, role = Role.RadioButton) {
                        picked = m
                        scope.launch {
                            onPick(m)
                            delay(160)
                            close()
                        }
                    }
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Radio(on)
                Text(label(m), style = Type.body, modifier = Modifier.weight(1f))
                if (m == recommended) Text("Recommended", style = Type.small)
            }
        }
    }
}

/** The clipboard times on offer (app_core::storage::CLIPBOARD_CHOICES). */
internal val CLIPBOARD_CHOICES = listOf(15, 30, 60, 90, 120)

internal fun clipboardLabel(s: Int) = if (s < 60) "After $s seconds" else if (s == 60) "After 1 minute" else if (s % 60 == 0) "After ${s / 60} minutes" else "After ${s / 60}½ minutes"

/**
 * Settings › Never save: the apps and websites where BlackBoxus won't offer
 * to save logins, chosen with "Never for this app" in the save sheet.
 */
@Composable
internal fun NeverSavePage(list: List<String>, onBack: () -> Unit, onChanged: (List<String>) -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    PageScreen("Never save", onBack, backLabel = "Settings") {
        PageLede(
            if (list.isEmpty()) "None yet. When BlackBoxus offers to save a login, choose “Never for this app” to add it here."
            else "BlackBoxus won't offer to save logins in these. It still fills logins you saved yourself.",
        )
        if (list.isNotEmpty()) {
            BoxCard {
                list.forEachIndexed { i, entry ->
                    if (i > 0) Hair()
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(entry, style = Type.body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        SmallButton(
                            "Remove",
                            {
                                busy = true
                                scope.launch {
                                    try {
                                        val left = list - entry
                                        val saved = Api.updateSettings("never_save" to JsonArray(left.map(::JsonPrimitive)))
                                        onChanged(saved.never_save)
                                    } catch (e: Exception) {
                                        onNotice(errorMessage(e))
                                    } finally {
                                        busy = false
                                    }
                                }
                            },
                            kind = ButtonKind.Ghost, enabled = !busy,
                        )
                    }
                }
            }
        }
    }
}
