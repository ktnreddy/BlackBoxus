package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.GrantView
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch
import java.text.Collator

/** The icon for item types listed with an icon rather than a letter. */
internal fun typeIcon(type: String): AppIcon? = when (type) {
    "note" -> AppIcon.Note
    "identity" -> AppIcon.Identity
    "api" -> AppIcon.Api
    else -> null
}

/** What [VaultsTab] shows above the list. */
data class VaultBanners(
    val offline: Boolean = false,
    val waiting: Int = 0,
    val conflicts: Int = 0,
    val emergencyRequest: GrantView? = null,
    val unknownKeys: Boolean = false,
)

/** `VaultsTab.svelte`: the vault's items, searchable, with filters. */
@Composable
fun VaultsTab(
    vault: VaultSummary?,
    items: List<ItemSummary>,
    banners: VaultBanners,
    syncing: Boolean,
    denying: Boolean,
    writable: Boolean,
    onVaults: () -> Unit,
    onItem: (ItemSummary) -> Unit,
    onMore: (ItemSummary) -> Unit,
    onCopy: (ItemSummary) -> Unit,
    onAdd: () -> Unit,
    onSync: () -> Unit,
    onDeny: () -> Unit,
    onLock: () -> Unit,
    onConflicts: () -> Unit,
    onEmptyTrash: suspend () -> Unit,
) {
    var filter by rememberSaveable { mutableStateOf("all") }
    var query by rememberSaveable { mutableStateOf("") }
    var byName by rememberSaveable { mutableStateOf(false) }
    val collator = remember { Collator.getInstance().apply { strength = Collator.SECONDARY } }

    val active = items.filter { it.trashed_ms == null && it.archived_ms == null }
    val archived = items.filter { it.trashed_ms == null && it.archived_ms != null }
    val trashed = items.filter { it.trashed_ms != null }
    val tags = active.flatMap { it.tags }.toSortedSet(collator).toList()
    val filters = buildList {
        add("all" to "All items")
        if (active.any { it.favorite }) add("favorite" to "Favourites")
        add("login" to "Logins")
        add("card" to "Cards")
        add("note" to "Notes")
        add("code" to "Codes")
        tags.forEach { add("#$it" to "# $it") }
        if (archived.isNotEmpty()) add("archive" to "Archive · ${archived.size}")
        if (trashed.isNotEmpty()) add("trash" to "Trash · ${trashed.size}")
    }
    // A filter whose chip went away (the last favourite, say) falls back to All.
    LaunchedEffect(filters.map { it.first }) {
        if (filters.none { it.first == filter }) filter = "all"
    }

    fun inFilter(i: ItemSummary) = when {
        filter == "all" -> true
        filter == "favorite" -> i.favorite
        filter == "code" -> i.has_code
        filter.startsWith("#") -> filter.drop(1) in i.tags
        else -> i.type == filter
    }
    val q = query.trim().lowercase()
    val base = when (filter) {
        "trash" -> trashed
        "archive" -> archived
        else -> active.filter(::inFilter)
    }
    val shown = base
        .filter { q.isEmpty() || "${it.title} ${it.subtitle} ${it.tags.joinToString(" ")}".lowercase().contains(q) }
        .let { found ->
            if (byName) {
                found.sortedWith { a, b -> collator.compare(a.title, b.title) }
            } else {
                // Favourites first in All; otherwise newest first.
                found.sortedWith(
                    compareByDescending<ItemSummary> { if (filter == "all") it.favorite else false }
                        .thenByDescending { it.modified_ms },
                )
            }
        }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            Header(vault, active.size, query, { query = it }, syncing, onVaults, onSync, onLock)
            Row(
                Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Dropdown(
                    label = "Show",
                    shown = filters.firstOrNull { it.first == filter }?.second ?: "All items",
                    options = filters,
                    on = filter != "all",
                    onPick = { filter = it },
                    modifier = Modifier.weight(1f),
                    fill = true,
                )
                Dropdown(
                    label = "Sort",
                    shown = if (byName) "A–Z" else "Recent",
                    options = listOf("recent" to "Recent", "name" to "A–Z"),
                    on = false,
                    onPick = { byName = it == "name" },
                )
            }
            LazyColumn(
                Modifier.weight(1f).fillMaxWidth(),
                // Room below the last item, so the add button never covers its copy button.
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 4.dp, bottom = 88.dp),
            ) {
                item { Banners(vault, banners, syncing, denying, onSync, onConflicts, onDeny) }
                if (filter == "trash") {
                    item { TrashNote(writable, onEmptyTrash) }
                } else if (filter == "archive") {
                    item { InfoNote("Archived items are kept and synced, but not listed in the vault or offered for autofill.") }
                }
                if (shown.isNotEmpty()) {
                    items(shown, key = { it.id }) { item ->
                        ItemRow(item, copyable = (item.type == "login" || item.type == "card") && filter != "trash", onItem, onMore, onCopy)
                    }
                } else if (!syncing) {
                    item { Empty(filter, active.isEmpty(), vault, writable, onAdd) }
                }
            }
        }
        if (writable && filter != "trash" && filter != "archive") {
            Box(
                Modifier.align(Alignment.BottomEnd).padding(end = 20.dp, bottom = 20.dp).size(60.dp)
                    .shadow(16.dp, RoundedCornerShape(20.dp), ambientColor = Palette.accent, spotColor = Palette.accent)
                    .clip(RoundedCornerShape(20.dp)).background(Palette.accent)
                    .clickable(role = Role.Button, onClickLabel = "Add an item", onClick = onAdd),
                contentAlignment = Alignment.Center,
            ) {
                AppIconView(AppIcon.Plus, size = 26.dp, weight = 2.2f, tint = Palette.accentInk, label = "Add an item")
            }
        }
    }
}

@Composable
private fun Header(
    vault: VaultSummary?,
    count: Int,
    query: String,
    onQuery: (String) -> Unit,
    syncing: Boolean,
    onVaults: () -> Unit,
    onSync: () -> Unit,
    onLock: () -> Unit,
) {
    Column(
        Modifier.statusBarsPadding().padding(start = 20.dp, end = 20.dp, top = 28.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).clip(RoundedCornerShape(12.dp))
                    .clickable(role = Role.Button, onClickLabel = "Switch vault", onClick = onVaults),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Image(painterResource(R.drawable.logo), null, Modifier.size(32.dp).clip(RoundedCornerShape(9.dp)))
                Text(
                    vault?.name ?: "Vaults",
                    style = Type.body.copy(fontSize = 24.sp, fontWeight = FontWeight.Medium, letterSpacing = (-0.02).em),
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                )
                AppIconView(AppIcon.Down, size = 18.dp, tint = Palette.muted)
            }
            val spin = rememberInfiniteTransition(label = "sync")
            val angle by spin.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart), label = "angle")
            RoundTool(
                AppIcon.Refresh, if (syncing) "Syncing" else "Sync now", onSync, enabled = !syncing,
                tint = if (syncing) Palette.accent else Palette.soft,
                modifier = Modifier.padding(end = 8.dp),
                iconModifier = if (syncing) Modifier.rotate(angle) else Modifier,
            )
            RoundTool(AppIcon.Lock, "Lock now", onLock)
        }
        Row(
            Modifier.fillMaxWidth().height(52.dp).clip(CircleShape).background(Palette.panel)
                .border(1.dp, Palette.line, CircleShape).padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            AppIconView(AppIcon.Search, size = 20.dp, tint = Palette.muted)
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                if (query.isEmpty()) {
                    Text("Search $count ${if (count == 1) "item" else "items"}", style = Type.body.copy(color = Palette.dim), maxLines = 1)
                }
                BasicTextField(
                    query, onQuery, singleLine = true, textStyle = Type.body,
                    cursorBrush = SolidColor(Palette.accent), modifier = Modifier.fillMaxWidth(),
                )
            }
            if (query.isNotEmpty()) {
                AppIconView(
                    AppIcon.X, size = 18.dp, tint = Palette.muted, label = "Clear search",
                    modifier = Modifier.clip(CircleShape).clickable { onQuery("") },
                )
            }
        }
    }
}

/** One of the two dropdowns under the search: what's shown, and the order. */
@Composable
private fun Dropdown(
    label: String,
    shown: String,
    options: List<Pair<String, String>>,
    on: Boolean,
    onPick: (String) -> Unit,
    modifier: Modifier = Modifier,
    /** Takes the row's spare width (the Show dropdown). */
    fill: Boolean = false,
) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        Row(
            (if (fill) Modifier.fillMaxWidth() else Modifier).height(44.dp).clip(CircleShape)
                .background(if (on) Color(0x1AFF6A1A) else Palette.panel)
                .border(1.dp, if (on) Color(0x61FF6A1A) else Palette.line, CircleShape)
                .clickable(role = Role.DropdownList, onClickLabel = "$label: $shown") { open = true }
                .padding(start = 16.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                shown,
                style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = if (on) Palette.accentSoft else Palette.soft),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = if (fill) Modifier.weight(1f) else Modifier,
            )
            AppIconView(AppIcon.Down, size = 16.dp, tint = Palette.muted)
        }
        DropdownMenu(
            expanded = open,
            onDismissRequest = { open = false },
            containerColor = Palette.panel2,
            shape = RoundedCornerShape(16.dp),
        ) {
            for ((id, text) in options) {
                val current = text == shown
                DropdownMenuItem(
                    text = { Text(text, style = Type.body.copy(color = if (current) Palette.accent else Palette.text)) },
                    onClick = {
                        open = false
                        onPick(id)
                    },
                    trailingIcon = if (current) {
                        { AppIconView(AppIcon.Check, size = 18.dp, tint = Palette.accent) }
                    } else {
                        null
                    },
                )
            }
        }
    }
}

@Composable
private fun RoundTool(
    icon: AppIcon,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    tint: Color = Palette.soft,
    iconModifier: Modifier = Modifier,
) {
    Box(
        modifier.size(44.dp).clip(CircleShape).background(Palette.panel).border(1.dp, Palette.line, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        AppIconView(icon, size = 20.dp, tint = tint, label = label, modifier = iconModifier)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ItemRow(
    item: ItemSummary,
    copyable: Boolean,
    onItem: (ItemSummary) -> Unit,
    onMore: (ItemSummary) -> Unit,
    onCopy: (ItemSummary) -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(16.dp))
            .combinedClickable(
                onClick = { onItem(item) },
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    onMore(item)
                },
                onLongClickLabel = "More actions",
            )
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        LetterBadge(item.title, icon = typeIcon(item.type), logo = item.logo)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (item.favorite) {
                    Text("★", style = Type.rowMain.copy(color = Palette.accent), modifier = Modifier.padding(end = 6.dp))
                }
                Text(item.title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Text(
                item.subtitle + if (item.has_code) " · one-time code on" else "",
                style = Type.small.copy(fontSize = 14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        item.pending?.let { pending ->
            val bad = pending == "conflict"
            Row(
                Modifier.height(26.dp).clip(RoundedCornerShape(13.dp)).background(Palette.panel2).padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                val color = if (bad) Colors.errorText else Palette.accentSoft
                AppIconView(if (bad) AppIcon.Alert else AppIcon.Clock, size = 13.dp, weight = 2.2f, tint = color)
                Text(
                    when (pending) {
                        "new" -> "New"
                        "edited" -> "Edited"
                        else -> "Conflict"
                    },
                    style = Type.small.copy(fontSize = 12.sp, color = color),
                )
            }
        }
        if (copyable) {
            Box(
                Modifier.size(40.dp).clip(CircleShape)
                    .clickable(role = Role.Button) { onCopy(item) },
                contentAlignment = Alignment.Center,
            ) {
                AppIconView(
                    AppIcon.Copy, size = 20.dp, tint = Palette.muted,
                    label = if (item.type == "card") "Copy card number for ${item.title}" else "Copy password for ${item.title}",
                )
            }
        } else {
            Spacer(Modifier.width(40.dp))
        }
    }
}

@Composable
private fun Banner(icon: AppIcon, title: String, body: String, action: String? = null, actionEnabled: Boolean = true, onAction: () -> Unit = {}) {
    val shape = RoundedCornerShape(18.dp)
    Row(
        Modifier.padding(start = 4.dp, end = 4.dp, bottom = 8.dp).fillMaxWidth().clip(shape)
            .background(Color(0x1AFF6A1A)).border(1.dp, Color(0x61FF6A1A), shape)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AppIconView(icon, size = 22.dp, weight = 1.8f, tint = Palette.accentSoft)
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium))
            Text(body, style = Type.note)
            if (action != null) {
                Text(
                    action,
                    style = Type.note.copy(color = if (actionEnabled) Palette.accentSoft else Palette.dim, fontWeight = FontWeight.Medium),
                    modifier = Modifier.clip(RoundedCornerShape(8.dp))
                        .clickable(enabled = actionEnabled, role = Role.Button, onClick = onAction)
                        .padding(vertical = 4.dp),
                )
            }
        }
    }
}

@Composable
private fun Banners(
    vault: VaultSummary?,
    b: VaultBanners,
    syncing: Boolean,
    denying: Boolean,
    onSync: () -> Unit,
    onConflicts: () -> Unit,
    onDeny: () -> Unit,
) {
    Column {
        if (b.offline) {
            val waiting = if (b.waiting > 0) " ${b.waiting} ${if (b.waiting == 1) "change" else "changes"} waiting." else ""
            Banner(
                AppIcon.Offline, "You're offline",
                "Everything still works. New and edited items are kept safe on this phone and sync by themselves " +
                    "when you're back online.$waiting",
                if (syncing) "Trying…" else "Try again", !syncing, onSync,
            )
        }
        if (b.conflicts > 0) {
            Banner(
                AppIcon.Alert,
                if (b.conflicts == 1) "An item was changed in two places" else "${b.conflicts} items were changed in two places",
                "Choose which version to keep.", "Review", true, onConflicts,
            )
        }
        b.emergencyRequest?.let { request ->
            Banner(
                AppIcon.Alert, "Your trusted contact asked for access",
                "If you do nothing, they can open your vaults in ${request.wait_days} days.",
                "Deny", !denying, onDeny,
            )
        }
        if (vault != null && vault.newer > 0) {
            val one = vault.newer == 1
            Banner(
                AppIcon.Alert,
                if (one) "1 item needs a newer BlackBoxus" else "${vault.newer} items need a newer BlackBoxus",
                "${if (one) "It was" else "They were"} saved by a newer version on another device, and " +
                    "${if (one) "is" else "are"} kept safe as ${if (one) "it is" else "they are"}. " +
                    "Update this app to see ${if (one) "it" else "them"}.",
            )
        }
        if (b.unknownKeys) {
            Banner(
                AppIcon.ShieldAlert, "A device key you didn't add",
                "If you didn't sign in on a new device, change your master password.",
            )
        }
    }
}

@Composable
private fun InfoNote(text: String, content: @Composable () -> Unit = {}) {
    Column(
        Modifier.padding(top = 4.dp, bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp))
            .background(Palette.panel).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(text, style = Type.note.copy(color = Palette.muted))
        content()
    }
}

@Composable
private fun TrashNote(writable: Boolean, onEmpty: suspend () -> Unit) {
    var confirm by remember { mutableStateOf(false) }
    var emptying by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    InfoNote(
        "Items in the trash are deleted for good 30 days after they were moved here. Press and hold one to restore it.",
    ) {
        if (writable) {
            Text(
                when {
                    emptying -> "Emptying…"
                    confirm -> "Tap again: this can't be undone"
                    else -> "Empty the trash"
                },
                style = Type.note.copy(color = Palette.accentSoft, fontWeight = FontWeight.Medium),
                modifier = Modifier.clip(RoundedCornerShape(8.dp))
                    .clickable(enabled = !emptying, role = Role.Button) {
                        if (!confirm) {
                            confirm = true
                        } else {
                            emptying = true
                            scope.launch {
                                try {
                                    onEmpty()
                                } finally {
                                    emptying = false
                                    confirm = false
                                }
                            }
                        }
                    }
                    .padding(vertical = 4.dp),
            )
        }
    }
}

@Composable
private fun Empty(filter: String, vaultEmpty: Boolean, vault: VaultSummary?, writable: Boolean, onAdd: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(top = 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val text = when {
            filter == "trash" -> "The trash is empty."
            filter == "archive" -> "Nothing is archived."
            vaultEmpty -> "Nothing in ${vault?.name ?: "this vault"} yet."
            else -> "No matches."
        }
        if (filter != "trash" && filter != "archive" && vaultEmpty) {
            Box(
                Modifier.size(64.dp).clip(RoundedCornerShape(20.dp)).background(Palette.panel2),
                contentAlignment = Alignment.Center,
            ) { AppIconView(AppIcon.Vault, size = 30.dp, tint = Palette.accentSoft) }
        }
        Text(text, style = Type.body.copy(color = Palette.soft))
        if (filter != "trash" && filter != "archive" && vaultEmpty && writable) {
            Box(
                Modifier.heightIn(min = 48.dp).clip(CircleShape).background(Palette.accent)
                    .clickable(role = Role.Button, onClick = onAdd).padding(horizontal = 22.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text("Add your first item", style = Type.button.copy(fontSize = 15.sp, color = Palette.accentInk))
            }
        }
    }
}
