package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.LinkMade
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Checkbox
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date

/** `NameVault.svelte`: creates a vault, or renames the one shown. */
@Composable
fun NameVault(rename: Boolean, vault: VaultSummary?, onBack: () -> Unit, onDone: (List<VaultSummary>, String?) -> Unit) {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(if (rename) vault?.name ?: "" else "") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val trimmed = name.trim()
    val ready = trimmed.isNotEmpty() && trimmed.codePointCount(0, trimmed.length) <= 64 && !busy
    fun submit() {
        if (!ready) return
        busy = true
        error = ""
        scope.launch {
            try {
                if (rename && vault != null) {
                    onDone(Api.renameVault(vault.id, trimmed), vault.id)
                } else {
                    val created = Api.createVault(trimmed)
                    onDone(created.vaults, created.id)
                }
            } catch (e: Exception) {
                error = errorMessage(e)
                busy = false
            }
        }
    }
    PageScreen(
        if (rename) "Rename vault" else "New vault", onBack, backLabel = "Cancel",
        footer = { BigButton(if (rename) "Save" else "Create vault", ::submit, enabled = ready) },
    ) {
        PageLede("Use vaults to keep things apart, like Family or Work. You can share a vault with others.")
        Field(
            name, { if (it.length <= 64) name = it }, label = "Name", placeholder = "Family, Work…", enabled = !busy,
            capitalization = KeyboardCapitalization.Words, onDone = ::submit, imeAction = androidx.compose.ui.text.input.ImeAction.Done,
        )
        ErrorText(error)
    }
}

/** Deletes the vault shown, for good, after the master password. */
@Composable
fun DeleteVaultPage(vault: VaultSummary, onBack: () -> Unit, onDone: (List<VaultSummary>) -> Unit) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val count = if (vault.items == 1) "its 1 item" else "its ${vault.items} items"
    PageScreen("Delete ${vault.name}", onBack, backLabel = "Cancel") {
        PageLede("${vault.name} and $count, with their files and history, are deleted from every device and from our server. This can't be undone.")
        if (vault.shared) {
            Note("Others are in this vault. Remove them first, from Share, so nobody loses what you shared with them.", warn = true)
        } else {
            Note("Export your vaults first if you want a copy (Settings › Data).", icon = AppIcon.Info)
        }
        Field(password, { password = it }, label = "Master password", password = true, enabled = !busy && !vault.shared)
        ErrorText(error)
        BigButton(
            if (busy) "Deleting…" else "Delete ${vault.name} for good",
            {
                busy = true
                error = ""
                val typed = password
                scope.launch {
                    try {
                        val left = Api.deleteVault(vault.id, typed)
                        password = ""
                        onDone(left)
                    } catch (e: Exception) {
                        error = errorMessage(e)
                        busy = false
                    }
                }
            },
            kind = ButtonKind.Danger, enabled = !busy && !vault.shared && password.isNotEmpty(),
        )
    }
}

private val LINK_HOURS = listOf(1 to "1 hour", 24 to "1 day", 168 to "7 days", 720 to "30 days")
private val LINK_VIEWS = listOf(1 to "Once", 5 to "5 times", 100 to "100 times")

/** `ShareLinkPage.svelte`: some fields of one item, by link, for someone without BlackBoxus. */
@Composable
fun ShareLinkPage(vault: String, itemId: String, onBack: () -> Unit, onNotice: (String) -> Unit, preview: ItemView? = null) {
    val scope = rememberCoroutineScope()
    var item by remember { mutableStateOf(preview) }
    val chosen = remember { mutableStateListOf<Int>() }
    var hours by remember { mutableIntStateOf(24) }
    var views by remember { mutableIntStateOf(1) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var made by remember { mutableStateOf<LinkMade?>(null) }

    LaunchedEffect(vault, itemId) {
        try {
            val full = preview ?: Api.getItem(vault, itemId)
            item = full
            chosen.clear()
            full.fields.forEachIndexed { i, f -> if (f.kind != "totp" && f.kind != "notes") chosen.add(i) }
        } catch (e: Exception) {
            error = errorMessage(e)
        }
    }
    val fmt = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT)

    PageScreen(
        "Share by link", onBack, backLabel = item?.title ?: "Back", form = true,
        footer = {
            val m = made
            if (m != null) {
                BigButton("Copy link", {
                    scope.launch {
                        runCatching { Api.copyText(m.url) }
                            .onSuccess { onNotice("Link copied. The clipboard clears in 30 seconds.") }
                            .onFailure { error = errorMessage(it) }
                    }
                }, icon = AppIcon.Copy, flow = true)
            } else {
                BigButton(if (busy) "Making the link…" else "Make the link", {
                    val it = item ?: return@BigButton
                    busy = true
                    error = ""
                    scope.launch {
                        try {
                            made = Api.createShareLink(vault, it.id, chosen.sorted(), hours, views)
                        } catch (e: Exception) {
                            error = errorMessage(e)
                        } finally {
                            busy = false
                        }
                    }
                }, enabled = !busy && item != null && chosen.isNotEmpty(), flow = true)
            }
        },
    ) {
        val m = made
        val it = item
        if (m != null) {
            PageLede(
                "Anyone with this link can see what you chose, until ${fmt.format(Date(m.expires_ms))} or " +
                    (if (m.max_views == 1) "it's opened once" else "it's opened ${m.max_views} times") +
                    ". It's only shown now: send it straight away.",
                form = true,
            )
            val shape = RoundedCornerShape(16.dp)
            SelectionContainer {
                Text(
                    m.url, style = Type.mono(14).copy(lineHeight = 1.5.em),
                    modifier = Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.line, shape).padding(16.dp),
                )
            }
        } else if (it != null) {
            Text(
                buildAnnotatedString {
                    append("Send ")
                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = Palette.text)) { append(it.title) }
                    append(" to someone without BlackBoxus. It's encrypted on this phone; the key is only in the link, so we can't read it.")
                },
                style = Type.lede.copy(fontSize = androidx.compose.ui.unit.TextUnit(15f, androidx.compose.ui.unit.TextUnitType.Sp)),
            )
            Text("What to share", style = Type.label)
            BoxCard {
                val shareable = it.fields.withIndex().filter { (_, f) -> f.kind != "totp" }
                shareable.forEachIndexed { n, (i, f) ->
                    if (n > 0) Hair()
                    val on = i in chosen
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp)
                            .clickable(enabled = !busy, role = Role.Checkbox) { if (on) chosen.remove(i) else chosen.add(i) }
                            .padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Checkbox(on, { c -> if (c) chosen.add(i) else chosen.remove(i) })
                        Column(Modifier.weight(1f)) {
                            Text(if (f.kind == "title") "Title" else label(f), style = Type.body)
                            if (f.concealed) Text("Hidden until they tap Show", style = Type.small)
                        }
                    }
                }
            }
            if (it.fields.any { f -> f.kind == "totp" }) Text("One-time codes can't be shared by link.", style = Type.small)
            PickRow("Works for", hours, LINK_HOURS, { h -> hours = h })
            PickRow("Opens", views, LINK_VIEWS, { v -> views = v })
        }
        ErrorText(error)
    }
}
