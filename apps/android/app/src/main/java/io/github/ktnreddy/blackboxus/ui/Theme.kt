package io.github.ktnreddy.blackboxus.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** The phone design's colours (apps/desktop/src/app.css), unchanged. */
object Palette {
    val bg = Color(0xFF0B0B0C)
    val side = Color(0xFF0F0F11)
    val panel = Color(0xFF151517)
    val panel2 = Color(0xFF1C1C1F)
    val line = Color(0xFF2A2A2E)
    val hair = Color(0xFF1F1F22)
    val text = Color(0xFFF4F4F5)
    val soft = Color(0xFFD4D4D8)
    val muted = Color(0xFFA1A1AA)
    val dim = Color(0xFF8A8A93)
    val accent = Color(0xFFFF6A1A)
    val accentHover = Color(0xFFFF7C33)
    val accentInk = Color(0xFF140800)
    val accentSoft = Color(0xFFFFB27F)
    val good = Color(0xFF5EDB8F)
    val danger = Color(0xFFFF6B6B)
}

/** Other colours the phone design uses. */
object Colors {
    /** `.m-error`, `.m-btn.danger` */
    val errorText = Color(0xFFFCA5A5)
    val dangerLine = Color(0x66FCA5A5)
    /** `.m-note.warn` */
    val warnFill = Color(0x1AFF6A1A)
    val accentLine = Color(0x61FF6A1A)
    /** Switch and checkbox borders. */
    val control = Color(0xFF52525B)
    /** Strength meter. */
    val fair = Color(0xFFFBBF24)
    val strong = Color(0xFF86EFAC)
    /** Letter badge tints (apps/desktop/src/mobile/tint.ts). */
    val tints = listOf(
        Color(0xFFFFB27F), Color(0xFF93C5FD), Color(0xFFD4D4D8), Color(0xFFF4F4F5),
        Color(0xFFFCD34D), Color(0xFF86EFAC), Color(0xFFFCA5A5),
    )
}

/** Orange on near-black, always: the app has one look, in any system theme. */
@Composable
fun BlackBoxusTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Palette.accent,
            onPrimary = Palette.accentInk,
            secondary = Palette.accentSoft,
            background = Palette.bg,
            onBackground = Palette.text,
            surface = Palette.panel,
            onSurface = Palette.text,
            surfaceVariant = Palette.panel2,
            onSurfaceVariant = Palette.muted,
            outline = Palette.line,
            outlineVariant = Palette.hair,
            error = Palette.danger,
        ),
        content = content,
    )
}
