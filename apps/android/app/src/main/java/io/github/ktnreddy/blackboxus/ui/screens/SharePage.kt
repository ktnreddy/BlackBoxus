package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.LookedUp
import io.github.ktnreddy.blackboxus.core.MemberView
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.IconButton
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.tintFor
import kotlinx.coroutines.launch

private val ROLES = mapOf("owner" to "Owner", "editor" to "Can edit", "viewer" to "Can view")

/** `SharePage.svelte`: a vault's members, and sharing it with someone. */
@Composable
fun SharePage(
    vault: VaultSummary,
    onBack: () -> Unit,
    onNotice: (String) -> Unit,
    onChanged: () -> Unit,
    preview: List<MemberView>? = null,
) {
    val scope = rememberCoroutineScope()
    var members by remember { mutableStateOf(preview ?: emptyList()) }
    var sharingId by remember { mutableStateOf("") }
    var role by remember { mutableStateOf("editor") }
    var found by remember { mutableStateOf<LookedUp?>(null) }
    var comparing by remember { mutableStateOf<LookedUp?>(null) }
    var selected by remember { mutableStateOf<String?>(null) }
    var confirming by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val owner = members.any { it.you && it.role == "owner" }

    if (preview == null) LaunchedEffect(vault.id) {
        runCatching { Api.vaultMembers(vault.id) }.onSuccess { members = it }.onFailure { error = errorMessage(it) }
    }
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
    fun lookUp() {
        if (sharingId.isBlank()) return
        run {
            comparing = null
            found = Api.lookUpMember(vault.id, sharingId.trim())
        }
    }

    PageScreen("Members", onBack, backLabel = vault.name) {
        if (owner) {
            Field(
                sharingId, { sharingId = it }, placeholder = "Add someone by sharing ID", mono = true, enabled = !busy,
                imeAction = androidx.compose.ui.text.input.ImeAction.Search, onDone = ::lookUp,
                trailing = { IconButton(AppIcon.Plus, "Look up", ::lookUp, filled = true, enabled = !busy && sharingId.isNotBlank()) },
            )
        }
        ErrorText(error)
        BoxCard {
            members.forEachIndexed { n, m ->
                if (n > 0) Hair()
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button) {
                        selected = if (selected == m.sharing_id) null else m.sharing_id
                        confirming = false
                    }.padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    val letter = if (m.you) "Y" else m.sharing_id.split("-").getOrNull(1)?.firstOrNull()?.uppercase() ?: "?"
                    Box(Modifier.size(40.dp).clip(CircleShape).background(Palette.panel2), contentAlignment = Alignment.Center) {
                        Text(letter, style = Type.rowMain.copy(color = tintFor(m.sharing_id), fontWeight = FontWeight.SemiBold))
                    }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(if (m.you) "You" else m.sharing_id, style = if (m.you) Type.rowMain else Type.mono(15), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(if (m.you) m.sharing_id else "Sharing ID", style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    Text(ROLES[m.role] ?: m.role, style = Type.label)
                    AppIconView(AppIcon.Next, size = 16.dp, tint = Palette.muted)
                }
                if (selected == m.sharing_id) {
                    FlowRow(
                        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 14.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (!m.you) {
                            Pill("Safety number", enabled = !busy, color = Palette.text) {
                                run {
                                    found = null
                                    comparing = Api.compareSafetyNumber(m.sharing_id)
                                }
                            }
                        }
                        if (owner && !m.you) {
                            for (r in listOf("editor", "viewer")) {
                                if (m.role != r) {
                                    Pill("Make “${ROLES[r]}”", enabled = !busy, color = Palette.text) {
                                        run {
                                            members = Api.changeMemberRole(vault.id, m.sharing_id, r)
                                            selected = null
                                            onNotice("Role changed.")
                                        }
                                    }
                                }
                            }
                            Pill(if (confirming) "Tap again to remove" else "Remove", enabled = !busy, color = Colors.errorText, line = Color(0x66FCA5A5)) {
                                if (!confirming) {
                                    confirming = true
                                } else {
                                    run {
                                        members = Api.removeMember(vault.id, m.sharing_id)
                                        selected = null
                                        onNotice("Removed. The vault key was replaced and items re-encrypted.")
                                    }
                                }
                            }
                        }
                        if (m.you && !owner) {
                            Pill(if (confirming) "Tap again to leave" else "Leave this vault", enabled = !busy, color = Colors.errorText, line = Color(0x66FCA5A5)) {
                                if (!confirming) {
                                    confirming = true
                                } else {
                                    run {
                                        Api.leaveVault(vault.id)
                                        onNotice("You left ${vault.name}.")
                                        onChanged()
                                        onBack()
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        found?.let { f ->
            NumberCard("Check their safety number", f, "Compare it with them in person or on a call before you share. If it matches, nobody slipped in their own key.") {
                Segments(listOf("editor" to "Can edit", "viewer" to "Can view"), role) { role = it }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BigButton("Doesn't match", {
                        found = null
                        sharingId = ""
                        onNotice("Not shared. Check the sharing ID with them again.")
                    }, kind = ButtonKind.Ghost, enabled = !busy, modifier = Modifier.weight(1f))
                    BigButton("It matches", {
                        run {
                            members = Api.shareVault(vault.id, f.sharing_id, role)
                            found = null
                            sharingId = ""
                            onNotice("Shared ${vault.name}. They'll be asked to accept it.")
                            onChanged()
                        }
                    }, enabled = !busy, modifier = Modifier.weight(1f))
                }
            }
        }
        comparing?.let { c -> NumberCard("Safety number", c, "It should match what they see for you.") {} }
        if (owner) {
            Text(
                "Removing someone replaces the vault key, so they can't read anything added later. Change passwords they could see.",
                style = Type.small.copy(lineHeight = 1.5.em), modifier = Modifier.padding(horizontal = 8.dp),
            )
        }
    }
}

@Composable
private fun NumberCard(title: String, found: LookedUp, body: String, extra: @Composable () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Colors.accentLine, shape).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(title, style = Type.rowMain)
        Text(found.safety_number.joinToString(" "), style = Type.mono(20).copy(letterSpacing = 1.sp, lineHeight = 1.5.em))
        Text(body, style = Type.small.copy(lineHeight = 1.45.em))
        extra()
    }
}
