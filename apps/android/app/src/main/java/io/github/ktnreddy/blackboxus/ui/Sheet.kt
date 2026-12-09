package io.github.ktnreddy.blackboxus.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Inside a [Sheet]: its column, and [close]. */
class SheetScope internal constructor(column: ColumnScope, private val dismiss: (() -> Unit) -> Unit) : ColumnScope by column {
    /**
     * Slides the sheet down, as dragging it does, then runs [then]. A
     * choice made in a sheet closes it this way, rather than the sheet
     * vanishing at once.
     */
    fun close(then: () -> Unit = {}) = dismiss(then)
}

/**
 * `Sheet.svelte`: Android's own bottom sheet (drag down, Back or a tap
 * outside closes it), in the app's panel colour.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(onClose: () -> Unit, gap: Dp = 8.dp, content: @Composable SheetScope.() -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    var closing by remember { mutableStateOf(false) }
    val dismiss: (() -> Unit) -> Unit = { then ->
        if (!closing) {
            closing = true
            scope.launch { state.hide() }.invokeOnCompletion {
                onClose()
                then()
            }
        }
    }
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = state,
        containerColor = Palette.panel,
        contentColor = Palette.text,
        scrimColor = Color(0x99000000),
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        dragHandle = { BottomSheetDefaults.DragHandle(color = Palette.line) },
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 12.dp, end = 12.dp, bottom = 16.dp).navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(gap),
        ) { SheetScope(this, dismiss).content() }
    }
}

/** `.act`: one action in a sheet, with its icon. */
@Composable
fun SheetAction(
    text: String,
    icon: AppIcon,
    onClick: () -> Unit,
    accent: Boolean = false,
    danger: Boolean = false,
    enabled: Boolean = true,
    note: String? = null,
) {
    val color = if (danger) Colors.errorText else Palette.text
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        AppIconView(
            icon, size = 22.dp, weight = 1.8f,
            tint = when {
                danger -> Colors.errorText
                accent -> Palette.accent
                else -> Palette.soft
            },
        )
        Text(
            text, style = Type.body.copy(color = if (enabled) color else Palette.dim),
            maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
        )
        if (note != null) Text(note, style = Type.small)
    }
}

/** `.toast`: a white note near the bottom, for a few seconds. */
@Composable
fun Toast(text: String, low: Boolean, modifier: Modifier = Modifier) {
    AnimatedVisibility(
        visible = text.isNotEmpty(),
        enter = slideInVertically { it / 2 } + fadeIn(),
        exit = slideOutVertically { it / 2 } + fadeOut(),
        modifier = modifier,
    ) {
        Box(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = if (low) 28.dp else 96.dp).navigationBarsPadding()) {
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.text)
                    .padding(horizontal = 18.dp, vertical = 14.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AppIconView(AppIcon.Check, size = 18.dp, tint = Palette.bg)
                Text(text, style = Type.toast)
            }
        }
    }
}

/**
 * A small square badge for a vault or item: its site's [logo] when there
 * is one, otherwise an icon or a letter in its tint.
 */
@Composable
fun LetterBadge(name: String, size: Dp = 44.dp, icon: AppIcon? = null, radius: Dp = 12.dp, logo: String? = null) {
    val drawn by rememberSiteLogo(logo)
    Box(
        Modifier.size(size).clip(RoundedCornerShape(radius)).background(
            when (drawn?.light) {
                // A square logo fills the tile; its own colour sits behind
                // so the rounded edge shows no white rim.
                true -> drawn?.fill?.takeIf { drawn?.full == true } ?: Color.White
                false -> Color(0xFF2A2A2E)
                null -> Palette.panel2
            },
        ),
        contentAlignment = Alignment.Center,
    ) {
        val tint = tintFor(name)
        val shown = drawn
        if (shown != null) {
            androidx.compose.foundation.Image(
                shown.image, contentDescription = null,
                modifier = Modifier.size(if (shown.full) size else size * 0.62f),
            )
        } else if (icon != null) {
            AppIconView(icon, size = 20.dp, tint = tint)
        } else {
            Text(
                name.firstOrNull()?.uppercase() ?: "?",
                style = Type.rowMain.copy(fontSize = if (size >= 56.dp) 24.sp else if (size >= 48.dp) 18.sp else 17.sp, color = tint, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
            )
        }
    }
}
