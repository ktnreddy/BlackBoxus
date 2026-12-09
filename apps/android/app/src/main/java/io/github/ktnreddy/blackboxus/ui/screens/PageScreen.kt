package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.IconButton
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type

/**
 * `Page.svelte`: a full-screen page over the tabs, with a back button, a
 * big title, its content, and an optional footer for its main buttons.
 */
@Composable
fun PageScreen(
    title: String,
    onBack: () -> Unit,
    backLabel: String = "Back",
    /** Form pages (passwords, keys) use wider margins than list pages. */
    form: Boolean = false,
    small: Boolean = false,
    action: @Composable RowScope.() -> Unit = {},
    footer: (@Composable ColumnScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val side = if (form) 24.dp else 16.dp
    Column(Modifier.fillMaxSize().background(Palette.bg).imePadding()) {
        Row(
            Modifier.fillMaxWidth().statusBarsPadding().padding(start = 12.dp, end = 12.dp, top = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            // A Settings page opened from one of Settings' own pages goes
            // back there, so it's named after it.
            val label = if (backLabel == "Settings") LocalSettingsPage.current ?: backLabel else backLabel
            IconButton(AppIcon.Back, label, onBack)
            if (label != "Back") Text(label, style = Type.body.copy(fontSize = 17.sp, fontWeight = FontWeight.Medium))
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically, content = action)
        }
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState())
                .padding(start = side, end = side, top = 16.dp, bottom = 24.dp)
                .then(if (footer == null) Modifier.navigationBarsPadding() else Modifier),
            verticalArrangement = Arrangement.spacedBy(if (form) 16.dp else 14.dp),
        ) {
            Text(
                title,
                style = Type.title.copy(fontSize = if (small) 28.sp else 30.sp, fontWeight = FontWeight.Light),
                modifier = Modifier.padding(horizontal = if (form) 0.dp else 8.dp),
            )
            content()
        }
        if (footer != null) {
            Column(
                Modifier.fillMaxWidth().navigationBarsPadding().padding(start = side, end = side, top = 16.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                content = footer,
            )
        }
    }
}

/** `.m-lede` inside a page. */
@Composable
fun PageLede(text: String, form: Boolean = false) =
    Text(text, style = Type.lede.copy(fontSize = 15.sp), modifier = Modifier.padding(horizontal = if (form) 0.dp else 8.dp))

/** `.sl-label`: a small heading above a group. */
@Composable
fun GroupLabel(text: String) =
    Text(text, style = Type.small, modifier = Modifier.padding(start = 8.dp, end = 8.dp, top = 4.dp))

/** `.sl-note`: an info note in a panel. */
@Composable
fun PageNote(text: String, icon: AppIcon = AppIcon.Info) {
    val shape = RoundedCornerShape(18.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AppIconView(icon, size = 22.dp, tint = Palette.muted)
        Text(text, style = Type.note.copy(lineHeight = 1.45.em), modifier = Modifier.weight(1f))
    }
}

/** The Settings page a page was opened from, if any (its back button's name). */
val LocalSettingsPage = androidx.compose.runtime.compositionLocalOf<String?> { null }
