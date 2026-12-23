package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Switch
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.colouredSecret
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/** A tab's big title, as `.gn-h1`. */
@Composable
internal fun TabTitle(text: String, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().statusBarsPadding().padding(start = 24.dp, end = 16.dp, top = 40.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = Type.title.copy(fontWeight = FontWeight.Normal), modifier = Modifier.weight(1f))
        trailing()
    }
}

/** `.gn-seg`: two or three choices side by side. */
@Composable
internal fun Segments(options: List<Pair<String, String>>, selected: String, onSelect: (String) -> Unit) {
    val shape = RoundedCornerShape(24.dp)
    Row(Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(4.dp)) {
        for ((id, name) in options) {
            val on = id == selected
            Box(
                Modifier.weight(1f).heightIn(min = 44.dp).clip(RoundedCornerShape(20.dp))
                    .background(if (on) Palette.line else Color.Transparent)
                    .clickable(role = Role.Tab) { onSelect(id) },
                contentAlignment = Alignment.Center,
            ) {
                Text(name, style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = if (on) Palette.text else Palette.muted))
            }
        }
    }
}

/** A row in a settings group: a label and a control. */
@Composable
internal fun OptionRow(label: String, modifier: Modifier = Modifier, control: @Composable RowScope.() -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(label, style = Type.body, modifier = Modifier.weight(1f))
        control()
    }
}

/**
 * A label, its number and a slider that moves smoothly and rounds to whole
 * numbers, with a tick felt at each one. A plain round thumb on a thin
 * track: no end dot, no gap around the thumb.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SliderRow(label: String, value: Int, range: IntRange, onChange: (Int) -> Unit) {
    val haptics = LocalHapticFeedback.current
    val state = remember(range) { SliderState(value.toFloat(), 0, range.first.toFloat()..range.last.toFloat()) }
    LaunchedEffect(value) { if (state.value.roundToInt() != value) state.value = value.toFloat() }
    val colors = SliderDefaults.colors(
        thumbColor = Palette.accent,
        activeTrackColor = Palette.accent,
        inactiveTrackColor = Palette.line,
        activeTickColor = Color.Transparent,
        inactiveTickColor = Color.Transparent,
    )
    Column(Modifier.padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, style = Type.body, modifier = Modifier.weight(1f))
            AnimatedContent(
                value,
                transitionSpec = {
                    val up = targetState > initialState
                    (slideInVertically { h -> if (up) h else -h } + fadeIn()) togetherWith (slideOutVertically { h -> if (up) -h else h } + fadeOut())
                },
                label = "count",
            ) { n -> Text("$n", style = Type.body.copy(color = Palette.accentSoft, fontWeight = FontWeight.SemiBold)) }
        }
        Slider(
            state = state,
            onValueChange = { v: Float ->
                state.value = v
                val n = v.roundToInt()
                if (n != value) {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onChange(n)
                }
            },
            onValueChangeFinished = { state.value = state.value.roundToInt().toFloat() },
            colors = colors,
            thumb = { _: SliderState ->
                Box(Modifier.size(24.dp).shadow(3.dp, CircleShape).clip(CircleShape).background(Palette.text))
            },
            track = { state: SliderState ->
                SliderDefaults.Track(
                    sliderState = state,
                    modifier = Modifier.height(6.dp),
                    colors = colors,
                    drawStopIndicator = null,
                    thumbTrackGapSize = 0.dp,
                )
            },
            modifier = Modifier.semantics { contentDescription = label },
        )
    }
}

private val KINDS = listOf("passphrase" to "Passphrase", "random" to "Random password", "pin" to "PIN", "username" to "Username")
private val NAME_SEPARATORS = listOf("" to "None", "." to "Dot (.)", "_" to "Underscore (_)", "-" to "Hyphen (-)")
private val SEPARATORS = listOf("-" to "Hyphen (-)", "." to "Dot (.)", " " to "Space")
private val SCORES = mapOf("Very strong" to 4, "Strong" to 3, "Fair" to 2)

/** `GeneratorTab.svelte`: makes a password, passphrase, PIN or username to copy. */
@Composable
fun GeneratorTab(onNotice: (String) -> Unit, preview: Generated? = null, previewKind: String = "passphrase") {
    val scope = rememberCoroutineScope()
    var kind by rememberSaveable { mutableStateOf(previewKind) }
    var length by rememberSaveable { mutableIntStateOf(20) }
    var digits by rememberSaveable { mutableStateOf(true) }
    var symbols by rememberSaveable { mutableStateOf(true) }
    var words by rememberSaveable { mutableIntStateOf(4) }
    var separator by rememberSaveable { mutableStateOf("-") }
    var number by rememberSaveable { mutableStateOf(true) }
    var pinLength by rememberSaveable { mutableIntStateOf(6) }
    var nameSeparator by rememberSaveable { mutableStateOf("") }
    var nameNumber by rememberSaveable { mutableStateOf(true) }
    var result by remember { mutableStateOf(preview) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1500)
            copied = false
        }
    }

    if (preview == null) {
        LaunchedEffect(kind, length, digits, symbols, words, separator, number, pinLength, nameSeparator, nameNumber, round) {
            try {
                result = when (kind) {
                    "random" -> Api.randomPassword(length, digits, symbols)
                    "pin" -> Api.pin(pinLength)
                    "username" -> Api.username(nameSeparator, nameNumber)
                    else -> Api.passphrase(words, separator, number)
                }
                error = ""
            } catch (e: Exception) {
                error = errorMessage(e)
            }
        }
    }
    // Don't keep a password on screen after leaving the tab.
    DisposableEffect(Unit) { onDispose { result = null } }

    val score = result?.let { SCORES[it.label] ?: 1 } ?: 0
    val tone = when {
        score >= 4 -> Colors.strong
        score == 3 -> Palette.accentSoft
        else -> Colors.errorText
    }

    Column(Modifier.fillMaxSize()) {
        TabTitle("Generator")
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            BoxCard {
                OptionRow("Make a") {
                    Dropdown(
                        label = "What to make",
                        shown = KINDS.first { it.first == kind }.second,
                        options = KINDS,
                        on = false,
                        onPick = { kind = it },
                    )
                }
            }

            val shape = RoundedCornerShape(24.dp)
            Column(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Colors.accentLine, shape)
                    .padding(horizontal = 22.dp, vertical = 28.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                val pw = result?.password ?: ""
                // A passphrase alternates white and orange words and wraps
                // only between them; a random one is coloured by kind.
                val text = if (kind == "passphrase" && separator.isNotEmpty()) {
                    buildAnnotatedString {
                        val all = pw.split(separator)
                        all.forEachIndexed { i, w ->
                            if (i % 2 == 1 && !w.all(Char::isDigit)) withStyle(SpanStyle(color = Palette.accentSoft)) { append(w) } else append(w)
                            if (i < all.lastIndex) append(if (separator == " ") " " else "$separator\u200B")
                        }
                    }
                } else {
                    colouredSecret(pw)
                }
                Crossfade(text, animationSpec = tween(180), label = "password") { shown ->
                    Text(shown, style = Type.mono(24).copy(lineHeight = 1.45.em), modifier = Modifier.heightIn(min = 35.dp).fillMaxWidth())
                }
                val note = when (kind) {
                    "pin" -> "$pinLength digits · never an easy one like 1234"
                    "username" -> "Two random words, so it says nothing about you"
                    else -> null
                }
                if (note != null) Text(note, style = Type.small)
                result?.takeIf { note == null }?.let { r ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(Modifier.width(120.dp).height(6.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                            repeat(4) { i ->
                                Box(Modifier.weight(1f).height(6.dp).clip(RoundedCornerShape(3.dp)).background(if (score > i) tone else Palette.line))
                            }
                        }
                        Text(
                            "${r.label} · ${if (kind == "passphrase") "$words words" else "$length characters"}",
                            style = Type.small.copy(color = tone),
                        )
                    }
                }
                ErrorText(error)
            }

            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                WideButton("New one", AppIcon.Refresh, accent = false, modifier = Modifier.weight(1f)) { round++ }
                WideButton(
                    if (copied) "Copied" else "Copy", if (copied) AppIcon.Check else AppIcon.Copy,
                    accent = true, enabled = result != null, modifier = Modifier.weight(1f),
                ) {
                    val r = result ?: return@WideButton
                    copied = true
                    scope.launch {
                        runCatching { Api.copyText(r.password) }
                            .onSuccess { onNotice("Copied · clears in 30 s") }
                            .onFailure { onNotice(errorMessage(it)) }
                    }
                }
            }

            BoxCard {
                if (kind == "pin") {
                    SliderRow("Digits", pinLength, 4..12) { pinLength = it }
                } else if (kind == "username") {
                    OptionRow("Separator") {
                        Dropdown(
                            label = "Separator",
                            shown = NAME_SEPARATORS.first { it.first == nameSeparator }.second,
                            options = NAME_SEPARATORS,
                            on = false,
                            onPick = { nameSeparator = it },
                        )
                    }
                    Hair()
                    OptionRow("Add a number") { Switch(nameNumber, { nameNumber = it }) }
                } else if (kind == "passphrase") {
                    SliderRow("Words", words, 3..10) { words = it }
                    Hair()
                    OptionRow("Separator") {
                        Dropdown(
                            label = "Separator",
                            shown = SEPARATORS.firstOrNull { it.first == separator }?.second ?: "Hyphen (-)",
                            options = SEPARATORS,
                            on = false,
                            onPick = { separator = it },
                        )
                    }
                    Hair()
                    OptionRow("Add a number") { Switch(number, { number = it }) }
                } else {
                    SliderRow("Length", length, 8..64) { length = it }
                    Hair()
                    OptionRow("Numbers") { Switch(digits, { digits = it }) }
                    Hair()
                    OptionRow("Symbols") { Switch(symbols, { symbols = it }) }
                }
            }
            Text(
                if (kind == "passphrase" || kind == "username") "Words come from the EFF list. Nothing you make here is saved unless you put it in an item."
                else "Nothing you make here is saved unless you put it in an item.",
                style = Type.small.copy(lineHeight = 1.5.em), modifier = Modifier.padding(horizontal = 6.dp),
            )
        }
    }
}

/** `.gn-new`, `.gn-copy`: a wide round button with an icon. */
@Composable
internal fun WideButton(text: String, icon: AppIcon?, accent: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    Row(
        modifier.heightIn(min = 56.dp).clip(CircleShape)
            .then(if (accent) Modifier.background(if (enabled) Palette.accent else Palette.accent.copy(alpha = 0.5f)) else Modifier.border(1.dp, Palette.line, CircleShape))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 16.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val color = if (accent) Palette.accentInk else Palette.text
        if (icon != null) AppIconView(icon, size = 20.dp, tint = color)
        Text(text, style = Type.body.copy(fontWeight = if (accent) FontWeight.SemiBold else FontWeight.Medium, color = color))
    }
}
