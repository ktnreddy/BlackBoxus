package io.github.ktnreddy.blackboxus.autofill

import io.github.ktnreddy.blackboxus.core.Core
import org.json.JSONObject

/**
 * Carries the autofill screens' questions to the shared Rust code, which
 * holds the unlocked vaults, and brings the answers back. Nothing here
 * keeps vault data: an answer goes straight to the screen that asked.
 *
 * The service runs in the app's own process, where the Rust side is
 * started with the app ([io.github.ktnreddy.blackboxus.BlackBoxusApp]), so
 * questions are answered directly. Locked, the answer says so.
 */
object AutofillBroker {
    /** Whether the Rust side is running in this process. */
    fun connected(): Boolean = Core.started

    /**
     * Asks and returns the answer, or null if the Rust side isn't running.
     * Never call on the main thread. [timeoutMs] is kept for the callers:
     * answers come straight from here.
     */
    @Suppress("UNUSED_PARAMETER")
    fun ask(question: JSONObject, timeoutMs: Long): JSONObject? {
        if (!Core.started) return null
        question.remove("id")
        // Called on background threads, where anything thrown would close
        // the app (and the app being filled can't show it): an answer that
        // can't be read counts as an error.
        return try {
            val answer = JSONObject(Core.invoke("autofill", JSONObject().put("ask", question).toString()))
            answer.optJSONObject("ok") ?: JSONObject().put("error", answer.optJSONObject("error")?.optString("code") ?: "error")
        } catch (e: Exception) {
            JSONObject().put("error", "error")
        }
    }
}
