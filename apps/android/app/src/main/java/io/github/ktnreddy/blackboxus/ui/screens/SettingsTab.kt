package io.github.ktnreddy.blackboxus.ui.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings as AndroidSettings
import android.view.autofill.AutofillManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.KitView
import io.github.ktnreddy.blackboxus.core.SaveTo
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.NewPassword
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.Switch
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.widgets.ComingSetupActivity
import io.github.ktnreddy.blackboxus.widgets.ComingWidget
import io.github.ktnreddy.blackboxus.widgets.DetailsSetupActivity
import io.github.ktnreddy.blackboxus.widgets.DetailsWidget
import io.github.ktnreddy.blackboxus.widgets.DrawnWidget
import io.github.ktnreddy.blackboxus.widgets.DropWidget
import io.github.ktnreddy.blackboxus.widgets.LockAllWidget
import io.github.ktnreddy.blackboxus.widgets.LockTile
import io.github.ktnreddy.blackboxus.widgets.NewPasswordWidget
import io.github.ktnreddy.blackboxus.widgets.PicksSetupActivity
import io.github.ktnreddy.blackboxus.widgets.PicksWidget
import io.github.ktnreddy.blackboxus.widgets.Widgets
import kotlinx.coroutines.launch

/** The pages Settings opens. */
/** The pages the Settings list opens. */
private enum class Area { Unlocking, Autofill, SignIn, Account, Widgets, Data, About }

private enum class Sub { Password, Email, NewSecretKey, NeverSave, TwoStep, History, Recovery, Kit, Trusted, AddDevice, Devices, Links, Import, Export, Feedback, Delete }

private val LOCK_CHOICES = listOf(0, 1, 5, 15, 60)

private fun lockLabel(m: Int) = when (m) {
    0 -> "Straight away"
    60 -> "After 1 hour"
    else -> "After $m minute${if (m == 1) "" else "s"}"
}

private fun lockTiny(m: Int) = when (m) {
    0 -> "At once"
    60 -> "1 hour"
    else -> "$m min"
}

/** The website's pages (app_core::api::SITE_PAGES). */
internal val SITE_PAGES = mapOf(
    "download" to "https://blackboxus.pages.dev/download",
    "whats-new" to "https://blackboxus.pages.dev/whats-new",
    "privacy" to "https://blackboxus.pages.dev/privacy",
    "security" to "https://blackboxus.pages.dev/security",
    "source" to "https://github.com/ktnreddy/BlackBoxus",
)

internal fun openPage(context: Context, page: String) {
    val url = SITE_PAGES[page] ?: return
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)) }
}

/**
 * A newer published version, asked about at most once a day unless [now]
 * (Settings › About › Check for updates). Throws if it can't be asked.
 */
private suspend fun updateCheck(context: Context, now: Boolean = false): String? {
    val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
    val at = prefs.getLong("at", 0)
    if (!now && System.currentTimeMillis() - at < 86_400_000) return prefs.getString("version", null)
    return Api.checkForUpdate().also {
        prefs.edit().putLong("at", System.currentTimeMillis()).putString("version", it).apply()
    }
}

/**
 * Whether BlackBoxus offers passkeys in Android's sign-in sheet, or null
 * before Android 14, which has no such sheet.
 */
private fun passkeysOn(context: Context): Boolean? {
    if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return null
    return runCatching {
        val manager = context.getSystemService(android.credentials.CredentialManager::class.java) ?: return null
        manager.isEnabledCredentialProviderService(
            android.content.ComponentName(context, io.github.ktnreddy.blackboxus.passkeys.CredentialService::class.java),
        )
    }.getOrNull()
}

/** Android's page for choosing password and passkey services. */
private fun openCredentialSettings(context: Context) {
    runCatching {
        context.startActivity(
            Intent("android.settings.CREDENTIAL_PROVIDER", Uri.parse("package:${context.packageName}")),
        )
    }.onFailure {
        runCatching { context.startActivity(Intent(AndroidSettings.ACTION_SETTINGS)) }
    }
}

/** Whether BlackBoxus is the phone's autofill service, or null if the phone has none. */
private fun autofillOn(context: Context): Boolean? = runCatching {
    val manager = context.getSystemService(AutofillManager::class.java) ?: return null
    if (!manager.isAutofillSupported) null else manager.hasEnabledAutofillServices()
}.getOrNull()

private const val CHROME = "com.android.chrome"

/**
 * Whether Chrome lets autofill services fill web pages ("Autofill using
 * another service"), or null if Chrome isn't installed or can't say.
 * Chrome's documented content provider; it answers with 0 or 1.
 */
private fun chromeThirdParty(context: Context): Boolean? = try {
    val uri = Uri.Builder().scheme("content")
        .authority("$CHROME.AutofillThirdPartyModeContentProvider").path("autofill_third_party_mode").build()
    context.contentResolver.query(uri, arrayOf("autofill_third_party_state"), null, null, null)?.use { c ->
        val column = c.getColumnIndex("autofill_third_party_state")
        if (column >= 0 && c.moveToFirst()) c.getInt(column) == 1 else null
    }
} catch (e: RuntimeException) {
    null
}

/** Opens Chrome's autofill settings, where another service can be chosen. */
private fun openChromeSettings(context: Context) {
    val intent = Intent(Intent.ACTION_APPLICATION_PREFERENCES)
        .addCategory(Intent.CATEGORY_DEFAULT).addCategory(Intent.CATEGORY_APP_BROWSER).addCategory(Intent.CATEGORY_PREFERENCE)
        .setPackage(CHROME)
    runCatching { context.startActivity(intent) }.onFailure {
        // Chrome too old for this: its app page instead.
        runCatching { context.startActivity(Intent(AndroidSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$CHROME"))) }
    }
}

/** Browsers' and apps' package names, as people know them. */
private val APP_NAMES = mapOf(
    "com.android.chrome" to "Chrome",
    "com.sec.android.app.sbrowser" to "Samsung Internet",
    "org.mozilla.firefox" to "Firefox",
    "com.brave.browser" to "Brave",
    "com.microsoft.emmx" to "Edge",
    "com.duckduckgo.mobile.android" to "DuckDuckGo",
)

/** What happened the last time Android asked about a form, in plain words. */
private fun autofillLast(context: Context): String {
    val last = io.github.ktnreddy.blackboxus.autofill.AutofillLog.last(context)
    val at = last.optLong("at")
    if (at == 0L) {
        return if (last.optLong("connected_at") == 0L) {
            "Android hasn't started BlackBoxus's autofill yet. Restart the phone, then tap a password field in any app."
        } else {
            "Android hasn't asked about any form yet. Tap a username or password field in another app."
        }
    }
    val pkg = last.optString("app")
    val app = APP_NAMES[pkg] ?: pkg
    val s = maxOf(0L, (System.currentTimeMillis() - at) / 1000)
    val ago = when {
        s < 60 -> "just now"
        s < 3600 -> "${s / 60} min ago"
        s < 86400 -> "${s / 3600} h ago"
        else -> day(at)
    }
    return when (last.optString("outcome")) {
        "offered" -> "Last: $app, $ago. “Fill with BlackBoxus” was offered."
        "no_fields" -> "Last: $app, $ago. No username or password field was found there, so nothing was offered."
        "error" -> "Last: $app, $ago. Something went wrong reading that form, so nothing was offered."
        else -> "Last: $app, $ago."
    }
}

/** Android's screen for choosing the autofill service, or its Settings if there's none. */
private fun openAutofillService(context: Context) {
    runCatching {
        context.startActivity(Intent(AndroidSettings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, Uri.parse("package:${context.packageName}")))
    }.onFailure {
        runCatching { context.startActivity(Intent(AndroidSettings.ACTION_SETTINGS)) }
    }
}

/** `SettingsTab.svelte` */
@Composable
fun SettingsTab(
    status: AppStatus,
    autoLockMinutes: Int,
    onAutoLock: (Int) -> Unit,
    onChange: (AppStatus, String?) -> Unit,
    onKit: (KitView) -> Unit,
    onNotice: (String) -> Unit,
    vaults: List<VaultSummary>,
    offline: Boolean,
    syncedAt: Long,
    syncing: Boolean,
    onSync: () -> Unit,
    preview: Boolean = false,
    /** Screenshots only: which page of the list starts open. */
    previewArea: String? = null,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var area by remember { mutableStateOf(previewArea?.let { Area.valueOf(it) }) }
    var sub by remember { mutableStateOf<Sub?>(null) }
    var lockSheet by remember { mutableStateOf(false) }
    var clipboardSheet by remember { mutableStateOf(false) }
    /** This phone's other settings: the clipboard, screenshots, never save. */
    var local by remember { mutableStateOf(io.github.ktnreddy.blackboxus.core.Settings()) }
    LaunchedEffect(preview) { if (!preview) runCatching { Api.settings() }.onSuccess { local = it } }
    var signOutSheet by remember { mutableStateOf(false) }
    var accountsSheet by remember { mutableStateOf(false) }
    if (accountsSheet) AccountsSheet(status.accounts, { onChange(it, null) }) { accountsSheet = false }
    var busy by remember { mutableStateOf(false) }
    var recoveryOn by remember { mutableStateOf<Boolean?>(null) }
    var contactSet by remember { mutableStateOf<Boolean?>(null) }
    var sharingId by remember { mutableStateOf("") }
    var newer by remember { mutableStateOf<String?>(null) }
    var updating by remember { mutableStateOf(false) }
    var checking by remember { mutableStateOf(false) }
    var autofill by remember { mutableStateOf(if (preview) false else autofillOn(context)) }
    var passkeysOn by remember { mutableStateOf(if (preview) false else passkeysOn(context)) }
    var chrome by remember { mutableStateOf(if (preview) null else chromeThirdParty(context)) }
    var lastFill by remember { mutableStateOf(if (preview) "" else autofillLast(context)) }

    if (!preview) {
        LaunchedEffect(Unit) {
            runCatching { Api.mySharingId() }.onSuccess { sharingId = it }
            newer = runCatching { updateCheck(context) }.getOrNull()
        }
        LaunchedEffect(offline, sub) {
            if (offline || sub != null) return@LaunchedEffect
            runCatching { Api.recoveryKeyStatus() }.onSuccess { recoveryOn = it }
            runCatching { Api.emergencyStatus() }.onSuccess { contactSet = it.contact != null }
        }
        // Checked again when the person comes back from the phone's settings.
        LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
            autofill = autofillOn(context)
            passkeysOn = passkeysOn(context)
            chrome = chromeThirdParty(context)
            lastFill = autofillLast(context)
        }
    }
    BackHandler(enabled = area != null && sub == null) { area = null }
    BackHandler(enabled = sub != null) { sub = null }

    val synced = when {
        offline -> "Offline · changes sync later"
        syncedAt == 0L -> "Syncing…"
        else -> {
            val minutes = (System.currentTimeMillis() - syncedAt) / 60_000
            if (minutes < 1) "Synced just now" else "Synced $minutes min ago"
        }
    }

    fun toggleFingerprint() {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val next = if (status.hello.enabled) Api.helloDisable() else Api.helloEnable()
                onChange(next, null)
                onNotice("Fingerprint unlock is ${if (next.hello.enabled) "on" else "off"}.")
            } catch (e: CoreException) {
                if (e.code != "hello_cancelled") onNotice(e.message)
            } catch (e: Exception) {
                onNotice(errorMessage(e))
            } finally {
                busy = false
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        TabTitle("Settings")
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            val shape = RoundedCornerShape(20.dp)
            Row(
                Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.hair, shape).padding(horizontal = 16.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Box(Modifier.size(44.dp).clip(CircleShape).background(Color(0x24FF6A1A)), contentAlignment = Alignment.Center) {
                    Text(
                        status.account?.email?.firstOrNull()?.uppercase() ?: "?",
                        style = Type.body.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = Palette.accentSoft),
                    )
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(status.account?.email ?: "", style = Type.rowMain, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(if (syncing) "Syncing…" else synced, style = Type.small)
                }
                Box(
                    Modifier.heightIn(min = 36.dp).clip(CircleShape).background(Palette.panel).border(1.dp, Palette.line, CircleShape)
                        .clickable(enabled = !syncing, role = Role.Button, onClick = onSync).padding(horizontal = 14.dp, vertical = 8.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        if (syncing) "Syncing…" else "Sync now",
                        style = Type.chip.copy(color = if (syncing) Palette.muted else Palette.text),
                    )
                }
            }

            newer?.let { v ->
                Group {
                    SetRow(
                        if (updating) "Downloading BlackBoxus $v…" else "BlackBoxus $v is available",
                        "Downloads it, checks it's the one we signed, then Android asks to install it. Your vaults stay as they are.",
                        enabled = !updating,
                    ) {
                        updating = true
                        scope.launch {
                            try {
                                if (Api.updateCheck() == null) {
                                    // This build can't install updates itself.
                                    openPage(context, "download")
                                } else if (!context.packageManager.canRequestPackageInstalls()) {
                                    onNotice("Allow BlackBoxus to install updates, then tap the update again.")
                                    runCatching {
                                        context.startActivity(
                                            Intent(AndroidSettings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")),
                                        )
                                    }
                                } else {
                                    io.github.ktnreddy.blackboxus.update.Updater.install(context)
                                }
                            } catch (e: Exception) {
                                onNotice(errorMessage(e))
                            } finally {
                                updating = false
                            }
                        }
                    }
                }
            }

            when {
                autofill == false -> Note(
                    "Autofill is off, so BlackBoxus can't fill passwords in other apps. Tap to turn it on.", warn = true,
                    modifier = Modifier.clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button) { openAutofillService(context) },
                )
                passkeysOn == false -> Note(
                    "Passkeys are off, so apps and sites can't use the passkeys in BlackBoxus. Tap to turn them on.", warn = true,
                    modifier = Modifier.clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button) { openCredentialSettings(context) },
                )
            }

            Group {
                val fingerprint = status.hello.available || status.hello.setup_needed
                AreaRow(
                    if (fingerprint) AppIcon.Fingerprint else AppIcon.Lock, "Unlocking",
                    if (fingerprint) "Fingerprint, lock timer, clipboard" else "Lock timer, clipboard, screenshots",
                    lockTiny(autoLockMinutes),
                ) { area = Area.Unlocking }
                autofill?.let { on ->
                    Hair()
                    AreaRow(
                        AppIcon.Key, "Autofill & passkeys", "Fill in apps, passkeys, never save",
                        if (!on) "Off" else if (passkeysOn == false) "Passkeys off" else "On",
                        warn = !on || passkeysOn == false,
                    ) { area = Area.Autofill }
                }
                Hair()
                AreaRow(AppIcon.Phone, "Sign-in & devices", "Two-step login, devices, history") { area = Area.SignIn }
                Hair()
                AreaRow(AppIcon.Users, "Switch account", "Or add another", if (status.accounts.size > 1) "${status.accounts.size}" else null) { accountsSheet = true }
                Hair()
                AreaRow(AppIcon.Shield, "Account", "Email, password, Emergency Kit, recovery") { area = Area.Account }
                Hair()
                AreaRow(AppIcon.Clock, "Widgets", "Quick picks, my details, lock tile") { area = Area.Widgets }
                Hair()
                AreaRow(AppIcon.File, "Data", "Import, export, shared links") { area = Area.Data }
                Hair()
                AreaRow(AppIcon.Info, "About", "Feedback, what's new, privacy, source code") { area = Area.About }
            }

            Group {
                SetRow("Sign out of this phone", "Your vaults stay safe on the server. Signing in again needs your email, Secret Key and master password.", danger = true, arrow = false) { signOutSheet = true }
            }
            Text(
                "BlackBoxus ${status.version}", style = Type.small.copy(color = Color(0xFF71717A)),
                textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
            )
        }
    }

    when (area) {
        Area.Unlocking -> PageScreen("Unlocking", { area = null }, backLabel = "Settings") {
            Group {
                if (status.hello.available || status.hello.setup_needed) {
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text("Unlock with fingerprint", style = Type.body)
                            Text(
                                when {
                                    !status.hello.available -> "Set up fingerprint in your phone's Settings first"
                                    offline && !status.hello.enabled -> "Needs a connection to turn on"
                                    status.hello.enabled -> "Master password still needed every 14 days"
                                    else -> "Uses the fingerprints saved on this phone"
                                },
                                style = Type.small,
                            )
                        }
                        Switch(
                            status.hello.enabled, { toggleFingerprint() },
                            enabled = !busy && status.hello.available && !(offline && !status.hello.enabled),
                        )
                    }
                    Hair()
                }
                SetRow("Lock after", "How long BlackBoxus stays open while you're away. Locking erases the keys from memory.", value = lockTiny(autoLockMinutes)) { lockSheet = true }
                Hair()
                SetRow(
                    "Clear copied passwords",
                    "How long a copied password or code stays on the clipboard.",
                    value = clipboardLabel(local.clipboard_seconds).removePrefix("After "),
                ) { clipboardSheet = true }
                Hair()
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Allow screenshots", style = Type.body)
                        Text(
                            if (local.allow_screenshots) "Screenshots and screen recordings can show your passwords"
                            else "Blocked, so passwords never end up in a screenshot or the recent-apps view",
                            style = Type.small,
                        )
                    }
                    Switch(local.allow_screenshots, { on ->
                        scope.launch {
                            runCatching { Api.updateSettings("allow_screenshots" to kotlinx.serialization.json.JsonPrimitive(on)) }
                                .onSuccess {
                                    local = it
                                    io.github.ktnreddy.blackboxus.MainActivity.applyScreenshots(context, it.allow_screenshots)
                                }
                                .onFailure { onNotice(errorMessage(it)) }
                        }
                    })
                }
            }
            if (status.hello.available || status.hello.setup_needed) {
                SetNote(
                    "Fingerprints are added and removed in your phone's Settings. Any of them can unlock BlackBoxus. " +
                        "When one is added, fingerprint unlock turns off until you turn it on again here.",
                )
            }
        }
        Area.Widgets -> PageScreen("Widgets", { area = null }, backLabel = "Settings") {
            WidgetGroups(onNotice)
            SetNote(
                "No widget ever shows a password, code, username, card or document number. BlackBoxus keeps the names and logos of the items " +
                    "you choose on this phone, encrypted, and forgets them when you sign out or switch account. " +
                    "Press and hold a widget to change its size.",
            )
        }
        Area.Autofill -> PageScreen("Autofill & passkeys", { area = null }, backLabel = "Settings") {
            SaveToSetting(onNotice)
            autofill?.let { on ->
                Group {
                    SetRow(
                        "Fill in other apps",
                        if (on) "BlackBoxus is your autofill service" else "Choose BlackBoxus as your autofill service",
                        value = if (on) "On" else "Off",
                    ) {
                        openAutofillService(context)
                    }
                    // Android 14 and later: passkeys (and passwords) in the
                    // system's own sign-in sheet, turned on separately.
                    passkeysOn?.let { keys ->
                        Hair()
                        SetRow(
                            "Passkeys",
                            if (keys) "Sign in and save passkeys with BlackBoxus"
                            else "Turn on BlackBoxus under Passwords, passkeys & autofill",
                            value = if (keys) "On" else "Off",
                        ) { openCredentialSettings(context) }
                    }
                    val c = chrome
                    if (on && c != null) {
                        Hair()
                        SetRow(
                            "Fill in Chrome",
                            if (c) "Chrome lets BlackBoxus fill its pages"
                            else "Chrome uses its own password manager. Tap, choose “Autofill using another service”, then restart Chrome",
                            value = if (c) "On" else "Off",
                        ) { openChromeSettings(context) }
                    }
                    Hair()
                    SetRow(
                        "Never save",
                        "Apps and websites where BlackBoxus won't offer to save logins.",
                        value = if (local.never_save.isEmpty()) "None" else "${local.never_save.size}",
                    ) { sub = Sub.NeverSave }
                    Hair()
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("Passkey upgrades", style = Type.body)
                            Text(
                                if (local.passkey_upgrades) "Right after BlackBoxus fills a password, a site or app may add a passkey to that login"
                                else "Sites and apps must ask before adding a passkey",
                                style = Type.small,
                            )
                        }
                        Switch(local.passkey_upgrades, { on ->
                            scope.launch {
                                runCatching { Api.updateSettings("passkey_upgrades" to kotlinx.serialization.json.JsonPrimitive(on)) }
                                    .onSuccess { local = it }
                                    .onFailure { onNotice(errorMessage(it)) }
                            }
                        })
                    }
                }
                SetNote(
                    "Tap a username or password field in any app, then choose “Fill with BlackBoxus”. " +
                        "If a browser offers its own password manager instead, turn that off in the browser's settings.",
                )
                if (on && lastFill.isNotEmpty()) SetNote(lastFill)
            }
        }
        Area.SignIn -> PageScreen("Sign-in & devices", { area = null }, backLabel = "Settings") {
            Group {
                val needs = if (offline) "Needs a connection" else null
                SetRow("Two-step login", "A code from an authenticator app when you sign in on a new device.", value = needs, enabled = !offline) { sub = Sub.TwoStep }
                Hair()
                SetRow("Add a device", "Scan the code a new phone or computer shows, so it signs in without typing your Secret Key.", value = needs, enabled = !offline) { sub = Sub.AddDevice }
                Hair()
                SetRow("Signed-in devices", "Where your account is signed in. Sign out any you don't recognise.", value = needs, enabled = !offline) { sub = Sub.Devices }
                Hair()
                SetRow("Sign-in history", "Where your account signed in, and failed attempts.", value = needs, enabled = !offline) { sub = Sub.History }
            }
        }
        Area.Account -> PageScreen("Account", { area = null }, backLabel = "Settings") {
            Group {
                val needs = if (offline) "Needs a connection" else null
                SetRow("Email address", "What you sign in with. Change it if you move to a new address.", value = needs, enabled = !offline) { sub = Sub.Email }
                Hair()
                SetRow("Change master password", "The password you type to unlock. Your other devices ask for the new one next time.", value = needs, enabled = !offline) { sub = Sub.Password }
                Hair()
                SetRow("Emergency Kit", "Your email and Secret Key, needed to sign in on a new device. Keep it on paper.", value = "View") { sub = Sub.Kit }
                Hair()
                SetRow("New Secret Key", "If your Emergency Kit was lost or seen by someone, make the old one useless.", value = needs, enabled = !offline) { sub = Sub.NewSecretKey }
                Hair()
                SetRow("Recovery key", "A spare key for choosing a new master password if you forget yours.", value = recoveryOn?.let { if (it) "On" else "Off" }, enabled = !offline) { sub = Sub.Recovery }
                Hair()
                SetRow("Trusted contact", "Someone who can ask to read your vaults if you can't. You get a waiting period to say no.", value = contactSet?.let { if (it) "Set" else "Not set" }, enabled = !offline) { sub = Sub.Trusted }
            }


            Group {
                SetRow("Delete your account", "After 7 days, unless you sign in again before then.", value = if (offline) "Needs a connection" else null, danger = true, arrow = false, enabled = !offline) { sub = Sub.Delete }
            }
        }
        Area.Data -> PageScreen("Data", { area = null }, backLabel = "Settings") {
            Group {
                val needs = if (offline) "Needs a connection" else null
                SetRow("Import passwords", "From Bitwarden, 1Password, KeePass, Chrome, a CSV file, or a BlackBoxus export.", enabled = !offline) { sub = Sub.Import }
                Hair()
                SetRow("Export your vaults", "An encrypted backup file, or a CSV to move to another app.") { sub = Sub.Export }
                Hair()
                SetRow("Shared links", "Links you made to share an item. Stop any you no longer need.", value = needs, enabled = !offline) { sub = Sub.Links }
                if (sharingId.isNotEmpty()) {
                    Hair()
                    SetRow("Your sharing ID", "Give this to someone so they can share a vault with you. Tap to copy.", value = sharingId.take(8) + "…", arrow = false, mono = true) {
                        scope.launch {
                            runCatching { Api.copyText(sharingId) }
                                .onSuccess { onNotice("Sharing ID copied. Send it to people who want to share a vault with you.") }
                                .onFailure { onNotice(errorMessage(it)) }
                        }
                    }
                }
            }
        }
        Area.About -> PageScreen("About", { area = null }, backLabel = "Settings") {
            Group {
                SetRow("Send feedback", "Tell us what's wrong or what you'd like. Not linked to your account.", value = if (offline) "Needs a connection" else null, enabled = !offline) { sub = Sub.Feedback }
                Hair()
                SetRow("What's new", "What changed in each version, on the BlackBoxus website.") { openPage(context, "whats-new") }
                Hair()
                SetRow("Privacy", "What BlackBoxus stores about you, and why.") { openPage(context, "privacy") }
                Hair()
                SetRow("Source code", "BlackBoxus is free software. Read or check every line.") { openPage(context, "source") }
            }
            Group {
                // Asked now, rather than waiting for the daily check; a
                // newer version shows at the top of Settings to install.
                SetRow(
                    "Check for updates",
                    newer?.let { "BlackBoxus $it is available: back in Settings, tap it to update." }
                        ?: "You have BlackBoxus ${status.version}.",
                    value = if (checking) "Checking…" else if (offline) "Needs a connection" else null,
                    enabled = !checking && !offline,
                ) {
                    checking = true
                    scope.launch {
                        try {
                            newer = updateCheck(context, now = true)
                            onNotice(newer?.let { "BlackBoxus $it is available. Update it at the top of Settings." } ?: "You have the latest version.")
                        } catch (e: Exception) {
                            onNotice(errorMessage(e))
                        } finally {
                            checking = false
                        }
                    }
                }
            }
        }
        null -> Unit
    }

    if (lockSheet) {
        ChoiceSheet(
            "Lock after", "How long BlackBoxus stays open after you leave the app.",
            LOCK_CHOICES, autoLockMinutes, ::lockLabel, recommended = 1, onClose = { lockSheet = false },
        ) { m ->
            runCatching { Api.setAutoLock(m) }
                .onSuccess { onAutoLock(it.auto_lock_minutes) }
                .onFailure { onNotice(errorMessage(it)) }
        }
    }

    if (clipboardSheet) {
        ChoiceSheet(
            "Clear copied passwords", "How long a copied password or code stays on the clipboard before BlackBoxus clears it.",
            CLIPBOARD_CHOICES, local.clipboard_seconds, ::clipboardLabel, recommended = 30, onClose = { clipboardSheet = false },
        ) { s ->
            runCatching { Api.updateSettings("clipboard_seconds" to kotlinx.serialization.json.JsonPrimitive(s)) }
                .onSuccess { local = it }
                .onFailure { onNotice(errorMessage(it)) }
        }
    }

    if (signOutSheet) {
        Sheet({ signOutSheet = false }) {
            Text("Sign out of this phone?", style = Type.body.copy(fontSize = 20.sp, fontWeight = FontWeight.Medium), modifier = Modifier.padding(horizontal = 8.dp))
            Text(
                "Your vaults stay safe on the server. To sign in again you'll need your email, Secret Key and master password.",
                style = Type.label.copy(lineHeight = 1.45.em), modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 10.dp),
            )
            BigButton("Sign out", {
                busy = true
                scope.launch {
                    try {
                        val out = Api.signOut()
                        io.github.ktnreddy.blackboxus.passkeys.Transfer.withdraw(context)
                        onChange(out, null)
                    } catch (e: Exception) {
                        onNotice(errorMessage(e))
                        busy = false
                    }
                }
            }, kind = ButtonKind.Danger, enabled = !busy)
            BigButton("Cancel", { signOutSheet = false }, kind = ButtonKind.Ghost, enabled = !busy)
        }
    }

    val back = { sub = null }
    val from = when (area) {
        Area.Unlocking -> "Unlocking"
        Area.Autofill -> "Autofill"
        Area.SignIn -> "Sign-in"
        Area.Account -> "Account"
        Area.Widgets -> "Widgets"
        Area.Data -> "Data"
        Area.About -> "About"
        null -> null
    }
    androidx.compose.runtime.CompositionLocalProvider(LocalSettingsPage provides from) {
    when (sub) {
        Sub.Password -> ChangePasswordPage(status.account?.email ?: "", back, onNotice)
        Sub.Email -> ChangeEmailPage(
            status.account?.email ?: "", recoveryOn, back,
            onChanged = { s, notice ->
                recoveryOn = false
                onChange(s, null)
                onNotice(notice)
            },
            onNewRecoveryKey = { sub = Sub.Recovery },
        )
        Sub.TwoStep -> TwoStepPage(back, onNotice)
        Sub.History -> SignInHistoryPage(back)
        Sub.NeverSave -> NeverSavePage(local.never_save, back, { local = local.copy(never_save = it) }, onNotice)
        Sub.NewSecretKey -> NewSecretKeyPage(back) { kit ->
            sub = null
            onNotice("Secret Key replaced. Save the new Emergency Kit; the old one no longer works.")
            onKit(kit)
        }
        Sub.Recovery -> RecoveryPage(back, onNotice) { kit ->
            sub = null
            onKit(kit)
        }
        Sub.Kit -> KitPasswordPage(back) { kit ->
            sub = null
            onKit(kit)
        }
        Sub.Trusted -> TrustedPage(back, onNotice)
        Sub.AddDevice -> AddDevicePage(back, onNotice)
        Sub.Devices -> DevicesPage(back, onNotice)
        Sub.Links -> LinksPage(back, onNotice)
        Sub.Import -> ImportPage(vaults, back, onNotice)
        Sub.Export -> ExportPage(status.account?.email ?: "", back, onNotice)
        Sub.Feedback -> FeedbackPage(back, onNotice)
        Sub.Delete -> DeleteAccountPage(back) { s, why -> onChange(s, why) }
        null -> Unit
    }
    }
}

@Composable
internal fun Radio(on: Boolean) {
    Box(
        Modifier.size(22.dp).clip(CircleShape).border(2.dp, if (on) Palette.accent else Color(0xFF3F3F46), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (on) Box(Modifier.size(10.dp).clip(CircleShape).background(Palette.accent))
    }
}

@Composable
private fun SetNote(text: String) = Text(text, style = Type.small.copy(lineHeight = 1.45.em), modifier = Modifier.padding(horizontal = 8.dp))

@Composable
private fun Group(content: @Composable ColumnScope.() -> Unit) = BoxCard(content)

/** Settings › Widgets: the home screen widgets and the Quick Settings tile. */
@Composable
private fun WidgetGroups(onNotice: (String) -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val manager = remember { android.appwidget.AppWidgetManager.getInstance(context) }
    var placed by remember { mutableStateOf(emptySet<Class<*>>()) }
    val all = listOf(PicksWidget::class.java, DetailsWidget::class.java, NewPasswordWidget::class.java, LockAllWidget::class.java, DropWidget::class.java, ComingWidget::class.java)
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_RESUME) {
        placed = all.filter { Widgets.placed(context, it) }.toSet()
    }

    @Composable
    fun widget(name: String, about: String, provider: Class<out DrawnWidget>) = SetRow(
        name, if (provider in placed) "On your home screen. Tap to add another." else about,
        value = if (provider in placed) "On" else "Add",
    ) {
        val asked = manager?.isRequestPinAppWidgetSupported == true &&
            manager.requestPinAppWidget(android.content.ComponentName(context, provider), null, null)
        if (!asked) onNotice("Press and hold your home screen, tap Widgets, then find BlackBoxus.")
    }

    Group {
        widget("Quick picks", "Logins, one-time codes and cards you use often", PicksWidget::class.java)
        Hair()
        SetRow("What's on Quick picks", "Choose up to 8") {
            context.startActivity(android.content.Intent(context, PicksSetupActivity::class.java))
        }
    }
    Group {
        widget("My details", "Copy an address or passport number into forms", DetailsWidget::class.java)
        Hair()
        SetRow("What's on My details", "Choose up to 6, from your addresses") {
            context.startActivity(android.content.Intent(context, DetailsSetupActivity::class.java))
        }
    }
    Group {
        widget("Coming up", "When cards, a passport or a password run out", ComingWidget::class.java)
        Hair()
        SetRow("What's on Coming up", "Choose up to 6, from what has a date") {
            context.startActivity(android.content.Intent(context, ComingSetupActivity::class.java))
        }
    }
    Group {
        widget("Drop in", "Take in a note, password, QR code or file, even while locked", DropWidget::class.java)
        Hair()
        widget("New password", "Make and copy a strong password", NewPasswordWidget::class.java)
        Hair()
        widget("Lock everywhere", "Lock this phone and all your other devices", LockAllWidget::class.java)
        Hair()
        SetRow("Lock tile", "Lock from any app, or unlock, in Quick Settings", value = "Add") {
            val asked = LockTile.offer(context) { added -> if (added) onNotice("The tile is in Quick Settings.") }
            if (!asked) onNotice("Swipe down twice, tap the pencil, then drag the BlackBoxus tile up.")
        }
    }
}

/** The vault new things go to unless another is chosen. Nothing to set with one vault. */
@Composable
private fun SaveToSetting(onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var to by remember { mutableStateOf(SaveTo()) }
    LaunchedEffect(Unit) { runCatching { Api.saveTo() }.onSuccess { to = it } }
    SaveToSettingRow(to) { id ->
        scope.launch { runCatching { Api.setSaveTo(id) }.onSuccess { to = it }.onFailure { onNotice(errorMessage(it)) } }
    }
}

@Composable
internal fun SaveToSettingRow(to: SaveTo, onPick: (String) -> Unit) {
    // With one vault there's a choice only if it isn't used by itself: it's someone else's.
    if (to.vaults.size < 2 && (to.vaults.isEmpty() || to.chosen != null)) return
    Group {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text("New items go to", style = Type.body)
                Text("What you save from other apps, and what you drop in and leave for later. You can choose another each time.", style = Type.small)
            }
            Dropdown(
                label = "New items go to",
                shown = to.vaults.firstOrNull { it.id == to.chosen }?.name ?: "Choose",
                options = to.vaults.map { it.id to it.name },
                on = false,
                onPick = onPick,
            )
        }
    }
}

/** A row of the Settings list: an icon, what's inside, and how it's set. */
@Composable
private fun AreaRow(icon: AppIcon, label: String, sub: String, value: String? = null, warn: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(Palette.panel2), contentAlignment = Alignment.Center) {
            AppIconView(icon, size = 19.dp, tint = Palette.text)
        }
        Column(Modifier.weight(1f).padding(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label, style = Type.body)
            Text(sub, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (value != null) {
            Text(value, style = Type.body.copy(fontSize = 15.sp, color = if (warn) Palette.accentSoft else Palette.muted), maxLines = 1)
        }
        AppIconView(AppIcon.Next, size = 18.dp, tint = Palette.muted)
    }
}

/** `.st-row`: a label and a line under it, a value, and an arrow. */
@Composable
private fun SetRow(
    label: String,
    sub: String,
    value: String? = null,
    enabled: Boolean = true,
    danger: Boolean = false,
    arrow: Boolean = true,
    mono: Boolean = false,
    onClick: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val alpha = if (enabled) 1f else 0.55f
        Column(Modifier.weight(1f).padding(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label, style = Type.body.copy(color = (if (danger) Colors.errorText else Palette.text).copy(alpha = alpha)))
            Text(sub, style = Type.small.copy(color = Palette.muted.copy(alpha = alpha)))
        }
        if (value != null) {
            Text(
                value, style = (if (mono) Type.mono(14) else Type.body.copy(fontSize = 15.sp)).copy(color = Palette.muted),
                maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 140.dp),
            )
        }
        if (arrow) AppIconView(AppIcon.Next, size = 18.dp, tint = Palette.muted)
    }
}

/** Settings › Change master password. */
@Composable
private fun ChangePasswordPage(email: String, onBack: () -> Unit, onNotice: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    PageScreen(
        "Change master password", onBack, backLabel = "Settings", form = true,
        footer = {
            Text("Your recovery key keeps working.", style = Type.small, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth())
            BigButton(if (busy) "Changing…" else "Change password", {
                busy = true
                error = ""
                val (c, n, a) = Triple(current, next, again)
                current = ""
                scope.launch {
                    try {
                        Api.changePassword(c, n, a)
                        next = ""
                        again = ""
                        onBack()
                        onNotice("Master password changed. Your other devices need the new one to sign in.")
                    } catch (e: Exception) {
                        error = errorMessage(e)
                    } finally {
                        busy = false
                    }
                }
            }, enabled = !busy && current.isNotEmpty() && ok, flow = true)
        },
    ) {
        PageLede("Your other devices will ask for the new one next time they unlock.", form = true)
        Field(current, { current = it }, label = "Current password", password = true, enabled = !busy)
        NewPassword(email, next, { next = it }, again, { again = it }, { ok = it }, enabled = !busy, label = "New password", big = false)
        ErrorText(error)
    }
}

/** Settings › Recovery key. */
@Composable
private fun RecoveryPage(onBack: () -> Unit, onNotice: (String) -> Unit, onKit: (KitView) -> Unit) {
    val scope = rememberCoroutineScope()
    var has by remember { mutableStateOf<Boolean?>(null) }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { has = runCatching { Api.recoveryKeyStatus() }.getOrNull() }
    fun make() {
        busy = true
        error = ""
        val typed = password
        password = ""
        scope.launch {
            try {
                onKit(Api.createRecoveryKey(typed))
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }
    fun drop() {
        busy = true
        error = ""
        val typed = password
        password = ""
        scope.launch {
            try {
                Api.removeRecoveryKey(typed)
                has = false
                onNotice("Recovery key removed.")
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }
    PageScreen(
        "Recovery key", onBack, backLabel = "Settings", form = true,
        footer = has?.let { on ->
            {
                if (on) {
                    BigButton("Make a new key (old one stops working)", ::make, kind = ButtonKind.Danger, enabled = !busy && password.isNotEmpty())
                    BigButton("Remove recovery key", ::drop, kind = ButtonKind.Ghost, enabled = !busy && password.isNotEmpty())
                } else {
                    BigButton("Make a recovery key", ::make, enabled = !busy && password.isNotEmpty(), flow = true)
                }
            }
        },
    ) {
        PageLede("If you forget your master password, a recovery key lets you choose a new one. Keep it on paper, away from your phone.", form = true)
        val on = has
        if (on == null) {
            Text("Checking…", style = Type.small)
        } else {
            Note(
                if (on) "Your account has a recovery key. It was shown once, when it was made."
                else "Your account has no recovery key. Without one, a forgotten password means losing your data.",
                warn = !on, icon = if (on) AppIcon.Check else AppIcon.Alert,
            )
            Note("Anyone with this key can open your vaults. Screenshots are blocked while it's on screen.")
            Field(password, { password = it }, label = "Master password, to confirm", password = true, enabled = !busy)
            ErrorText(error)
        }
    }
}

/** Settings › Emergency Kit: the master password, then the kit. */
@Composable
private fun KitPasswordPage(onBack: () -> Unit, onKit: (KitView) -> Unit) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    PageScreen(
        "Emergency Kit", onBack, backLabel = "Settings", form = true,
        footer = {
            BigButton("Show the kit", {
                busy = true
                error = ""
                val typed = password
                password = ""
                scope.launch {
                    try {
                        onKit(Api.showEmergencyKit(typed))
                    } catch (e: Exception) {
                        error = errorMessage(e)
                    } finally {
                        busy = false
                    }
                }
            }, enabled = !busy && password.isNotEmpty(), flow = true)
        },
    ) {
        PageLede("It shows your Secret Key, which you need to sign in on a new device. Enter your master password to see it.", form = true)
        Field(password, { password = it }, label = "Master password", password = true, enabled = !busy)
        ErrorText(error)
    }
}
