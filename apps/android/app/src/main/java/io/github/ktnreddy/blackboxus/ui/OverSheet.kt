package io.github.ktnreddy.blackboxus.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.SaveTarget
import io.github.ktnreddy.blackboxus.core.SaveTo
import io.github.ktnreddy.blackboxus.ui.screens.Dropdown

/** A sheet of ours over another app or the home screen, in its own activity. */
@Composable
fun OverSheet(onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    BackHandler { onClose() }
    Box(
        Modifier.fillMaxSize().background(Color(0x99000000))
            .clickable(remember { MutableInteractionSource() }, null, onClick = onClose),
        contentAlignment = Alignment.BottomCenter,
    ) {
        Column(
            Modifier.widthIn(max = 560.dp).fillMaxWidth()
                .background(Palette.panel, RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                .clickable(remember { MutableInteractionSource() }, null) {}
                .navigationBarsPadding().imePadding()
                .padding(start = 24.dp, end = 24.dp, top = 28.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            content = content,
        )
    }
}

/**
 * Unlocking inside an [OverSheet]: the fingerprint, asked for once by
 * itself, or the master password.
 */
@Composable
fun ColumnScope.UnlockPart(
    email: String,
    fingerprint: Boolean,
    error: String?,
    busy: Boolean,
    onFingerprint: () -> Unit,
    onPassword: (String) -> Unit,
) {
    var password by remember { mutableStateOf("") }
    Text(stringResource(R.string.passkeys_unlock_title), style = Type.rowMain)
    Text(stringResource(R.string.passkeys_unlock_as, email), style = Type.small)
    Gap(6.dp)
    if (fingerprint) {
        BigButton(stringResource(R.string.autofill_use_fingerprint), onFingerprint, Modifier.fillMaxWidth(), enabled = !busy)
        LaunchedEffect(Unit) { onFingerprint() }
    }
    ErrorText(error)
    Field(
        password,
        { password = it },
        Modifier.fillMaxWidth(),
        placeholder = stringResource(R.string.autofill_master_password),
        password = true,
        imeAction = ImeAction.Done,
        onDone = { onPassword(password).also { password = "" } },
    )
    BigButton(
        stringResource(R.string.autofill_unlock),
        { onPassword(password).also { password = "" } },
        Modifier.fillMaxWidth(),
        kind = if (fingerprint) ButtonKind.Ghost else ButtonKind.Primary,
        enabled = !busy && password.isNotEmpty(),
    )
}

/**
 * Which vault something new goes to, as a dropdown, and who else sees it
 * there. Nothing with a single vault, unless that one is shared.
 */
@Composable
fun SaveToRow(to: SaveTo, into: SaveTarget?, onPick: (SaveTarget) -> Unit) {
    if (to.vaults.size > 1) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.passkeys_in_vault), style = Type.label)
            Dropdown(
                label = stringResource(R.string.passkeys_in_vault),
                shown = into?.name ?: stringResource(R.string.save_to_choose),
                options = to.vaults.map { it.id to it.name },
                on = false,
                onPick = { id -> to.vaults.firstOrNull { it.id == id }?.let(onPick) },
            )
        }
    }
    if (into?.shared == true) Text(stringResource(R.string.save_to_shared, into.name), style = Type.small)
}
