package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.KitView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.Checkbox
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.FlowLede
import io.github.ktnreddy.blackboxus.ui.FlowScreen
import io.github.ktnreddy.blackboxus.ui.FlowStep
import io.github.ktnreddy.blackboxus.ui.FlowTop
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Type

private val Zinc500 = Color(0xFF71717A)

/**
 * `Kit.svelte`: the Emergency Kit to write down. Screenshots are blocked
 * (the window is secure), so paper is the way to keep it.
 */
@Composable
fun Kit(kit: KitView, again: Boolean, step: String?, onDone: () -> Unit) {
    var written by remember { mutableStateOf(false) }
    FlowScreen(
        top = if (step != null) FlowTop.Steps(3, null) else FlowTop.None,
        foot = if (again) null else {
            { BigButton("Continue", onDone, enabled = written, flow = true) }
        },
    ) {
        if (step == null && again) {
            Row(Modifier.fillMaxWidth().padding(top = 32.dp), horizontalArrangement = Arrangement.End) {
                SmallButton("Done", onDone, kind = ButtonKind.Ghost)
            }
        }
        if (step != null) FlowStep(step)
        Text(
            when {
                again -> "Your Emergency Kit"
                kit.recovery_key != null && step == null -> "Write down your new recovery key"
                else -> "Write down your Secret Key"
            },
            style = Type.flowTitle.copy(fontSize = 32.sp),
        )
        FlowLede(
            "You need it with your master password on any new device. Screenshots are blocked to keep it off " +
                "your photo backups.",
        )
        KitBox {
            Text("Secret Key · for ${kit.email}", style = Type.small)
            SecretKeyText(kit.secret_key)
            Text(
                "This is one key, ${kit.secret_key.replace("-", "").length} characters long. The dashes only split it " +
                    "into groups so it's easier to copy; you can type it with or without them. It has no letters O or I, " +
                    "so nothing is mistaken for 0 or 1.",
                style = Type.small,
            )
        }
        kit.recovery_key?.let { key ->
            val words = key.split("-").filter { it.isNotEmpty() }
            KitBox {
                Text("Recovery key · shown only now", style = Type.small)
                RecoveryWords(words)
                Text(
                    "A second, separate key: ${words.size} words, kept in this order. It lets you choose a new master " +
                        "password if you ever forget yours. This is the only time it is shown.",
                    style = Type.small,
                )
            }
        }
        if (!again) {
            val shape = RoundedCornerShape(18.dp)
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(shape).background(Palette.panel)
                    .border(1.dp, Palette.hair, shape)
                    .clickable(role = Role.Checkbox) { written = !written }
                    .padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Checkbox(written, { written = it })
                Text("I've written it down and kept it somewhere safe", style = Type.body)
            }
        }
        Text("", Modifier.padding(bottom = 16.dp))
    }
}

@Composable
private fun KitBox(content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(22.dp)
    Column(
        Modifier.padding(top = 6.dp).fillMaxWidth().clip(shape).background(Palette.panel)
            .border(1.dp, Colors.accentLine, shape).padding(horizontal = 18.dp, vertical = 22.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) { content() }
}

/** `KeyGrid.svelte`: one key; a line may break only after a dash. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SecretKeyText(key: String) {
    val groups = key.split("-").filter { it.isNotEmpty() }
    SelectionContainer {
        FlowRow(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.panel2)
                .padding(horizontal = 12.dp, vertical = 14.dp)
                .semantics { contentDescription = "Secret Key " + groups.joinToString(" dash ") },
            horizontalArrangement = Arrangement.Center,
        ) {
            groups.forEachIndexed { i, g ->
                Text(
                    buildAnnotatedString {
                        append(g)
                        if (i < groups.lastIndex) withStyle(SpanStyle(color = Zinc500)) { append("-") }
                    },
                    style = Type.mono(21).copy(lineHeight = 1.6.em, letterSpacing = 1.sp),
                    softWrap = false,
                )
            }
        }
    }
}

/** `KeyGrid.svelte` numbered: the recovery key's words in two columns. */
@Composable
private fun RecoveryWords(words: List<String>) {
    SelectionContainer {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            words.chunked(2).forEachIndexed { row, pair ->
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    pair.forEachIndexed { col, word ->
                        Row(
                            Modifier.weight(1f),
                            verticalAlignment = Alignment.Bottom,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text("${row * 2 + col + 1}", style = Type.small.copy(fontSize = 12.sp, color = Zinc500), modifier = Modifier.width(14.dp))
                            Text(word, style = Type.mono(18).copy(letterSpacing = 1.sp), textAlign = TextAlign.Start)
                        }
                    }
                    if (pair.size == 1) Text("", Modifier.weight(1f))
                }
            }
        }
    }
}
