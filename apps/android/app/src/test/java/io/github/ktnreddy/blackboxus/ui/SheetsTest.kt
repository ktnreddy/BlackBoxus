package io.github.ktnreddy.blackboxus.ui

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import io.github.ktnreddy.blackboxus.core.AccountChoice
import io.github.ktnreddy.blackboxus.core.SaveTarget
import io.github.ktnreddy.blackboxus.core.SaveTo
import io.github.ktnreddy.blackboxus.core.VaultOffer
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.screens.AccountsSheet
import io.github.ktnreddy.blackboxus.ui.screens.OfferSheet
import io.github.ktnreddy.blackboxus.ui.screens.OrganizeSheet
import io.github.ktnreddy.blackboxus.ui.screens.SaveToSettingRow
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

    private val offer = VaultOffer("v9", "Home and bills", "4T7K2M-9QXWE-31RVB-HZ5ND-08CJA", "editor", 12, 2)

    @Test
    fun offerSheet() {
        compose.setContent { BlackBoxusTheme { OfferSheet(offer, null, false, "", {}, {}, {}, {}) } }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/12-offer.png")
        compose.onNodeWithText("Accept").assertExists()
    }

    /** The safety number shown; declining asks once more. */
    @Test
    fun offerSheetChecked() {
        var declined = false
        val number = listOf("40217", "95503", "18846", "77120", "03391", "62458", "81974", "26035", "59712", "44380", "10267", "93658")
        compose.setContent { BlackBoxusTheme { OfferSheet(offer, number, false, "", {}, {}, { declined = true }, {}) } }
        compose.waitForIdle()
        compose.onNodeWithText("Decline").performScrollTo().performClick()
        org.junit.Assert.assertFalse(declined)
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/13-offer-checked.png")
        compose.onNodeWithText("Tap again to decline").performClick()
        org.junit.Assert.assertTrue(declined)
    }

    /** Settings › Autofill & passkeys: nothing to set with one vault. */
    @Test
    fun whereNewItemsGo() {
        var picked = ""
        val both = SaveTo(listOf(SaveTarget("f", "Family", shared = true), SaveTarget("p", "Personal")), "p")
        val to = androidx.compose.runtime.mutableStateOf(both.copy(vaults = both.vaults.takeLast(1)))
        compose.setContent { BlackBoxusTheme { SaveToSettingRow(to.value) { picked = it } } }
        compose.onNodeWithText("New items go to").assertDoesNotExist()
        to.value = both
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/17g-save-to.png")
        compose.onNodeWithText("Personal").performClick()
        compose.onNodeWithText("Family").performClick()
        org.junit.Assert.assertEquals("f", picked)
    }

    @Test
    fun accountsSheet() {
        compose.setContent { BlackBoxusTheme { AccountsSheet(two, {}) {} } }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/53-accounts.png")
        compose.onNodeWithText("Add another account").assertExists()
    }
}
