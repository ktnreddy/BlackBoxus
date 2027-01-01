package io.github.ktnreddy.blackboxus.ui.screens

import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.FieldView
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.DmMono
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.breakable
import io.github.ktnreddy.blackboxus.ui.colouredSecret
import java.text.DateFormat
import java.time.LocalDate
import java.util.Date
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal val FIELD_LABELS = mapOf(
    "username" to "Username",
    "password" to "Password",
    "url" to "Website",
    "notes" to "Notes",
    "totp" to "One-time code",
    "cardholder" to "Name on card",
    "card_number" to "Card number",
    "card_expiry" to "Expires",
    "card_code" to "Security code",
    "text" to "Text",
    "concealed" to "Hidden text",
)

internal val TYPE_NAMES = mapOf(
    "login" to "Login",
    "note" to "Secure note",
    "card" to "Card",
    "identity" to "Identity",
    "api" to "API credential",
)

private val MONO = setOf("card_number", "card_expiry", "card_code")

internal fun label(f: FieldView) = f.label.ifEmpty { FIELD_LABELS[f.kind] ?: "Field" }

/** A date the way the phone writes it: "3 Dec 2026", never broken across lines. */
internal fun day(ms: Long): String = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(ms)).replace(' ', '\u00A0')

internal fun fileSize(bytes: Long): String = when {
    bytes < 1024 -> "$bytes bytes"
    bytes < 1024 * 1024 -> "${(bytes + 512) / 1024} KB"
    else -> String.format(java.util.Locale.getDefault(), "%.1f MB", bytes / 1_048_576.0)
}

internal fun edited(ms: Long, now: Long = System.currentTimeMillis()): String {
    val days = (now - ms) / 86_400_000
    return when {
        days < 1 -> "Edited today"
        days == 1L -> "Edited yesterday"
        days < 30 -> "Edited $days days ago"
        else -> "Edited ${day(ms)}"
    }
}

private fun host(url: String) = url.replace(Regex("^[a-z]+://", RegexOption.IGNORE_CASE), "").replace(Regex("/.*$"), "")

/** The name a picked file shows under, from Android's file list. */
internal fun displayName(context: android.content.Context, uri: Uri): String =
    runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }
    }.getOrNull() ?: uri.lastPathSegment?.substringAfterLast('/') ?: "Attachment"

/**
 * `ItemPage.svelte`: one item. Concealed values are fetched only when asked
 * for and hidden again after 30 seconds; copies go through the Rust side,
 * which clears the clipboard.
 */
@Composable
fun ItemPage(
    vault: String,
    vaultName: String,
    itemId: String,
    subtitle: String,
    writable: Boolean,
    onBack: () -> Unit,
    onEdit: (ItemView) -> Unit,
    onMore: () -> Unit,
    onNotice: (String) -> Unit,
    /** After the item changed here (its star), so the list catches up. */
    onChanged: () -> Unit = {},
    /** The star as the list shows it, which is where it's kept. */
    favorite: Boolean? = null,
    /** The star was tapped: shown at once, saved by the list. */
    onStar: ((on: Boolean, before: Boolean) -> Unit)? = null,
    /** A trashed item is only read: put it back to change it. */
    onRestore: (() -> Unit)? = null,
    /** The item, for previews and tests: nothing is fetched. */
    preview: ItemView? = null,
    previewCode: TotpCode? = null,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var item by remember { mutableStateOf(preview) }
    var error by remember { mutableStateOf("") }
    val revealed = remember { mutableStateMapOf<Int, String>() }
    val oldShown = remember { mutableStateMapOf<Int, String>() }
    var historyOpen by remember { mutableStateOf(false) }
    var code by remember { mutableStateOf(previewCode) }
    var filing by remember { mutableStateOf(false) }
    var confirmRemoveFile by remember { mutableStateOf<Int?>(null) }
    var saving by remember { mutableStateOf<Int?>(null) }

    suspend fun reload() {
        runCatching { Api.getItem(vault, itemId) }
            .onSuccess { item = it }
            .onFailure { error = errorMessage(it) }
    }
    if (preview == null) LaunchedEffect(vault, itemId) { reload() }

    // Each showing counts, so an older 30-second timer never hides a newer one.
    val shownAt = remember { mutableStateMapOf<Int, Int>() }
    fun show(index: Int) {
        scope.launch {
            try {
                revealed[index] = Api.revealField(vault, itemId, index)
                val mine = (shownAt[index] ?: 0) + 1
                shownAt[index] = mine
                delay(30_000)
                if (shownAt[index] == mine) revealed.remove(index)
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }
    fun toggle(index: Int) {
        if (revealed.containsKey(index)) revealed.remove(index) else show(index)
    }
    // A card's values show only while the eye is held.
    val held = remember { mutableStateMapOf<Int, Boolean>() }
    fun hold(index: Int) {
        held[index] = true
        scope.launch {
            runCatching { Api.revealField(vault, itemId, index) }
                .onSuccess { v -> if (held[index] == true) revealed[index] = v }
                .onFailure { e -> onNotice(errorMessage(e)) }
        }
    }
    fun release(index: Int) {
        held.remove(index)
        revealed.remove(index)
    }
    fun copy(f: FieldView, index: Int) {
        scope.launch {
            try {
                Api.copyField(vault, itemId, index)
                val what = FIELD_LABELS[f.kind] ?: "It"
                onNotice(if (f.concealed) "$what copied · clears in 30 s" else "$what copied")
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }
    fun toggleOld(index: Int) {
        if (oldShown.containsKey(index)) {
            oldShown.remove(index)
            return
        }
        scope.launch {
            runCatching { Api.revealOldValue(vault, itemId, index) }
                .onSuccess { oldShown[index] = it }
                .onFailure { onNotice(errorMessage(it)) }
        }
    }
    fun copyOld(index: Int) {
        scope.launch {
            runCatching { Api.copyOldValue(vault, itemId, index) }
                .onSuccess { onNotice("Copied · clears in 30 s") }
                .onFailure { onNotice(errorMessage(it)) }
        }
    }
    fun putBack(index: Int) {
        if (preview != null) return
        scope.launch {
            try {
                Api.restoreOldValue(vault, itemId, index)
                // Shown values are kept by their place, which moves.
                oldShown.clear()
                revealed.clear()
                item = Api.getItem(vault, itemId)
                onChanged()
                onNotice("Put back. What it replaced is in the history.")
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }
    var clearingHistory by remember { mutableStateOf(false) }
    fun clearHistory() {
        clearingHistory = false
        if (preview != null) return
        scope.launch {
            try {
                Api.markItem(vault, itemId, "clear_history")
                oldShown.clear()
                item = Api.getItem(vault, itemId)
                onNotice("History cleared")
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }
    var removingKey by remember { mutableStateOf(false) }
    fun removePasskey() {
        removingKey = false
        if (preview != null) return
        scope.launch {
            try {
                Api.markItem(vault, itemId, "remove_passkey")
                item = Api.getItem(vault, itemId)
                onNotice("Passkey removed")
                onChanged()
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }
    fun toggleFavourite() {
        val current = item ?: return
        val star = onStar
        if (star != null && preview == null) {
            val on = favorite ?: current.favorite
            star(!on, on)
            return
        }
        val action = if (current.favorite) "unfavorite" else "favorite"
        item = current.copy(favorite = !current.favorite)
        if (preview != null) return
        scope.launch {
            try {
                Api.markItem(vault, itemId, action)
                onNotice(if (action == "favorite") "Added to favourites" else "Removed from favourites")
                onChanged()
            } catch (e: Exception) {
                item = current
                onNotice(errorMessage(e))
            }
        }
    }
    fun openSite() {
        scope.launch {
            try {
                val url = Api.website(vault, itemId)
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE))
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            }
        }
    }

    fun fileTask(task: suspend () -> Unit) {
        if (filing) return
        filing = true
        scope.launch {
            try {
                task()
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            } finally {
                filing = false
            }
        }
    }
    // Android's file screens: the app isn't "away" while they're open.
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        scope.launch { runCatching { Api.systemScreenClosed() } }
        if (uri == null) return@rememberLauncherForActivityResult
        fileTask {
            val name = displayName(context, uri)
            val fd = context.contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: error("no file")
            Api.addAttachment(vault, itemId, name, fd)
            reload()
            onNotice("File attached.")
        }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        scope.launch { runCatching { Api.systemScreenClosed() } }
        val index = saving
        saving = null
        if (uri == null || index == null) return@rememberLauncherForActivityResult
        fileTask {
            val fd = context.contentResolver.openFileDescriptor(uri, "wt")?.detachFd() ?: error("no file")
            Api.openAttachment(vault, itemId, index, fd)
            onNotice("File saved.")
        }
    }
    var picture by remember(itemId) { mutableStateOf<ShownPicture?>(null) }
    fun viewFile(index: Int) = fileTask {
        val found = Api.viewAttachment(vault, itemId, index)
        picture = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { decodePicture(found) }
            ?: throw IllegalStateException("This picture couldn't be shown. Save it to open it in another app.")
    }
    picture?.let { PictureView(it) { picture = null } }

    fun attach() {
        if (filing) return
        scope.launch {
            runCatching { Api.systemScreenOpened() }
            pick.launch(arrayOf("*/*"))
        }
    }
    fun saveFile(index: Int, name: String) {
        if (filing) return
        saving = index
        scope.launch {
            runCatching { Api.systemScreenOpened() }
            save.launch(name)
        }
    }
    fun removeFile(index: Int) {
        if (confirmRemoveFile != index) {
            confirmRemoveFile = index
            return
        }
        fileTask {
            Api.removeAttachment(vault, itemId, index)
            confirmRemoveFile = null
            reload()
            onNotice("Attachment removed.")
        }
    }

    val it = item
    val totpIndex = it?.fields?.indexOfFirst { f -> f.kind == "totp" } ?: -1
    if (preview == null && totpIndex >= 0) {
        LaunchedEffect(totpIndex) {
            while (true) {
                runCatching { Api.totpCode(vault, itemId, totpIndex) }.onSuccess { c -> code = c }
                delay(1000)
            }
        }
    }

    Column(Modifier.fillMaxSize().background(Palette.bg)) {
        PageHead(onBack) {
            if (writable && it != null && it.trashed_ms == null) {
                io.github.ktnreddy.blackboxus.ui.StarButton(favorite ?: it.favorite, ::toggleFavourite)
            }
            // In the trash an item is only read or restored, not changed.
            if (writable && it != null && it.trashed_ms == null) HeadButton("Edit") { onEdit(it) }
            if (writable && it != null && it.trashed_ms != null && onRestore != null) HeadButton("Restore", onClick = onRestore)
            if (it?.type != "card") {
                io.github.ktnreddy.blackboxus.ui.IconButton(AppIcon.More, "More actions", onMore, tint = Palette.soft)
            }
        }
        when {
            error.isNotEmpty() -> Text(error, style = Type.error, modifier = Modifier.padding(16.dp))
            it == null -> Unit
            it.type == "card" -> CardBody(it, vaultName, subtitle, revealed, ::hold, ::release, ::copy)
            else -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            ) {
                Hero(it, vaultName)
                Column(
                    Modifier.padding(start = 16.dp, end = 16.dp, bottom = 24.dp).navigationBarsPadding(),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    StateNotes(it)
                    val indexed = it.fields.withIndex().toList()
                    val account = indexed.filter { (_, f) -> f.kind == "username" || f.kind == "password" }
                    val addresses = indexed.filter { (_, f) -> f.kind == "url" && !f.value.isNullOrEmpty() }
                    // Logins saved in an app are kept under it ("androidapp://…").
                    val (appAddresses, webAddresses) = addresses.partition { (_, f) -> isAppAddress(f.value ?: "") }
                    val website = webAddresses.firstOrNull()
                    val notes = indexed.filter { (_, f) -> f.kind == "notes" && !f.value.isNullOrEmpty() }
                    val others = indexed.filter { (_, f) -> f.kind !in setOf("username", "password", "url", "notes", "totp") }

                    if (account.isNotEmpty()) BoxCard {
                        account.forEachIndexed { n, (i, f) ->
                            if (n > 0) Hair()
                            FieldRow(f, revealed[i], { toggle(i) }, { copy(f, i) }, accent = f.kind == "password")
                        }
                    }
                    if (totpIndex >= 0) CodeCard(code) {
                        val c = code ?: return@CodeCard
                        scope.launch {
                            runCatching { Api.copyText(c.code) }
                                .onSuccess { onNotice("Code copied · clears in 30 s") }
                                .onFailure { e -> onNotice(errorMessage(e)) }
                        }
                    }
                    if (website != null) {
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Palette.panel)
                                .border(1.dp, Palette.hair, RoundedCornerShape(20.dp))
                                .clickable(role = Role.Button, onClickLabel = "Open website") { openSite() }
                                .padding(horizontal = 18.dp, vertical = 16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text("Website", style = Type.small)
                                Text(host(website.value.value ?: ""), style = Type.body)
                            }
                            AppIconView(AppIcon.Open, size = 20.dp, tint = Palette.muted)
                        }
                    }
                    for ((_, f) in appAddresses) {
                        val pkg = appPackage(f.value ?: "")
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Palette.panel)
                                .border(1.dp, Palette.hair, RoundedCornerShape(20.dp))
                                .clickable(role = Role.Button, onClickLabel = "Open app") {
                                    val launch = context.packageManager.getLaunchIntentForPackage(pkg)
                                    if (launch != null) runCatching { context.startActivity(launch) } else onNotice("That app isn't installed")
                                }
                                .padding(horizontal = 18.dp, vertical = 16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text("App", style = Type.small)
                                Text(appName(context, pkg), style = Type.body)
                            }
                            AppIconView(AppIcon.Open, size = 20.dp, tint = Palette.muted)
                        }
                    }
                    for ((_, f) in notes) {
                        Column(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Palette.panel)
                                .border(1.dp, Palette.hair, RoundedCornerShape(20.dp)).padding(horizontal = 18.dp, vertical = 16.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(label(f), style = Type.small)
                            SelectionContainer {
                                Text(f.value ?: "", style = Type.body.copy(fontSize = 15.sp, lineHeight = 1.5.em, color = Palette.soft))
                            }
                        }
                    }
                    if (others.isNotEmpty()) BoxCard {
                        others.forEachIndexed { n, (i, f) ->
                            if (n > 0) Hair()
                            FieldRow(f, revealed[i], { toggle(i) }, { copy(f, i) })
                        }
                    }
                    if (it.history.isNotEmpty()) BoxCard {
                        val count = it.history.size
                        val mayChange = writable && it.trashed_ms == null
                        BoxHead(AppIcon.History, "History", Modifier.clickable(role = Role.Button) { historyOpen = !historyOpen }) {
                            Text("$count earlier ${if (count == 1) "value" else "values"}", style = Type.label)
                        }
                        if (historyOpen) {
                            it.history.forEachIndexed { n, old ->
                                Hair()
                                val name = old.label.ifEmpty { if (old.kind == "title") "Name" else FIELD_LABELS[old.kind] ?: "Field" }
                                val f = FieldView(old.kind, "$name · until ${day(old.at_ms)}", old.value, old.concealed)
                                FieldRow(f, oldShown[n], { toggleOld(n) }, { copyOld(n) }, copyLabel = "Copy earlier $name")
                                if (mayChange) {
                                    Box(Modifier.padding(start = 12.dp, bottom = 12.dp)) { Pill("Put back", color = Palette.accentSoft) { putBack(n) } }
                                }
                            }
                            if (mayChange) {
                                Hair()
                                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                    if (clearingHistory) {
                                        SmallButton("Clear for good", ::clearHistory, kind = ButtonKind.Primary)
                                        SmallButton("Keep it", { clearingHistory = false }, kind = ButtonKind.Ghost)
                                    } else {
                                        Pill("Clear history", color = Palette.muted) { clearingHistory = true }
                                    }
                                }
                            }
                        }
                    }
                    it.passkey?.let { key ->
                        // The passkey: where it signs in, and for whom. Its key
                        // is never shown or copied; it can only be removed.
                        BoxCard {
                            BoxHead(AppIcon.Key, "Passkey") {
                                if (writable && it.trashed_ms == null && !removingKey) {
                                    Pill("Remove", color = Palette.muted) { removingKey = true }
                                }
                            }
                            Hair()
                            Column(Modifier.padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text(key.site, style = Type.body.copy(fontSize = 17.sp))
                                Text(key.user_name.ifEmpty { key.display_name }, style = Type.small)
                            }
                            if (removingKey) {
                                Hair()
                                Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                    Text(
                                        "Remove this passkey? You'll sign in to ${key.site} with your password or another passkey instead. " +
                                            "It doesn't remove it from the site's own settings.",
                                        style = Type.note,
                                    )
                                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                        SmallButton("Remove", ::removePasskey, kind = ButtonKind.Primary)
                                        SmallButton("Keep it", { removingKey = false }, kind = ButtonKind.Ghost)
                                    }
                                }
                            }
                        }
                    }
                    val canFile = writable && it.trashed_ms == null
                    if (it.attachments.isNotEmpty() || canFile) BoxCard {
                        BoxHead(AppIcon.File, "Attached files") {
                            if (canFile) Pill(if (filing) "Working…" else "Attach", enabled = !filing, color = Palette.accent) { attach() }
                        }
                        if (it.attachments.isEmpty()) {
                            Text(
                                "Files up to 5 MB, such as an ID scan. Encrypted like the rest of the item.",
                                style = Type.label, modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
                            )
                        }
                        it.attachments.forEachIndexed { n, file ->
                            Hair()
                            Row(
                                Modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp, top = 14.dp, bottom = 14.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                    Text(file.name, style = Type.body.copy(fontSize = 17.sp))
                                    Text(fileSize(file.size), style = Type.small)
                                }
                                if (isPicture(file.name)) RoundButton(AppIcon.Eye, "Look at ${file.name}", enabled = !filing) { viewFile(n) }
                                RoundButton(AppIcon.Save, "Save ${file.name}", enabled = !filing) { saveFile(n, file.name) }
                                if (canFile) {
                                    val sure = confirmRemoveFile == n
                                    Pill(
                                        if (sure) "Tap again" else "Remove", enabled = !filing,
                                        color = if (sure) Colors.errorText else Palette.soft,
                                        line = if (sure) Color(0xFF6B2A2A) else Palette.line,
                                    ) { removeFile(n) }
                                }
                            }
                        }
                    }
                    Text(
                        "${edited(it.modified_ms)} · Copied passwords clear after 30 seconds",
                        style = Type.small, modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp),
                    )
                }
            }
        }
    }
}

/** The top of a page: back on the left, [actions] on the right. */
@Composable
internal fun PageHead(onBack: () -> Unit, icon: AppIcon = AppIcon.Back, backLabel: String = "Back", actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().statusBarsPadding().padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        io.github.ktnreddy.blackboxus.ui.IconButton(icon, backLabel, onBack)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically, content = actions)
    }
}

/** `.edit`: an outlined pill in a page's header. */
@Composable
internal fun HeadButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 46.dp).clip(CircleShape).border(1.dp, Palette.line, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = if (enabled) Palette.text else Palette.dim))
    }
}

/** `.box`: a rounded panel holding rows. */
@Composable
internal fun BoxCard(content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Column(Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape), content = content)
}

@Composable
internal fun Hair() = Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.hair))

@Composable
private fun BoxHead(icon: AppIcon, title: String, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AppIconView(icon, size = 20.dp, tint = Palette.text)
        Text(title, style = Type.rowMain, modifier = Modifier.weight(1f))
        trailing()
    }
}

/** `.attach`, `.fremove`: a small outlined pill. */
@Composable
internal fun Pill(text: String, enabled: Boolean = true, color: Color = Palette.soft, line: Color = Palette.line, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 36.dp).clip(CircleShape).border(1.dp, line, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 14.dp, vertical = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.chip.copy(color = if (enabled) color else Palette.dim))
    }
}

/** `.cp`: a round button, filled in the panel colour or orange. */
@Composable
internal fun RoundButton(icon: AppIcon, label: String, accent: Boolean = false, plain: Boolean = false, size: Int = 48, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.size(size.dp).clip(CircleShape)
            .background(
                when {
                    plain -> Color.Transparent
                    accent -> Palette.accent
                    else -> Palette.panel2
                },
            )
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        AppIconView(
            icon, size = 20.dp,
            tint = when {
                !enabled -> Palette.dim
                accent -> Palette.accentInk
                plain -> Palette.soft
                else -> Palette.text
            },
        )
    }
}

/** `.frow`: a field's label and value, with show and copy. */
@Composable
private fun FieldRow(
    f: FieldView,
    shown: String?,
    onToggle: () -> Unit,
    onCopy: () -> Unit,
    accent: Boolean = false,
    copyLabel: String = "Copy ${label(f)}",
) {
    // The whole row copies on a tap, as on iPhone; the button shows it worked.
    Row(
        Modifier.fillMaxWidth()
            .clickable(role = Role.Button, onClickLabel = copyLabel, onClick = onCopy)
            .padding(start = 18.dp, end = 8.dp, top = 14.dp, bottom = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (accent) 8.dp else 12.dp),
    ) {
        Column(Modifier.weight(1f).animateContentSize(), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(label(f), style = Type.small)
            if (!f.concealed) {
                Text(f.value ?: "", style = Type.body.copy(fontSize = 17.sp))
            } else {
                Crossfade(shown, animationSpec = tween(if (shown == null) 600 else 200), label = "reveal") { value ->
                    if (value != null) {
                        Text(colouredSecret(breakable(value)), style = Type.mono(17))
                    } else {
                        Text(
                            "••••••••••••", style = Type.body.copy(fontSize = 20.sp, letterSpacing = 3.sp, color = Palette.soft),
                            modifier = Modifier.semantics { contentDescription = "Hidden" },
                        )
                    }
                }
            }
        }
        if (f.concealed) {
            RoundButton(
                if (shown != null) AppIcon.EyeOff else AppIcon.Eye,
                if (shown != null) "Hide ${label(f)}" else "Show ${label(f)}", plain = true, onClick = onToggle,
            )
        }
        io.github.ktnreddy.blackboxus.ui.CopyButton(copyLabel, onCopy, accent = accent)
    }
}

@Composable
private fun Hero(item: ItemView, vaultName: String) {
    Row(
        Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 8.dp, bottom = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        LetterBadge(item.title, size = 60.dp, radius = 16.dp, logo = item.logo)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                item.title,
                style = Type.body.copy(fontSize = 26.sp, fontWeight = FontWeight.Medium, letterSpacing = (-0.02).em),
            )
            Text("${TYPE_NAMES[item.type] ?: "Item"} · $vaultName", style = Type.label)
            if (item.tags.isNotEmpty()) {
                FlowRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (t in item.tags) {
                        Text(
                            "# $t", style = Type.small.copy(color = Palette.soft),
                            modifier = Modifier.clip(CircleShape).background(Palette.panel2).padding(horizontal = 10.dp, vertical = 3.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun StateNotes(item: ItemView) {
    val expires = item.expires
    if (expires != null && item.trashed_ms == null) {
        val date = runCatching { LocalDate.parse(expires) }.getOrNull()
        if (date != null) {
            val overdue = !date.isAfter(LocalDate.now())
            val ms = date.atStartOfDay(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli()
            val words = if (item.type == "login") {
                if (overdue) "This password was due for a change on" else "Change this password by"
            } else {
                if (overdue) "Ran out on" else "Runs out on"
            }
            StateNote(
                "$words ${day(ms)}.",
                due = overdue,
            )
        }
    }
    val trashed = item.trashed_ms
    val archived = item.archived_ms
    when {
        trashed != null -> StateNote("In the trash since ${day(trashed)}. It's deleted for good 30 days after that. Restore it to change or use it again.")
        archived != null -> StateNote("Archived on ${day(archived)}: kept and synced, but not listed or offered for autofill.")
    }
}

@Composable
private fun StateNote(text: String, due: Boolean = false) {
    Text(
        text,
        style = Type.note.copy(color = if (due) Color(0xFFFFC9C9) else Color(0xFFFDBA74)),
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp))
            .background(if (due) Color(0x1FFF6B6B) else Color(0x1AFF6A1A)).padding(horizontal = 14.dp, vertical = 12.dp),
    )
}

/**
 * The time a code has left, as a safe's dial: one tick per part of the
 * period, turning one step a second past the mark at the top. Ticks still
 * to come are lit; the last five seconds turn red and beat gently.
 */
@Composable
internal fun CodeDial(code: TotpCode?) {
    val period = code?.period?.coerceAtLeast(1) ?: 30
    val left = code?.remaining?.coerceIn(0, period) ?: period
    val gone = period - left
    val ending = code != null && left <= 5
    // One beat for each of the last seconds, so nothing runs in between.
    val beat = remember { Animatable(1f) }
    LaunchedEffect(left, ending) {
        if (ending && left > 0) beat.animateTo(1.08f, tween(400))
        beat.animateTo(1f, tween(400))
    }
    val lit by animateColorAsState(if (ending) Palette.danger else Palette.accent, tween(300), label = "lit")
    // Each second clicks one step on; a new code spins the dial back.
    val turn by animateFloatAsState(
        -360f * gone / period,
        if (gone == 0) tween(700) else spring(dampingRatio = 0.55f, stiffness = 500f),
        label = "turn",
    )
    Box(
        Modifier.size(64.dp).scale(beat.value)
            .semantics { contentDescription = "${code?.remaining ?: 0} seconds left" },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(64.dp)) {
            val u = size.width / 64f
            fun tick(degrees: Float, outer: Float, inner: Float, color: Color, width: Float, cap: StrokeCap) {
                val a = Math.toRadians(degrees - 90.0)
                val d = Offset(cos(a).toFloat(), sin(a).toFloat())
                drawLine(color, center + d * (outer * u), center + d * (inner * u), width * u, cap)
            }
            drawCircle(Palette.panel, radius = 31 * u)
            drawCircle(Palette.bg, radius = 26.5f * u)
            drawCircle(Palette.line, radius = 26.5f * u, style = Stroke(u))
            rotate(turn) {
                repeat(60) { tick(it * 6f, 30.5f, 27.5f, Palette.line, 0.9f, StrokeCap.Butt) }
                val step = 360f / DIAL_TICKS
                repeat(DIAL_TICKS) {
                    val on = it * period >= gone * DIAL_TICKS
                    tick(it * step + step / 2, 24.5f, 20f, if (on) lit else Palette.line, 1.7f, StrokeCap.Round)
                }
            }
            val mark = Path().apply {
                moveTo(center.x - 5 * u, -3 * u)
                lineTo(center.x + 5 * u, -3 * u)
                lineTo(center.x, 5 * u)
                close()
            }
            drawPath(mark, lit)
        }
        Text(
            code?.remaining?.toString() ?: "",
            style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = if (ending) Palette.danger else Palette.text),
        )
    }
}

/** Ticks around the dial: one a second for the usual 30-second codes. */
private const val DIAL_TICKS = 30

/** The one-time code, with a safe dial counting down beside it. */
@Composable
private fun CodeCard(code: TotpCode?, onCopy: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(horizontal = 18.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        CodeDial(code)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("One-time code", style = Type.small)
            val shown = code?.code?.let { c -> if (c.length > 3) c.take(3) + " " + c.drop(3) else c } ?: ""
            // The new code rolls in when it changes.
            AnimatedContent(
                shown,
                transitionSpec = { (slideInVertically { h -> h / 2 } + fadeIn()) togetherWith (slideOutVertically { h -> -h / 2 } + fadeOut()) },
                label = "code",
            ) { c -> SelectionContainer { Text(c, style = Type.mono(28).copy(letterSpacing = 2.sp), maxLines = 1) } }
        }
        io.github.ktnreddy.blackboxus.ui.CopyButton("Copy one-time code", onCopy, enabled = code != null)
    }
}

/** A card: drawn as a card, and each value shown only while held. */
@Composable
private fun CardBody(
    item: ItemView,
    vaultName: String,
    subtitle: String,
    revealed: Map<Int, String>,
    onShow: (Int) -> Unit,
    onHide: (Int) -> Unit,
    onCopy: (FieldView, Int) -> Unit,
) {
    val last4 = Regex("•••• (\\d{4})").find(subtitle)?.groupValues?.get(1) ?: "••••"
    val holder = item.fields.firstOrNull { it.kind == "cardholder" }?.value ?: ""
    val expiry = item.fields.firstOrNull { it.kind == "card_expiry" }?.value ?: ""
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 24.dp).navigationBarsPadding(),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val shape = RoundedCornerShape(22.dp)
        Column(
            Modifier.fillMaxWidth().height(214.dp).clip(shape)
                .background(Brush.linearGradient(listOf(Color(0xFF1F1F23), Color(0xFF121214))))
                .border(1.dp, Palette.line, shape).padding(22.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(item.title, style = Type.body.copy(fontSize = 17.sp, fontWeight = FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(vaultName, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // A card chip, drawn rather than a flat grey box.
            Canvas(Modifier.width(44.dp).height(32.dp)) {
                val r = androidx.compose.ui.geometry.CornerRadius(6.dp.toPx())
                drawRoundRect(Brush.linearGradient(listOf(Color(0xFFE9C46A), Color(0xFFB08A3E))), cornerRadius = r)
                val line = Color(0x66000000)
                val w = size.width
                val h = size.height
                drawLine(line, Offset(0f, h / 3), Offset(w * 0.35f, h / 3), 1.dp.toPx())
                drawLine(line, Offset(0f, h * 2 / 3), Offset(w * 0.35f, h * 2 / 3), 1.dp.toPx())
                drawLine(line, Offset(w * 0.65f, h / 3), Offset(w, h / 3), 1.dp.toPx())
                drawLine(line, Offset(w * 0.65f, h * 2 / 3), Offset(w, h * 2 / 3), 1.dp.toPx())
                drawRoundRect(line, topLeft = Offset(w * 0.35f, h * 0.2f), size = Size(w * 0.3f, h * 0.6f), cornerRadius = androidx.compose.ui.geometry.CornerRadius(3.dp.toPx()), style = Stroke(1.dp.toPx()))
            }
            Text("•••• •••• •••• $last4", style = Type.mono(22).copy(letterSpacing = 2.sp), maxLines = 1)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(holder.uppercase(), style = Type.body.copy(fontSize = 14.sp, color = Palette.soft))
                Text(expiry.replace(Regex("\\s"), ""), style = Type.body.copy(fontSize = 14.sp, color = Palette.soft))
            }
        }
        BoxCard {
            val rows = item.fields.withIndex().filter { it.value.kind != "notes" }
            rows.forEachIndexed { n, (i, f) ->
                if (n > 0) Hair()
                Row(
                    Modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(label(f), style = Type.small)
                        val value = when {
                            !f.concealed -> f.value ?: ""
                            revealed.containsKey(i) -> revealed[i] ?: ""
                            f.kind == "card_number" -> "•••• •••• •••• $last4"
                            else -> "•••"
                        }
                        Text(
                            if (revealed.containsKey(i) && f.kind != "cardholder") colouredSecret(value) else androidx.compose.ui.text.AnnotatedString(value),
                            style = if (f.kind in MONO) Type.mono(17) else Type.body.copy(fontSize = 17.sp),
                        )
                    }
                    if (f.concealed) {
                        Box(
                            Modifier.size(44.dp).clip(CircleShape)
                                .semantics { contentDescription = "Hold to show ${label(f)}" }
                                .pointerInput(i) {
                                    detectTapGestures(onPress = {
                                        onShow(i)
                                        tryAwaitRelease()
                                        onHide(i)
                                    })
                                },
                            contentAlignment = Alignment.Center,
                        ) { AppIconView(AppIcon.Eye, size = 20.dp, tint = Palette.soft) }
                    }
                    io.github.ktnreddy.blackboxus.ui.CopyButton("Copy ${label(f)}", { onCopy(f, i) }, size = 44)
                }
            }
        }
        Text("The full number and security code only show while you hold the eye button.", style = Type.small, modifier = Modifier.padding(horizontal = 6.dp))
    }
}

/** Whether a saved address is an Android app's, not a website's. */
internal fun isAppAddress(value: String) = value.trim().startsWith("androidapp://", ignoreCase = true)

/** The package name in an app's address ("androidapp://com.example.app?cert=…"). */
internal fun appPackage(value: String) =
    value.trim().substringAfter("://").substringBefore('?').substringBefore('/')

/** The name an app shows on the home screen, or its package name if it isn't installed. */
internal fun appName(context: android.content.Context, pkg: String): String = try {
    val pm = context.packageManager
    pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString()
} catch (e: android.content.pm.PackageManager.NameNotFoundException) {
    pkg
}
