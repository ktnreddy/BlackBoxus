package io.github.ktnreddy.blackboxus.ui

import androidx.compose.runtime.Composable
import com.github.takahirom.roborazzi.captureRoboImage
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
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.DeviceView
import io.github.ktnreddy.blackboxus.core.Finding
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.Health
import io.github.ktnreddy.blackboxus.core.TwoStep
import io.github.ktnreddy.blackboxus.ui.screens.DevicesPage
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
        val now = 1_764_700_000_000L
        val synced = Synced(
            vaults = listOf(
                VaultSummary("v1", "Personal", items = 6, writable = true, owner = true),
                VaultSummary("v2", "Family", items = 3, writable = true, owner = true, shared = true),
            ),
            offline = true,
            waiting = 2,
        )
        val items = listOf(
            ItemSummary("1", "login", "GitHub", "maya@example.com", now, has_code = true, favorite = true, tags = listOf("work")),
            ItemSummary("2", "login", "Gmail", "maya@example.com", now - 1000),
            ItemSummary("3", "card", "Visa", "•••• 4242", now - 2000),
            ItemSummary("4", "note", "Wi-Fi at home", "Note", now - 3000, pending = "edited"),
            ItemSummary("5", "login", "Bank of 🦊", "maya", now - 4000),
            ItemSummary("6", "api", "Cloudflare token", "API key", now - 5000),
        )
        val status = locked.copy(locked = false)
        shot("09-vaults") { Main(status, { _, _ -> }, preview = synced, previewItems = items) }
        shot("10-vaults-online") {
            Main(status, { _, _ -> }, preview = synced.copy(offline = false, waiting = 0), previewItems = items)
        }
    }

    @Test
    fun kit() {
        val kit = KitView(
            email = "maya@example.com",
            server = "api.blackboxus.workers.dev",
            secret_key = "A3K7-QH2M-9PXR-T4WN-8BCD-62FG-VJ5L",
            recovery_key = "maple-orbit-lantern-quiet-harbor-velvet-cinder-meadow-falcon-ripple-summit-tundra",
        )
        shot("08-kit") { Kit(kit, again = false, step = "Step 3 of 4", onDone = {}) }
    }

    @Test
    fun item() {
        val now = System.currentTimeMillis()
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
            tags = listOf("work", "dev"),
            password_history = listOf(now - 40 * 86_400_000L),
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
        val vault = VaultSummary("v1", "Personal", items = 6, writable = true, owner = true)
        val vaults = listOf(vault, VaultSummary("v2", "Family", writable = true))
        shot("13-new-login") { EditItem(vault, vaults, null, "login", {}, { _, _ -> }, preview = emptyMap()) }
        shot("14-edit-login") {
            EditItem(
                vault, vaults, login, "login", {}, { _, _ -> },
                preview = mapOf("username" to "maya@example.com", "password" to "quiet-harbor-velvet-7", "url" to "github.com"),
            )
        }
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
            two_step = listOf(TwoStep("v1", "Personal", "4", "GitHub", "maya", "github.com")),
        )
        shot("16-security") { SecurityTab(emptyList(), { _, _ -> }, preview = health) }
        val status = locked.copy(locked = false, version = "1.0.0", hello = HelloStatus(available = true, enabled = true))
        shot("17-settings") {
            SettingsTab(status, 1, {}, { _, _ -> }, {}, {}, emptyList(), false, System.currentTimeMillis(), false, {}, preview = true)
        }
        val now = System.currentTimeMillis()
        shot("18-devices") {
            DevicesPage({}, {}, preview = listOf(
                DeviceView("a", "Android · BlackBoxus 1.0.0", now - 90 * 86_400_000L, now, current = true),
                DeviceView("b", "Windows · BlackBoxus 0.3.0", now - 30 * 86_400_000L, now - 5 * 3_600_000L),
            ))
        }
    }
}
