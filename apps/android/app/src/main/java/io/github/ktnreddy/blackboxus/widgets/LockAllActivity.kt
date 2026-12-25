package io.github.ktnreddy.blackboxus.widgets

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * What Lock everywhere opens. Telling the other devices takes the account's
 * session, which is only there while unlocked, so a locked phone asks for
 * the fingerprint first. Then this phone locks too.
 */
class LockAllActivity : UnlockingSheet() {
    private var told by mutableStateOf(false)

    override suspend fun opened(status: AppStatus) {
        told = runCatching { tell() }.isSuccess
        // Locked either way: that needs nobody else.
        withContext(Dispatchers.IO) { Core.invoke("lock_now", "{}") }
        show()
    }

    private suspend fun tell() = try {
        Api.lockOtherDevices()
    } catch (e: CoreException) {
        if (e.code != "offline") throw e
        // It may only have been offline when it was last opened.
        Api.sync()
        Api.lockOtherDevices()
    }

    @Composable
    override fun ColumnScope.Content() = LockedPart(told, ::finish)
}

/** How it went. */
@Composable
internal fun ColumnScope.LockedPart(told: Boolean, onClose: () -> Unit) {
    Text(stringResource(R.string.widget_lock_all), style = Type.rowMain)
    Text(stringResource(if (told) R.string.widget_lock_all_done else R.string.widget_lock_all_failed), style = Type.note)
    Gap(8.dp)
    BigButton(stringResource(R.string.passkeys_close), onClose, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
}
