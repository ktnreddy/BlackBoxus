package io.github.ktnreddy.blackboxus.ui

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import io.github.ktnreddy.blackboxus.core.AccountChoice
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.screens.AccountsSheet
import io.github.ktnreddy.blackboxus.ui.screens.OrganizeSheet
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Sheets slide in, so each is pictured once it has settled. Next to
 * [ScreensTest], whose screens are pictured as they first appear.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-xxhdpi", application = android.app.Application::class)
@OptIn(ExperimentalRoborazziApi::class)
class SheetsTest {
    @get:Rule val compose = createComposeRule()

    private val two = listOf(AccountChoice("a", "maya@example.com", true), AccountChoice("b", "maya@northwind.example"))

    @Test
    fun organizeSheet() {
        compose.setContent {
            BlackBoxusTheme {
                OrganizeSheet(
                    "3 items", listOf("Bank", "Travel"),
                    listOf(VaultSummary("v2", "Work", items = 2, writable = true, owner = true, mine = true), VaultSummary("v3", "Family", items = 9, writable = true, shared = true)),
                    false, {}, {}, {},
                )
            }
        }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/44b-organize.png")
        compose.onNodeWithText("Travel").assertExists()
        compose.onNodeWithText("Family").assertExists()
    }

    @Test
    fun accountsSheet() {
        compose.setContent { BlackBoxusTheme { AccountsSheet(two, {}) {} } }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/53-accounts.png")
        compose.onNodeWithText("Add another account").assertExists()
    }
}
