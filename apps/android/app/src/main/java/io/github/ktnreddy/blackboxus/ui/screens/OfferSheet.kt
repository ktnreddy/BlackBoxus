package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.VaultOffer
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.core.errorMessage
import kotlinx.coroutines.launch

private val COULD = mapOf(
    "owner" to "See, change and share everything",
    "editor" to "See and change everything",
    "viewer" to "See everything, change nothing",
)

/** [OfferSheet] with what its buttons do. */
@Composable
internal fun OfferFlow(offer: VaultOffer, onAccepted: (List<VaultSummary>) -> Unit, onDeclined: () -> Unit, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    var number by remember { mutableStateOf<List<String>?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    fun run(task: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                task()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }
    OfferSheet(
        offer, number, busy, error,
        onCheck = { run { number = Api.compareSafetyNumber(offer.from).safety_number } },
        onAccept = { run { onAccepted(Api.acceptOffer(offer.vault)) } },
        onDecline = {
            run {
                Api.declineOffer(offer.vault)
                onDeclined()
            }
        },
        onClose = onClose,
    )
}

/**
 * A vault someone shares with this account, before it's accepted. Until
 * then it isn't in the list, isn't searched and never fills anything.
 */
@Composable
internal fun OfferSheet(
    offer: VaultOffer,
    number: List<String>?,
    busy: Boolean,
    error: String,
    onCheck: () -> Unit,
    onAccept: () -> Unit,
    onDecline: () -> Unit,
    onClose: () -> Unit,
) {
    var sure by remember { mutableStateOf(false) }
    Sheet(onClose, gap = 14.dp) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(
                Modifier.size(48.dp).clip(RoundedCornerShape(14.dp)).background(Colors.warnFill),
                contentAlignment = Alignment.Center,
            ) { AppIconView(AppIcon.Users, size = 24.dp, weight = 1.8f, tint = Palette.accentSoft) }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    offer.name, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium),
                )
                Text("Someone wants to share this vault with you", style = Type.small)
            }
        }
        val shape = RoundedCornerShape(20.dp)
        Column(Modifier.fillMaxWidth().clip(shape).background(Palette.panel2).border(1.dp, Palette.hair, shape)) {
            Fact("From this sharing ID", offer.from, mono = true)
            Hair()
            Fact("You will be able to", COULD[offer.role] ?: offer.role)
            Hair()
            Fact("In it now", "${count(offer.items, "item")}, ${count(offer.people, "other person", "other people")}")
            Hair()
            if (number == null) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(enabled = !busy, role = Role.Button, onClick = onCheck)
                        .padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Check it's really them", style = Type.body.copy(color = Palette.accentSoft), modifier = Modifier.weight(1f))
                    AppIconView(AppIcon.Next, size = 16.dp, tint = Palette.muted)
                }
            } else {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("Safety number", style = Type.rowMain)
                    Text(number.joinToString(" "), style = Type.mono(19).copy(letterSpacing = 1.sp, lineHeight = 1.5.em))
                    Text("Call them and compare. They see the same number for you in the vault's Members.", style = Type.small.copy(lineHeight = 1.45.em))
                }
            }
        }
        Text(
            "Accept only if you were expecting it. They chose the name, and everyone in the vault sees what you save there.",
            style = Type.note, modifier = Modifier.padding(horizontal = 8.dp),
        )
        ErrorText(error)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            BigButton("Accept", onAccept, enabled = !busy)
            BigButton(
                if (sure) "Tap again to decline" else "Decline", { if (sure) onDecline() else sure = true },
                kind = if (sure) ButtonKind.Danger else ButtonKind.Ghost, enabled = !busy,
            )
        }
    }
}

private fun count(n: Int, one: String, many: String = one + "s"): String = if (n == 1) "1 $one" else "$n $many"

@Composable
private fun Fact(label: String, value: String, mono: Boolean = false) = Column(
    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 11.dp),
    verticalArrangement = Arrangement.spacedBy(2.dp),
) {
    Text(label, style = Type.small)
    Text(value, style = if (mono) Type.mono(15) else Type.rowMain)
}
