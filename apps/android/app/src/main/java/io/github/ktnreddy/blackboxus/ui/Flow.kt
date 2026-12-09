package io.github.ktnreddy.blackboxus.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The phone column: on tablets and wide windows the app keeps 640dp in the middle. */
@Composable
fun PhoneColumn(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(Palette.bg), contentAlignment = Alignment.TopCenter) {
        Box(Modifier.widthIn(max = 640.dp).fillMaxSize()) { content() }
    }
}

/** What sits above a flow's title: a back arrow, or the sign-up progress. */
sealed interface FlowTop {
    /** Nothing. */
    data object None : FlowTop

    /** `.m-fl-top`: a back arrow. */
    data class Back(val onBack: () -> Unit) : FlowTop

    /** `StepHeader.svelte`: sign-up's progress, step [step] of 4. */
    data class Steps(val step: Int, val onBack: (() -> Unit)?) : FlowTop
}

/**
 * `.m-fl`: a full-screen flow. The title and fields scroll in the middle;
 * the buttons stay at the bottom, above the keyboard.
 */
@Composable
fun FlowScreen(
    top: FlowTop,
    modifier: Modifier = Modifier,
    glow: Boolean = false,
    mainTop: Dp = 16.dp,
    gap: Dp = 14.dp,
    foot: (@Composable ColumnScope.() -> Unit)? = null,
    footGap: Dp = 12.dp,
    footAlign: Alignment.Horizontal = Alignment.Start,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier
            .fillMaxSize()
            .background(Palette.bg)
            .then(if (glow) Modifier.welcomeGlow() else Modifier)
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .imePadding(),
    ) {
        when (top) {
            FlowTop.None -> Unit
            is FlowTop.Back -> Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 16.dp)) {
                IconButton(AppIcon.Back, "Back", top.onBack)
            }
            is FlowTop.Steps -> StepHeader(top.step, top.onBack)
        }
        Column(
            Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(start = 24.dp, end = 24.dp, top = mainTop),
            verticalArrangement = Arrangement.spacedBy(gap),
            content = content,
        )
        if (foot != null) {
            Column(
                Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 16.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(footGap),
                horizontalAlignment = footAlign,
                content = foot,
            )
        }
    }
}

/** `StepHeader.svelte`: a back arrow on its own row, then four segments. */
@Composable
fun StepHeader(step: Int, onBack: (() -> Unit)?) {
    Column(Modifier.padding(top = 16.dp)) {
        Row(Modifier.height(44.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            if (onBack != null) IconButton(AppIcon.Back, "Back", onBack)
        }
        Row(
            Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            for (n in 1..4) {
                Box(
                    Modifier.weight(1f).height(4.dp).clip(RoundedCornerShape(2.dp))
                        .background(if (n <= step) Palette.accent else Palette.line),
                )
            }
        }
    }
}

/** `.m-fl-step` */
@Composable
fun FlowStep(text: String) = Text(text, style = Type.step.copy(color = Palette.accentSoft))

/** `.m-fl-title` */
@Composable
fun FlowTitle(text: String) = Text(text, style = Type.flowTitle)

/** `.m-fl-lede` */
@Composable
fun FlowLede(text: String, modifier: Modifier = Modifier) = Text(text, style = Type.lede, modifier = modifier)

/** The welcome screen's glow: an orange haze low on the right, as the
 *  design's `radial-gradient(ellipse 80% 50% at 85% 100%, …)`. */
fun Modifier.welcomeGlow(): Modifier = this.drawBehind {
    val center = androidx.compose.ui.geometry.Offset(size.width * 0.85f, size.height)
    val radius = size.width * 0.8f
    scale(scaleX = 1f, scaleY = (size.height * 0.5f) / radius, pivot = center) {
        drawCircle(
            Brush.radialGradient(
                0f to Color(0x29FF6A1A),
                0.7f to Color.Transparent,
                center = center,
                radius = radius,
            ),
            radius = radius,
            center = center,
        )
    }
}
