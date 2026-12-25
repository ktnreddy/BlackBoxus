package io.github.ktnreddy.blackboxus.widgets

import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.AreaField
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.screens.Hair
import io.github.ktnreddy.blackboxus.ui.screens.ScanOverlay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * What Drop in opens: something goes in and nothing comes out, so it never
 * asks to unlock. It's sealed at once to the account's own public key
 * (docs/spec/06-items.md, 6.12), and only opening the vaults can read it.
 */
class DropInActivity : UnlockingSheet() {
    internal enum class At { Choose, Note, Password, Done }

    private var at by mutableStateOf(At.Choose)
    private var scanning by mutableStateOf(false)
    private var busy by mutableStateOf(false)
    private var error by mutableStateOf<String?>(null)

    private val pick = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        lifecycleScope.launch {
            runCatching { Api.systemScreenClosed() }
            if (uri != null) drop { withContext(Dispatchers.IO) { file(uri) } }
        }
    }

    override suspend fun begin() {
        val signedIn = app.started && runCatching { Api.status().account != null }.getOrDefault(false)
        if (!signedIn) return fail(getString(R.string.widget_signed_out))
        if (!runCatching { Api.dropsWaiting().ready }.getOrDefault(false)) return fail(getString(R.string.drop_not_ready))
        show()
        choose(intent.action)
    }

    /** Never asked to unlock, so there's nothing to do once open. */
    override suspend fun opened(status: AppStatus) = Unit

    private fun choose(what: String?) {
        error = null
        when (what) {
            NOTE -> at = At.Note
            PASSWORD -> at = At.Password
            CODE -> scanning = true
            FILE -> lifecycleScope.launch {
                runCatching { Api.systemScreenOpened() }
                pick.launch(arrayOf("*/*"))
            }
        }
    }

    private suspend fun file(uri: Uri) {
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "File"
        val fd = contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: error("no file")
        Api.dropInFile(name, fd)
    }

    private suspend fun drop(what: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        runCatching { what() }
            .onSuccess {
                at = At.Done
                withContext(Dispatchers.IO) { Widgets.drawDrop(applicationContext) }
            }
            .onFailure { error = errorMessage(it) }
        busy = false
    }

    private fun dropText(kind: String, text: String) {
        lifecycleScope.launch { drop { Api.dropIn(kind, text) } }
    }

    @Composable
    override fun ColumnScope.Content() = DropPart(
        at, busy, error,
        onChoose = ::choose,
        onText = ::dropText,
        onMore = { error = null; at = At.Choose },
        onClose = ::finish,
    )

    @Composable
    override fun Over() {
        if (!scanning) return
        ScanOverlay(
            onScanned = { text ->
                if (scanning) {
                    scanning = false
                    dropText("code", text)
                }
            },
            onClose = { why ->
                scanning = false
                error = why
            },
            denied = stringResource(R.string.drop_camera),
        )
    }

    companion object {
        const val CHOOSE = "io.github.ktnreddy.blackboxus.DROP"
        const val NOTE = "io.github.ktnreddy.blackboxus.DROP_NOTE"
        const val PASSWORD = "io.github.ktnreddy.blackboxus.DROP_PASSWORD"
        const val CODE = "io.github.ktnreddy.blackboxus.DROP_CODE"
        const val FILE = "io.github.ktnreddy.blackboxus.DROP_FILE"
    }
}

/** The sheet, wherever it's [at]. */
@Composable
internal fun ColumnScope.DropPart(
    at: DropInActivity.At,
    busy: Boolean,
    error: String?,
    onChoose: (String) -> Unit,
    onText: (String, String) -> Unit,
    onMore: () -> Unit,
    onClose: () -> Unit,
) {
    // Only while this sheet is open; never saved with the screen.
    var text by remember(at) { mutableStateOf("") }
    Text(stringResource(R.string.widget_drop), style = Type.rowMain)
    when (at) {
        DropInActivity.At.Choose -> {
            Text(stringResource(R.string.drop_locked), style = Type.note)
            ErrorText(error)
            Gap(2.dp)
            Choice(AppIcon.Note, R.string.drop_note, !busy) { onChoose(DropInActivity.NOTE) }
            Hair()
            Choice(AppIcon.Key, R.string.drop_password, !busy) { onChoose(DropInActivity.PASSWORD) }
            Hair()
            Choice(AppIcon.Scan, R.string.drop_code, !busy) { onChoose(DropInActivity.CODE) }
            Hair()
            Choice(AppIcon.File, R.string.drop_file, !busy) { onChoose(DropInActivity.FILE) }
        }
        DropInActivity.At.Note, DropInActivity.At.Password -> {
            val password = at == DropInActivity.At.Password
            Text(stringResource(R.string.drop_locked), style = Type.note)
            ErrorText(error)
            val put = { if (!busy && text.isNotBlank()) onText(if (password) "password" else "note", text) }
            if (password) {
                Field(
                    text, { text = it }, Modifier.fillMaxWidth(), placeholder = stringResource(R.string.drop_password),
                    password = true, imeAction = ImeAction.Done, onDone = { put() },
                )
            } else {
                AreaField(text, { text = it }, Modifier.fillMaxWidth(), placeholder = stringResource(R.string.drop_note), mono = false)
            }
            BigButton(stringResource(R.string.drop_button), { put() }, Modifier.fillMaxWidth(), enabled = !busy && text.isNotBlank())
        }
        DropInActivity.At.Done -> {
            Text(stringResource(R.string.drop_done), style = Type.note)
            Gap(4.dp)
            BigButton(stringResource(R.string.drop_more), onMore, Modifier.fillMaxWidth())
            BigButton(stringResource(R.string.passkeys_close), onClose, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
        }
    }
}

@Composable
private fun Choice(icon: AppIcon, name: Int, enabled: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        AppIconView(icon, size = 22.dp, tint = Palette.accent)
        Text(stringResource(name), style = Type.body, modifier = Modifier.weight(1f))
        AppIconView(AppIcon.Next, size = 18.dp, tint = Palette.muted)
    }
}
