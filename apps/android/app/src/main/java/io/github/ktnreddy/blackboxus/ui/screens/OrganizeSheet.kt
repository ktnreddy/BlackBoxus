package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Moved
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.SheetAction
import io.github.ktnreddy.blackboxus.ui.SmallButton
import io.github.ktnreddy.blackboxus.ui.Type

/**
 * Tags the picked items or moves them to another vault. [tags] are the
 * ones in use, or null to offer only moving (one item is tagged by
 * editing it).
 */
@Composable
internal fun OrganizeSheet(
    title: String,
    tags: List<String>?,
    vaults: List<VaultSummary>,
    offline: Boolean,
    onTag: (String) -> Unit,
    onMove: (VaultSummary) -> Unit,
    onClose: () -> Unit,
) {
    Sheet(onClose, gap = 4.dp) {
        val sheet = this
        val heading = Modifier.padding(start = 12.dp, end = 8.dp, top = 14.dp, bottom = 4.dp)
        Text(title, style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(start = 12.dp, end = 8.dp))
        androidx.compose.foundation.layout.Column {
            if (tags != null) {
                var typed by remember { mutableStateOf("") }
                val add = { if (typed.isNotBlank()) sheet.close { onTag(typed.trim()) } }
                Text("Add a tag", style = Type.label, modifier = heading)
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Field(
                        typed, { typed = it }, Modifier.weight(1f), placeholder = "New tag",
                        capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done, onDone = add,
                    )
                    SmallButton("Add", add, Modifier.heightIn(min = 48.dp), enabled = typed.isNotBlank())
                }
                for (tag in tags) SheetAction(tag, AppIcon.Tag, { sheet.close { onTag(tag) } })
            }
            Text("Move to another vault", style = Type.label, modifier = heading)
            if (offline) {
                Text("Moving needs a connection.", style = Type.small, modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
            } else if (vaults.isEmpty()) {
                Text("You have no other vault you can add to.", style = Type.small, modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
            }
            for (v in vaults) {
                SheetAction(v.name, AppIcon.Vault, { sheet.close { onMove(v) } }, enabled = !offline, note = if (v.shared) "Shared" else null)
            }
            if (!offline && vaults.any { it.shared }) {
                Text(
                    "People in a shared vault see what you move there. An item's history doesn't go along.",
                    style = Type.small, modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }
    }
}

/** What a move says when it's done. */
internal fun movedText(done: Moved, vault: String): String {
    val moved = if (done.moved == 1) "1 item moved to $vault" else "${done.moved} items moved to $vault"
    if (done.with_files == 0) return moved
    val stayed = if (done.with_files == 1) "1 item with files stayed" else "${done.with_files} items with files stayed"
    return if (done.moved == 0) "$stayed: files can't be moved yet" else "$moved. $stayed: files can't be moved yet"
}
