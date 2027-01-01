package io.github.ktnreddy.blackboxus.widgets

import android.graphics.Rect
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.animationsOff
import io.github.ktnreddy.blackboxus.ui.screens.clipboardLabel
import kotlin.math.roundToInt

/** The card at one moment, in pixels; [open] goes from 0, on the widget, to 1. */
private data class Pose(
    val left: Float, val top: Float, val wide: Float, val tall: Float, val upper: Float, val lower: Float, val open: Float,
)

private fun between(a: Pose, b: Pose, t: Float) = Pose(
    lerp(a.left, b.left, t), lerp(a.top, b.top, t), lerp(a.wide, b.wide, t), lerp(a.tall, b.tall, t),
    lerp(a.upper, b.upper, t), lerp(a.lower, b.lower, t), lerp(a.open, b.open, t),
)

private const val OPENING = 760
private const val CLOSING = 460
private val Rise = CubicBezierEasing(0.3f, 0f, 0.3f, 1f)
private val Unfold = CubicBezierEasing(0.2f, 0.8f, 0.2f, 1f)
private val Return = CubicBezierEasing(0.4f, 0f, 0.2f, 1f)
private val EaseOut = CubicBezierEasing(0f, 0f, 0.58f, 1f)

/**
 * One of My details, already copied. Its card slides up out of the pocket on
 * the home screen, from [from] (where it was tapped, on the screen), and
 * opens; closing plays that back. It just appears with animations turned
 * off, or when the home screen didn't say where it was.
 */
@Composable
internal fun WalletCard(
    field: String,
    whose: String?,
    value: String,
    drawing: Int,
    row: WalletRow,
    from: Rect?,
    copied: Boolean,
    clears: Int,
    onCopy: () -> Unit,
    onClosed: () -> Unit,
) {
    val view = LocalView.current
    val still = animationsOff()
    // Milliseconds since it began to open, and to close.
    val opening = remember { Animatable(0f) }
    val shutting = remember { Animatable(0f) }
    var closing by remember { mutableStateOf(false) }
    val close = { closing = true }
    BackHandler { close() }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val (wide, tall) = constraints.maxWidth.toFloat() to constraints.maxHeight.toFloat()
        fun px(dp: Float) = dp * density.density
        val opened = remember(wide, tall) {
            val w = minOf(wide - px(44f), px(420f))
            // Taller for large text.
            val h = px(204f) * density.fontScale.coerceIn(1f, 1.5f)
            val top = minOf(tall * 0.33f, tall - h - px(96f)).coerceAtLeast(px(24f))
            Pose((wide - w) / 2, top, w, h, px(20f), px(20f), 1f)
        }
        // Not taken on trust: a card somewhere on this screen, or nothing.
        val start = remember(wide, tall) {
            val at = IntArray(2).also(view::getLocationOnScreen)
            from?.let { Rect(it).apply { offset(-at[0], -at[1]) } }
                ?.takeIf { it.width() >= px(40f) && it.height() >= px(12f) && Rect(0, 0, wide.toInt(), tall.toInt()).contains(it) }
                ?.let { Pose(it.left.toFloat(), it.top.toFloat(), it.width().toFloat(), it.height().toFloat(), px(12f), 0f, 0f) }
        }
        val moves = !still && start != null
        LaunchedEffect(Unit) {
            if (moves) opening.animateTo(OPENING.toFloat(), tween(OPENING, easing = LinearEasing)) else opening.snapTo(OPENING.toFloat())
        }
        LaunchedEffect(closing) {
            if (!closing) return@LaunchedEffect
            opening.stop()
            if (moves) shutting.animateTo(CLOSING.toFloat(), tween(CLOSING, easing = LinearEasing))
            onClosed()
        }

        fun pose(): Pose {
            if (!moves || start == null) return opened
            val raised = start.copy(top = start.top - px(48f), tall = start.tall + px(34f), lower = px(6f))
            val o = opening.value / OPENING
            val now = if (o < 0.36f) between(start, raised, Rise.transform(o / 0.36f))
            else between(raised, opened, Unfold.transform((o - 0.36f) / 0.64f))
            val s = shutting.value / CLOSING
            return when {
                s <= 0f -> now
                // Not far out yet: straight back.
                now.open <= 0f -> between(now, start, Return.transform(s))
                s < 0.6f -> between(now, raised, Return.transform(s / 0.6f))
                else -> between(raised, start, Return.transform((s - 0.6f) / 0.4f))
            }
        }
        // What isn't on the widget comes in last, and goes first.
        fun late(): Float = if (!moves) 1f else
            EaseOut.transform(((opening.value - 480) / 260).coerceIn(0f, 1f)) * (1 - shutting.value / 120).coerceIn(0f, 1f)
        fun dark(): Float = if (!moves) 1f else (opening.value / 420).coerceIn(0f, 1f) * (1 - shutting.value / CLOSING)

        Box(
            Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = 0.6f * dark()) }
                .clickable(remember { MutableInteractionSource() }, null, onClickLabel = stringResource(R.string.passkeys_close), onClick = close),
        )

        val shape = { p: Pose -> RoundedCornerShape(p.upper, p.upper, p.lower, p.lower) }
        Box(
            Modifier
                .layout { measurable, constraints ->
                    val p = pose()
                    val placed = measurable.measure(Constraints.fixed(p.wide.roundToInt(), p.tall.roundToInt()))
                    layout(constraints.maxWidth, constraints.maxHeight) { placed.place(p.left.roundToInt(), p.top.roundToInt()) }
                }
                .graphicsLayer {
                    val p = pose()
                    this.shape = shape(p)
                    clip = true
                    shadowElevation = lerp(px(4f), px(20f), p.open)
                }
                // Lighter along its top edge.
                .drawBehind {
                    val p = pose()
                    drawRect(Color(row.card))
                    val light = Path().apply {
                        val r = CornerRadius(p.upper)
                        addRoundRect(RoundRect(0f, px(1f), size.width, size.height + p.upper, r, r))
                        fillType = androidx.compose.ui.graphics.PathFillType.EvenOdd
                        addRect(androidx.compose.ui.geometry.Rect(Offset.Zero, Size(size.width, size.height + p.upper)))
                    }
                    drawPath(light, Color.White, alpha = lerp(0.18f, 0.3f, p.open))
                }
                .clickable(role = Role.Button, onClickLabel = stringResource(R.string.widget_copy_detail, field.lowercase()), onClick = onCopy),
        ) {
            /** Puts something at [place] of its size and the card's pose, whatever size the card is. */
            fun Modifier.at(place: (Pose, Int, Int) -> Offset) = layout { measurable, _ ->
                val p = pose()
                val placed = measurable.measure(Constraints(maxWidth = (opened.wide - px(40f)).roundToInt()))
                layout(p.wide.roundToInt(), p.tall.roundToInt()) {
                    place(p, placed.width, placed.height).let { placed.place(it.x.roundToInt(), it.y.roundToInt()) }
                }
            }
            val middle = (start ?: opened).tall / 2
            Icon(
                painterResource(drawing), null,
                Modifier.at { p, w, h -> Offset(p.wide + px(26f) - w, p.tall + px(34f) - h) }.size(190.dp).graphicsLayer { alpha = 0.12f * late() },
                tint = Color(row.drawing),
            )
            Icon(
                painterResource(drawing), null,
                Modifier.at { p, w, h -> Offset(p.wide - lerp(px(14f), px(18f), p.open) - lerp(w * 11f / 12, w.toFloat(), p.open), lerp(middle, px(29f), p.open) - h / 2f) }
                    .size(24.dp).graphicsLayer { lerp(20f / 24, 1f, pose().open).let { scaleX = it; scaleY = it } },
                tint = Color(row.drawing),
            )
            val name = TextStyle(color = Color(row.ink), fontFamily = FontFamily.Default, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, lineHeight = 21.sp)
            Row(
                Modifier.at { p, _, h -> Offset(lerp(px(14f), px(20f), p.open), lerp(middle, px(20f) + h / 2f, p.open) - h / 2f) }.graphicsLayer {
                    lerp(15f / 17, 1f, pose().open).let { scaleX = it; scaleY = it }
                    transformOrigin = TransformOrigin(0f, 0.5f)
                },
            ) {
                // Only the first word is on the widget.
                Text(field.removeSuffix(" number"), style = name, maxLines = 1)
                if (field.endsWith(" number") || field == "Phone") Text(" number", Modifier.graphicsLayer { alpha = late() }, style = name, maxLines = 1)
            }
            Column(
                Modifier.at { p, _, h -> Offset(px(20f), p.tall - px(20f) - h) }.graphicsLayer { alpha = late() },
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (whose != null) Text(whose, style = Type.small.copy(color = Color(0xFFB4B4BC)), maxLines = 1)
                BasicText(
                    value, Modifier.fillMaxWidth(), style = Type.mono(23).copy(color = Color(row.ink), lineHeight = 1.3.em), maxLines = 4,
                    autoSize = TextAutoSize.StepBased(12.sp, if (value.length > 17) 18.sp else 23.sp, 1.sp),
                )
            }
        }

        Row(
            Modifier
                .layout { measurable, constraints ->
                    val placed = measurable.measure(Constraints(maxWidth = opened.wide.roundToInt()))
                    layout(constraints.maxWidth, constraints.maxHeight) {
                        placed.place((constraints.maxWidth - placed.width) / 2, (opened.top + opened.tall + px(20f)).roundToInt())
                    }
                }
                .graphicsLayer { alpha = late() }.semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AppIconView(if (copied) AppIcon.Check else AppIcon.Copy, size = 18.dp, tint = Palette.accent)
            Text(
                if (copied) stringResource(R.string.widget_copied, clipboardLabel(clears).lowercase()) else stringResource(R.string.widget_copy_card),
                style = Type.body.copy(fontSize = 15.sp),
            )
        }

        Box(
            Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(top = 8.dp, end = 14.dp).graphicsLayer { alpha = late() }
                .size(48.dp).padding(2.dp).clip(CircleShape).background(Color(0xA6000000)).clickable(role = Role.Button, onClick = close),
            contentAlignment = Alignment.Center,
        ) {
            AppIconView(AppIcon.X, size = 22.dp, tint = Color.White, label = stringResource(R.string.passkeys_close))
        }
    }
}
