package io.github.ktnreddy.blackboxus.autofill

import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.TextView
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements

/** Stands in for the shared Rust code: answers what it was told to. */
@Implements(AutofillBroker::class)
class StandIn {
    @Implementation
    fun connected() = true

    @Implementation
    fun ask(question: JSONObject, timeoutMs: Long): JSONObject? = synchronized(asked) {
        asked += question
        JSONObject(if (question.getString("kind") == "save_to") vaults else """{"saved":true,"updated":false,"vault_name":"X"}""")
    }

    companion object {
        val asked = mutableListOf<JSONObject>()
        var vaults = ""
    }
}

/** Saving a login typed into another app says where it goes, and lets it be changed. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(
    sdk = [36], qualifiers = "w411dp-h891dp-xxhdpi", application = android.app.Application::class,
    shadows = [StandIn::class], instrumentedPackages = ["io.github.ktnreddy.blackboxus.autofill"],
)
@OptIn(ExperimentalRoborazziApi::class)
class SaveWhereTest {
    private val family = """{"id":"f","name":"Family","shared":true}"""
    private val personal = """{"id":"p","name":"Personal","shared":false}"""

    private fun all(view: View): List<TextView> = when {
        view.visibility != View.VISIBLE -> emptyList()
        view is ViewGroup -> (0 until view.childCount).flatMap { all(view.getChildAt(it)) }
        view is TextView -> listOf(view)
        else -> emptyList()
    }

    private fun AutofillSaveActivity.words() = all(findViewById(android.R.id.content)).joinToString("\n") { it.text }

    /** Lets the worker answer. */
    private fun settle() = repeat(20) {
        Thread.sleep(20)
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun open(vaults: String): AutofillSaveActivity {
        StandIn.asked.clear()
        StandIn.vaults = vaults
        PendingSave.put(PendingSave("shop.example", "maya@example.com", "pw".toCharArray(), "https://shop.example", "com.android.chrome"))
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(android.Manifest.permission.HIDE_OVERLAY_WINDOWS)
        return Robolectric.buildActivity(AutofillSaveActivity::class.java).setup().get().also { settle() }
    }

    private fun AutofillSaveActivity.save(): JSONObject {
        all(findViewById(android.R.id.content)).first { it is Button && it.text == "Save" }.performClick()
        settle()
        return StandIn.asked.last()
    }

    @After
    fun forget() = PendingSave.clear()

    @Test
    fun severalVaults() {
        val sheet = open("""{"vaults":[$family,$personal],"chosen":"p","update":null}""")
        assertTrue(sheet.words(), sheet.words().contains("Vault\nPersonal"))
        captureScreenRoboImage("build/screens/92-save-where.png")
        val saved = sheet.save()
        assertEquals("save" to "p", saved.getString("kind") to saved.getString("vault"))
    }

    @Test
    fun oneVault() {
        val sheet = open("""{"vaults":[$personal],"chosen":"p","update":null}""")
        assertFalse(sheet.words().contains("Vault\n"))
        assertTrue(sheet.save().isNull("vault"))
    }

    @Test
    fun anotherPersonsVaultIsNeverTakenByItself() {
        val sheet = open("""{"vaults":[$family,{"id":"w","name":"Work","shared":true}],"chosen":null,"update":null}""")
        assertTrue(sheet.words().contains("Choose a vault"))
        assertEquals("save_to", sheet.save().getString("kind"))
    }

    @Test
    fun oneThereAlreadyIsUpdatedWhereItIs() {
        val sheet = open("""{"vaults":[$family,$personal],"chosen":"f","update":"Family"}""")
        assertTrue(sheet.words().contains("updated in Family") && !sheet.words().contains("Vault\n"))
        assertTrue(sheet.save().isNull("vault"))
    }
}
