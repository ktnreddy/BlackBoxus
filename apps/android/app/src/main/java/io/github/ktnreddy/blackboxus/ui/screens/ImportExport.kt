package io.github.ktnreddy.blackboxus.ui.screens

import android.net.Uri
import android.provider.DocumentsContract
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.ImportPreview
import io.github.ktnreddy.blackboxus.core.ImportProgress
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.Checkbox
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.NewPassword
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.LocalDate

/**
 * Android's "open a file" screen. While it's up the app isn't "away", so
 * leaving for it doesn't lock. Calls [onPicked] with the chosen file.
 */
@Composable
internal fun rememberOpenFile(onPicked: (Uri) -> Unit): () -> Unit {
    val scope = rememberCoroutineScope()
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        scope.launch { runCatching { Api.systemScreenClosed() } }
        if (uri != null) onPicked(uri)
    }
    return {
        scope.launch {
            runCatching { Api.systemScreenOpened() }
            launcher.launch(arrayOf("*/*"))
        }
    }
}

/** Android's "save a file" screen, as [rememberOpenFile]; takes a suggested name. */
@Composable
internal fun rememberCreateFile(mime: String, onPicked: (Uri) -> Unit): (String) -> Unit {
    val scope = rememberCoroutineScope()
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mime)) { uri ->
        scope.launch { runCatching { Api.systemScreenClosed() } }
        if (uri != null) onPicked(uri)
    }
    return { name ->
        scope.launch {
            runCatching { Api.systemScreenOpened() }
            launcher.launch(name)
        }
    }
}

private enum class ImportStep { Choose, Password, Preview, Running, Done }

/** Settings › Import passwords. */
@OptIn(kotlinx.coroutines.DelicateCoroutinesApi::class)
@Composable
fun ImportPage(vaults: List<VaultSummary>, onBack: () -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val writable = vaults.filter { it.writable }
    var step by remember { mutableStateOf(ImportStep.Choose) }
    var exportPassword by remember { mutableStateOf("") }
    var ownExport by remember { mutableStateOf(false) }
    var keepass by remember { mutableStateOf(false) }
    var fileName by remember { mutableStateOf("") }
    var preview by remember { mutableStateOf<ImportPreview?>(null) }
    var target by remember { mutableStateOf(writable.firstOrNull()?.id ?: "") }
    var progress by remember { mutableStateOf<ImportProgress?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var duplicates by remember { mutableIntStateOf(0) }

    // Forget the chosen file when leaving before importing.
    val running by androidx.compose.runtime.rememberUpdatedState(step == ImportStep.Running)
    DisposableEffect(Unit) {
        onDispose { if (!running) GlobalScope.launch { runCatching { Api.importFinish(false) } } }
    }

    val choose = rememberOpenFile { uri ->
        busy = true
        error = ""
        scope.launch {
            try {
                val name = displayName(context, uri)
                val fd = context.contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: error("no file")
                val chosen = Api.importChosen(name, fd)
                fileName = chosen.file_name
                preview = chosen.preview
                ownExport = chosen.needs_password
                keepass = chosen.password_for == "keepass"
                step = if (chosen.needs_password) ImportStep.Password else ImportStep.Preview
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    // Another password manager on this phone hands everything over
    // through Android (Credential Exchange), then the usual preview.
    fun fromApp() {
        busy = true
        error = ""
        scope.launch {
            try {
                val got = io.github.ktnreddy.blackboxus.passkeys.Transfer.receive(context)
                val chosen = Api.importTransfer(got.from, got.json)
                fileName = chosen.file_name
                preview = chosen.preview
                ownExport = false
                keepass = false
                step = ImportStep.Preview
            } catch (e: androidx.credentials.providerevents.exception.ImportCredentialsCancellationException) {
                // The person closed Android's list: nothing to say.
            } catch (e: androidx.credentials.providerevents.exception.ImportCredentialsException) {
                error = "None of your apps offered their passwords. Export a file from the other app instead."
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(target, preview) {
        duplicates = 0
        if (target.isNotEmpty() && preview != null && step == ImportStep.Preview) {
            duplicates = runCatching { Api.importDuplicates(target) }.getOrDefault(0)
        }
    }
    val p = preview
    val total = if (p == null) 0 else maxOf(0, p.logins + p.notes + p.others - duplicates)

    PageScreen(
        "Import passwords", onBack, backLabel = "Settings",
        footer = when (step) {
            ImportStep.Preview -> {
                {
                    BigButton("Import $total ${if (total == 1) "item" else "items"}", {
                        busy = true
                        error = ""
                        scope.launch {
                            try {
                                Api.importStart(target)
                                step = ImportStep.Running
                                while (true) {
                                    val now = Api.importProgress()
                                    progress = now
                                    if (!now.running) break
                                    delay(500)
                                }
                                step = ImportStep.Done
                                if (progress?.error == null) onNotice("Imported ${progress?.done ?: 0} items.")
                            } catch (e: Exception) {
                                error = errorMessage(e)
                            } finally {
                                busy = false
                            }
                        }
                    }, enabled = !busy && target.isNotEmpty() && total > 0, flow = true)
                }
            }
            ImportStep.Done -> {
                { BigButton("Done", { scope.launch { runCatching { Api.importFinish(false) }; onBack() } }, flow = true) }
            }
            else -> null
        },
    ) {
        PageLede("Pick an export from your old password manager or browser, a KeePass database, or a BlackBoxus export (.blackboxus) you made earlier.")
        if (step == ImportStep.Password) {
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = Palette.text)) { append(fileName) }
                    append(
                        if (keepass) " is a KeePass database. Type its master password. It opens here and isn't saved."
                        else " is a BlackBoxus export. Type the export password chosen when it was made.",
                    )
                },
                style = Type.note, modifier = Modifier.padding(horizontal = 8.dp),
            )
            Field(exportPassword, { exportPassword = it }, label = if (keepass) "KeePass master password" else "Export password", password = true, enabled = !busy)
            BigButton(
                if (busy) "Opening… (a few seconds)" else if (keepass) "Open the database" else "Open the export",
                {
                    busy = true
                    error = ""
                    val typed = exportPassword
                    scope.launch {
                        try {
                            preview = Api.importOpenExport(typed)
                            exportPassword = ""
                            step = ImportStep.Preview
                        } catch (e: Exception) {
                            error = errorMessage(e)
                        } finally {
                            busy = false
                        }
                    }
                },
                enabled = !busy && exportPassword.isNotEmpty(),
            )
        }
        if (step == ImportStep.Choose || (step == ImportStep.Preview && p != null)) {
            val shape = RoundedCornerShape(20.dp)
            Row(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape)
                    .clickable(enabled = !busy, role = Role.Button, onClick = choose).padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(Color(0x24FF6A1A)), contentAlignment = Alignment.Center) {
                    AppIconView(AppIcon.File, size = 22.dp, tint = Palette.accentSoft)
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    if (step == ImportStep.Preview && p != null) {
                        Text(fileName, style = Type.rowMain)
                        Text("${p.source} format", style = Type.small)
                    } else {
                        Text("Choose a file", style = Type.rowMain)
                        Text("Bitwarden, 1Password, KeePass, Chrome, Firefox, LastPass and more", style = Type.small)
                    }
                }
                if (step == ImportStep.Preview) Text("Change", style = Type.link)
            }
        }
        if (step == ImportStep.Choose) {
            val shape = RoundedCornerShape(20.dp)
            Row(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape)
                    .clickable(enabled = !busy, role = Role.Button, onClick = ::fromApp).padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(Color(0x24FF6A1A)), contentAlignment = Alignment.Center) {
                    AppIconView(AppIcon.Phone, size = 22.dp, tint = Palette.accentSoft)
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text("From another app on this phone", style = Type.rowMain)
                    Text("Google Password Manager and others that offer it, with no file to keep safe", style = Type.small)
                }
            }
        }
        if (step == ImportStep.Preview && p != null) {
            BoxCard {
                val rows = buildList {
                    add(Triple("Logins found", "${p.logins}", Palette.text))
                    if (p.notes > 0) add(Triple("Notes found", "${p.notes}", Palette.text))
                    if (p.others > 0) add(Triple("Cards and other items", "${p.others}", Palette.text))
                    if (p.folders > 0) add(Triple("Folders, kept as tags", "${p.folders}", Palette.text))
                    if (duplicates > 0) add(Triple("Already in your vault", "$duplicates skipped", Palette.muted))
                    if (p.skipped > 0) add(Triple("Left out (empty or deleted)", "${p.skipped}", Colors.errorText))
                }
                rows.forEach { (label, value, color) ->
                    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(label, style = Type.body.copy(color = Palette.soft), modifier = Modifier.weight(1f))
                        Text(value, style = Type.rowMain.copy(color = color))
                    }
                    Hair()
                }
                Box(Modifier.padding(8.dp)) {
                    PickRow("Put them in", target, writable.map { it.id to it.name }, { target = it })
                }
            }
            if (!ownExport) Note("This file holds your passwords in plain text. Delete it from Downloads once the import finishes.", warn = true)
        } else if (step == ImportStep.Running || step == ImportStep.Done) {
            val pr = progress
            val shape = RoundedCornerShape(20.dp)
            Column(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("${if (step == ImportStep.Done) "Finished" else "Importing…"} ${pr?.done ?: 0} of ${pr?.total ?: total}", style = Type.body)
                val tenths = if (pr != null && pr.total > 0) (pr.done * 10 + pr.total / 2) / pr.total else 0
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    repeat(10) { n ->
                        Box(Modifier.weight(1f).height(6.dp).clip(RoundedCornerShape(3.dp)).background(if (tenths > n) Palette.accent else Palette.line))
                    }
                }
                pr?.waiting_seconds?.let { Text("The server asked us to slow down. Carrying on in ${it}s.", style = Type.small) }
            }
            ErrorText(pr?.error)
            if (step == ImportStep.Done && !ownExport) {
                Note("Now delete $fileName in your Files app. It still holds your passwords in plain text.", warn = true)
            }
        }
        ErrorText(error)
    }
}

/** Settings › Export your vaults: encrypted (the default) or a plain CSV. */
@Composable
fun ExportPage(email: String, onBack: () -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var format by remember { mutableStateOf("encrypted") }
    var master by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf(false) }
    var understood by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val encrypted = format == "encrypted"
    val ready = master.isNotEmpty() && (if (encrypted) ok else understood)
    val day = LocalDate.now().toString()

    val save = rememberCreateFile(if (encrypted) "application/octet-stream" else "text/csv") { uri ->
        busy = true
        error = ""
        scope.launch {
            try {
                val fd = context.contentResolver.openFileDescriptor(uri, "wt")?.detachFd() ?: error("no file")
                val done = Api.exportFile(fd, format, master, password.takeIf { encrypted }, confirm.takeIf { encrypted }, day)
                master = ""
                password = ""
                confirm = ""
                val left = if (done.left_out > 0) " ${done.left_out} left out: they need a newer app." else ""
                onNotice("Exported ${done.items} items from ${done.vaults} ${if (done.vaults == 1) "vault" else "vaults"}.$left")
                onBack()
            } catch (e: Exception) {
                // Nothing usable was written: take the empty file away again.
                runCatching { DocumentsContract.deleteDocument(context.contentResolver, uri) }
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    PageScreen(
        "Export your vaults", onBack, backLabel = "Settings", form = true,
        footer = {
            BigButton(
                if (busy) "Preparing the file…" else "Choose where to save it",
                {
                    save(
                        if (encrypted) "BlackBoxus export $day.blackboxus" else "BlackBoxus export $day UNENCRYPTED.csv",
                    )
                },
                enabled = !busy && ready, flow = true,
            )
        },
    ) {
        PageLede("A copy of every vault you can open, in one file: a backup to keep, or a way to move to another account or app.", form = true)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Choice("Encrypted (.blackboxus) · recommended", "Locked with an export password you choose now. Only BlackBoxus can open it.", encrypted) { format = "encrypted" }
            Choice("Plain CSV", "For moving to another password manager. Not encrypted.", !encrypted) { format = "csv" }
        }
        Field(master, { master = it }, label = "Your master password, to confirm it's you", password = true, enabled = !busy)
        if (encrypted) {
            NewPassword(email, password, { password = it }, confirm, { confirm = it }, { ok = it }, enabled = !busy, label = "Export password", big = false)
            Text(
                "Use a different password from your master password, and keep it with the file's location. Without it the file can't be opened, by anyone.",
                style = Type.small,
            )
        } else {
            Note("Anyone who gets the CSV can read every password in it. Import it right away, then delete it.", warn = true)
            Row(
                Modifier.fillMaxWidth().clickable(role = Role.Checkbox) { understood = !understood },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Checkbox(understood, { understood = it })
                Text("I understand this file isn't encrypted", style = Type.body)
            }
        }
        ErrorText(error)
    }
}

@Composable
private fun Choice(main: String, sub: String, on: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(if (on) Color(0x14FF6A1A) else Palette.panel)
            .border(if (on) 2.dp else 1.dp, if (on) Palette.accent else Palette.line, shape)
            .clickable(role = Role.RadioButton, onClick = onClick).padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Radio(on)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(main, style = Type.rowMain)
            Text(sub, style = Type.small)
        }
    }
}
