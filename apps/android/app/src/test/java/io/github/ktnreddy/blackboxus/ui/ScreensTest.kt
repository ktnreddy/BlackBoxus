package io.github.ktnreddy.blackboxus.ui

import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.runtime.Composable
import com.github.takahirom.roborazzi.captureRoboImage
import io.github.ktnreddy.blackboxus.core.SecurityKey
import io.github.ktnreddy.blackboxus.core.TwoStepStatus
import io.github.ktnreddy.blackboxus.ui.screens.AddKeyPage
import io.github.ktnreddy.blackboxus.ui.screens.TwoStepPage
import io.github.ktnreddy.blackboxus.core.AccountChoice
import io.github.ktnreddy.blackboxus.core.AccountView
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.AttachmentView
import io.github.ktnreddy.blackboxus.core.FieldView
import io.github.ktnreddy.blackboxus.core.HelloStatus
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.KitView
import io.github.ktnreddy.blackboxus.core.Synced
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.core.VaultOffer
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.DeviceView
import io.github.ktnreddy.blackboxus.core.CardDue
import io.github.ktnreddy.blackboxus.core.Finding
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.Health
import io.github.ktnreddy.blackboxus.core.OldValue
import io.github.ktnreddy.blackboxus.core.SiteAdvice
import io.github.ktnreddy.blackboxus.ui.screens.AddDevicePage
import io.github.ktnreddy.blackboxus.ui.screens.DevicesPage
import io.github.ktnreddy.blackboxus.ui.screens.SignInNoticeCard
import io.github.ktnreddy.blackboxus.core.SignInNotice
import io.github.ktnreddy.blackboxus.ui.screens.EditItem
import io.github.ktnreddy.blackboxus.ui.screens.GeneratorTab
import io.github.ktnreddy.blackboxus.ui.screens.SecurityTab
import io.github.ktnreddy.blackboxus.ui.screens.SettingsTab
import io.github.ktnreddy.blackboxus.ui.screens.FirstRun
import io.github.ktnreddy.blackboxus.ui.screens.FirstRunStep
import io.github.ktnreddy.blackboxus.ui.screens.ItemPage
import io.github.ktnreddy.blackboxus.ui.screens.Kit
import io.github.ktnreddy.blackboxus.ui.screens.Main
import io.github.ktnreddy.blackboxus.ui.screens.Unlock
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Renders the screens on this computer, as pictures in build/screens, to look
 * at without a phone. A Pixel-sized screen.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-xxhdpi", application = android.app.Application::class)
class ScreensTest {
    private fun shot(name: String, content: @Composable () -> Unit) =
        captureRoboImage("build/screens/$name.png") {
            BlackBoxusTheme { PhoneColumn { content() } }
        }

    private val locked = AppStatus(
        account = AccountView("maya@example.com"),
        locked = true,
        hello = HelloStatus(available = true, enabled = false),
    )

    @Test
    fun firstRun() {
        shot("01-welcome") { FirstRun("", {}, {}, {}) }
        shot("02-email") { FirstRun("", {}, {}, {}, startAt = listOf(FirstRunStep.Email)) }
        shot("03-password") {
            FirstRun("", {}, {}, {}, startAt = listOf(FirstRunStep.Email, FirstRunStep.Password))
        }
        shot("04-sign-in") { FirstRun("", {}, {}, {}, startAt = listOf(FirstRunStep.SignIn)) }
        shot("05-recover") {
            FirstRun("", {}, {}, {}, startAt = listOf(FirstRunStep.SignIn, FirstRunStep.Recover))
        }
    }

    @Test
    fun unlock() {
        shot("06-unlock") { Unlock(locked, "", {}, {}, {}) }
        shot("07-unlock-fingerprint") {
            Unlock(locked.copy(hello = HelloStatus(available = true, enabled = true)), "", {}, {}, {})
        }
    }

    @Test
    fun main() {
        preloadLogos(listOf("github", "google-gmail"))
        val now = 1_764_700_000_000L
        val synced = Synced(
            vaults = listOf(
                VaultSummary("v1", "Personal", items = 6, writable = true, owner = true, mine = true),
                VaultSummary("v2", "Family", items = 3, writable = true, owner = true, mine = true, shared = true),
            ),
            offline = true,
            waiting = 2,
        )
        val items = listOf(
            ItemSummary("1", "login", "GitHub", "maya@example.com", now, has_code = true, favorite = true, tags = listOf("work"), logo = "github"),
            ItemSummary("2", "login", "Gmail", "maya@example.com", now - 1000, logo = "google-gmail"),
            ItemSummary("3", "card", "Visa", "•••• 4242", now - 2000),
            ItemSummary("4", "note", "Wi-Fi at home", "Note", now - 3000, pending = "edited"),
            ItemSummary("5", "login", "Bank of 🦊", "maya", now - 4000),
            ItemSummary("6", "api", "Cloudflare token", "API key", now - 5000),
        )
        val status = locked.copy(locked = false)
        shot("09-vaults") { Main(status, { _, _ -> }, preview = synced, previewItems = items) }
        shot("11-vault-offered") {
            Main(
                status, { _, _ -> },
                preview = synced.copy(
                    offline = false, waiting = 0,
                    offers = listOf(VaultOffer("v9", "Home and bills", "4T7K2M-9QXWE-31RVB-HZ5ND-08CJA", "editor", 12, 2)),
                ),
                previewItems = items,
            )
        }
        shot("10-vaults-online") {
            Main(status, { _, _ -> }, preview = synced.copy(offline = false, waiting = 0), previewItems = items)
        }
    }

    /** A password made from the home screen opens the form, once, filled in. */
    @Test
    fun passwordFromTheWidget() {
        val synced = Synced(
            vaults = listOf(
                VaultSummary("v1", "Shared with me", writable = false),
                VaultSummary("v2", "Personal", writable = true, owner = true, mine = true),
            ),
        )
        QuickActions.newLogin("harvest-canyon-violet-7-lantern")
        shot("70-new-login-from-widget") { Main(locked.copy(locked = false), { _, _ -> }, preview = synced) }
        org.junit.Assert.assertNull(QuickActions.newLogin.value)
    }

    /** Lots of items, in A–Z order: letter sections and the index. */
    @Test
    fun lots() {
        val now = 1_764_700_000_000L
        val sites = listOf(
            "Adobe" to "adobe", "Airbnb" to "airbnb", "Amazon" to "amazon", "Apple" to "apple", "Asana" to "asana",
            "Booking.com" to null, "Bitwarden" to null, "Canva" to "canva", "Discord" to "discord", "Dropbox" to "dropbox",
            "eBay" to "ebay", "Etsy" to "etsy", "Facebook" to "facebook", "Figma" to "figma", "GitHub" to "github",
            "GitLab" to "gitlab", "Gmail" to "google-gmail", "Instagram" to "instagram", "LinkedIn" to "linkedin",
            "Netflix" to "netflix", "Notion" to "notion", "PayPal" to "paypal", "Reddit" to "reddit", "Slack" to "slack",
            "Spotify" to "spotify", "Stripe" to "stripe", "Uber" to "uber", "Zoom" to "zoom",
        )
        val items = sites.mapIndexed { i, (name, logo) ->
            ItemSummary("$i", "login", name, "maya@example.com", now - i * 1000L, favorite = i % 9 == 4, logo = logo)
        }
        preloadLogos(sites.mapNotNull { it.second })
        val vault = VaultSummary("v1", "Personal", items = items.size, writable = true, owner = true, mine = true)
        shot("19-vaults-a-z") {
            io.github.ktnreddy.blackboxus.ui.screens.VaultsTab(
                vault, items, io.github.ktnreddy.blackboxus.ui.screens.VaultBanners(), syncing = false, denying = false, writable = true,
                onVaults = {}, onItem = {}, onMore = {}, onCopy = {}, onAdd = {}, onSync = {}, onDeny = {}, onLock = {},
                onConflicts = {}, onEmptyTrash = {}, startByName = true,
            )
        }
    }

    /** The Trash and Archive pages, and picking several items. */
    @Test
    fun trashArchiveAndSelecting() {
        val now = 1_765_000_000_000L
        val day = 86_400_000L
        preloadLogos(listOf("twitter", "dropbox", "yahoo", "github", "google-gmail", "netflix", "spotify", "amazon"))
        val bin = listOf(
            ItemSummary("t1", "login", "Old Twitter", "maya", now - 28 * day, logo = "twitter", trashed_ms = now - 28 * day),
            ItemSummary("t2", "note", "Office Wi-Fi", "Note", now - 25 * day, trashed_ms = now - 25 * day),
            ItemSummary("t3", "login", "Dropbox", "maya@example.com", now - 7 * day, logo = "dropbox", trashed_ms = now - 7 * day),
            ItemSummary("t4", "card", "Old bank card", "•••• 1881", now - 3 * day, trashed_ms = now - 3 * day),
            ItemSummary("t5", "note", "Locker code", "Note", now - day, trashed_ms = now - day),
            ItemSummary("a1", "login", "Yahoo Mail", "maya@yahoo.com", now - 90 * day, logo = "yahoo", archived_ms = now - 260 * day),
            ItemSummary("a2", "note", "Hostel Wi-Fi", "Note", now - 300 * day, archived_ms = now - 330 * day),
        )
        val live = listOf(
            ItemSummary("1", "login", "GitHub", "maya@example.com", now, has_code = true, favorite = true, logo = "github"),
            ItemSummary("2", "login", "Gmail", "maya@example.com", now - 1000, favorite = true, logo = "google-gmail"),
            ItemSummary("3", "login", "Netflix", "maya@example.com", now - 2000, logo = "netflix"),
            ItemSummary("4", "login", "Amazon", "maya@example.com", now - 3000, logo = "amazon"),
            ItemSummary("5", "card", "Visa", "•••• 4242", now - 4000),
            ItemSummary("6", "login", "Spotify", "maya@example.com", now - 5000, logo = "spotify"),
        )
        val items = live + bin
        val vault = VaultSummary("v1", "Personal", items = live.size, writable = true, owner = true, mine = true)
        fun tab(filter: String, picked: Set<String> = emptySet(), list: List<ItemSummary> = items) = @Composable {
            io.github.ktnreddy.blackboxus.ui.screens.VaultsTab(
                vault, list, io.github.ktnreddy.blackboxus.ui.screens.VaultBanners(), syncing = false, denying = false, writable = true,
                onVaults = {}, onItem = {}, onMore = {}, onCopy = {}, onAdd = {}, onSync = {}, onDeny = {}, onLock = {},
                onConflicts = {}, onEmptyTrash = {}, startFilter = filter, startSelected = picked, now = now,
            )
        }
        shot("40-list-with-more", tab("all"))
        shot("41-trash", tab("trash"))
        shot("42-trash-selecting", tab("trash", setOf("t1", "t2", "t4")))
        shot("43-archive", tab("archive"))
        shot("44-list-selecting", tab("all", setOf("3", "4")))
        shot("45-trash-empty", tab("trash", list = live))
        val work = VaultSummary("v2", "Work", items = 2, writable = true, owner = true, mine = true)
        val workItems = listOf(
            ItemSummary("w1", "login", "GitHub (work)", "maya@acme.dev", now, logo = "github"),
            ItemSummary("w2", "note", "Office door code", "Note", now),
        )
        shot("46-search-everywhere") {
            io.github.ktnreddy.blackboxus.ui.screens.VaultsTab(
                vault, items, io.github.ktnreddy.blackboxus.ui.screens.VaultBanners(), syncing = false, denying = false, writable = true,
                onVaults = {}, onItem = {}, onMore = {}, onCopy = {}, onAdd = {}, onSync = {}, onDeny = {}, onLock = {},
                onConflicts = {}, onEmptyTrash = {}, now = now, startQuery = "git",
                otherVaults = listOf(work), previewElsewhere = listOf(work to workItems),
            )
        }
    }

    /** Very large text (the phone's biggest font size). */
    @Test
    @Config(fontScale = 2.0f)
    fun bigText() {
        val now = System.currentTimeMillis()
        preloadLogos(listOf("github"))
        val login = ItemView(
            id = "1", type = "login", title = "GitHub",
            fields = listOf(
                FieldView("username", value = "maya.rao.longname@example.com"),
                FieldView("password", concealed = true),
                FieldView("totp", concealed = true),
            ),
            modified_ms = now, favorite = true, tags = listOf("work"), logo = "github",
        )
        shot("20-item-big-text") {
            ItemPage("v1", "Personal", "1", "maya@example.com", true, {}, {}, {}, {}, preview = login, previewCode = TotpCode("492817", 30, 4))
        }
        shot("21-generator-big-text") { GeneratorTab({}, preview = Generated("maple-orbit-lantern7-quiet", 58, "Very strong")) }
    }

    /** The logos are drawn by the real Rust core; fetched before the shot. */
    private fun preloadLogos(names: List<String>) = kotlinx.coroutines.runBlocking {
        for (n in names) SiteLogos.load(n)
    }

    @Test
    fun kit() {
        val kit = KitView(
            email = "maya@example.com",
            server = "api.blackboxus.workers.dev",
            secret_key = "A3K7-QH2M-9PXR-T4WN-8BCD-62FG-VJ5L",
            recovery_key = "BR1-7KQ2MX-P9DW4T-HJ3V8N-Q5RC2F-X8MT6W-K4PZ9D-V2HN7Q-R6JX3M-T9WC5K",
        )
        shot("08-kit") { Kit(kit, again = false, step = "Step 3 of 4", onDone = {}) }
    }

    @Test
    fun item() {
        val now = System.currentTimeMillis()
        preloadLogos(listOf("github", "google-gmail"))
        val login = ItemView(
            id = "1", type = "login", title = "GitHub",
            fields = listOf(
                FieldView("username", value = "maya@example.com"),
                FieldView("password", concealed = true),
                FieldView("url", value = "https://github.com/login"),
                FieldView("totp", concealed = true),
                FieldView("notes", value = "Recovery codes are in the safe."),
                FieldView("concealed", "PIN", concealed = true),
            ),
            modified_ms = now - 3 * 86_400_000L,
            favorite = true,
            logo = "github",
            passkey = io.github.ktnreddy.blackboxus.core.PasskeyView("github.com", "maya@example.com"),
            tags = listOf("work", "dev"),
            history = listOf(
                OldValue(now - 9 * 86_400_000L, "username", value = "maya.rao@old-mail.example"),
                OldValue(now - 40 * 86_400_000L, "password", concealed = true),
                OldValue(now - 90 * 86_400_000L, "text", "Branch", "Pune"),
            ),
            attachments = listOf(AttachmentView("passport.pdf", 845_000)),
        )
        shot("11-item") {
            ItemPage("v1", "Personal", "1", "maya@example.com", true, {}, {}, {}, {}, preview = login, previewCode = TotpCode("492817", 30, 18))
        }
        val card = ItemView(
            id = "3", type = "card", title = "Visa",
            fields = listOf(
                FieldView("cardholder", value = "Maya Rao"),
                FieldView("card_number", concealed = true),
                FieldView("card_expiry", value = "08 / 29"),
                FieldView("card_code", concealed = true),
            ),
        )
        shot("12-card") { ItemPage("v1", "Personal", "3", "•••• 4242", true, {}, {}, {}, {}, preview = card) }
        val vault = VaultSummary("v1", "Personal", items = 6, writable = true, owner = true, mine = true)
        val vaults = listOf(vault, VaultSummary("v2", "Family", writable = true))
        shot("13b-new-address") { EditItem(vault, vaults, null, "identity", {}, { _, _ -> }, preview = emptyMap()) }
        shot("13-new-login") { EditItem(vault, vaults, null, "login", {}, { _, _ -> }, preview = emptyMap()) }
        shot("13c-custom-fields") {
            EditItem(
                vault, vaults, null, "note", {}, { _, _ -> }, preview = mapOf("notes" to "Locker at the gym"),
                previewExtra = listOf(
                    io.github.ktnreddy.blackboxus.core.FieldInput("text", "Locker number", "214"),
                    io.github.ktnreddy.blackboxus.core.FieldInput("text", "", ""),
                    io.github.ktnreddy.blackboxus.core.FieldInput("text", "", "8841"),
                ),
            )
        }
        shot("14-edit-login") {
            EditItem(
                vault, vaults, login, "login", {}, { _, _ -> },
                preview = mapOf("username" to "maya@example.com", "password" to "quiet-harbor-velvet-7", "url" to "github.com"),
            )
        }
    }

    private val two = listOf(AccountChoice("a", "maya@example.com", true), AccountChoice("b", "maya@northwind.example"))

    @Test
    fun severalAccounts() {
        shot("54-unlock-accounts") { Unlock(locked.copy(accounts = two), "", {}, {}, {}) }
        shot("55-add-account") { FirstRun("", {}, {}, {}, accounts = two.map { it.copy(active = false) }) }
    }

    @Test
    fun securityKey() {
        val keys = listOf(SecurityKey("a", 1_760_000_000_000), SecurityKey("b", 1_765_000_000_000))
        shot("51-two-step-keys") { TwoStepPage({}, {}, TwoStepStatus(true, 9, keys)) }
        shot("52-add-key") { AddKeyPage({}, {}) }
    }

    @Test
    fun tabs() {
        shot("15-generator") { GeneratorTab({}, preview = Generated("maple-orbit-lantern7-quiet", 58, "Very strong")) }
        val health = Health(
            logins = 24, score = 79, leaks_checked = true,
            findings = listOf(
                Finding("v1", "Personal", "1", "Dropbox", "maya@example.com", leaked = 3_861_000),
                Finding("v1", "Personal", "2", "Gmail", "maya@example.com", reused = 2),
                Finding("v1", "Personal", "3", "Netflix", "maya", reused = 2, weak = true),
            ),
            two_step = listOf(SiteAdvice("v1", "Personal", "4", "GitHub", "maya", "github.com")),
            insecure = listOf(SiteAdvice("v1", "Personal", "5", "Book club", "maya", "books.example.com")),
            cards = listOf(CardDue("v1", "Personal", "6", "Travel card", "2027-01")),
        )
        shot("16-security") { SecurityTab(emptyList(), { _, _ -> }, preview = health) }
        val status = locked.copy(locked = false, version = "1.0.0", hello = HelloStatus(available = true, enabled = true))
        shot("17-settings") {
            SettingsTab(status, 1, {}, { _, _ -> }, {}, {}, emptyList(), false, System.currentTimeMillis(), false, {}, preview = true)
        }
        for ((n, page) in listOf("a" to "Unlocking", "b" to "Autofill", "c" to "SignIn", "d" to "Account", "e" to "Data", "f" to "Widgets")) {
            shot("17$n-settings-${page.lowercase()}") {
                SettingsTab(status, 1, {}, { _, _ -> }, {}, {}, emptyList(), false, System.currentTimeMillis(), false, {}, preview = true, previewArea = page)
            }
        }
        val now = System.currentTimeMillis()
        shot("18-devices") {
            DevicesPage({}, {}, preview = listOf(
                DeviceView("a", "Android · BlackBoxus 1.0.0", now - 90 * 86_400_000L, now, current = true),
                DeviceView("b", "Windows · BlackBoxus 0.3.0", now - 30 * 86_400_000L, now - 5 * 3_600_000L),
            ))
        }
    }

    @Test
    fun anAttachedPicture() {
        val made = android.graphics.Bitmap.createBitmap(900, 560, android.graphics.Bitmap.Config.ARGB_8888)
        android.graphics.Canvas(made).drawColor(0xFF4B7F8C.toInt())
        shot("21-picture") { io.github.ktnreddy.blackboxus.ui.screens.PictureScreen(io.github.ktnreddy.blackboxus.ui.screens.ShownPicture("Passport scan.png", made.asImageBitmap())) {} }
        // Not something Android can draw: said, not a crash.
        org.junit.Assert.assertNull(io.github.ktnreddy.blackboxus.ui.screens.decodePicture(io.github.ktnreddy.blackboxus.core.Picture("x.png", "image/png", "aGVsbG8=")))
    }

    @Test
    fun devices() {
        shot("19-add-device") { AddDevicePage({}, {}) }
        shot("20-sign-in-notice") {
            SignInNoticeCard(
                SignInNotice("a".repeat(43), "Windows · BlackBoxus 1.0.0", System.currentTimeMillis()),
                {}, {},
            )
        }
    }
}
