package io.github.ktnreddy.blackboxus.core

/**
 * What only Android can do, called by the Rust side from any thread (see
 * apps/android/bridge/src/platform.rs). Kept by name: see proguard-rules.pro.
 */
interface Platform {
    /** Something happened: a sync hint, import progress, the vaults locking. */
    fun onEvent(name: String, payload: String)

    /** 0: a fingerprint or face can be checked now; 1: once one is set up; 2: no. */
    fun fingerprintStatus(): Int

    /** Encrypts [plain] with the fingerprint key: `ok:<sealed>` or `error:<code>`. */
    fun fingerprintSeal(plain: String): String

    /** Decrypts what [fingerprintSeal] made: `ok:<plain>` or `error:<code>`. */
    fun fingerprintOpen(sealed: String): String

    /** Copies a secret, marked sensitive, and clears it again later. */
    /** Copies [text], cleared again after [seconds] (as text, from Settings). */
    fun copySecret(text: String, seconds: String): Boolean

    /** Clears what was copied, now. */
    fun clearClipboard()
}
