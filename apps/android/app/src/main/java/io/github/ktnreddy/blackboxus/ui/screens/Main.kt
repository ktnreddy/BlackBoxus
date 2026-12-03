package io.github.ktnreddy.blackboxus.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.CoreEvent
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.GrantView
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.Synced
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.SheetAction
import io.github.ktnreddy.blackboxus.ui.Toast
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.launch

private enum class Tab(val label: String, val icon: AppIcon) {
    Vaults("Vaults", AppIcon.Vault),
    Generator("Generator", AppIcon.Wand),
    Security("Security", AppIcon.Shield),
    Settings("Settings", AppIcon.Settings),
}

/** A page over the tabs. */
private sealed interface Page {
    data class Item(val id: String) : Page
    data class Edit(val item: ItemView?, val type: String) : Page
    data object Share : Page
    data class Name(val rename: Boolean) : Page
    data object Conflicts : Page
    data class Link(val id: String) : Page
}

private sealed interface SheetKind {
    data object Vaults : SheetKind
    data class Item(val item: ItemSummary) : SheetKind
}

private val MARKED = mapOf(
    "favorite" to "Added to favourites",
    "unfavorite" to "Removed from favourites",
    "trash" to "Moved to the trash. It's deleted for good after 30 days",
    "restore" to "Restored",
    "archive" to "Archived. It's kept, but not listed or offered for autofill",
    "unarchive" to "Back in the vault",
)

/**
 * `Main.svelte`: the unlocked app. Four tabs, pages over them, sheets for
 * switching vaults and an item's actions, and a toast for what happened.
 */
@Composable
fun Main(
    status: AppStatus,
    onChange: (AppStatus, String?) -> Unit,
    events: Flow<CoreEvent> = emptyFlow(),
    /** Starting data, for previews and tests: no sync is run. */
    preview: Synced? = null,
    previewItems: List<ItemSummary> = emptyList(),
) {
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableStateOf(Tab.Vaults) }
    val pages = remember { mutableStateListOf<Page>() }
    var sheet by remember { mutableStateOf<SheetKind?>(null) }

    var vaults by remember { mutableStateOf(preview?.vaults ?: emptyList()) }
    var vaultId by rememberSaveable { mutableStateOf(preview?.vaults?.firstOrNull()?.id) }
    var items by remember { mutableStateOf(previewItems) }
    var syncing by remember { mutableStateOf(preview == null) }
    var offline by remember { mutableStateOf(preview?.offline ?: false) }
    var unknownKeys by remember { mutableStateOf(preview?.unknown_keys ?: false) }
    var emergencyRequest by remember { mutableStateOf<GrantView?>(preview?.emergency_request) }
    var waiting by remember { mutableIntStateOf(preview?.waiting ?: 0) }
    var conflicts by remember { mutableIntStateOf(preview?.conflicts ?: 0) }
    var syncedAt by remember { mutableLongStateOf(0L) }
    var autoLockMinutes by remember { mutableIntStateOf(10) }
    var toast by remember { mutableStateOf("") }
    var toastJob by remember { mutableStateOf<Job?>(null) }
    var denying by remember { mutableStateOf(false) }
    /** The Emergency Kit on screen (Settings › Emergency Kit, or a new recovery key). */
    var kitShown by remember { mutableStateOf<io.github.ktnreddy.blackboxus.core.KitView?>(null) }
    var lastTouch by remember { mutableLongStateOf(System.currentTimeMillis()) }

    val vault = vaults.firstOrNull { it.id == vaultId }
    val writable = vault?.writable == true

    fun notify(text: String, ms: Long = 3500) {
        toast = text
        toastJob?.cancel()
        toastJob = scope.launch {
            delay(ms)
            toast = ""
        }
    }

    fun show(page: Page) = pages.add(page)
    fun back() {
        when {
            sheet != null -> sheet = null
            pages.isNotEmpty() -> pages.removeAt(pages.lastIndex)
        }
    }
    BackHandler(enabled = pages.isNotEmpty()) { back() }

    suspend fun refreshItems() {
        val id = vaultId ?: run { items = emptyList(); return }
        try {
            items = Api.listItems(id)
        } catch (e: Exception) {
            notify(errorMessage(e))
        }
    }

    fun listed(all: List<ItemSummary>) = all.count { it.trashed_ms == null && it.archived_ms == null }

    suspend fun refreshPending() {
        runCatching { Api.pendingChanges() }.onSuccess {
            waiting = it.waiting
            conflicts = it.conflicts.size
        }
    }

    suspend fun changed() {
        refreshItems()
        vaults = vaults.map { if (it.id == vaultId) it.copy(items = listed(items)) else it }
        if (offline) refreshPending()
    }

    suspend fun lockNow(why: String? = null) {
        runCatching { Api.lock() }.onSuccess { onChange(it, why) }
    }

    suspend fun sync() {
        syncing = true
        try {
            val synced = Api.sync()
            vaults = synced.vaults
            offline = synced.offline
            unknownKeys = synced.unknown_keys
            emergencyRequest = synced.emergency_request
            waiting = synced.waiting
            conflicts = synced.conflicts
            if (vaults.none { it.id == vaultId }) vaultId = vaults.firstOrNull()?.id
            syncedAt = System.currentTimeMillis()
            refreshItems()
            // Items in the trash for 30 days are deleted for good.
            runCatching { Api.purgeOldTrash() }.onSuccess { if (it > 0) refreshItems() }
        } catch (e: CoreException) {
            if (e.code == "signed_out") {
                lockNow(
                    if (offline) "You're back online. Unlock with your master password to sync."
                    else "Your session ended. Unlock with your master password.",
                )
            } else {
                notify(e.message)
            }
        } catch (e: Exception) {
            notify(errorMessage(e))
        } finally {
            syncing = false
        }
    }

    if (preview == null) {
        LaunchedEffect(Unit) {
            if (status.deletion_cancelled) {
                notify("Signing in cancelled your account's deletion. Your account and vaults stay.", 12_000)
            }
            runCatching { Api.settings() }.onSuccess { autoLockMinutes = it.auto_lock_minutes }
            // Show this phone's copy straight away; the sync then brings it
            // up to date.
            runCatching { Api.localVaults() }.onSuccess { local ->
                if (vaults.isEmpty() && local.vaults.isNotEmpty()) {
                    vaults = local.vaults
                    waiting = local.waiting
                    conflicts = local.conflicts
                    if (vaults.none { it.id == vaultId }) vaultId = vaults.firstOrNull()?.id
                    refreshItems()
                }
            }
            sync()
        }
        // Sync shortly after the server says something changed; lock when
        // the Rust side locked because the app was left.
        LaunchedEffect(events) {
            var pending: Job? = null
            events.collect { event ->
                when (event.name) {
                    "server-hint" -> {
                        pending?.cancel()
                        pending = launch {
                            delay(1500)
                            while (syncing || pages.lastOrNull() is Page.Edit) delay(1500)
                            sync()
                        }
                    }
                    "locked-away" -> runCatching { Api.status() }
                        .onSuccess { onChange(it, "Locked because you left the app.") }
                    "app-back" -> {
                        lastTouch = System.currentTimeMillis()
                        if (!syncing) sync()
                    }
                }
            }
        }
        // While offline, try again every 30 seconds.
        LaunchedEffect(offline) {
            while (offline) {
                delay(30_000)
                if (!syncing) sync()
            }
        }
        // Lock after the chosen time without a touch; "straight away" (0)
        // means a minute without one.
        LaunchedEffect(autoLockMinutes) {
            val idleMs = maxOf(1, autoLockMinutes) * 60_000L
            while (true) {
                delay(15_000)
                if (System.currentTimeMillis() - lastTouch > idleMs) lockNow()
            }
        }
    }

    suspend fun copyKind(item: ItemSummary, kind: String) {
        val id = vault?.id ?: return
        try {
            val full = Api.getItem(id, item.id)
            val index = full.fields.indexOfFirst { it.kind == kind }
            if (index < 0) {
                notify(if (kind == "password") "This login has no password." else "Nothing to copy.")
            } else {
                Api.copyField(id, item.id, index)
                notify(
                    when (kind) {
                        "username" -> "Username copied"
                        "card_number" -> "Card number copied · clears in 30 s"
                        else -> "Password copied · clears in 30 s"
                    },
                )
            }
        } catch (e: Exception) {
            notify(errorMessage(e))
        }
    }

    fun editType(type: String) = if (type == "note" || type == "card") type else "login"

    suspend fun saved(id: String, target: String, wasNew: Boolean) {
        vaultId = target
        refreshItems()
        vaults = vaults.map { if (it.id == vaultId) it.copy(items = listed(items)) else it }
        back()
        if (offline) {
            refreshPending()
            notify("Saved on this phone. It syncs when you're back online.")
        } else {
            syncedAt = System.currentTimeMillis()
            notify("Saved and synced.")
        }
        if (wasNew) show(Page.Item(id))
    }

    Box(
        Modifier.fillMaxSize().background(Palette.bg).pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                    lastTouch = System.currentTimeMillis()
                }
            }
        },
    ) {
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f)) {
                when (tab) {
                    Tab.Vaults -> VaultsTab(
                        vault = vault,
                        items = items,
                        banners = VaultBanners(offline, waiting, conflicts, emergencyRequest, unknownKeys),
                        syncing = syncing,
                        denying = denying,
                        writable = writable,
                        onVaults = { sheet = SheetKind.Vaults },
                        onItem = { show(Page.Item(it.id)) },
                        onMore = { sheet = SheetKind.Item(it) },
                        onCopy = { scope.launch { copyKind(it, if (it.type == "card") "card_number" else "password") } },
                        onAdd = { show(Page.Edit(null, "login")) },
                        onSync = { scope.launch { sync() } },
                        onDeny = {
                            val request = emergencyRequest ?: return@VaultsTab
                            denying = true
                            scope.launch {
                                try {
                                    Api.denyEmergency(request.sharing_id)
                                    emergencyRequest = null
                                    notify("Request denied.")
                                } catch (e: Exception) {
                                    notify(errorMessage(e))
                                } finally {
                                    denying = false
                                }
                            }
                        },
                        onLock = { scope.launch { lockNow() } },
                        onConflicts = { show(Page.Conflicts) },
                        onEmptyTrash = {
                            val id = vault?.id
                            if (id != null) {
                                try {
                                    val n = Api.emptyTrash(id)
                                    changed()
                                    notify(if (n == 1) "1 item deleted for good" else "$n items deleted for good")
                                } catch (e: Exception) {
                                    notify(errorMessage(e))
                                }
                            }
                        },
                    )
                    Tab.Generator -> GeneratorTab(onNotice = { notify(it) })
                    Tab.Security -> SecurityTab(vaults, onOpen = { v, id ->
                        // Fixing a password means editing it: open the login's edit page.
                        vaultId = v
                        scope.launch {
                            refreshItems()
                            try {
                                val full = Api.getItem(v, id)
                                show(Page.Edit(full, editType(full.type)))
                            } catch (e: Exception) {
                                notify(errorMessage(e))
                            }
                        }
                    })
                    Tab.Settings -> SettingsTab(
                        status = status,
                        autoLockMinutes = autoLockMinutes,
                        onAutoLock = { autoLockMinutes = it },
                        onChange = onChange,
                        onKit = { kitShown = it },
                        onNotice = { notify(it) },
                        vaults = vaults,
                        offline = offline,
                        syncedAt = syncedAt,
                        syncing = syncing,
                        onSync = { scope.launch { sync() } },
                    )
                }
            }
            NavBar(tab) { tab = it }
        }

        when (val page = pages.lastOrNull()) {
            null -> Unit
            is Page.Item -> if (vault != null) {
                val summary = items.firstOrNull { it.id == page.id }
                ItemPage(
                    vault = vault.id,
                    vaultName = vault.name,
                    itemId = page.id,
                    subtitle = summary?.subtitle ?: "",
                    writable = writable,
                    onBack = ::back,
                    onEdit = { show(Page.Edit(it, editType(it.type))) },
                    onMore = { if (summary != null) sheet = SheetKind.Item(summary) },
                    onNotice = { notify(it) },
                )
            }
            is Page.Edit -> if (vault != null) {
                androidx.compose.runtime.key(page) {
                    EditItem(
                        vault = vault,
                        vaults = vaults,
                        existing = page.item,
                        type = page.type,
                        onClose = ::back,
                        onSaved = { id, target -> scope.launch { saved(id, target, page.item == null) } },
                    )
                }
            }
            Page.Share -> if (vault != null) {
                SharePage(vault, ::back, onNotice = { notify(it) }, onChanged = { scope.launch { sync() } })
            }
            is Page.Name -> NameVault(page.rename, vault, ::back) { list, id ->
                vaults = list
                if (id != null) vaultId = id
                scope.launch { refreshItems() }
                back()
            }
            Page.Conflicts -> ConflictPage(::back, onResolved = { left ->
                conflicts = left
                scope.launch { refreshItems() }
                if (left == 0) back()
            }, onNotice = { notify(it) })
            is Page.Link -> if (vault != null) ShareLinkPage(vault.id, page.id, ::back, onNotice = { notify(it) })
        }

        when (val s = sheet) {
            SheetKind.Vaults -> VaultSheet(
                vaults, vaultId, offline, vault,
                onChoose = { id ->
                    vaultId = id
                    sheet = null
                    scope.launch { refreshItems() }
                },
                onNew = {
                    sheet = null
                    show(Page.Name(rename = false))
                },
                onShare = {
                    sheet = null
                    show(Page.Share)
                },
                onClose = { sheet = null },
            )
            is SheetKind.Item -> ItemSheet(
                s.item, writable, offline,
                onCopy = { kind ->
                    sheet = null
                    scope.launch { copyKind(s.item, kind) }
                },
                onMark = { action ->
                    val id = vault?.id ?: return@ItemSheet
                    sheet = null
                    scope.launch {
                        try {
                            Api.markItem(id, s.item.id, action)
                            // Leaving the list: close the item's page too, if it's open.
                            if ((action == "trash" || action == "archive") && pages.lastOrNull() == Page.Item(s.item.id)) back()
                            changed()
                            notify(MARKED[action] ?: "Done")
                        } catch (e: Exception) {
                            notify(errorMessage(e))
                        }
                    }
                },
                onDelete = {
                    val id = vault?.id ?: return@ItemSheet
                    sheet = null
                    scope.launch {
                        try {
                            Api.deleteItem(id, s.item.id)
                            if (pages.lastOrNull() == Page.Item(s.item.id)) back()
                            changed()
                            notify(if (offline) "Deleted on this phone. It syncs when you're back online." else "Deleted.")
                        } catch (e: Exception) {
                            notify(errorMessage(e))
                        }
                    }
                },
                onEdit = {
                    val id = vault?.id ?: return@ItemSheet
                    sheet = null
                    scope.launch {
                        try {
                            val full = Api.getItem(id, s.item.id)
                            show(Page.Edit(full, editType(full.type)))
                        } catch (e: Exception) {
                            notify(errorMessage(e))
                        }
                    }
                },
                onLink = {
                    sheet = null
                    show(Page.Link(s.item.id))
                },
                onClose = { sheet = null },
            )
            null -> Unit
        }

        kitShown?.let { k ->
            BackHandler { kitShown = null }
            Box(Modifier.fillMaxSize().background(Palette.bg)) { // A new recovery key must be written down; the kit alone is just shown.
                Kit(k, again = k.recovery_key == null, step = null, onDone = { kitShown = null }) }
        }

        Toast(toast, low = pages.isNotEmpty(), modifier = Modifier.align(Alignment.BottomCenter))
    }
}

@Composable
private fun NavBar(tab: Tab, onTab: (Tab) -> Unit) {
    Column(Modifier.fillMaxWidth().background(Palette.bg)) {
        HorizontalDivider(thickness = 1.dp, color = Palette.hair)
        Row(
            Modifier.fillMaxWidth().navigationBarsPadding().height(80.dp).padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 18.dp),
        ) {
            for (t in Tab.entries) {
                val on = t == tab
                Column(
                    Modifier.weight(1f).clip(RoundedCornerShape(16.dp))
                        .clickable(role = Role.Tab, onClickLabel = t.label) { onTab(t) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box(
                        Modifier.width(56.dp).height(30.dp).clip(RoundedCornerShape(15.dp))
                            .background(if (on) Color(0x24FF6A1A) else Color.Transparent),
                        contentAlignment = Alignment.Center,
                    ) {
                        AppIconView(t.icon, size = 20.dp, tint = if (on) Palette.accent else Palette.muted)
                    }
                    Text(
                        t.label,
                        style = Type.small.copy(fontSize = 12.sp, fontWeight = FontWeight.Medium, color = if (on) Palette.accent else Palette.muted),
                    )
                }
            }
        }
    }
}

@Composable
private fun VaultSheet(
    vaults: List<VaultSummary>,
    current: String?,
    offline: Boolean,
    vault: VaultSummary?,
    onChoose: (String) -> Unit,
    onNew: () -> Unit,
    onShare: () -> Unit,
    onClose: () -> Unit,
) {
    Sheet(onClose) {
        Text("Your vaults", style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 8.dp))
        for (v in vaults) {
            val on = v.id == current
            Row(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(16.dp))
                    .background(if (on) Color(0x14FF6A1A) else Color.Transparent)
                    .clickable(role = Role.Button) { onChoose(v.id) }
                    .padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                LetterBadge(v.name)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(v.name, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val who = if (v.owner) (if (v.shared) "shared" else "only you") else "shared with you"
                    Text(
                        "${v.items} ${if (v.items == 1) "item" else "items"} · $who${if (v.writable) "" else " · view only"}",
                        style = Type.small,
                    )
                }
                if (on) AppIconView(AppIcon.Check, size = 22.dp, weight = 2.2f, tint = Palette.accent, label = "Current vault")
            }
        }
        Row(Modifier.padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlineButton("New vault", enabled = !offline, onClick = onNew, modifier = Modifier.weight(1f))
            OutlineButton(vault?.let { "Share ${it.name}" } ?: "Share", enabled = vault != null && !offline, onClick = onShare, modifier = Modifier.weight(1f))
        }
    }
}

@Composable
private fun OutlineButton(text: String, enabled: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier.heightIn(min = 52.dp).clip(CircleShape)
            .border(1.dp, Palette.line, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text, style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = if (enabled) Palette.text else Palette.dim),
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ItemSheet(
    item: ItemSummary,
    writable: Boolean,
    offline: Boolean,
    onCopy: (String) -> Unit,
    onMark: (String) -> Unit,
    onDelete: () -> Unit,
    onEdit: () -> Unit,
    onLink: () -> Unit,
    onClose: () -> Unit,
) {
    var confirmRemove by remember { mutableStateOf(false) }
    Sheet(onClose, gap = 4.dp) {
        Row(
            Modifier.padding(start = 8.dp, end = 8.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            LetterBadge(item.title, size = 48.dp, icon = if (item.type == "login") null else typeIcon(item.type) ?: if (item.type == "card") AppIcon.Card else null, radius = 13.dp, logo = item.logo)
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(item.title, style = Type.rowMain.copy(fontSize = 18.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(item.subtitle, style = Type.small.copy(fontSize = 14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (item.type == "login") {
            SheetAction("Copy password", AppIcon.Copy, { onCopy("password") }, accent = true)
            SheetAction("Copy username", AppIcon.Copy, { onCopy("username") })
        } else if (item.type == "card") {
            SheetAction("Copy card number", AppIcon.Copy, { onCopy("card_number") }, accent = true)
        }
        if (writable && item.trashed_ms != null) {
            SheetAction("Restore", AppIcon.Restore, { onMark("restore") }, accent = true)
            SheetAction(
                if (confirmRemove) "Tap again: this can't be undone" else "Delete for good", AppIcon.Trash,
                { if (confirmRemove) onDelete() else confirmRemove = true }, danger = true,
            )
        } else if (writable) {
            SheetAction(
                if (item.favorite) "Remove from favourites" else "Add to favourites", AppIcon.Star,
                { onMark(if (item.favorite) "unfavorite" else "favorite") }, accent = item.favorite,
            )
            SheetAction("Edit", AppIcon.Edit, onEdit)
            SheetAction("Share by link", AppIcon.Link, onLink, enabled = !offline, note = if (offline) "Needs a connection" else null)
            SheetAction(
                if (item.archived_ms != null) "Take out of the archive" else "Archive", AppIcon.Archive,
                { onMark(if (item.archived_ms != null) "unarchive" else "archive") },
            )
            SheetAction("Move to trash", AppIcon.Trash, { onMark("trash") }, danger = true)
        }
    }
}

