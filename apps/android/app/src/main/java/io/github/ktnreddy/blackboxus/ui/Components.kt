package io.github.ktnreddy.blackboxus.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

// The phone design's building blocks (apps/desktop/src/mobile/mobile.css),
// one composable per class. Sizes are the design's, in dp.

private fun Modifier.press(
    enabled: Boolean,
    role: Role,
    onClick: () -> Unit,
    interaction: MutableInteractionSource? = null,
): Modifier = this.clickable(
    interactionSource = interaction,
    indication = ripple(),
    enabled = enabled,
    role = role,
    onClick = onClick,
)

// ── Buttons ─────────────────────────────────────────────────────────────

/** How a [BigButton] looks. */
enum class ButtonKind { Primary, Ghost, Danger }

/**
 * `.m-btn` and `.m-fl-btn`: full width, 56dp (58dp in flows) tall, orange,
 * or outlined for [ButtonKind.Ghost] and [ButtonKind.Danger].
 */
@Composable
fun BigButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    enabled: Boolean = true,
    flow: Boolean = false,
    icon: AppIcon? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val shape = CircleShape
    // A primary button that can't be pressed yet is grey, not a dimmed
    // orange, which read as dark brown and still looked pressable.
    val (fill, ink, border) = when (kind) {
        ButtonKind.Primary if !enabled -> Triple(Palette.panel2, Palette.dim, BorderStroke(1.dp, Palette.line))
        ButtonKind.Primary -> Triple(if (pressed) Palette.accentHover else Palette.accent, Palette.accentInk, null)
        ButtonKind.Ghost -> Triple(Color.Transparent, Palette.text, BorderStroke(1.dp, Palette.line))
        ButtonKind.Danger -> Triple(Color.Transparent, Colors.errorText, BorderStroke(1.dp, Colors.dangerLine))
    }
    val height = when {
        flow -> 58.dp
        kind == ButtonKind.Primary -> 56.dp
        else -> 52.dp
    }
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = height)
            .alpha(if (enabled || kind == ButtonKind.Primary) 1f else 0.45f)
            .clip(shape)
            .background(fill, shape)
            .then(if (border != null) Modifier.border(border, shape) else Modifier)
            .press(enabled, Role.Button, onClick, interaction)
            .padding(horizontal = 20.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) AppIconView(icon, tint = ink, size = 20.dp)
        Text(
            text,
            style = (if (kind == ButtonKind.Primary) Type.button else Type.buttonQuiet).copy(color = ink),
            textAlign = TextAlign.Center,
        )
    }
}

/** `.m-btn.small`: a shorter button that fits its words. */
@Composable
fun SmallButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    enabled: Boolean = true,
) {
    val shape = CircleShape
    val filled = kind == ButtonKind.Primary && enabled
    val ink = when {
        filled -> Palette.accentInk
        kind == ButtonKind.Primary -> Palette.dim
        kind == ButtonKind.Danger -> Colors.errorText
        else -> Palette.text
    }
    Box(
        modifier
            .heightIn(min = 44.dp)
            .alpha(if (enabled || kind == ButtonKind.Primary) 1f else 0.45f)
            .clip(shape)
            .background(
                when {
                    filled -> Palette.accent
                    kind == ButtonKind.Primary -> Palette.panel2
                    else -> Color.Transparent
                },
                shape,
            )
            .then(if (!filled) Modifier.border(1.dp, if (kind == ButtonKind.Danger) Colors.dangerLine else Palette.line, shape) else Modifier)
            .press(enabled, Role.Button, onClick)
            .padding(horizontal = 18.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.button.copy(fontSize = Type.value.fontSize, color = ink))
    }
}

/** `.m-link` and `.m-fl-link`: words in light orange that act. */
@Composable
fun LinkButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Box(
        modifier
            .heightIn(min = 44.dp)
            .clip(RoundedCornerShape(12.dp))
            .press(enabled, Role.Button, onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.link, textAlign = TextAlign.Center)
    }
}

/** `.m-icon`: a 44dp round button with one icon. */
@Composable
fun IconButton(
    icon: AppIcon,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    filled: Boolean = false,
    tint: Color = Palette.text,
    enabled: Boolean = true,
) {
    Box(
        modifier
            .size(44.dp)
            .clip(CircleShape)
            .background(if (filled) Palette.panel2 else Color.Transparent)
            .press(enabled, Role.Button, onClick),
        contentAlignment = Alignment.Center,
    ) {
        AppIconView(icon, tint = tint, label = label)
    }
}

// ── Text ────────────────────────────────────────────────────────────────

/** `.m-section`: a small heading above a list. */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, style = Type.small, modifier = modifier.padding(start = 8.dp, end = 8.dp, top = 10.dp))
}

/** `.m-error` */
@Composable
fun ErrorText(text: String?, modifier: Modifier = Modifier) {
    if (!text.isNullOrEmpty()) Text(text, style = Type.error, modifier = modifier.padding(horizontal = 4.dp))
}

// ── Fields ──────────────────────────────────────────────────────────────

/** How big a [Field] is: the usual 56dp, or 60dp on sign-up. */
enum class FieldSize { Normal, Big }

/**
 * `.m-field` with its `.m-label`: a rounded box that turns orange while
 * typing. Passwords show dots until the eye is pressed, in DM Mono.
 */
@Composable
fun Field(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String? = null,
    password: Boolean = false,
    size: FieldSize = FieldSize.Normal,
    keyboard: KeyboardType = KeyboardType.Text,
    capitalization: KeyboardCapitalization = KeyboardCapitalization.None,
    imeAction: ImeAction = ImeAction.Next,
    onDone: (() -> Unit)? = null,
    enabled: Boolean = true,
    mono: Boolean = false,
    trailing: (@Composable RowScope.() -> Unit)? = null,
) {
    var shown by remember { mutableStateOf(false) }
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val big = size == FieldSize.Big
    val shape = RoundedCornerShape(if (big) 18.dp else 16.dp)
    val style: TextStyle = when {
        password && !shown -> Type.fieldMono
        password || mono -> Type.fieldMono.copy(fontSize = Type.field.fontSize, letterSpacing = Type.body.letterSpacing)
        big -> Type.fieldBig
        else -> Type.field
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (label != null) Text(label, style = Type.label, modifier = Modifier.padding(start = 4.dp))
        Row(
            Modifier
                .fillMaxWidth()
                .height(if (big) 60.dp else 56.dp)
                .clip(shape)
                .background(Palette.panel)
                .border(if (focused) 2.dp else 1.dp, if (focused) Palette.accent else Palette.line, shape)
                .padding(start = if (big) 18.dp else 16.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty() && placeholder != null) {
                    Text(placeholder, style = style.copy(color = Palette.dim), maxLines = 1)
                }
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    enabled = enabled,
                    singleLine = true,
                    textStyle = style,
                    cursorBrush = SolidColor(Palette.accent),
                    interactionSource = interaction,
                    visualTransformation = if (password && !shown) PasswordVisualTransformation() else VisualTransformation.None,
                    keyboardOptions = KeyboardOptions(
                        keyboardType = if (password) KeyboardType.Password else keyboard,
                        capitalization = capitalization,
                        autoCorrectEnabled = !password && keyboard == KeyboardType.Text && !mono,
                        imeAction = imeAction,
                    ),
                    keyboardActions = KeyboardActions(onDone = { onDone?.invoke() }, onGo = { onDone?.invoke() }),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            if (password) {
                IconButton(
                    if (shown) AppIcon.EyeOff else AppIcon.Eye,
                    label = if (shown) "Hide password" else "Show password",
                    onClick = { shown = !shown },
                    tint = if (big) Palette.soft else Palette.muted,
                    modifier = if (big) Modifier.size(48.dp) else Modifier,
                )
            }
            trailing?.invoke(this)
        }
    }
}

/** `.m-field.area`: several lines, in DM Mono. */
@Composable
fun AreaField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String? = null,
    minLines: Int = 4,
    mono: Boolean = true,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(16.dp)
    val style = if (mono) Type.area else Type.body
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (label != null) Text(label, style = Type.label, modifier = Modifier.padding(start = 4.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(Palette.panel)
                .border(if (focused) 2.dp else 1.dp, if (focused) Palette.accent else Palette.line, shape)
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            if (value.isEmpty() && placeholder != null) Text(placeholder, style = style.copy(color = Palette.dim))
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                textStyle = style,
                minLines = minLines,
                cursorBrush = SolidColor(Palette.accent),
                interactionSource = interaction,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

// ── Lists ───────────────────────────────────────────────────────────────

/** `.m-list`: a rounded card of rows, with hairlines between them. */
@Composable
fun ListCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Column(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Palette.panel)
            .border(1.dp, Palette.hair, shape),
        content = content,
    )
}

/** The hairline between rows of a [ListCard]. */
@Composable
fun RowDivider() = HorizontalDivider(thickness = 1.dp, color = Palette.hair)

/**
 * `.m-row`: at least 64dp, an optional [leading] badge or icon, the
 * [main] line and an optional [sub] line, and [trailing] content.
 */
@Composable
fun ListRow(
    main: String,
    modifier: Modifier = Modifier,
    sub: String? = null,
    onClick: (() -> Unit)? = null,
    mainColor: Color = Palette.text,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
) {
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .then(if (onClick != null) Modifier.press(true, Role.Button, onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading?.invoke()
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(main, style = Type.rowMain.copy(color = mainColor), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!sub.isNullOrEmpty()) Text(sub, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        trailing?.invoke(this)
    }
}

/** `.m-badge`: a 40dp tile with an icon or a letter. */
@Composable
fun Badge(modifier: Modifier = Modifier, icon: AppIcon? = null, letter: String? = null, tint: Color = Palette.accentSoft) {
    Box(
        modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(Palette.panel2),
        contentAlignment = Alignment.Center,
    ) {
        when {
            icon != null -> AppIconView(icon, tint = tint, size = 20.dp)
            letter != null -> Text(letter, style = Type.rowMain.copy(color = tint, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold))
        }
    }
}

/** The letter badge's colour for a name, as tint.ts picks it, so names
 *  keep the colour they had. */
fun tintFor(name: String): Color = Colors.tints[(tintHash(name) % Colors.tints.size).toInt()]

/** tint.ts's hash: an unsigned 32-bit `h * 31 + code point`. */
internal fun tintHash(name: String): Long {
    var h = 0L
    var i = 0
    while (i < name.length) {
        val cp = name.codePointAt(i)
        h = (h * 31 + cp) and 0xFFFFFFFFL
        i += Character.charCount(cp)
    }
    return h
}

// ── Notes, chips, switches ──────────────────────────────────────────────

/** `.m-note`: an explanation in a card, orange-tinted when [warn]. */
@Composable
fun Note(text: String, modifier: Modifier = Modifier, warn: Boolean = false, icon: AppIcon = if (warn) AppIcon.Alert else AppIcon.Info) {
    val shape = RoundedCornerShape(18.dp)
    Row(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(if (warn) Colors.warnFill else Palette.panel)
            .border(1.dp, if (warn) Colors.accentLine else Palette.hair, shape)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AppIconView(icon, size = 20.dp, tint = if (warn) Palette.accentSoft else Palette.muted, modifier = Modifier.padding(top = 1.dp))
        Text(text, style = Type.note)
    }
}

/** `.m-chip`: a pill that's orange when [selected]. */
@Composable
fun Chip(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val shape = CircleShape
    Box(
        modifier
            .height(36.dp)
            .clip(shape)
            .background(if (selected) Palette.accent else Color.Transparent)
            .then(if (selected) Modifier else Modifier.border(1.dp, Palette.line, shape))
            .press(true, Role.Tab, onClick)
            .padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.chip.copy(color = if (selected) Palette.accentInk else Palette.soft))
    }
}

/** `.m-switch`: Material 3 proportions in the app's colours. */
@Composable
fun Switch(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    androidx.compose.material3.Switch(
        checked = checked,
        onCheckedChange = onCheckedChange,
        enabled = enabled,
        modifier = modifier,
        colors = androidx.compose.material3.SwitchDefaults.colors(
            checkedThumbColor = Palette.accentInk,
            checkedTrackColor = Palette.accent,
            checkedBorderColor = Palette.accent,
            uncheckedThumbColor = Palette.muted,
            uncheckedTrackColor = Palette.panel2,
            uncheckedBorderColor = Colors.control,
        ),
    )
}

/** `.m-check`: a dark checkbox, for confirmations. */
@Composable
fun Checkbox(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    androidx.compose.material3.Checkbox(
        checked = checked,
        onCheckedChange = onCheckedChange,
        modifier = modifier,
        colors = androidx.compose.material3.CheckboxDefaults.colors(
            checkedColor = Palette.accent,
            uncheckedColor = Colors.control,
            checkmarkColor = Palette.accentInk,
        ),
    )
}

/** `.m-meter`: four bars and a word, for password strength (0 to 4). */
@Composable
fun StrengthMeter(score: Int, words: String, modifier: Modifier = Modifier) {
    // The app's orange, brighter as it gets stronger. Only the generator
    // keeps the green, where a strong password is the whole point.
    val color = when {
        score >= 4 -> Palette.accent
        score <= 1 -> Palette.muted
        else -> Palette.accentSoft
    }
    Row(modifier.padding(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            repeat(4) { i ->
                Box(
                    Modifier.weight(1f).height(6.dp).clip(RoundedCornerShape(3.dp))
                        .background(if (i < score) color else Palette.line),
                )
            }
        }
        Text(words, style = Type.small.copy(color = color))
    }
}

/** Space of [height]. */
@Composable
fun Gap(height: Dp) = Spacer(Modifier.height(height))

/** Space of [width]. */
@Composable
fun HGap(width: Dp) = Spacer(Modifier.width(width))

/** The padding of `.m-fl-main`. */
val FlowPadding = PaddingValues(start = 24.dp, end = 24.dp, top = 16.dp)

/** A button-sized empty area at least [min] tall, for layout. */
fun Modifier.minTouch(min: Dp = 48.dp) = this.defaultMinSize(minWidth = min, minHeight = min)
