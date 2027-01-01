package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.AccountChoice
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.passkeys.Transfer
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.SheetAction
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch

/** The most accounts one phone can hold. */
private const val MAX_ACCOUNTS = 5

/**
 * The accounts on this phone: tap one to switch to it, which locks the one
 * in use. Only one is ever open, and autofill offers only its logins.
 */
@Composable
internal fun AccountsSheet(accounts: List<AccountChoice>, onChange: (AppStatus) -> Unit, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }

    fun run(work: suspend () -> AppStatus) {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                val next = work()
                // The other account's transfer entry goes; this one's is
                // offered again once unlocked.
                runCatching { Transfer.withdraw(context) }
                onClose()
                onChange(next)
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    Sheet(onClose, gap = 4.dp) {
        Text("Accounts", style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(horizontal = 12.dp))
        Text(
            "Switching locks the account you're using. Autofill fills only from the one in use.",
            style = Type.small, modifier = Modifier.padding(start = 12.dp, end = 12.dp, top = 4.dp, bottom = 8.dp),
        )
        for (a in accounts) {
            SheetAction(
                a.email, if (a.active) AppIcon.Check else AppIcon.Users,
                { if (a.active) onClose() else run { Api.switchAccount(a.id) } },
                accent = a.active, enabled = !busy, note = if (a.active) "In use" else null,
            )
        }
        if (accounts.size < MAX_ACCOUNTS && accounts.any { it.active }) {
            SheetAction("Add another account", AppIcon.UserPlus, { run { Api.addAccount() } }, enabled = !busy)
        }
        ErrorText(error)
    }
}
