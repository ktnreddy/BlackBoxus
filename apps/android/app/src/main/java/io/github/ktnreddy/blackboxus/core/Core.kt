package io.github.ktnreddy.blackboxus.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * The shared Rust code (apps/android/bridge). Everything that touches keys,
 * vaults or the server happens there; the screens ask for it by command,
 * as the desktop app's window does.
 */
object Core {
    init {
        System.loadLibrary("blackboxus")
    }

    /** Loads the library (done by this object's first use). */
    fun load() = Unit

    /** Whether [start] succeeded in this process. */
    @Volatile
    var started = false
        internal set

    /** Starts the Rust side on [dataDir] with [platform]. Once per process. */
    external fun start(dataDir: String, platform: Platform): Boolean

    /**
     * Runs [command] with [args] (a JSON object) and answers
     * `{"ok": …}` or `{"error": {"code", "message"}}`. Blocks: call it off
     * the main thread.
     */
    external fun invoke(command: String, args: String): String
}

/** A failure the Rust side reported, with its code and the words to show. */
class CoreException(val code: String, override val message: String) : Exception(message)

/** Reads an answer from [Core.invoke]: its value, or a [CoreException]. */
fun parseAnswer(answer: String): JsonElement {
    val json = Json.parseToJsonElement(answer).jsonObject
    json["error"]?.let { error ->
        val fields = error.jsonObject
        throw CoreException(
            code = fields["code"]?.jsonPrimitive?.content ?: "internal",
            message = fields["message"]?.jsonPrimitive?.content ?: "Something went wrong.",
        )
    }
    return json["ok"] ?: JsonNull
}

/** Runs [command] with [args] and returns its value, or throws [CoreException]. */
fun call(command: String, args: JsonObject = JsonObject(emptyMap())): JsonElement =
    parseAnswer(Core.invoke(command, args.toString()))
