package io.github.ktnreddy.blackboxus.core

import java.nio.file.Files
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/**
 * Drives the real Rust bridge through JNI, built for this computer (the
 * build's buildRustHost task), with a stand-in for the phone.
 */
class BridgeTest {
    /** No fingerprint, a clipboard that records, events kept. */
    private class FakePlatform : Platform {
        val events = mutableListOf<Pair<String, String>>()
        var copied: String? = null
        override fun onEvent(name: String, payload: String) {
            events += name to payload
        }
        override fun fingerprintStatus() = 2
        override fun fingerprintSeal(plain: String) = "error:unavailable"
        override fun fingerprintOpen(sealed: String) = "error:unavailable"
        override fun copySecret(text: String, seconds: String): Boolean {
            copied = text
            return true
        }
        override fun clearClipboard() {
            copied = null
        }
    }

    private fun code(block: () -> Unit): String {
        try {
            block()
        } catch (e: CoreException) {
            return e.code
        }
        fail("expected an error")
        return ""
    }

    @Test
    fun theBridgeStartsAndAnswersCommands() {
        // Before start, everything is refused.
        assertEquals("internal", code { call("app_status") })

        val dir = Files.createTempDirectory("blackboxus-bridge").toFile()
        val platform = FakePlatform()
        assertTrue(Core.start(dir.path, platform))

        // A new install: no account, locked.
        val status = call("app_status").jsonObject
        assertEquals("null", status["account"].toString())

        // Arguments go by name; secrets too.
        val rating = call(
            "rate_password",
            JsonObject(
                mapOf(
                    "password" to JsonPrimitive("correct horse battery staple"),
                    "email" to JsonPrimitive("me@example.com"),
                ),
            ),
        ).jsonObject
        assertTrue(rating.containsKey("acceptable"))

        // Copying uses the phone's clipboard.
        call("copy_text", JsonObject(mapOf("text" to JsonPrimitive("s3cret"))))
        assertEquals("s3cret", platform.copied)

        // Errors come back as codes, with words to show.
        assertEquals("no_account", code { call("unlock", JsonObject(mapOf("password" to JsonPrimitive("x")))) })
        assertEquals("invalid_request", code { call("no_such_command") })
        assertEquals("invalid_request", code { parseAnswer(Core.invoke("rate_password", "[1, 2]")) })
        assertEquals(
            "invalid_request",
            code { call("rate_password", JsonObject(mapOf("password" to JsonPrimitive(3)))) },
        )

        // Fingerprint unlock reports it isn't available here.
        val unlocks = call("app_status").jsonObject["hello"]
        if (unlocks != null) assertEquals("false", unlocks.jsonObject["available"]?.jsonPrimitive?.content ?: "false")
        dir.deleteRecursively()
    }
}
