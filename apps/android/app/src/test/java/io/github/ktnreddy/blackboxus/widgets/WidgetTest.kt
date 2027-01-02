package io.github.ktnreddy.blackboxus.widgets

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.FieldView
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.SaveTarget
import io.github.ktnreddy.blackboxus.core.SaveTo
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.ui.BlackBoxusTheme
import io.github.ktnreddy.blackboxus.ui.OverSheet
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-xxhdpi", application = android.app.Application::class)
@OptIn(ExperimentalRoborazziApi::class)
class WidgetTest {
    @get:Rule val compose = createComposeRule()
    private val context get() = ApplicationProvider.getApplicationContext<android.app.Application>()

    private fun entry(name: String) = WidgetEntry("k$name", "vault-id", "item-id", name)

    @Test
    fun namesOnTheHomeScreenAreNeverPrivate() {
        fun name(title: String, user: String, site: String?) = widgetName(title, user, site, "Login")
        assertEquals("GitHub", name("GitHub", "maya@example.com", "github.com"))
        // Anything added to the name is dropped for the website.
        assertEquals("github.com", name("GitHub maya work", "maya@example.com", "github.com"))
        assertEquals("google.com", name("My mail", "maya@example.com", "accounts.google.com"))
        assertEquals("Google", name("Google", "maya@example.com", "accounts.google.com"))
        assertEquals("id.me", name("Mine", "maya@example.com", "id.me"))
        assertEquals("github.com", name("maya@example.com", "maya@example.com", "github.com"))
        // A site that is the username itself.
        assertEquals("Login", name("Blog", "mayablogs", "mayablogs.wordpress.com"))
        assertEquals("Login", name("Maya", "maya", null))
        assertEquals("Login", name("Visa 4242", "", null))
        assertEquals("Login", name("Bank 12-34 56", "", null))
        assertEquals("Login", name("a@b.example", "", null))
        assertEquals("Work VPN", name("Work VPN", "maya@example.com", null))
        assertEquals("Login", name("", "", null))
    }

    @Test
    fun theWebsiteInPlaceOfAUsernameIsNotTakenForOne() {
        val item = ItemSummary("i", "login", "Mail", subtitle = "https://mail.example/login", site = "mail.example", has_code = true)
        assertEquals("Mail", Widgets.pick(context, "v", item).name)
    }

    @Test
    fun sameNamesAreNumbered() {
        // Not a login and its own code, which has a clock on it.
        val names = numbered(listOf(entry("a"), entry("b"), entry("a").copy(code = true), entry("a"))).map { it.name }
        assertEquals(listOf("a", "b", "a", "a 2"), names)
    }

    /** Lays a widget out as a home screen would, and pictures it. */
    private fun picture(file: String, views: RemoteViews, wide: Int, tall: Int): View {
        val density = context.resources.displayMetrics.density
        val (w, h) = (wide * density).toInt() to (tall * density).toInt()
        val view = views.apply(context, FrameLayout(context))
        view.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        view.layout(0, 0, w, h)
        val picture = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(picture))
        File("build/screens").mkdirs()
        File("build/screens/$file.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return view
    }

    @Test
    fun aCardIsOnlyEverCalledCard() {
        val shown = Widgets.pick(context, "v", ItemSummary("i", "card", "Visa 4242 maya", subtitle = "4242"))
        assertEquals("Card", shown.name)
        assertTrue(shown.card)
    }

    @Test
    fun oldPhonesPickTheLargestShapeThatFits() {
        val picks = Widgets.picks(context, true, emptyList(), emptyMap()).keys
        assertEquals(Shape(230, 110), shapeFor(picks, 344, 178))
        assertEquals(Shape(230, 286), shapeFor(picks, 344, 370))
        val details = Widgets.details(context, true, emptyList()).keys
        assertEquals(Shape(110, 140), shapeFor(details, 165, 178))
        assertEquals(Shape(230, 140), shapeFor(details, 344, 178))
        // Smaller than any of them.
        assertEquals(Shape(110, 110), shapeFor(details, 30, 30))
    }

    private val eight = listOf("GitHub", "Google", "Netflix").map(::entry) + entry("Card").copy(card = true) +
        entry("GitHub").copy(key = "code", code = true) + listOf("Dropbox", "Spotify", "example.com").map(::entry)

    @Test
    fun quickPicksInBothSizes() {
        val all = Widgets.picks(context, true, eight, emptyMap())
        fun at(file: String, wide: Int, tall: Int) = texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
        assertEquals(listOf("GitHub", "Google", "Netflix", "Card", "Search vault"), at("80-picks-4x2", 344, 178))
        val every = listOf("Search vault", "GitHub", "Google", "Netflix", "Card", "GitHub", "Dropbox", "Spotify", "example.com", "New login", "New password")
        assertEquals(every, at("80-picks-4x4", 344, 370))
    }

    @Test
    fun emptyWidgetsSayWhatToDo() {
        fun at(all: Map<Shape, RemoteViews>, file: String) = texts(picture(file, all.getValue(shapeFor(all.keys, 344, 178)), 344, 178))
        assertEquals(listOf("Tap to choose your quick picks", "Search vault"), at(Widgets.picks(context, true, emptyList(), emptyMap()), "82-picks-empty"))
        assertEquals(listOf("Sign in to BlackBoxus first"), at(Widgets.picks(context, false, emptyList(), emptyMap()), "82-picks-signed-out"))
        assertEquals(listOf("Tap to choose your details", "My details"), at(Widgets.details(context, true, emptyList()), "82-details-empty"))
    }

    private fun detail(name: String, who: String) = WidgetEntry(who + name, "v", who, name, field = name, who = who)

    @Test
    fun myDetailsInBothSizes() {
        val mine = listOf("Passport number", "PAN number", "Address", "Email", "Licence number", "Phone").map { detail(it, "Home") }
        val both = mine.take(3) + listOf("Address", "PAN number").map { detail(it, "Mum") }
        fun at(file: String, list: List<WidgetEntry>, wide: Int, tall: Int): List<String> {
            val all = Widgets.details(context, true, list)
            val shown = texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
            assertEquals("My details", shown.last())
            return shown.dropLast(1)
        }
        assertEquals(listOf("Passport", "PAN", "Address"), at("83-details-2x2", mine, 165, 178))
        assertEquals(listOf("Passport", "PAN", "Address", "Email", "Licence", "Phone"), at("83-details-4x2", mine, 344, 178))
        assertEquals(6, at("83-details-4x2-low", mine, 300, 112).size)
        assertEquals(6, at("83-details-4x2-tall", mine, 380, 236).size)
        at("83-details-4x2-five", mine.take(5), 344, 178)
        at("83-details-4x2-one", mine.take(1), 344, 178)
        at("83-details-2x2-two", mine.take(2), 165, 178)
        at("83-details-2x2-name", listOf("Full name").map { detail(it, "Home") } + mine.take(2), 165, 178)
        // Two people: each card says whose.
        assertEquals(both.flatMap { listOf(it.name.removeSuffix(" number"), it.who) }, at("83-details-4x2-two", both, 344, 178))
        at("83-details-2x2-people", both.drop(2), 165, 178)
    }

    private val address = ItemView(
        "i", "identity", "Home",
        fields = listOf(
            FieldView("text", "Full name", "Maya Rao"), FieldView("text", "Address", "12 Lake Road"), FieldView("text", "Address line 2", ""),
            FieldView("text", "City", "Pune"), FieldView("text", "Postal code", "411001"), FieldView("concealed", "Passport number", concealed = true),
            FieldView("text", "PIN 4242", "x"), FieldView("text", "Phone", " "),
        ),
    )

    @Test
    fun onlyKnownDetailsCanBeChosen() {
        // Not a name someone made up, nor an empty one.
        assertEquals(listOf("Full name", "Address", "Passport number"), detailsOf(address))
        assertEquals(5, detailField(address, "Passport number"))
        assertEquals("12 Lake Road, Pune, 411001", addressLine(address))
        val someone = Widgets.detail(context, "v", ItemSummary("i", "identity", "Z1234567"), "Passport number")
        assertEquals("Passport number" to "Someone", someone.name to someone.who)
    }

    @Test
    fun theNewPasswordWidget() {
        val views = Widgets.newPassword(context)
        assertEquals(listOf("New password", "Tap to make one"), texts(picture("64-new-password", views, 165, 178)))
    }

    @Test
    fun lockEverywhere() = assertEquals(listOf("Lock all"), texts(picture("85-lock-all", Widgets.lockAll(context), 75, 82)))

    @Test
    fun dropInSaysOnlyHowMuchWaits() {
        fun at(file: String, waiting: Int, wide: Int, tall: Int): List<String> {
            val all = Widgets.drop(context, waiting)
            return texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
        }
        assertEquals(listOf("Drop in", "2 waiting to be filed"), at("86-drop-2x2", 2, 165, 178))
        assertEquals(listOf("Drop in", "Tap to add something"), at("86-drop-2x2-none", 0, 165, 178))
        assertEquals(listOf("2 waiting to be filed", "Note", "Password", "QR code", "File"), at("86-drop-4x2", 2, 344, 178))
    }

    @Test
    fun comingUpInBothSizes() {
        val today = java.time.LocalDate.of(2027, 1, 1)
        fun due(name: String, date: String, change: Boolean = false) = entry(name).copy(date = date, change = change)
        val login = due("github.com", "2027-03-01", change = true)
        val mine = listOf(due("Passport", "2031-05-09"), due("Card", "2027-01-13").copy(card = true), login, due("Fridge warranty", "2027-09-01"))
        val all = Widgets.coming(context, true, mine, today)
        fun at(file: String, wide: Int, tall: Int) = texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
        assertEquals(listOf("12", "days until your card runs out", "13 Jan"), at("88-coming-2x2", 165, 178))
        assertEquals(listOf("Coming up", "Card", "13 Jan", "github.com", "1 Mar", "Fridge warranty", "1 Sept").map { it.replace("Sept", shortDate(java.time.LocalDate.of(2027, 9, 1), today).drop(2)) }, at("88-coming-4x2", 344, 178))
        val none = Widgets.coming(context, true, emptyList(), today)
        assertEquals(listOf("Coming up", "Tap to choose what to count down to"), texts(picture("88-coming-none", none.getValue(Shape(230, 160)), 344, 178)))
        fun on(entry: WidgetEntry, date: String) = countdown(entry, java.time.LocalDate.parse(date), today)
        assertEquals("1" to "day until Passport runs out", on(mine[0], "2027-01-02"))
        assertEquals("4" to "years until Passport runs out", on(mine[0], "2031-05-09"))
        assertEquals("0" to "Passport runs out today", on(mine[0], "2027-01-01"))
        assertEquals("0" to "days left. Your card has run out", on(mine[1], "2026-12-31"))
        assertEquals("59" to "days until you change github.com", on(login, "2027-03-01"))
        assertEquals("0" to "Time to change github.com", on(login, "2026-12-01"))
        assertEquals("9 May 2031", shortDate(java.time.LocalDate.of(2031, 5, 9), today))
    }

    @Test
    fun whatIsComingUpHasASafeName() {
        fun dated(type: String, title: String) = Widgets.dated(context, "v", ItemSummary("i", type, title, due = "2027-05-09"))
        assertEquals("Passport", dated("identity", "Passport")?.name)
        // Its number, typed as the name.
        assertEquals("Something", dated("identity", "Passport Z1234567")?.name)
        assertEquals("Card", dated("card", "Visa 4242")?.name)
        assertEquals(null, Widgets.dated(context, "v", ItemSummary("i", "note", "Fridge")))
    }

    @Test
    fun droppingSomethingIn() {
        var put = Triple("", "", "")
        var asked = ""
        var added = ""
        var later = 0
        val private = SaveTarget("p", "Personal")
        val family = SaveTarget("f", "Family", shared = true)
        val at = androidx.compose.runtime.mutableStateOf(DropInActivity.At.Choose)
        sheet("90-drop-choose") {
            DropPart(
                at.value, false, null, SaveTo(listOf(family, private), "p"), "Personal",
                { asked = it }, { k, t, n -> put = Triple(k, t, n) }, {}, { added = it.name }, {}, { later++ },
            )
        }
        compose.onNodeWithText("QR code").performClick()
        assertEquals(DropInActivity.CODE, asked)
        fun to(next: DropInActivity.At, name: String) {
            at.value = next
            compose.waitForIdle()
            captureScreenRoboImage("build/screens/$name.png")
        }
        at.value = DropInActivity.At.Note
        compose.waitForIdle()
        compose.onAllNodes(androidx.compose.ui.test.hasSetTextAction())[0].performTextInput("Gate code is with the guard")
        compose.onAllNodes(androidx.compose.ui.test.hasSetTextAction())[1].performTextInput("Gate")
        captureScreenRoboImage("build/screens/90-drop-note.png")
        compose.onNodeWithText("Drop it in").performClick()
        assertEquals(Triple("note", "Gate code is with the guard", "Gate"), put)
        // Sealed already: now or later.
        to(DropInActivity.At.Sealed, "90-drop-sealed")
        compose.onNodeWithText("Unlock and add it now").assertExists()
        compose.onNodeWithText("Later").performClick()
        assertEquals(1, later)
        // The private vault first, and another by choice, which says who sees it.
        to(DropInActivity.At.Where, "90-drop-where")
        compose.onNodeWithText("Family is shared", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Personal").performClick()
        compose.onNodeWithText("Family").performClick()
        compose.onNodeWithText("Family is shared", substring = true).assertExists()
        captureScreenRoboImage("build/screens/90-drop-shared.png")
        compose.onNodeWithText("Add to vault").performClick()
        assertEquals("Family", added)
        to(DropInActivity.At.Added, "90-drop-added")
        // What was typed doesn't come back for the next one.
        to(DropInActivity.At.Password, "90-drop-password")
        compose.onNodeWithText("Gate code is with the guard").assertDoesNotExist()
    }

    @Test
    fun choosingWhatIsComingUp() {
        val all = listOf(entry("Passport").copy(date = "2031-05-09"), entry("Card").copy(card = true, date = "2099-01-31"))
        sheet("91-coming-pick") { PickPart(WidgetKind.Coming, all, mapOf("kPassport" to "Passport", "kCard" to "Visa 4242"), listOf("kPassport"), false, {}, {}, {}) }
        compose.onNodeWithText("Runs out 9 May 2031").assertExists()
        compose.onNodeWithText("Runs out 31 Jan 2099 · shows as Card").assertExists()
    }

    @Test
    fun lockedEverywhere() {
        sheet("92-locked-everywhere") { LockedPart(true) {} }
        compose.onNodeWithText("Close").assertExists()
    }

    /** The shapes the home screen's widget picker shows. */
    @Test
    fun thePreviewsCanBeDrawn() {
        for (layout in listOf(R.layout.widget_picks_preview, R.layout.widget_details_preview, R.layout.widget_new_password, R.layout.widget_coming_preview)) {
            picture("65-preview-${context.resources.getResourceEntryName(layout)}", RemoteViews(context.packageName, layout), 344, 178)
        }
    }

    private fun sheet(file: String, content: @Composable ColumnScope.() -> Unit) {
        compose.setContent { BlackBoxusTheme { OverSheet({}, content) } }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/$file.png")
    }

    @Test
    fun aFavouriteLogin() {
        val login = ItemView(
            "i", "login", "GitHub",
            fields = listOf(FieldView("url", value = "github.com"), FieldView("username", value = "maya@example.com"), FieldView("password", concealed = true)),
        )
        val copied = mutableListOf<Pair<Int, String>>()
        sheet("66-pick-login") { FieldsPart(login, TotpCode("492817", 30, 18), "Password", 30, { i, n -> copied += i to n }, { copied += -1 to "code" }) }
        compose.onNodeWithText("Password copied. Clears after 30 seconds.").assertExists()
        compose.onNodeWithContentDescription("Copy password").performClick()
        // By its place in the item, not on the sheet.
        compose.onNodeWithContentDescription("Copy one-time code").performClick()
        assertEquals(listOf(2 to "Password", -1 to "code"), copied)
    }

    @Test
    fun aFavouriteCard() {
        val card = ItemView(
            "i", "card", "Visa",
            fields = listOf(
                FieldView("cardholder", value = "Maya"), FieldView("card_number", concealed = true),
                FieldView("card_expiry", value = "08/29"), FieldView("card_code", concealed = true),
            ),
        )
        sheet("67-pick-card") { FieldsPart(card, null, null, 30, { _, _ -> }, {}) }
        compose.onNodeWithText("Tap to copy").assertExists()
        compose.onNodeWithContentDescription("Copy card number").assertExists()
    }

    @Test
    fun aNewPassword() {
        var saved = 0
        sheet("68-new-password-sheet") {
            NewPasswordPart(Generated("harvest-canyon-violet-7-lantern", 57, "Very strong"), "passphrase", true, 30, true, {}, {}, {}, { saved++ })
        }
        compose.onNodeWithText("Copied. Clears after 30 seconds.").assertExists()
        compose.onNodeWithText("Save as a login").performClick()
        assertEquals(1, saved)
    }

    /** Slid out of the widget: a few moments of it, then all of it. */
    @Test
    fun aDetail() {
        var closed = false
        var said by androidx.compose.runtime.mutableStateOf(true)
        val density = context.resources.displayMetrics.density
        fun dp(n: Int) = (n * density).toInt()
        compose.mainClock.autoAdvance = false
        compose.setContent {
            BlackBoxusTheme {
                WalletCard(
                    "Passport number", null, "Z0000000", R.drawable.widget_detail_passport, WalletRow.Back,
                    android.graphics.Rect(dp(39), dp(64), dp(186), dp(105)), said, 30, {}, { closed = true },
                )
            }
        }
        compose.mainClock.advanceTimeByFrame()
        for (ms in listOf(1, 180, 110, 90, 130, 300)) {
            compose.mainClock.advanceTimeBy(ms.toLong())
            captureScreenRoboImage("build/screens/68-detail-${compose.mainClock.currentTime}.png")
        }
        compose.onNodeWithText("Z0000000").assertExists()
        compose.onNodeWithText("Copied. Clears after 30 seconds.").assertExists()
        compose.runOnUiThread {
            said = false
            androidx.compose.runtime.snapshots.Snapshot.sendApplyNotifications()
        }
        compose.mainClock.advanceTimeBy(50)
        compose.onNodeWithText("No longer on the clipboard. Tap the card to copy.").assertExists()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.mainClock.advanceTimeBy(200)
        androidx.compose.runtime.snapshots.Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeBy(250)
        assertEquals(false, closed)
        captureScreenRoboImage("build/screens/68-detail-closing.png")
        compose.mainClock.advanceTimeBy(600)
        assertEquals(true, closed)
    }

    /** Nowhere to slide from: it's there at once. A long one, and whose. */
    @Test
    fun aLongDetail() {
        compose.setContent {
            BlackBoxusTheme {
                WalletCard("Address", "Mum", "12 Lake Road, Flat 4B, Riverside Gardens, Pune, Maharashtra 411001, India", R.drawable.widget_detail_address, WalletRow.Front, null, true, 30, {}, {})
            }
        }
        captureScreenRoboImage("build/screens/68-detail-long.png")
        compose.onNodeWithText("Mum").assertExists()
    }

    @Test
    fun choosingMyDetails() {
        val all = listOf("Address", "Passport number").map { detail(it, "Home") } + detail("PAN number", "Mum")
        sheet("69-details-pick") { PickPart(WidgetKind.Details, all, all.associate { it.key to it.who!! }, listOf(all[0].key), false, {}, {}, {}) }
        compose.onNodeWithText("PAN number").assertExists()
        compose.onNodeWithText("Mum").assertExists()
    }

    private fun texts(view: View): List<String> = when (view) {
        is TextView -> if (view.isShownIn()) listOf(view.text.toString()) else emptyList()
        is android.view.ViewGroup -> (0 until view.childCount).flatMap { texts(view.getChildAt(it)) }
        else -> emptyList()
    }

    private fun View.isShownIn(): Boolean {
        var v: View? = this
        while (v != null) {
            if (v.visibility != View.VISIBLE) return false
            v = v.parent as? View
        }
        return true
    }

    @Test
    fun theCodeSheet() {
        compose.setContent {
            BlackBoxusTheme {
                OverSheet({}) { CodePart("GitHub", "maya@example.com", null, TotpCode("492817", 30, 18), "492817", 30) {} }
            }
        }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/61-widget-code.png")
        compose.onNodeWithText("492 817").assertExists()
        compose.onNodeWithText("Copied. Clears after 30 seconds.").assertExists()
    }

    @Test
    fun aNewCodeIsNotCalledCopied() {
        compose.setContent {
            BlackBoxusTheme { OverSheet({}) { CodePart("GitHub", "", null, TotpCode("111222", 30, 29), "492817", 30) {} } }
        }
        compose.waitForIdle()
        compose.onNodeWithText("New code. Tap to copy it.").assertExists()
    }

    @Test
    fun choosingQuickPicks() {
        val all = listOf(entry("GitHub"), entry("GitHub").copy(key = "code", code = true), entry("google.com"), entry("Card").copy(card = true))
        val titles = mapOf("kGitHub" to "GitHub", "code" to "GitHub", "kgoogle.com" to "Google maya", "kCard" to "Visa 4242")
        sheet("69-picks-pick") { PickPart(WidgetKind.Picks, all, titles, listOf("kGitHub", "code"), false, {}, {}, {}) }
        compose.onNodeWithText("Shows as google.com").assertExists()
        compose.onNodeWithText("Shows as Card").assertExists()
        compose.onNodeWithText("One-time code, copied at once").assertExists()
    }
}
