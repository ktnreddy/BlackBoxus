package io.github.ktnreddy.blackboxus.widgets

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.core.TotpCode
import io.github.ktnreddy.blackboxus.ui.BlackBoxusTheme
import io.github.ktnreddy.blackboxus.ui.OverSheet
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
        assertEquals("Mail", CodesWidget.entry(context, "v", item).name)
        assertTrue(CodesWidget.fits(item))
        assertFalse(CodesWidget.fits(item.copy(trashed_ms = 1)))
        assertFalse(CodesWidget.fits(item.copy(has_code = false)))
    }

    @Test
    fun sameNamesAreNumbered() =
        assertEquals(listOf("a", "b", "a 2"), numbered(listOf(entry("a"), entry("b"), entry("a"))).map { it.name })

    /** Lays the widget out as a home screen would, and pictures it. */
    private fun draw(file: String, signedIn: Boolean, vararg names: String): View {
        val density = context.resources.displayMetrics.density
        val (w, h) = (348 * density).toInt() to (178 * density).toInt()
        val parent = FrameLayout(context)
        val view = CodesWidget.views(context, signedIn, names.map(::entry), emptyMap()).apply(context, parent)
        view.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        view.layout(0, 0, w, h)
        val picture = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(picture))
        File("build/screens").mkdirs()
        File("build/screens/$file.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return view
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
    fun theWidget() {
        val dots = "••• •••"
        assertEquals(
            listOf("One-time codes", "GitHub", dots, "Google", dots, "Dropbox", dots, "example.com", dots),
            texts(draw("60-widget", true, "GitHub", "Google", "Dropbox", "example.com")),
        )
        assertEquals(listOf("One-time codes", "A", dots, "B", dots, "C", dots), texts(draw("60b-widget-three", true, "A", "B", "C")))
        assertEquals(listOf("One-time codes", "Tap to choose accounts"), texts(draw("60c-widget-empty", true)))
        assertEquals(listOf("One-time codes", "Sign in to BlackBoxus first"), texts(draw("60d-widget-signed-out", false)))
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
    fun theAccountPicker() {
        val all = listOf("GitHub", "google.com", "Dropbox", "Discord", "Login").map(::entry)
        val titles = all.associate { it.key to it.name } + ("kgoogle.com" to "Google maya") + ("kLogin" to "maya's server")
        compose.setContent {
            BlackBoxusTheme { OverSheet({}) { PickPart(all, titles, all.take(4).map { it.key }, false, {}, {}, {}) } }
        }
        compose.waitForIdle()
        captureScreenRoboImage("build/screens/62-widget-pick.png")
        compose.onNodeWithText("Shows as google.com").assertExists()
    }
}
