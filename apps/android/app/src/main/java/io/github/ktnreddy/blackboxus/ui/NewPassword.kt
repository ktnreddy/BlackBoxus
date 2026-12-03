package io.github.ktnreddy.blackboxus.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.Rating
import kotlinx.coroutines.delay

private val Amber = Color(0xFFFCD34D)

/**
 * `NewPassword.svelte`: a new master password typed twice, a strength
 * meter, and in plain words what still keeps the button grey. Calls
 * [onOk] with whether it's strong enough and both copies match.
 */
@Composable
fun ColumnScope.NewPassword(
    email: String,
    password: String,
    onPassword: (String) -> Unit,
    confirm: String,
    onConfirm: (String) -> Unit,
    onOk: (Boolean) -> Unit,
    enabled: Boolean,
    label: String = "Master password",
    big: Boolean = true,
) {
    var rating by remember { mutableStateOf<Rating?>(null) }
    LaunchedEffect(password, email) {
        if (password.isEmpty()) {
            rating = null
            return@LaunchedEffect
        }
        delay(150)
        rating = runCatching { Api.ratePassword(password, email) }.getOrNull()
    }
    val matches = confirm.isNotEmpty() && confirm == password
    val ok = rating?.acceptable == true && matches
    LaunchedEffect(ok) { onOk(ok) }

    val size = if (big) FieldSize.Big else FieldSize.Normal
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Field(password, onPassword, label = label, password = true, size = size, enabled = enabled)
        if (big) Meter(rating, big = true)
    }
    Field(
        confirm,
        onConfirm,
        label = "Type it again",
        password = true,
        size = size,
        enabled = enabled,
        imeAction = androidx.compose.ui.text.input.ImeAction.Done,
        modifier = if (big) Modifier.padding(top = 4.dp) else Modifier,
    )
    if (!big) Meter(rating, big = false)

    val why = whyNot(password, confirm, rating, matches)
    when {
        why.isNotEmpty() -> Why(why, Amber)
        ok -> Why("Both match and it's strong enough. You can continue.", Colors.strong)
    }
}

/** What still stands between the user and the button, so a grey button
 *  is never left unexplained. */
private fun whyNot(password: String, confirm: String, rating: Rating?, matches: Boolean): String {
    if (password.isEmpty()) return ""
    val r = rating ?: return "Checking how strong it is…"
    if (r.chars < r.min_chars) {
        val more = r.min_chars - r.chars
        return "Add $more more character${if (more == 1) "" else "s"}. A master password needs at least " +
            "${r.min_chars}, because it is the one thing protecting everything else."
    }
    if (!r.acceptable) {
        val hint = r.hint?.trimEnd('.')?.let { ": $it" } ?: ""
        return "Still too easy to guess$hint. Add another word or two."
    }
    if (confirm.isEmpty()) return "Strong enough. Now type it again below, to make sure there's no typo."
    if (!matches) return "The two passwords don't match yet. Check the second one for a typo."
    return ""
}

@Composable
private fun Why(text: String, color: Color) {
    Text(
        text,
        style = Type.note.copy(color = color),
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Palette.panel2)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    )
}

@Composable
private fun Meter(rating: Rating?, big: Boolean) {
    val r = rating ?: return
    val tone = when {
        r.score >= 4 -> if (big) Colors.strong else Palette.accent
        r.score == 3 -> if (big) Amber else Palette.accent
        else -> Colors.errorText
    }
    Column(Modifier.padding(horizontal = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (big) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Bars(r.score, tone, Modifier.weight(1f), gap = 3, height = 6)
                Text(r.label, style = Type.small.copy(color = tone))
            }
        } else {
            Bars(r.score, tone, Modifier.fillMaxWidth(), gap = 6, height = 5)
            val words = if (r.guess_time.isNotEmpty()) "${r.label} · would take ${r.guess_time} to guess" else r.label
            Text(words, style = Type.label.copy(color = Palette.soft))
        }
        Text("${r.chars} of at least ${r.min_chars} characters", style = Type.small)
    }
}

@Composable
private fun Bars(score: Int, color: Color, modifier: Modifier, gap: Int, height: Int) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(gap.dp)) {
        for (n in 1..4) {
            Box(
                Modifier.weight(1f).height(height.dp).clip(RoundedCornerShape(3.dp))
                    .background(if (score >= n) color else Palette.line),
            )
        }
    }
}
