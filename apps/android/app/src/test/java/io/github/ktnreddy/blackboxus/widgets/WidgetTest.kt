package io.github.ktnreddy.blackboxus.widgets

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.FieldView
import io.github.ktnreddy.blackboxus.core.Generated
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.ItemView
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
        val shapes = Widgets.picks(context, true, emptyList(), emptyMap()).keys
        assertEquals(Shape(56, 56), shapeFor(shapes, 75, 82))
        assertEquals(Shape(210, 56), shapeFor(shapes, 344, 82))
        assertEquals(Shape(126, 126), shapeFor(shapes, 165, 370))
        assertEquals(Shape(230, 146), shapeFor(shapes, 344, 178))
        assertEquals(Shape(276, 286), shapeFor(shapes, 344, 370))
        // Smaller than any of them.
        assertEquals(Shape(56, 56), shapeFor(shapes, 30, 30))
    }

    private val eight = listOf("GitHub", "Google", "Netflix").map(::entry) + entry("Card").copy(card = true) +
        entry("GitHub").copy(key = "code", code = true) + listOf("Dropbox", "Spotify", "example.com").map(::entry)

    @Test
    fun quickPicksInEverySize() {
        val all = Widgets.picks(context, true, eight, emptyMap())
        fun at(file: String, wide: Int, tall: Int) = texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
        // The small ones are logos only.
        assertEquals(emptyList<String>(), at("80-picks-1x1", 75, 82))
        assertEquals(emptyList<String>(), at("80-picks-2x1", 165, 82))
        assertEquals(emptyList<String>(), at("80-picks-4x1", 344, 82))
        assertEquals(emptyList<String>(), at("80-picks-2x2", 165, 178))
        val four = listOf("Search vault", "GitHub", "Google", "Netflix", "Card")
        assertEquals(four, at("80-picks-4x2", 344, 178))
        assertEquals(four + listOf("GitHub", "Dropbox", "Spotify", "example.com"), at("80-picks-4x3", 344, 274))
        assertEquals(four + listOf("GitHub", "Dropbox", "Spotify", "example.com", "New login", "New password"), at("80-picks-4x4", 344, 370))
        // The least room each may be drawn in.
        for ((shape, views) in all) picture("81-picks-least-${shape.wide}x${shape.tall}", views, shape.wide, shape.tall)
    }

    @Test
    fun emptyWidgetsSayWhatToDo() {
        fun at(all: Map<Shape, RemoteViews>, file: String) = texts(picture(file, all.getValue(shapeFor(all.keys, 344, 178)), 344, 178))
        assertEquals(listOf("Search vault", "Tap to choose your quick picks"), at(Widgets.picks(context, true, emptyList(), emptyMap()), "82-picks-empty"))
        assertEquals(listOf("Sign in to BlackBoxus first"), at(Widgets.picks(context, false, emptyList(), emptyMap()), "82-picks-signed-out"))
        assertEquals(listOf("My details", "Tap to choose your details"), at(Widgets.details(context, true, emptyList()), "82-details-empty"))
    }

    private fun detail(name: String, who: String) = WidgetEntry(who + name, "v", who, name, field = name, who = who)

    @Test
    fun myDetailsInEverySize() {
        val mine = listOf("Address", "Phone", "Email", "Passport number", "PAN number", "Licence number").map { detail(it, "Home") }
        val both = mine.take(4) + listOf("Address", "Phone", "PAN number").map { detail(it, "Mum") }
        fun at(file: String, list: List<WidgetEntry>, wide: Int, tall: Int): List<String> {
            val all = Widgets.details(context, true, list)
            return texts(picture(file, all.getValue(shapeFor(all.keys, wide, tall)), wide, tall))
        }
        assertEquals(listOf("Address"), at("83-details-2x1", mine, 165, 82))
        assertEquals(listOf("My details", "Address", "Phone", "Email"), at("83-details-2x2", mine, 165, 178))
        assertEquals(listOf("My details") + mine.map { it.name }, at("83-details-4x2", mine, 344, 178))
        // Two people: each line says whose.
        assertEquals(listOf("My details") + both.flatMap { listOf(it.name, it.who) }, at("83-details-4x3", both, 344, 274))
        for ((shape, views) in Widgets.details(context, true, both)) picture("84-details-least-${shape.wide}x${shape.tall}", views, shape.wide, shape.tall)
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

    /** The shapes the home screen's widget picker shows. */
    @Test
    fun thePreviewsCanBeDrawn() {
        for (layout in listOf(R.layout.widget_picks_preview, R.layout.widget_details_preview, R.layout.widget_new_password)) {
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

    @Test
    fun aDetail() {
        sheet("68-detail") { DetailPart(detail("Passport number", "Home"), "Z0000000", true, 30) {} }
        compose.onNodeWithText("Z0000000").assertExists()
        compose.onNodeWithText("Copied. Clears after 30 seconds.").assertExists()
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
