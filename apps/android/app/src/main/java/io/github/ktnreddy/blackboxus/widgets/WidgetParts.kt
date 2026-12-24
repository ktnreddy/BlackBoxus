package io.github.ktnreddy.blackboxus.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Checkbox
import io.github.ktnreddy.blackboxus.ui.CopyButton
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.colouredSecret
import io.github.ktnreddy.blackboxus.ui.screens.CodeDial
import io.github.ktnreddy.blackboxus.ui.screens.Segments
import io.github.ktnreddy.blackboxus.ui.screens.WideButton
import io.github.ktnreddy.blackboxus.ui.screens.clipboardLabel

/** The code, already copied, with the safe dial beside it. */
@Composable
internal fun ColumnScope.CodePart(
    name: String,
    username: String,
    logo: String?,
    code: TotpCode?,
    copied: String?,
    clears: Int,
    onCopy: () -> Unit,
) {
    Who(name, username, logo)
    Gap(4.dp)
    CodeRow(code, onCopy)
    val current = copied != null && copied == code?.code
    Said(if (current) stringResource(R.string.widget_copied, clipboardLabel(clears).lowercase()) else stringResource(R.string.widget_copy_again), current)
}

/** A one-time code with the safe dial. */
@Composable
private fun CodeRow(code: TotpCode?, onCopy: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.bg).border(1.dp, Palette.line, shape).padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        CodeDial(code)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(stringResource(R.string.widget_codes).removeSuffix("s"), style = Type.small)
            val c = code?.code.orEmpty()
            Text(if (c.length > 3) c.take(3) + " " + c.drop(3) else c, style = Type.mono(28).copy(letterSpacing = 1.sp), maxLines = 1)
        }
        CopyButton("Copy one-time code", onCopy, enabled = code != null)
    }
}

/** One detail, already copied, and shown so it can be checked. */
@Composable
internal fun ColumnScope.DetailPart(entry: WidgetEntry, value: String, copied: Boolean, clears: Int, onCopy: () -> Unit) {
    Who(entry.name, entry.who ?: stringResource(R.string.widget_details), null, AppIcon.Identity)
    Gap(4.dp)
    val shape = RoundedCornerShape(20.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.bg).border(1.dp, Palette.line, shape)
            .padding(start = 16.dp, end = 10.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(value, style = Type.body, modifier = Modifier.weight(1f))
        CopyButton("Copy ${entry.name.lowercase()}", onCopy)
    }
    Said(
        if (copied) stringResource(R.string.widget_copied, clipboardLabel(clears).lowercase()) else stringResource(R.string.widget_not_copied),
        copied,
    )
}

/** Whose sheet it is: the logo, the title and a second line. */
@Composable
private fun Who(name: String, second: String, logo: String?, icon: AppIcon? = null) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        LetterBadge(name, icon = icon, logo = logo)
        Column(Modifier.weight(1f)) {
            Text(name, style = Type.rowMain.copy(fontSize = 18.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (second.isNotEmpty()) Text(second, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** What just happened, under the rows; read out by a screen reader. */
@Composable
private fun Said(text: String, done: Boolean) {
    Row(
        Modifier.padding(horizontal = 4.dp, vertical = 6.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        AppIconView(if (done) AppIcon.Check else AppIcon.Copy, size = 18.dp, tint = Palette.accent)
        Text(text, style = Type.note)
    }
}

/** What a favourite offers to copy, by field kind, in this order. */
private val COPIED = listOf(
    "username" to "Username", "password" to "Password",
    "card_number" to "Card number", "card_expiry" to "Expiry date", "card_code" to "Security code",
)

/** A pick's fields with copy buttons. Hidden ones stay hidden. */
@Composable
internal fun ColumnScope.FieldsPart(
    item: ItemView,
    code: TotpCode?,
    said: String?,
    clears: Int,
    onCopy: (index: Int, name: String) -> Unit,
    onCode: () -> Unit,
) {
    val card = item.type == "card"
    Who(item.title, if (card) "Card" else "Login", item.logo, if (card) AppIcon.Card else null)
    Gap(4.dp)
    val rows = COPIED.mapNotNull { (kind, name) ->
        val index = item.fields.indexOfFirst { it.kind == kind }
        item.fields.getOrNull(index)?.takeIf { it.concealed || !it.value.isNullOrEmpty() }?.let { Triple(index, name, it) }
    }
    if (rows.isEmpty() && code == null) {
        Text(stringResource(R.string.widget_nothing), style = Type.note)
        Gap(8.dp)
        return
    }
    val shape = RoundedCornerShape(20.dp)
    for ((index, name, field) in rows) {
        Row(
            Modifier.fillMaxWidth().clip(shape).background(Palette.bg).border(1.dp, Palette.line, shape)
                .padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(name, style = Type.small)
                Text(if (field.concealed) "••••••••" else field.value.orEmpty(), style = Type.body, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            CopyButton("Copy ${name.lowercase()}", { onCopy(index, name) })
        }
    }
    if (code != null) CodeRow(code, onCode)
    Said(
        if (said == null) stringResource(R.string.widget_tap_to_copy) else stringResource(R.string.widget_field_copied, said, clipboardLabel(clears).lowercase()),
        said != null,
    )
}

/** A new password, already copied, with a way to keep it. */
@Composable
internal fun ColumnScope.NewPasswordPart(
    made: Generated?,
    kind: String,
    copied: Boolean,
    clears: Int,
    canSave: Boolean,
    onKind: (String) -> Unit,
    onNew: () -> Unit,
    onCopy: () -> Unit,
    onSave: () -> Unit,
) {
    Text(stringResource(R.string.widget_new_password), style = Type.rowMain.copy(fontSize = 18.sp))
    Segments(listOf("passphrase" to "Passphrase", "random" to "Random"), kind, onKind)
    val shape = RoundedCornerShape(20.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(Palette.bg).border(1.dp, Palette.line, shape).padding(horizontal = 18.dp, vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        val pw = made?.password.orEmpty()
        // Breaks between the words of a passphrase, not inside them.
        val shown = if (kind == "passphrase") androidx.compose.ui.text.AnnotatedString(pw.replace("-", "-\u200B")) else colouredSecret(pw)
        Text(shown, style = Type.mono(20), modifier = Modifier.heightIn(min = 56.dp).fillMaxWidth())
        Text(
            made?.let { "${it.label} · ${if (kind == "passphrase") "4 words" else "${NewPasswordActivity.LENGTH} characters"}" }.orEmpty(),
            style = Type.small,
        )
    }
    Said(
        if (copied) stringResource(R.string.widget_copied, clipboardLabel(clears).lowercase()) else stringResource(R.string.widget_not_copied),
        copied,
    )
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        WideButton("New one", AppIcon.Refresh, accent = false, modifier = Modifier.weight(1f), onClick = onNew)
        WideButton("Copy", AppIcon.Copy, accent = !canSave, modifier = Modifier.weight(1f), enabled = made != null, onClick = onCopy)
    }
    if (canSave) BigButton(stringResource(R.string.widget_save_login), onSave, Modifier.fillMaxWidth(), enabled = made != null)
}

/** What can be on a widget, to choose from; it says how each will show. */
@Composable
internal fun ColumnScope.PickPart(
    kind: WidgetKind,
    choices: List<WidgetEntry>,
    titles: Map<String, String>,
    chosen: List<String>,
    busy: Boolean,
    onToggle: (String) -> Unit,
    onSave: () -> Unit,
    onClose: () -> Unit,
) {
    Text(stringResource(if (kind == WidgetKind.Picks) R.string.widget_pick_title else R.string.widget_pick_details_title), style = Type.rowMain.copy(fontSize = 18.sp))
    if (choices.isEmpty()) {
        Text(stringResource(if (kind == WidgetKind.Picks) R.string.widget_pick_none else R.string.widget_pick_details_none), style = Type.note)
        Gap(6.dp)
        BigButton(stringResource(R.string.passkeys_close), onClose, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
        return
    }
    Text(stringResource(if (kind == WidgetKind.Picks) R.string.widget_pick_note else R.string.widget_pick_details_note), style = Type.note)
    var query by remember { mutableStateOf("") }
    if (choices.size > 8) {
        Field(query, { query = it }, Modifier.fillMaxWidth(), placeholder = "Search ${choices.size} items", imeAction = ImeAction.Done)
    }
    val words = query.trim()
    val shown = if (words.isEmpty()) choices else choices.filter { titles[it.key].orEmpty().contains(words, true) || it.name.contains(words, true) }
    LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).heightIn(max = 380.dp)) {
        items(shown, key = { it.key }) { e ->
            val on = e.key in chosen
            val able = on || chosen.size < kind.most
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
                    .clickable(enabled = able && !busy, role = Role.Checkbox) { onToggle(e.key) }
                    .alpha(if (able) 1f else 0.45f).padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                LetterBadge(titles[e.key] ?: e.name, icon = if (e.card) AppIcon.Card else if (e.field != null) AppIcon.Identity else null, logo = e.logo)
                Column(Modifier.weight(1f)) {
                    Text(e.field ?: titles[e.key] ?: e.name, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        when {
                            e.field != null -> titles[e.key].orEmpty()
                            e.code -> "One-time code, copied at once"
                            else -> "Shows as ${e.name}"
                        }, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Checkbox(on, { if (able && !busy) onToggle(e.key) })
            }
        }
    }
    Gap(4.dp)
    BigButton(stringResource(R.string.widget_save), onSave, Modifier.fillMaxWidth(), enabled = !busy)
}
