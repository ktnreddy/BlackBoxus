package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateIntAsState
import androidx.compose.animation.core.tween
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.CardDue
import io.github.ktnreddy.blackboxus.core.Finding
import io.github.ktnreddy.blackboxus.core.Health
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import java.text.DateFormat
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.util.Date

private enum class Kind(val title: String, val icon: AppIcon, val tone: Tone) {
    Leaked("Leaked passwords", AppIcon.Alert, Tone.Red),
    Reused("Reused passwords", AppIcon.Repeat, Tone.Amber),
    Weak("Weak passwords", AppIcon.LockOpen, Tone.Amber),
    Due("Due for a change", AppIcon.Clock, Tone.Amber),
    TwoStep("Two-step login available", AppIcon.Phone, Tone.Soft),
    Insecure("Websites without https", AppIcon.Link, Tone.Amber),
    Cards("Running out", AppIcon.Card, Tone.Amber),
}

/** Kinds listed only when there are some. */
private val WHEN_ANY = setOf(Kind.Due, Kind.Insecure, Kind.Cards)

/** One row of a kind's page: its item, and what's said and done about it. */
private data class Entry(val vault: String, val item: String, val title: String, val sub: String)

private enum class Tone(val fill: Color, val ink: Color, val countFill: Color) {
    Red(Color(0x1FFCA5A5), Colors.errorText, Color(0x29FCA5A5)),
    Amber(Color(0x24FF6A1A), Palette.accentSoft, Color(0x2EFF6A1A)),
    Soft(Palette.panel2, Palette.soft, Palette.panel2),
}

private fun has(f: Finding, k: Kind) = when (k) {
    Kind.Leaked -> f.leaked != null
    Kind.Reused -> f.reused > 0
    Kind.Due -> f.due != null
    Kind.Weak -> f.weak
    Kind.TwoStep, Kind.Insecure, Kind.Cards -> false
}

private fun count(h: Health?, k: Kind) = when {
    h == null -> 0
    k == Kind.TwoStep -> h.two_step.size
    k == Kind.Insecure -> h.insecure.size
    k == Kind.Cards -> h.cards.size
    else -> h.findings.count { has(it, k) }
}

private fun desc(h: Health?, k: Kind, n: Int) = when (k) {
    Kind.Leaked -> if (h != null && !h.leaks_checked) "Not checked yet" else "Seen in known data breaches"
    Kind.Reused -> if (n == 0) "Every login has its own" else "Same password on $n sites"
    Kind.TwoStep -> "Sites where you can add a one-time code"
    Kind.Due -> "Change-by dates that have come or come soon"
    Kind.Weak -> "Short or easy to guess"
    Kind.Insecure -> "Others on the network can read what's sent"
    Kind.Cards -> "Cards and documents, within two months"
}

private fun dueText(f: Finding): String {
    val due = f.due?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return ""
    val day = due.format(DateTimeFormatter.ofPattern("d MMM"))
    return if (f.overdue) "Was due $day" else "Change by $day"
}

private fun cardText(c: CardDue): String {
    c.date?.let { date ->
        val day = runCatching { LocalDate.parse(date) }.getOrNull()?.format(DateTimeFormatter.ofPattern("d MMM yyyy")) ?: return ""
        return if (c.expired) "Ran out on $day" else "Runs out on $day"
    }
    val month = runCatching { YearMonth.parse(c.month) }.getOrNull() ?: return ""
    val name = month.format(DateTimeFormatter.ofPattern("MMM yyyy"))
    return if (c.expired) "Expired in $name" else "Expires at the end of $name"
}

/** The score's colour: the app's orange, red only when it's poor. */
internal fun scoreColour(score: Int): androidx.compose.ui.graphics.Color =
    if (score >= 50) Palette.accent else Palette.danger

/**
 * `SecurityTab.svelte`: a score, the kinds of problem with how many of
 * each, and a page listing each kind's logins to fix.
 */
@Composable
fun SecurityTab(
    vaults: List<VaultSummary>,
    onOpen: (vault: String, item: String) -> Unit,
    preview: Health? = null,
) {
    var health by remember { mutableStateOf(preview) }
    var checking by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var checkedAt by remember { mutableStateOf<Long?>(null) }
    var list by remember { mutableStateOf<Kind?>(null) }

    // A quick check on this phone first, then the leak check, which asks
    // Have I Been Pwned with only a 5-character hash prefix per password.
    // Checks again after a save, when the vault list is replaced.
    if (preview == null) {
        LaunchedEffect(vaults) {
            checking = true
            error = ""
            try {
                health = Api.passwordHealth(false)
                checkedAt = System.currentTimeMillis()
                health = Api.passwordHealth(true)
                checkedAt = System.currentTimeMillis()
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                checking = false
            }
        }
    }
    BackHandler(enabled = list != null) { list = null }

    val h = health
    val problems = h?.findings?.count { it.weak || it.reused > 0 || it.leaked != null || it.overdue } ?: 0
    val verdict = when {
        h == null -> if (checking) "Checking…" else ""
        h.logins == 0 -> "Nothing to check yet"
        h.score >= 90 -> "Looking good"
        h.score >= 60 -> "Good, with a few fixes"
        else -> "Needs attention"
    }

    Column(Modifier.fillMaxSize()) {
        TabTitle("Security")
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 18.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            val shape = RoundedCornerShape(22.dp)
            Row(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(20.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                // The score counts up as it arrives, in the colour of how good it is.
                // No logins yet: nothing to score, rather than a perfect 100.
                val empty = h != null && h.logins == 0
                val target = if (empty) 0 else h?.score ?: 0
                val drawn by animateIntAsState(target, tween(900, easing = FastOutSlowInEasing), label = "score")
                val tone by animateColorAsState(scoreColour(target), tween(400), label = "tone")
                Box(Modifier.size(92.dp).semantics { contentDescription = "Score ${h?.score ?: 0} out of 100" }, contentAlignment = Alignment.Center) {
                    Canvas(Modifier.size(92.dp)) {
                        val stroke = 8.dp.toPx()
                        val r = 42.dp.toPx()
                        val topLeft = androidx.compose.ui.geometry.Offset(center.x - r, center.y - r)
                        val size = androidx.compose.ui.geometry.Size(r * 2, r * 2)
                        drawCircle(Palette.line, radius = r, style = Stroke(stroke))
                        drawArc(tone, -90f, 360f * drawn / 100f, false, topLeft, size, style = Stroke(stroke, cap = androidx.compose.ui.graphics.StrokeCap.Round))
                    }
                    Text(if (h == null || empty) "–" else "$drawn", style = Type.body.copy(fontSize = 28.sp, fontWeight = FontWeight.Medium))
                }
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(verdict, style = Type.body.copy(fontSize = 18.sp, fontWeight = FontWeight.Medium))
                    if (h != null) {
                        val at = checkedAt
                        val tail = when {
                            checking -> " Checking for leaks…"
                            at != null -> " Checked today, ${DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(at)).lowercase()}."
                            else -> ""
                        }
                        Text(if (h.logins == 0) "Logins you add are checked here." else "$problems of ${h.logins} logins need attention.$tail", style = Type.label.copy(lineHeight = 1.45.em))
                    }
                }
            }

            ErrorText(error)

            BoxCard {
                Kind.entries.filter { it !in WHEN_ANY || count(h, it) > 0 }.forEachIndexed { i, k ->
                    if (i > 0) Hair()
                    val n = count(h, k)
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 73.dp).clickable(enabled = n > 0, role = Role.Button) { list = k }.padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Box(Modifier.size(42.dp).clip(RoundedCornerShape(12.dp)).background(k.tone.fill), contentAlignment = Alignment.Center) {
                            AppIconView(k.icon, size = 21.dp, weight = 1.8f, tint = k.tone.ink)
                        }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(k.title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(desc(h, k, n), style = Type.small)
                        }
                        val zero = n == 0
                        Box(
                            Modifier.widthIn(min = 28.dp).height(28.dp).clip(CircleShape)
                                .background(if (zero) Palette.panel2 else k.tone.countFill).padding(horizontal = 9.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text("$n", style = Type.body.copy(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (zero) Palette.soft else k.tone.ink))
                        }
                    }
                }
            }

            val worst = h?.findings?.firstOrNull { it.leaked != null }
            if (worst != null) {
                val s = RoundedCornerShape(20.dp)
                Column(
                    Modifier.fillMaxWidth().clip(s).background(Colors.warnFill).border(1.dp, Colors.accentLine, s).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Initial(worst.title)
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(worst.title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("Found in a data breach", style = Type.small.copy(color = Colors.errorText))
                        }
                    }
                    WideButton("Change this password", null, accent = true, modifier = Modifier.fillMaxWidth().heightIn(max = 48.dp)) { onOpen(worst.vault, worst.item) }
                }
            }

            Text(
                "Leak checks use Have I Been Pwned. Only the first 5 characters of a one-way scrambled copy of each password leave your phone, never the password.",
                style = Type.small.copy(fontSize = 12.sp, lineHeight = 1.5.em, color = Color(0xFF71717A)),
                modifier = Modifier.padding(horizontal = 8.dp),
            )
        }
    }

    val k = list
    if (k != null && h != null) {
        // The phone's language, read so the screen follows a change to it.
        val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
        val rows = when (k) {
            Kind.TwoStep -> h.two_step.map { Entry(it.vault, it.item, it.title, it.site) }
            Kind.Insecure -> h.insecure.map { Entry(it.vault, it.item, it.title, it.site) }
            Kind.Cards -> h.cards.map { Entry(it.vault, it.item, it.title, cardText(it)) }
            else -> h.findings.filter { has(it, k) }.map { f ->
                val sub = when (k) {
                    Kind.Leaked -> "Seen ${String.format(locale, "%,d", f.leaked ?: 0)} times in breaches"
                    Kind.Due -> dueText(f)
                    else -> f.subtitle.ifEmpty { f.vault_name }
                }
                Entry(f.vault, f.item, f.title, sub)
            }
        }
        PageScreen(k.title, onBack = { list = null }, backLabel = "Security") {
            PageLede(
                when (k) {
                    Kind.TwoStep -> "These sites can ask for a one-time code as well as your password, so a stolen password alone isn't enough. Turn it on in the site's security settings, then add the setup key here."
                    Kind.Reused -> "If one of these sites is breached, attackers will try the same password on the others. Give each one its own."
                    Kind.Leaked -> "These passwords are in lists attackers use. Change them first."
                    Kind.Due -> "You asked to change these passwords by a date that has come, or comes within 30 days."
                    Kind.Weak -> "These are short or easy to guess. A generated password is much stronger."
                    Kind.Insecure -> "These websites are saved with http, so others on the network can read a password sent to them. If the site works with https, change the address."
                    Kind.Cards -> "These have run out, or will within two months."
                },
            )
            GroupLabel(
                when (k) {
                    Kind.TwoStep, Kind.Insecure -> "${rows.size} ${if (rows.size == 1) "site" else "sites"}"
                    Kind.Cards -> "${rows.size} ${if (rows.size == 1) "item" else "items"}"
                    Kind.Reused -> "These ${rows.size} share passwords"
                    else -> "${rows.size} to fix"
                },
            )
            BoxCard {
                val action = when (k) {
                    Kind.TwoStep -> "Set up"
                    Kind.Cards -> "Update"
                    else -> "Fix"
                }
                rows.forEachIndexed { i, r ->
                    if (i > 0) Hair()
                    FixRow(r.title, r.sub, action) { onOpen(r.vault, r.item) }
                }
            }
            PageNote(
                when (k) {
                    Kind.TwoStep -> "Set up opens the login for editing. Add one-time code, then paste the setup key the site shows."
                    Kind.Insecure -> "Fix opens the login for editing. Change http to https in its website."
                    Kind.Cards -> "Update opens it for editing. Type the new details, or delete it if you no longer use it."
                    else -> "Fix opens the login for editing. Change the password on the website first, then save the new one here."
                },
            )
        }
    }
}

@Composable
private fun Initial(title: String) {
    Box(Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(Palette.panel2), contentAlignment = Alignment.Center) {
        Text(title.firstOrNull()?.uppercase() ?: "?", style = Type.rowMain.copy(color = Palette.accentSoft, fontWeight = FontWeight.SemiBold))
    }
}

@Composable
private fun FixRow(title: String, sub: String, action: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 68.dp).padding(start = 16.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Initial(title)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(sub, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Pill(action, color = Palette.text, onClick = onClick)
    }
}
