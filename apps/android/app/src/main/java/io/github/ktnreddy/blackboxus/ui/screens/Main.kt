package io.github.ktnreddy.blackboxus.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.statusBarsPadding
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
import androidx.compose.runtime.collectAsState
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
import io.github.ktnreddy.blackboxus.core.VaultOffer
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.widgets.WidgetKind
import io.github.ktnreddy.blackboxus.widgets.WidgetStore
import io.github.ktnreddy.blackboxus.widgets.Widgets
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.SheetAction
import io.github.ktnreddy.blackboxus.ui.Toast
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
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
    data class Edit(val item: ItemView?, val type: String, /** For a new item. */ val password: String? = null) : Page
    data object Share : Page
    data class Name(val rename: Boolean) : Page
    data object DeleteVault : Page
    data object Conflicts : Page
    data class Link(val id: String) : Page
}

private sealed interface SheetKind {
    data object Vaults : SheetKind
    data class Item(val item: ItemSummary) : SheetKind
    data class Move(val item: ItemSummary) : SheetKind
    data class Offer(val offer: VaultOffer) : SheetKind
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
    val context = androidx.compose.ui.platform.LocalContext.current
    var tab by rememberSaveable { mutableStateOf(Tab.Vaults) }
    // A shortcut from the app's icon, now that the vaults are open.
    var searchRequest by remember { mutableIntStateOf(0) }
    val quick by io.github.ktnreddy.blackboxus.ui.QuickActions.pending.collectAsState()
    LaunchedEffect(quick) {
        when (quick) {
            io.github.ktnreddy.blackboxus.ui.QuickActions.GENERATE -> tab = Tab.Generator
            io.github.ktnreddy.blackboxus.ui.QuickActions.SEARCH -> {
                tab = Tab.Vaults
                searchRequest++
            }
            else -> return@LaunchedEffect
        }
        io.github.ktnreddy.blackboxus.ui.QuickActions.pending.value = null
    }
    val pages = remember { mutableStateListOf<Page>() }
    var sheet by remember { mutableStateOf<SheetKind?>(null) }

    var vaults by remember { mutableStateOf(preview?.vaults ?: emptyList()) }
    var vaultId by rememberSaveable { mutableStateOf(preview?.vaults?.firstOrNull()?.id) }
    var items by remember { mutableStateOf(previewItems) }
    var syncing by remember { mutableStateOf(preview == null) }
    /** Sign-ins from new devices not yet looked at. */
    var signIns by remember { mutableStateOf<List<io.github.ktnreddy.blackboxus.core.SignInNotice>>(emptyList()) }
    var offline by remember { mutableStateOf(preview?.offline ?: false) }
    var unknownKeys by remember { mutableStateOf(preview?.unknown_keys ?: false) }
    var unchecked by remember { mutableStateOf(preview?.unchecked ?: 0) }
    var offers by remember { mutableStateOf(preview?.offers ?: emptyList()) }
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
        if (text.isBlank()) return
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

    /** Each item's star as last saved, while a change to it waits. */
    val starSaved = remember { mutableMapOf<String, Boolean>() }
    val starJobs = remember { mutableMapOf<String, Job>() }
    val starLock = remember { Mutex() }

    suspend fun refreshItems() {
        val id = vaultId ?: run { items = emptyList(); return }
        try {
            val fresh = Api.listItems(id)
            // A star tapped but not saved yet stays as tapped.
            val shown = items.associateBy { it.id }
            items = if (starJobs.isEmpty()) fresh else fresh.map { f ->
                if (f.id in starJobs) shown[f.id]?.let { f.copy(favorite = it.favorite) } ?: f else f
            }
        } catch (e: Exception) {
            notify(errorMessage(e))
        }
    }

    // A password made from the home screen's widget: the form for a new
    // login, filled in, once there's a vault to save it in.
    val waitingLogin by io.github.ktnreddy.blackboxus.ui.QuickActions.newLogin.collectAsState()
    LaunchedEffect(waitingLogin, vaults) {
        val waiting = waitingLogin ?: return@LaunchedEffect
        if (vaults.isEmpty()) return@LaunchedEffect
        io.github.ktnreddy.blackboxus.ui.QuickActions.newLogin.value = null
        if (!waiting.fresh()) return@LaunchedEffect
        val into = vaults.firstOrNull { it.id == vaultId && it.writable } ?: vaults.firstOrNull { it.writable }
        if (into == null) {
            notify("You can't add items to any of your vaults.")
            return@LaunchedEffect
        }
        if (vaultId != into.id) {
            vaultId = into.id
            scope.launch { refreshItems() }
        }
        tab = Tab.Vaults
        sheet = null
        show(Page.Edit(null, "login", waiting.password))
    }

    // Tapped on the Coming up widget: that item, once its vault is here.
    val waitingItem by io.github.ktnreddy.blackboxus.ui.QuickActions.item.collectAsState()
    LaunchedEffect(waitingItem, vaults) {
        val key = waitingItem ?: return@LaunchedEffect
        if (vaults.isEmpty()) return@LaunchedEffect
        io.github.ktnreddy.blackboxus.ui.QuickActions.item.value = null
        val entry = withContext(kotlinx.coroutines.Dispatchers.IO) {
            val kept = WidgetStore.read(context, WidgetKind.Coming)
            kept.entries.firstOrNull { it.key == key && kept.account == Widgets.activeId(status) }
        }
        if (entry == null || vaults.none { it.id == entry.vault }) return@LaunchedEffect
        if (vaultId != entry.vault) {
            vaultId = entry.vault
            scope.launch { refreshItems() }
        }
        tab = Tab.Vaults
        sheet = null
        if (pages.lastOrNull() !is Page.Edit) show(Page.Item(entry.item))
    }

    /** What was dropped in from the home screen becomes items. */
    suspend fun putDropsAway() {
        // One is being given a vault on the Drop in sheet right now.
        if (io.github.ktnreddy.blackboxus.widgets.DropInActivity.choosing) return
        val filed = runCatching { Api.putDropsAway() }.getOrElse {
            if ((it as? CoreException)?.code != "locked") notify(errorMessage(it))
            return
        }
        if (filed.count == 0) return
        refreshItems()
        runCatching { vaults = Api.localVaults().vaults }
        notify("${filed.count} dropped-in ${if (filed.count == 1) "item is" else "items are"} in ${filed.vault}, tagged Dropped in.", 8000)
        withContext(kotlinx.coroutines.Dispatchers.IO) { Widgets.drawDrop(context.applicationContext) }
    }

    fun listed(all: List<ItemSummary>) = all.count { it.trashed_ms == null && it.archived_ms == null }

    suspend fun refreshPending() {
        runCatching { Api.pendingChanges() }.onSuccess {
            waiting = it.waiting
            conflicts = it.conflicts.size
        }
    }

    /**
     * Shows the star at once and saves it a moment later, so tapping it a
     * few times in a row saves only where it ends up (or nothing, if that's
     * where it started).
     */
    fun setStar(vaultId: String, item: String, on: Boolean, before: Boolean) {
        if (item !in starSaved) starSaved[item] = before
        items = items.map { if (it.id == item) it.copy(favorite = on) else it }
        starJobs.remove(item)?.cancel()
        lateinit var job: Job
        job = scope.launch {
            delay(STAR_WAIT_MS)
            starLock.withLock {
                // Started: finished even if the person leaves the page.
                withContext(NonCancellable) {
                    val saved = starSaved[item] ?: return@withContext
                    val last = starJobs[item] === job
                    if (saved == on) {
                        if (last) starSaved.remove(item)
                        return@withContext
                    }
                    try {
                        Api.markItem(vaultId, item, if (on) "favorite" else "unfavorite")
                        if (last) starSaved.remove(item) else starSaved[item] = on
                        if (last) notify(if (on) "Added to favourites" else "Removed from favourites")
                    } catch (e: Exception) {
                        if (last) {
                            starSaved.remove(item)
                            items = items.map { if (it.id == item) it.copy(favorite = saved) else it }
                            notify(errorMessage(e))
                        }
                    }
                }
            }
            if (starJobs[item] === job) starJobs.remove(item)
        }
        starJobs[item] = job
    }

    suspend fun changed() {
        refreshItems()
        vaults = vaults.map { if (it.id == vaultId) it.copy(items = listed(items)) else it }
        if (offline) refreshPending()
    }

    /** Moves items of vault [from] to another, and says how it went. */
    suspend fun moveTo(from: String, picked: List<ItemSummary>, to: VaultSummary) {
        try {
            val done = Api.moveItems(from, picked.map { it.id }, to.id)
            val open = pages.lastOrNull()
            if (done.moved > 0 && open is Page.Item && picked.any { it.id == open.id }) back()
            notify(movedText(done, to.name), 5000)
        } catch (e: Exception) {
            notify(errorMessage(e))
        }
        changed()
        runCatching { vaults = Api.localVaults().vaults }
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
            unchecked = synced.unchecked
            offers = synced.offers
            emergencyRequest = synced.emergency_request
            waiting = synced.waiting
            conflicts = synced.conflicts
            if (vaults.none { it.id == vaultId }) vaultId = startVault(vaults, LastVault.get(context))
            syncedAt = System.currentTimeMillis()
            refreshItems()
            putDropsAway()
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
        LaunchedEffect(vaultId) { vaultId?.let { LastVault.set(context, it) } }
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
                    if (vaults.none { it.id == vaultId }) vaultId = startVault(vaults, LastVault.get(context))
                    refreshItems()
                }
            }
            sync()
            runCatching { Api.signInNotices() }.onSuccess { signIns = it }
            // Offered in other password managers' "import from an app"
            // lists, now that there is something to give (Android 14+).
            if (android.os.Build.VERSION.SDK_INT >= 34) {
                status.account?.email?.let { io.github.ktnreddy.blackboxus.passkeys.Transfer.offer(context, it) }
            }
        }
        // Sync shortly after the server says something changed; lock when
        // the Rust side locked because the app was left.
        LaunchedEffect(events) {
            var pending: Job? = null
            events.collect { event ->
                when (event.name) {
                    "server-hint" -> if (event.payload.contains("\"sign_in\"")) {
                        launch {
                            // Give the new session a moment to be listed.
                            delay(1500)
                            runCatching { Api.signInNotices() }.onSuccess { signIns = it }
                        }
                    } else {
                        pending?.cancel()
                        pending = launch {
                            delay(1500)
                            while (syncing || pages.lastOrNull() is Page.Edit) delay(1500)
                            sync()
                        }
                    }
                    // Changes kept on the phone reached the server, or
                    // one clashed with a change made elsewhere.
                    "changes-sent" -> {
                        refreshPending()
                        if (pages.lastOrNull() !is Page.Edit) refreshItems()
                    }
                    "locked-away" -> runCatching { Api.status() }
                        .onSuccess { onChange(it, when {
                            event.payload.contains("asked") -> null
                            event.payload.contains("elsewhere") -> "Locked from another of your devices."
                            else -> "Locked because you left the app."
                        }) }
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

    fun editType(type: String) = if (type == "note" || type == "card" || type == "identity") type else "login"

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
            // The account signed in somewhere new: say so above everything.
            // It slides down into place, and back up once answered, rather
            // than pushing the screen around in one jump.
            androidx.compose.animation.AnimatedVisibility(
                visible = signIns.isNotEmpty(),
                enter = androidx.compose.animation.expandVertically() + androidx.compose.animation.fadeIn(),
                exit = androidx.compose.animation.shrinkVertically() + androidx.compose.animation.fadeOut(),
            ) {
                // The last one shown stays while it slides away.
                var last by remember { mutableStateOf(signIns.firstOrNull()) }
                signIns.firstOrNull()?.let { last = it }
                last?.let { notice ->
                    SignInNoticeCard(
                        notice,
                        onDone = { signIns = signIns.filter { it.signed_in_ms > notice.signed_in_ms } },
                        onNotice = { notify(it) },
                        modifier = Modifier.statusBarsPadding().padding(horizontal = 16.dp, vertical = 8.dp),
                    )
                }
            }
            Box(Modifier.weight(1f)) {
                when (tab) {
                    Tab.Vaults -> VaultsTab(
                        searchRequest = searchRequest,
                        vault = vault,
                        items = items,
                        banners = VaultBanners(offline, waiting, conflicts, emergencyRequest, unknownKeys, unchecked, offers.map { it.name }),
                        syncing = syncing,
                        denying = denying,
                        writable = writable,
                        onVaults = { sheet = SheetKind.Vaults },
                        onItem = { show(Page.Item(it.id)) },
                        onMore = { sheet = SheetKind.Item(it) },
                        otherVaults = vaults.filter { it.id != vaultId },
                        onItemElsewhere = { v, found ->
                            // Opens it in its own vault, as if chosen there.
                            scope.launch {
                                val loaded = runCatching { Api.listItems(v.id) }
                                vaultId = v.id
                                loaded.onSuccess { items = it }.onFailure { refreshItems() }
                                show(Page.Item(found.id))
                            }
                        },
                        onCopy = { scope.launch { copyKind(it, if (it.type == "card") "card_number" else "password") } },
                        onAdd = { show(Page.Edit(null, "login")) },
                        onSync = { scope.launch { sync() } },
                        onOffer = { offers.firstOrNull()?.let { sheet = SheetKind.Offer(it) } },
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
                        onMarkMany = { picked, action ->
                            val id = vault?.id
                            if (id != null && picked.isNotEmpty()) {
                                try {
                                    Api.markItems(id, picked.map { it.id }, action)
                                    changed()
                                    notify(markedMany(action, picked, vault?.name))
                                } catch (e: Exception) {
                                    changed()
                                    notify(errorMessage(e))
                                }
                            }
                        },
                        onTagMany = { picked, tag ->
                            val id = vault?.id
                            if (id != null && picked.isNotEmpty()) {
                                try {
                                    Api.tagItems(id, picked.map { it.id }, tag)
                                    changed()
                                    notify(if (picked.size == 1) "${picked[0].title} tagged $tag" else "${picked.size} items tagged $tag")
                                } catch (e: Exception) {
                                    changed()
                                    notify(errorMessage(e))
                                }
                            }
                        },
                        onMoveMany = { picked, to -> vault?.id?.let { moveTo(it, picked, to) } },
                        onDeleteMany = { picked ->
                            val id = vault?.id
                            if (id != null && picked.isNotEmpty()) {
                                try {
                                    for (item in picked) Api.deleteItem(id, item.id)
                                    changed()
                                    notify(if (picked.size == 1) "${picked[0].title} deleted for good" else "${picked.size} items deleted for good")
                                } catch (e: Exception) {
                                    changed()
                                    notify(errorMessage(e))
                                }
                            }
                        },
                        onRename = { show(Page.Name(rename = true)) },
                        onDeleteVault = { show(Page.DeleteVault) },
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
                    onChanged = { scope.launch { changed() } },
                    favorite = summary?.favorite,
                    onStar = { on, before -> setStar(vault.id, page.id, on, before) },
                    onRestore = {
                        scope.launch {
                            try {
                                Api.markItem(vault.id, page.id, "restore")
                                back()
                                changed()
                                notify("Restored")
                            } catch (e: Exception) {
                                notify(errorMessage(e))
                            }
                        }
                    },
                )
            }
            is Page.Edit -> if (vault != null) {
                androidx.compose.runtime.key(page) {
                    EditItem(
                        vault = vault,
                        vaults = vaults,
                        existing = page.item,
                        type = page.type,
                        preview = page.password?.let { mapOf("password" to it) },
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
            Page.DeleteVault -> if (vault != null) {
                val name = vault.name
                DeleteVaultPage(vault, ::back) { left ->
                    vaults = left
                    vaultId = startVault(left, null)
                    scope.launch { refreshItems() }
                    back()
                    notify("$name deleted")
                }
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
                    sheet = null
                    if (id != vaultId) {
                        // The new vault's items first, then both at once, so
                        // its name never shows over the old vault's list.
                        scope.launch {
                            val loaded = runCatching { Api.listItems(id) }
                            vaultId = id
                            loaded.onSuccess { items = it }.onFailure { refreshItems() }
                        }
                    }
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
            is SheetKind.Offer -> OfferFlow(
                s.offer,
                onAccepted = { list ->
                    sheet = null
                    offers = offers - s.offer
                    vaults = list
                    vaultId = s.offer.vault
                    scope.launch { refreshItems() }
                    notify("“${s.offer.name}” is in your vaults now.")
                },
                onDeclined = {
                    sheet = null
                    offers = offers - s.offer
                    notify("Declined. You're not in that vault.")
                },
                onClose = { sheet = null },
            )
            is SheetKind.Move -> OrganizeSheet(
                title = s.item.title,
                tags = null,
                vaults = vaults.filter { it.id != vaultId && it.writable },
                offline = offline,
                onTag = {},
                onMove = { to -> vaultId?.let { from -> scope.launch { moveTo(from, listOf(s.item), to) } } },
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
                    if (action == "favorite" || action == "unfavorite") {
                        setStar(id, s.item.id, action == "favorite", s.item.favorite)
                        return@ItemSheet
                    }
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
                onMove = { sheet = SheetKind.Move(s.item) },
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
        // The new vault is ticked at once, then the sheet slides away.
        var picked by remember { mutableStateOf<String?>(null) }
        val sheet = this
        Text("Your vaults", style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 8.dp))
        for (v in vaults) {
            val on = v.id == (picked ?: current)
            Row(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(16.dp))
                    .background(if (on) Color(0x14FF6A1A) else Color.Transparent)
                    .clickable(enabled = picked == null, role = Role.Button) {
                        picked = v.id
                        sheet.close { onChoose(v.id) }
                    }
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
            OutlineButton("New vault", enabled = !offline, onClick = { sheet.close(onNew) }, modifier = Modifier.weight(1f))
            OutlineButton(vault?.let { "Share ${it.name}" } ?: "Share", enabled = vault != null && !offline, onClick = { sheet.close(onShare) }, modifier = Modifier.weight(1f))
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
    onMove: () -> Unit,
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
            SheetAction("Copy password", AppIcon.Copy, { close { onCopy("password") } }, accent = true)
            SheetAction("Copy username", AppIcon.Copy, { close { onCopy("username") } })
        } else if (item.type == "card") {
            SheetAction("Copy card number", AppIcon.Copy, { close { onCopy("card_number") } }, accent = true)
        }
        if (writable && item.trashed_ms != null) {
            SheetAction("Restore", AppIcon.Restore, { close { onMark("restore") } }, accent = true)
            SheetAction(
                if (confirmRemove) "Tap again: this can't be undone" else "Delete for good", AppIcon.Trash,
                { if (confirmRemove) close(onDelete) else confirmRemove = true }, danger = true,
            )
        } else if (writable) {
            SheetAction(
                if (item.favorite) "Remove from favourites" else "Add to favourites", AppIcon.Star,
                { close { onMark(if (item.favorite) "unfavorite" else "favorite") } }, accent = item.favorite,
            )
            SheetAction("Edit", AppIcon.Edit, { close(onEdit) })
            SheetAction("Share by link", AppIcon.Link, { close(onLink) }, enabled = !offline, note = if (offline) "Needs a connection" else null)
            SheetAction("Move to another vault", AppIcon.Vault, { close(onMove) }, enabled = !offline, note = if (offline) "Needs a connection" else null)
            SheetAction(
                if (item.archived_ms != null) "Take out of the archive" else "Archive", AppIcon.Archive,
                { close { onMark(if (item.archived_ms != null) "unarchive" else "archive") } },
            )
            SheetAction("Move to trash", AppIcon.Trash, { close { onMark("trash") } }, danger = true)
        }
    }
}

/** What a change to several items says when it's done. */
/** How long the star waits for another tap before it's saved. */
private const val STAR_WAIT_MS = 600L

internal fun markedMany(action: String, picked: List<io.github.ktnreddy.blackboxus.core.ItemSummary>, vault: String?): String {
    val one = picked.singleOrNull()?.title
    val n = picked.size
    val where = vault ?: "the vault"
    return when (action) {
        "restore" -> if (one != null) "$one is back in $where" else "$n items are back in $where"
        "unarchive" -> if (one != null) "$one is back in $where" else "$n items are back in $where"
        "archive" -> if (one != null) "$one archived" else "$n items archived"
        "trash" -> if (one != null) "$one moved to the trash" else "$n items moved to the trash"
        "favorite" -> if (one != null) "$one added to favourites" else "$n items added to favourites"
        "unfavorite" -> if (one != null) "$one removed from favourites" else "$n items removed from favourites"
        else -> "Done"
    }
}
