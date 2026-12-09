package io.github.ktnreddy.blackboxus.ui

import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

// Small touches shared by the screens, the Android side of what the iPhone
// app does: copy buttons that tick, secrets coloured by kind, a star that
// pops. Plain Material motion; the glass look is Apple's only.

/** Symbols in a shown password (digits use [Palette.accentSoft]). */
val SymbolColour = Color(0xFF7DD3FC)

/**
 * A secret to show: digits in light orange, symbols in light blue, so
 * "0" and "O" or "l" and "1" can't be mixed up. Letters stay white.
 */
fun colouredSecret(text: String, base: Color = Palette.text): AnnotatedString = buildAnnotatedString {
    var i = 0
    while (i < text.length) {
        val cp = text.codePointAt(i)
        val part = String(Character.toChars(cp))
        val colour = when {
            Character.isDigit(cp) -> Palette.accentSoft
            !Character.isLetter(cp) && !Character.isWhitespace(cp) -> SymbolColour
            else -> base
        }
        if (colour == base) append(part) else withStyle(SpanStyle(color = colour)) { append(part) }
        i += Character.charCount(cp)
    }
}

/**
 * [text] with a break chance after each separator, so a long passphrase
 * wraps between its words rather than inside one ("qu / iet"). Only for
 * showing: copies go through the Rust side, never from this string.
 */
fun breakable(text: String): String = buildString(text.length + 8) {
    for (c in text) {
        append(c)
        if (c == '-' || c == '.' || c == '_' || c == '/') append('​')
    }
}

/** A round copy button whose icon turns into a tick for a moment. */
@Composable
fun CopyButton(
    label: String,
    onCopy: () -> Unit,
    modifier: Modifier = Modifier,
    accent: Boolean = false,
    size: Int = 48,
    enabled: Boolean = true,
    plain: Boolean = false,
) {
    var ticks by remember { mutableIntStateOf(0) }
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(ticks) {
        if (ticks > 0) {
            delay(1500)
            ticks = 0
        }
    }
    val ink = when {
        !enabled -> Palette.dim
        accent -> Palette.accentInk
        plain -> Palette.muted
        else -> Palette.text
    }
    Box(
        modifier.size(size.dp).clip(CircleShape)
            .background(
                when {
                    plain -> Color.Transparent
                    accent -> Palette.accent
                    else -> Palette.panel2
                },
            )
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label) {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                ticks++
                onCopy()
            }
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        AnimatedContent(
            ticks > 0,
            transitionSpec = { (scaleIn(initialScale = 0.6f) + fadeIn(tween(150))) togetherWith fadeOut(tween(120)) },
            label = "copied",
        ) { done ->
            AppIconView(
                if (done) AppIcon.Check else AppIcon.Copy,
                size = 20.dp,
                weight = if (done) 2.6f else 2f,
                tint = ink,
            )
        }
    }
}

/** A scale that pops each time [key] changes after the first showing. */
@Composable
fun rememberPop(key: Any?): Float {
    val scale = remember { Animatable(1f) }
    var first by remember { mutableIntStateOf(0) }
    LaunchedEffect(key) {
        if (first++ == 0) return@LaunchedEffect
        scale.snapTo(0.7f)
        scale.animateTo(1.25f, tween(120))
        scale.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium))
    }
    return scale.value
}

/** The favourite star for a page's header: filled orange when on. */
@Composable
fun StarButton(on: Boolean, onClick: () -> Unit, enabled: Boolean = true) {
    val pop = rememberPop(on)
    val haptics = LocalHapticFeedback.current
    Box(
        Modifier.size(44.dp).clip(CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = if (on) "Remove from favourites" else "Add to favourites") {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                onClick()
            }
            .semantics { contentDescription = if (on) "Favourite" else "Not a favourite" },
        contentAlignment = Alignment.Center,
    ) {
        AppIconView(
            if (on) AppIcon.StarFill else AppIcon.Star,
            size = 22.dp,
            tint = if (on) Palette.accent else Palette.soft,
            modifier = Modifier.scale(pop),
        )
    }
}

/** Whether the person turned animations off (Settings › Accessibility). */
@Composable
fun animationsOff(): Boolean {
    val context = androidx.compose.ui.platform.LocalContext.current
    return androidx.compose.runtime.remember {
        android.provider.Settings.Global.getFloat(
            context.contentResolver,
            android.provider.Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        ) == 0f
    }
}

/**
 * A short sideways shake and a "no" vibration each time [count] goes up:
 * a wrong password, said by touch as well as in red text. With animations
 * off, only the vibration.
 */
@Composable
fun Modifier.shakeOn(count: Int): Modifier {
    val offset = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    val haptics = androidx.compose.ui.platform.LocalHapticFeedback.current
    val still = animationsOff()
    androidx.compose.runtime.LaunchedEffect(count) {
        if (count == 0) return@LaunchedEffect
        haptics.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.Reject)
        if (still) return@LaunchedEffect
        for (x in listOf(10f, -9f, 7f, -5f, 3f, 0f)) {
            offset.animateTo(x, androidx.compose.animation.core.tween(45))
        }
    }
    return this.then(androidx.compose.ui.Modifier.graphicsLayer { translationX = offset.value * density })
}
