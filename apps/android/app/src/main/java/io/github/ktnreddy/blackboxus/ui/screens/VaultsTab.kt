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
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.GrantView
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Chip
import io.github.ktnreddy.blackboxus.ui.Colors
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.widthIn
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.LinkButton
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.CopyButton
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
    val unchecked: Int = 0,
    /** The names of the vaults others share, not accepted yet. */
    val offers: List<String> = emptyList(),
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
    onOffer: () -> Unit = {},
    onLock: () -> Unit,
    onConflicts: () -> Unit,
    onEmptyTrash: suspend () -> Unit,
    onRename: () -> Unit = {},
    onDeleteVault: () -> Unit = {},
    /** Restores, archives, trashes or favourites several items at once. */
    onMarkMany: suspend (List<ItemSummary>, String) -> Unit = { _, _ -> },
    /** Adds a tag to several items, or moves them to another vault. */
    onTagMany: suspend (List<ItemSummary>, String) -> Unit = { _, _ -> },
    onMoveMany: suspend (List<ItemSummary>, VaultSummary) -> Unit = { _, _ -> },
    /** Deletes several items from the trash for good. */
    onDeleteMany: suspend (List<ItemSummary>) -> Unit = {},
    /** Goes up by one to put the cursor in the search (the Search shortcut). */
    searchRequest: Int = 0,
    /** Start in A–Z order (screenshots of a long list). */
    startByName: Boolean = false,
    /** Start on this list, and with these items selected (screenshots). */
    startFilter: String = "all",
    startSelected: Set<String> = emptySet(),
    startOrganizing: Boolean = false,
    /** The time it is (screenshots, so "deleted in 2 days" stays put). */
    now: Long = System.currentTimeMillis(),
    /** The other vaults, so a search finds things in them too. */
    otherVaults: List<VaultSummary> = emptyList(),
    /** An item found in another vault was tapped. */
    onItemElsewhere: (VaultSummary, ItemSummary) -> Unit = { _, _ -> },
    /** Start with this search typed (screenshots). */
    startQuery: String = "",
    /** Other vaults' items, for screenshots: nothing is fetched. */
    previewElsewhere: List<Pair<VaultSummary, List<ItemSummary>>>? = null,
) {
    var filter by rememberSaveable { mutableStateOf(startFilter) }
    // Several items picked at once (press and hold, or Select).
    var selecting by rememberSaveable { mutableStateOf(startSelected.isNotEmpty()) }
    val selected = remember { androidx.compose.runtime.mutableStateListOf<String>().apply { addAll(startSelected) } }
    var confirm by remember { mutableStateOf<Confirm?>(null) }
    var organizing by remember { mutableStateOf(startOrganizing) }
    var working by remember { mutableStateOf(false) }
    val binScope = rememberCoroutineScope()
    fun stopSelecting() {
        selecting = false
        selected.clear()
    }
    fun open(list: String) {
        stopSelecting()
        filter = list
    }
    val inBin = filter == "trash" || filter == "archive"
    androidx.activity.compose.BackHandler(enabled = selecting || inBin) {
        if (selecting) stopSelecting() else open("all")
    }
    var query by rememberSaveable { mutableStateOf(startQuery) }
    var byName by rememberSaveable { mutableStateOf(startByName) }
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
    }
    // A filter whose chip went away (the last favourite, say) falls back to
    // All. The Archive and Trash pages stay open, even once they're empty.
    LaunchedEffect(filters.map { it.first }) {
        if (!inBin && filters.none { it.first == filter }) filter = "all"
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

    // Other vaults' items, read when a search starts, so one search finds
    // things everywhere. Read again after a sync changes the vaults.
    var elsewhere by remember(otherVaults) { mutableStateOf(previewElsewhere) }
    val searching = q.isNotEmpty() && !inBin && !selecting
    LaunchedEffect(searching, otherVaults) {
        if (!searching || elsewhere != null || otherVaults.isEmpty()) return@LaunchedEffect
        elsewhere = otherVaults.map { v -> v to (runCatching { Api.listItems(v.id) }.getOrDefault(emptyList())) }
    }
    val foundElsewhere = if (!searching) emptyList() else (elsewhere ?: emptyList()).flatMap { (v, list) ->
        list.filter {
            it.trashed_ms == null && it.archived_ms == null &&
                "${it.title} ${it.subtitle} ${it.tags.joinToString(" ")}".lowercase().contains(q)
        }.map { v to it }
    }.take(50)

    // The items picked, in the list's order.
    val picked = shown.filter { it.id in selected }
    fun act(run: suspend () -> Unit) {
        if (working) return
        working = true
        binScope.launch {
            try {
                run()
                stopSelecting()
            } finally {
                working = false
            }
        }
    }

    // The trash and the archive open like a page: they slide in from the
    // right and go back to the left, rather than the list's rows swapping
    // in place.
    val turn = remember { androidx.compose.animation.core.Animatable(1f) }
    val calm = io.github.ktnreddy.blackboxus.ui.animationsOff()
    var shownBin by remember { mutableStateOf(inBin) }
    LaunchedEffect(inBin) {
        if (inBin == shownBin) return@LaunchedEffect
        shownBin = inBin
        if (!calm) {
            turn.snapTo(0f)
            turn.animateTo(1f, androidx.compose.animation.core.tween(240, easing = androidx.compose.animation.core.FastOutSlowInEasing))
        }
    }
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxSize().graphicsLayer {
                alpha = 0.3f + 0.7f * turn.value
                translationX = (1f - turn.value) * (if (inBin) 40.dp else (-40).dp).toPx()
            },
        ) {
            when {
                selecting -> SelectBar(
                    count = selected.size,
                    all = shown.isNotEmpty() && selected.size == shown.size,
                    onClose = ::stopSelecting,
                    onAll = {
                        if (selected.size == shown.size) selected.clear()
                        else { selected.clear(); selected.addAll(shown.map { it.id }) }
                    },
                )
                inBin -> BinHeader(
                    trash = filter == "trash",
                    count = shown.size,
                    writable = writable,
                    onBack = { open("all") },
                    onSelect = { selecting = true },
                    onEmpty = { confirm = Confirm.EmptyTrash },
                )
                else -> Header(
                    vault, active.size, query, { query = it }, syncing, onVaults, onSync, onLock, searchRequest,
                    archived = archived.size, trashed = trashed.size, writable = writable,
                    onOpen = ::open, onSelect = { selecting = true },
                    onRename = onRename.takeIf { !banners.offline },
                    onDeleteVault = onDeleteVault.takeIf { !banners.offline && vault?.owner == true },
                )
            }
            if (!inBin) {
            // What's shown, as chips that scroll sideways (the iPhone's row),
            // and the order beside them.
            Row(
                Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // The chips fade out at the right edge rather than being cut.
                LazyRow(
                    Modifier.weight(1f)
                        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                        .drawWithContent {
                            drawContent()
                            val fade = 28.dp.toPx()
                            drawRect(
                                Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), startX = size.width - fade, endX = size.width),
                                blendMode = BlendMode.DstIn,
                            )
                        },
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    contentPadding = PaddingValues(end = 24.dp),
                ) {
                    items(filters, key = { it.first }) { (id, name) ->
                        Chip(name, id == filter, onClick = { filter = id }, modifier = Modifier.animateItem())
                    }
                }
                Dropdown(
                    label = "Sort",
                    shown = if (byName) "A–Z" else "Recent",
                    options = listOf("recent" to "Recent", "name" to "A–Z"),
                    on = false,
                    onPick = { byName = it == "name" },
                )
            }
            }
            // A long list in A–Z order gets letter sections and an index to
            // jump through them; favourites come first in All.
            val sections: List<Pair<String, List<ItemSummary>>>? =
                if (byName && shown.size >= 20 && filter != "trash" && filter != "archive") {
                    val favourites = if (filter == "all") shown.filter { it.favorite } else emptyList()
                    val rest = shown - favourites.toSet()
                    buildList {
                        if (favourites.isNotEmpty()) add("★" to favourites)
                        rest.groupBy { sectionLetter(it.title) }.toSortedMap(compareBy<String> { it == "#" }.thenBy { it })
                            .forEach { (letter, group) -> add(letter to group) }
                    }
                } else {
                    null
                }
            // The list and the trash or archive each keep their own place.
            val mainState = rememberLazyListState()
            val binState = rememberLazyListState()
            val listState = if (inBin) binState else mainState
            LaunchedEffect(filter) { if (inBin) binState.scrollToItem(0) }
            val scope = rememberCoroutineScope()
            // Another vault: its list fades in from the top, so the change
            // shows even when two vaults look alike.
            val appear = remember { androidx.compose.animation.core.Animatable(1f) }
            val still = io.github.ktnreddy.blackboxus.ui.animationsOff()
            var shownVault by remember { mutableStateOf(vault?.id) }
            LaunchedEffect(vault?.id) {
                if (vault?.id == shownVault) return@LaunchedEffect
                shownVault = vault?.id
                mainState.scrollToItem(0)
                if (!still) {
                    appear.snapTo(0f)
                    appear.animateTo(1f, androidx.compose.animation.core.tween(220))
                }
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
            // A new list for the trash or archive, so its rows simply appear
            // with the page instead of animating in one by one.
            key(inBin) {
            LazyColumn(
                Modifier.fillMaxSize().graphicsLayer {
                    alpha = appear.value
                    translationY = (1f - appear.value) * 12.dp.toPx()
                },
                state = listState,
                // Room below the last item, so the add button never covers its copy button.
                contentPadding = PaddingValues(start = 12.dp, end = if (sections != null) 26.dp else 12.dp, top = 4.dp, bottom = 88.dp),
            ) {
                item { Banners(vault, banners, syncing, denying, onSync, onConflicts, onDeny, onOffer) }
                if (inBin && shown.isNotEmpty() && !selecting) {
                    item {
                        InfoNote(
                            if (filter == "trash") {
                                "Deleted items wait here for 30 days, then they're gone for good on every device. Restore anything you still need."
                            } else {
                                "Kept, but out of your way: archived items aren't offered for filling, shown in search or counted in password health. Nothing is deleted."
                            },
                        )
                    }
                }
                if (inBin && shown.isNotEmpty()) {
                    // The trash, soonest gone first; the archive, newest first.
                    val groups = if (filter == "trash") {
                        val byEnd = shown.sortedBy { it.trashed_ms ?: 0 }
                        val soon = byEnd.filter { daysLeft(it, now) <= 7 }
                        listOf("Deleted soon" to soon, "Later" to (byEnd - soon.toSet())).filter { it.second.isNotEmpty() }
                    } else {
                        listOf("" to shown.sortedByDescending { it.archived_ms ?: 0 })
                    }
                    for ((heading, group) in groups) {
                        if (heading.isNotEmpty()) item(key = "head-$heading") { SectionHead(heading) }
                        items(group, key = { it.id }) { item ->
                            val trash = filter == "trash"
                            BinRow(
                                item,
                                note = if (trash) leftLabel(daysLeft(item, now)) else archivedLabel(item.archived_ms, now),
                                soon = trash && daysLeft(item, now) <= 7,
                                action = if (!writable) null else if (trash) "Restore" else "Unarchive",
                                selecting = selecting,
                                checked = item.id in selected,
                                onToggle = {
                                    selecting = true
                                    if (item.id in selected) selected.remove(item.id) else selected.add(item.id)
                                },
                                onOpen = { onItem(item) },
                                onAction = { act { onMarkMany(listOf(item), if (trash) "restore" else "unarchive") } },
                                modifier = Modifier.animateItem(),
                            )
                        }
                    }
                } else if (sections != null) {
                    for ((letter, group) in sections) {
                        stickyHeader(key = "section-$letter") { SectionHead(if (letter == "★") "Favourites" else letter) }
                        items(group, key = { it.id }) { item ->
                            ItemRow(
                                item, copyable = item.type == "login" || item.type == "card", onItem, onMore, onCopy, Modifier.animateItem(),
                                selecting = selecting, checked = item.id in selected,
                                onToggle = { if (item.id in selected) selected.remove(item.id) else selected.add(item.id) },
                            )
                        }
                    }
                } else if (shown.isNotEmpty()) {
                    items(shown, key = { it.id }) { item ->
                        ItemRow(
                            item, copyable = item.type == "login" || item.type == "card", onItem, onMore, onCopy, Modifier.animateItem(),
                            selecting = selecting, checked = item.id in selected,
                            onToggle = { if (item.id in selected) selected.remove(item.id) else selected.add(item.id) },
                        )
                    }
                } else if (!syncing && foundElsewhere.isEmpty()) {
                    item { Empty(filter, active.isEmpty(), vault, writable, onAdd) }
                }
                if (foundElsewhere.isNotEmpty()) {
                    item(key = "elsewhere") { SectionHead("In other vaults") }
                    items(foundElsewhere, key = { (v, it) -> "${v.id}/${it.id}" }) { (v, found) ->
                        // The vault's name where the username usually is.
                        val shownAs = found.copy(subtitle = if (found.subtitle.isEmpty()) v.name else "${v.name} · ${found.subtitle}")
                        ItemRow(
                            shownAs, copyable = false,
                            onItem = {
                                query = ""
                                onItemElsewhere(v, found)
                            },
                            onMore = {}, onCopy = {}, modifier = Modifier.animateItem(),
                        )
                    }
                }
            }
            }
            if (sections != null && sections.size > 1) {
                // Where each section's heading sits in the list (after the banners).
                val starts = buildList {
                    var at = 1
                    for ((_, group) in sections) {
                        add(at)
                        at += 1 + group.size
                    }
                }
                SectionIndex(
                    sections.map { it.first },
                    onPick = { n -> scope.launch { listState.scrollToItem(starts[n]) } },
                    modifier = Modifier.align(Alignment.CenterEnd).padding(end = 2.dp, bottom = 80.dp),
                )
            }
            }
        }
        if (selecting && writable) {
            SelectActions(
                list = filter,
                picked = picked,
                working = working,
                modifier = Modifier.align(Alignment.BottomCenter),
                onMark = { action -> act { onMarkMany(picked, action) } },
                onDelete = { confirm = Confirm.DeleteSelected },
                onOrganize = { organizing = true },
            )
        } else if (writable && !inBin) {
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
    if (organizing) {
        OrganizeSheet(
            title = if (picked.size == 1) picked[0].title else "${picked.size} items",
            tags = tags,
            vaults = otherVaults.filter { it.writable },
            offline = banners.offline,
            onTag = { tag -> act { onTagMany(picked, tag) } },
            onMove = { to -> act { onMoveMany(picked, to) } },
            onClose = { organizing = false },
        )
    }
    when (confirm) {
        Confirm.EmptyTrash -> ConfirmSheet(
            title = if (trashed.size == 1) "Delete 1 item for good?" else "Delete ${trashed.size} items for good?",
            text = "They're removed from every device and can't be restored. Restore anything you still need first.",
            button = if (trashed.size == 1) "Delete 1 item" else "Delete ${trashed.size} items",
            onClose = { confirm = null },
            onConfirm = { act { onEmptyTrash() } },
        )
        Confirm.DeleteSelected -> ConfirmSheet(
            title = if (picked.size == 1) "Delete ${picked[0].title} for good?" else "Delete ${picked.size} items for good?",
            text = "They're removed from every device and can't be restored.",
            button = if (picked.size == 1) "Delete for good" else "Delete ${picked.size} items",
            onClose = { confirm = null },
            onConfirm = { act { onDeleteMany(picked) } },
        )
        null -> {}
    }
}

/** What waits for a yes before anything is deleted for good. */
private enum class Confirm { EmptyTrash, DeleteSelected }

/** Whole days until a trashed item is deleted for good (30 after it was trashed). */
internal fun daysLeft(item: ItemSummary, now: Long): Int {
    val end = (item.trashed_ms ?: now) + 30L * 86_400_000L
    return ((end - now + 86_399_999L) / 86_400_000L).toInt().coerceAtLeast(0)
}

internal fun leftLabel(days: Int) = when {
    days <= 0 -> "Deleted today"
    days == 1 -> "Deleted tomorrow"
    else -> "Deleted in $days days"
}

internal fun archivedLabel(at: Long?, now: Long): String {
    if (at == null) return "Archived"
    val zone = java.time.ZoneId.systemDefault()
    val day = java.time.Instant.ofEpochMilli(at).atZone(zone).toLocalDate()
    val today = java.time.Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    return when {
        day == today -> "Archived today"
        day == today.minusDays(1) -> "Archived yesterday"
        day.year == today.year -> "Archived in " + day.month.getDisplayName(java.time.format.TextStyle.FULL, java.util.Locale.getDefault())
        else -> "Archived in " + day.month.getDisplayName(java.time.format.TextStyle.FULL, java.util.Locale.getDefault()) + " " + day.year
    }
}

/** The Trash or Archive page's top: back, its name and count, and its actions. */
@Composable
private fun BinHeader(trash: Boolean, count: Int, writable: Boolean, onBack: () -> Unit, onSelect: () -> Unit, onEmpty: () -> Unit) {
    Row(
        Modifier.statusBarsPadding().fillMaxWidth().padding(start = 12.dp, end = 20.dp, top = 24.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = "Back to all items", onClick = onBack),
            contentAlignment = Alignment.Center,
        ) { AppIconView(AppIcon.Back, size = 22.dp, tint = Palette.text, label = "Back") }
        Text(if (trash) "Trash" else "Archive", style = Type.body.copy(fontSize = 26.sp, letterSpacing = (-0.02).em))
        if (count > 0) Text("$count", style = Type.body.copy(fontSize = 16.sp, color = Palette.dim), modifier = Modifier.padding(top = 4.dp))
        Spacer(Modifier.weight(1f))
        if (writable && count > 0) {
            SmallButton("Select", onSelect, kind = ButtonKind.Ghost)
            if (trash) SmallButton("Empty", onEmpty, kind = ButtonKind.Danger)
        }
    }
}

/** The top while picking items: how many, stop, and all or none. */
@Composable
private fun SelectBar(count: Int, all: Boolean, onClose: () -> Unit, onAll: () -> Unit) {
    Row(
        Modifier.statusBarsPadding().fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 24.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = "Stop selecting", onClick = onClose),
            contentAlignment = Alignment.Center,
        ) { AppIconView(AppIcon.X, size = 22.dp, tint = Palette.text, label = "Stop selecting") }
        Text(
            if (count == 0) "Select items" else "$count selected",
            style = Type.body.copy(fontSize = 22.sp, letterSpacing = (-0.01).em), modifier = Modifier.weight(1f),
        )
        LinkButton(if (all) "Select none" else "Select all", onAll)
    }
}

/** The buttons for the picked items, in the app's own button style. */
@Composable
private fun SelectActions(
    list: String,
    picked: List<ItemSummary>,
    working: Boolean,
    onMark: (String) -> Unit,
    onDelete: () -> Unit,
    onOrganize: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val n = picked.size
    val none = n == 0 || working
    Row(
        modifier.fillMaxWidth().background(Palette.bg).border(1.dp, Palette.hair)
            .padding(horizontal = 16.dp, vertical = 12.dp).navigationBarsPadding(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        val grow = Modifier.weight(1f)
        when (list) {
            "trash" -> {
                SmallButton(if (n > 0) "Restore $n" else "Restore", { onMark("restore") }, grow, enabled = !none)
                SmallButton("Delete for good", onDelete, grow, kind = ButtonKind.Danger, enabled = !none)
            }
            "archive" -> {
                SmallButton(if (n > 0) "Unarchive $n" else "Unarchive", { onMark("unarchive") }, grow, enabled = !none)
                SmallButton("Move to trash", { onMark("trash") }, grow, kind = ButtonKind.Ghost, enabled = !none)
            }
            else -> {
                val allFavourite = n > 0 && picked.all { it.favorite }
                SmallButton(
                    if (allFavourite) "Unfavourite" else "Favourite",
                    { onMark(if (allFavourite) "unfavorite" else "favorite") }, grow, kind = ButtonKind.Ghost, enabled = !none,
                )
                SmallButton("Archive", { onMark("archive") }, grow, kind = ButtonKind.Ghost, enabled = !none)
                SmallButton("Trash", { onMark("trash") }, grow, kind = ButtonKind.Danger, enabled = !none)
                RoundButton(AppIcon.More, "Tag or move", size = 44, enabled = !none, onClick = onOrganize)
            }
        }
    }
}

/** A trashed or archived item: when it goes (or went), and one tap to bring it back. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun BinRow(
    item: ItemSummary,
    note: String,
    soon: Boolean,
    action: String?,
    selecting: Boolean,
    checked: Boolean,
    onToggle: () -> Unit,
    onOpen: () -> Unit,
    onAction: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val haptics = LocalHapticFeedback.current
    Row(
        modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(16.dp))
            .background(if (checked) Colors.warnFill else Color.Transparent)
            .combinedClickable(
                onClick = { if (selecting) onToggle() else onOpen() },
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    onToggle()
                },
                onLongClickLabel = "Select",
            )
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (selecting) CheckMark(checked)
        LetterBadge(item.title, icon = typeIcon(item.type), logo = item.logo)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(item.title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(note, style = Type.small.copy(fontSize = 14.sp, color = if (soon) Palette.accentSoft else Palette.muted), maxLines = 1)
        }
        if (action != null && !selecting) SmallButton(action, onAction, kind = ButtonKind.Ghost)
    }
}

/** The round check box of a picked item. */
@Composable
private fun CheckMark(checked: Boolean) {
    Box(
        Modifier.size(24.dp).clip(RoundedCornerShape(8.dp))
            .background(if (checked) Palette.accent else Color.Transparent)
            .border(2.dp, if (checked) Palette.accent else Palette.line, RoundedCornerShape(8.dp)),
        contentAlignment = Alignment.Center,
    ) {
        if (checked) AppIconView(AppIcon.Check, size = 16.dp, weight = 2.6f, tint = Palette.accentInk, label = "Selected")
    }
}

/** Asks before something can't be undone. */
@Composable
private fun ConfirmSheet(title: String, text: String, button: String, onClose: () -> Unit, onConfirm: () -> Unit) {
    io.github.ktnreddy.blackboxus.ui.Sheet(onClose, gap = 12.dp) {
        Text(title, style = Type.body.copy(fontSize = 21.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(horizontal = 12.dp))
        Text(text, style = Type.note.copy(color = Palette.muted), modifier = Modifier.padding(start = 12.dp, end = 12.dp, bottom = 8.dp))
        BigButton(button, { close { onConfirm() } }, kind = ButtonKind.Danger)
        BigButton("Cancel", { close {} }, kind = ButtonKind.Ghost)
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
    searchRequest: Int,
    archived: Int = 0,
    trashed: Int = 0,
    writable: Boolean = false,
    onOpen: (String) -> Unit = {},
    onSelect: () -> Unit = {},
    onRename: (() -> Unit)? = null,
    onDeleteVault: (() -> Unit)? = null,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(searchRequest) { if (searchRequest > 0) runCatching { focus.requestFocus() } }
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
            // Turns only while syncing: an animation that never stops keeps
            // the screen redrawing (and the battery busy) for nothing.
            val angle = if (syncing) {
                val spin = rememberInfiniteTransition(label = "sync")
                spin.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart), label = "angle").value
            } else {
                0f
            }
            RoundTool(
                AppIcon.Refresh, if (syncing) "Syncing" else "Sync now", onSync, enabled = !syncing,
                tint = if (syncing) Palette.accent else Palette.soft,
                modifier = Modifier.padding(end = 8.dp),
                iconModifier = if (syncing) Modifier.rotate(angle) else Modifier,
            )
            RoundTool(AppIcon.Lock, "Lock now", onLock, modifier = Modifier.padding(end = 8.dp))
            // Archive, Trash and picking several items, out of the way.
            var more by remember { mutableStateOf(false) }
            Box {
                RoundTool(AppIcon.More, "More", { more = true })
                DropdownMenu(
                    expanded = more,
                    onDismissRequest = { more = false },
                    containerColor = Palette.panel2,
                    shape = RoundedCornerShape(16.dp),
                ) {
                    @Composable
                    fun entry(icon: AppIcon, text: String, count: Int?, onClick: () -> Unit) = DropdownMenuItem(
                        text = {
                            Row(Modifier.widthIn(min = 170.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text(text, style = Type.body, modifier = Modifier.weight(1f))
                                if (count != null) Text("$count", style = Type.body.copy(color = Palette.dim))
                            }
                        },
                        leadingIcon = { AppIconView(icon, size = 20.dp, tint = Palette.soft) },
                        onClick = {
                            more = false
                            onClick()
                        },
                    )
                    if (writable) entry(AppIcon.Check, "Select items", null, onSelect)
                    entry(AppIcon.Archive, "Archive", archived) { onOpen("archive") }
                    entry(AppIcon.Trash, "Trash", trashed) { onOpen("trash") }
                    if (writable && onRename != null) entry(AppIcon.Edit, "Rename vault", null, onRename)
                    if (onDeleteVault != null) entry(AppIcon.Trash, "Delete vault", null, onDeleteVault)
                }
            }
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
                    cursorBrush = SolidColor(Palette.accent), modifier = Modifier.fillMaxWidth().focusRequester(focus),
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
internal fun Dropdown(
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
    modifier: Modifier = Modifier,
    selecting: Boolean = false,
    checked: Boolean = false,
    onToggle: () -> Unit = {},
) {
    val haptics = LocalHapticFeedback.current
    Row(
        modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(16.dp))
            .background(if (checked) Colors.warnFill else Color.Transparent)
            .combinedClickable(
                onClick = { if (selecting) onToggle() else onItem(item) },
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    if (selecting) onToggle() else onMore(item)
                },
                onLongClickLabel = if (selecting) "Select" else "More actions",
            )
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (selecting) CheckMark(checked)
        LetterBadge(item.title, icon = typeIcon(item.type), logo = item.logo)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (item.favorite) {
                    AppIconView(AppIcon.StarFill, size = 14.dp, tint = Palette.accent, label = "Favourite", modifier = Modifier.padding(end = 6.dp))
                }
                Text(item.title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // A one-time code is a small clock, as on iPhone: words got cut off.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                if (item.has_code) AppIconView(AppIcon.Clock, size = 13.dp, tint = Palette.muted, label = "Has a one-time code")
                Text(item.subtitle, style = Type.small.copy(fontSize = 14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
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
        if (selecting) {
            Spacer(Modifier.width(4.dp))
        } else if (copyable) {
            CopyButton(
                if (item.type == "card") "Copy card number for ${item.title}" else "Copy password for ${item.title}",
                { onCopy(item) }, size = 40, plain = true,
            )
        } else {
            Spacer(Modifier.width(40.dp))
        }
    }
}

/** The letter an item is listed under in A–Z order: "#" for anything else. */
internal fun sectionLetter(title: String): String {
    val first = title.trim().firstOrNull() ?: return "#"
    // Accented letters go with their plain letter (É under E).
    val plain = java.text.Normalizer.normalize(first.toString(), java.text.Normalizer.Form.NFD).first().uppercaseChar()
    return if (plain in 'A'..'Z') plain.toString() else "#"
}

/** A letter section's heading, staying at the top while its items scroll. */
@Composable
private fun SectionHead(text: String) {
    Text(
        text,
        style = Type.small.copy(fontWeight = FontWeight.SemiBold, color = Palette.accentSoft),
        modifier = Modifier.fillMaxWidth().background(Palette.bg).padding(start = 12.dp, top = 10.dp, bottom = 4.dp),
    )
}

/** The letters down the right edge: tap or drag to jump to a section. */
@Composable
private fun SectionIndex(letters: List<String>, onPick: (Int) -> Unit, modifier: Modifier = Modifier) {
    val haptics = LocalHapticFeedback.current
    var last by remember { mutableStateOf(-1) }
    var height by remember { mutableStateOf(1) }
    fun at(y: Float) {
        val n = ((y / height) * letters.size).toInt().coerceIn(0, letters.lastIndex)
        if (n != last) {
            last = n
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            onPick(n)
        }
    }
    Column(
        modifier.width(22.dp)
            .onSizeChanged { height = it.height.coerceAtLeast(1) }
            .pointerInput(letters) {
                detectTapGestures { at(it.y); last = -1 }
            }
            .pointerInput(letters) {
                detectVerticalDragGestures(onDragEnd = { last = -1 }) { change, _ -> at(change.position.y) }
            }
            .semantics { contentDescription = "Section index" },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        for (l in letters) {
            Text(l, style = Type.small.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold, color = Palette.accentSoft), modifier = Modifier.padding(vertical = 1.dp))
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
    onOffer: () -> Unit,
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
        if (b.offers.isNotEmpty()) {
            Banner(
                AppIcon.Users,
                if (b.offers.size == 1) "Someone wants to share a vault with you" else "${b.offers.size} vaults are shared with you",
                if (b.offers.size == 1) "It's called “${b.offers[0]}”. It isn't added until you accept." else "They aren't added until you accept.",
                "Take a look", true, onOffer,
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
        if (b.unchecked > 0) {
            Banner(
                AppIcon.ShieldAlert,
                if (b.unchecked == 1) "A vault couldn't be checked" else "${b.unchecked} vaults couldn't be checked",
                "${if (b.unchecked == 1) "It's" else "They're"} missing or out of date here. Your other vaults are up to date.",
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
private fun Empty(filter: String, vaultEmpty: Boolean, vault: VaultSummary?, writable: Boolean, onAdd: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(top = if (filter == "trash" || filter == "archive") 120.dp else 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val text = when {
            filter == "trash" -> "The trash is empty"
            filter == "archive" -> "Nothing is archived"
            vaultEmpty -> "Nothing in ${vault?.name ?: "this vault"} yet."
            else -> "No matches."
        }
        val bin = filter == "trash" || filter == "archive"
        if (bin || vaultEmpty) {
            Box(
                Modifier.size(64.dp).clip(RoundedCornerShape(20.dp)).background(Palette.panel2),
                contentAlignment = Alignment.Center,
            ) {
                AppIconView(
                    when (filter) {
                        "trash" -> AppIcon.Trash
                        "archive" -> AppIcon.Archive
                        else -> AppIcon.Vault
                    },
                    size = 30.dp, tint = if (bin) Palette.muted else Palette.accentSoft,
                )
            }
        }
        Text(text, style = Type.body.copy(fontSize = if (bin) 19.sp else 16.sp, color = if (bin) Palette.text else Palette.soft))
        if (bin) {
            Text(
                if (filter == "trash") "Items you delete wait here for 30 days, so you can change your mind."
                else "Archive items you want to keep but don't use, like old accounts. They stay out of your way.",
                style = Type.note.copy(color = Palette.muted, textAlign = androidx.compose.ui.text.style.TextAlign.Center),
                modifier = Modifier.padding(horizontal = 40.dp),
            )
        }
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
