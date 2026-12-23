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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Checkbox
import io.github.ktnreddy.blackboxus.ui.CopyButton
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.screens.CodeDial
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
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        LetterBadge(name, logo = logo)
        Column(Modifier.weight(1f)) {
            Text(name, style = Type.rowMain.copy(fontSize = 18.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (username.isNotEmpty()) Text(username, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    Gap(4.dp)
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
    val current = copied != null && copied == code?.code
    Row(
        Modifier.padding(horizontal = 4.dp, vertical = 6.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        AppIconView(if (current) AppIcon.Check else AppIcon.Copy, size = 18.dp, tint = Palette.accent)
        Text(
            if (current) stringResource(R.string.widget_copied, clipboardLabel(clears).lowercase()) else stringResource(R.string.widget_copy_again),
            style = Type.note,
        )
    }
}

/** The logins with a one-time code, to choose the widget's four from. */
@Composable
internal fun ColumnScope.PickPart(
    choices: List<WidgetEntry>,
    titles: Map<String, String>,
    chosen: List<String>,
    busy: Boolean,
    onToggle: (String) -> Unit,
    onSave: () -> Unit,
    onClose: () -> Unit,
) {
    Text(stringResource(R.string.widget_pick_title), style = Type.rowMain.copy(fontSize = 18.sp))
    if (choices.isEmpty()) {
        Text(stringResource(R.string.widget_pick_none), style = Type.note)
        Gap(6.dp)
        BigButton(stringResource(R.string.passkeys_close), onClose, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
        return
    }
    Text(stringResource(R.string.widget_pick_note), style = Type.note)
    LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).heightIn(max = 380.dp)) {
        items(choices, key = { it.key }) { e ->
            val on = e.key in chosen
            val able = on || chosen.size < WidgetStore.MOST
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
                    .clickable(enabled = able && !busy, role = Role.Checkbox) { onToggle(e.key) }
                    .alpha(if (able) 1f else 0.45f).padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                LetterBadge(titles[e.key] ?: e.name, logo = e.logo)
                Column(Modifier.weight(1f)) {
                    Text(titles[e.key] ?: e.name, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("Shows as ${e.name}", style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Checkbox(on, { if (able && !busy) onToggle(e.key) })
            }
        }
    }
    Gap(4.dp)
    BigButton(stringResource(R.string.widget_save), onSave, Modifier.fillMaxWidth(), enabled = !busy)
}
