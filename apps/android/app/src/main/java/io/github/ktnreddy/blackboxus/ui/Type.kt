package io.github.ktnreddy.blackboxus.ui

import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R

/** DM Sans, from its one variable file, at each weight the design uses. */
@OptIn(ExperimentalTextApi::class)
val DmSans = FontFamily(
    listOf(300, 400, 500, 600, 700).map { w ->
        Font(
            R.font.dm_sans,
            weight = FontWeight(w),
            variationSettings = FontVariation.Settings(FontVariation.weight(w)),
        )
    },
)

/** DM Mono, for passwords, codes and the Secret Key. */
val DmMono = FontFamily(
    Font(R.font.dm_mono_regular, FontWeight.Normal),
    Font(R.font.dm_mono_medium, FontWeight.Medium),
)

/** The text styles of the phone design (apps/desktop/src/mobile/mobile.css). */
object Type {
    private val base = TextStyle(fontFamily = DmSans, fontSize = 16.sp, color = Palette.text)

    /** `.m-display` */
    val display = base.copy(fontSize = 38.sp, lineHeight = 1.08.em, fontWeight = FontWeight.Light, letterSpacing = (-0.03).em)
    /** `.m-fl-title`: titles of the full-screen flows. */
    val flowTitle = base.copy(fontSize = 34.sp, lineHeight = 1.1.em, fontWeight = FontWeight.Light, letterSpacing = (-0.03).em)
    /** `.m-title` */
    val title = base.copy(fontSize = 30.sp, lineHeight = 1.15.em, fontWeight = FontWeight.Light, letterSpacing = (-0.02).em)
    /** `.m-lede` */
    val lede = base.copy(lineHeight = 1.5.em, color = Palette.soft)
    val body = base
    /** `.m-row .main` */
    val rowMain = base.copy(fontWeight = FontWeight.Medium)
    /** `.m-row .sub`, `.m-small`, `.m-section` */
    val small = base.copy(fontSize = 13.sp, color = Palette.muted)
    /** `.m-row .value` */
    val value = base.copy(fontSize = 15.sp, color = Palette.soft)
    /** `.m-label`, `.m-fl-label` */
    val label = base.copy(fontSize = 14.sp, color = Palette.muted)
    /** `.m-note` */
    val note = base.copy(fontSize = 14.sp, lineHeight = 1.45.em, color = Palette.soft)
    /** `.m-error` */
    val error = base.copy(fontSize = 14.sp, color = Colors.errorText)
    /** `.m-step-label`, `.m-fl-step` */
    val step = base.copy(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = Palette.accent)
    /** `.m-btn` */
    val button = base.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
    /** `.m-btn.ghost`, `.m-btn.danger` */
    val buttonQuiet = base.copy(fontWeight = FontWeight.Medium)
    /** `.m-link` */
    val link = base.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Palette.accentSoft)
    /** `.m-chip` */
    val chip = base.copy(fontSize = 14.sp, fontWeight = FontWeight.Medium)
    /** `.m-toast` */
    val toast = base.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Palette.bg)
    /** `.m-field input` */
    val field = base.copy(fontSize = 17.sp)
    /** `.m-field.big input` */
    val fieldBig = base.copy(fontSize = 18.sp)
    /** `.m-field input.mono`: passwords. */
    val fieldMono = base.copy(fontFamily = DmMono, fontSize = 18.sp, letterSpacing = 2.sp)
    /** `.m-field.area textarea` */
    val area = base.copy(fontFamily = DmMono)

    /** DM Mono at [size] sp, for keys. */
    fun mono(size: Int) = base.copy(fontFamily = DmMono, fontSize = size.sp)
}
