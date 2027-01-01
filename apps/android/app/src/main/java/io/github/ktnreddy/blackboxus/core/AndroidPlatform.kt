package io.github.ktnreddy.blackboxus.core

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow

/** An event from the Rust side, for the screens. */
data class CoreEvent(val name: String, val payload: String)

/**
 * The [Platform] for phones. The fingerprint key is the one the earlier
 * (Tauri) app made, with the same alias, cipher and stored format, so
 * fingerprint unlock keeps working after the update.
 */
class AndroidPlatform(context: Context) : Platform {
    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())

    /** The activity on screen, for the fingerprint prompt. */
    @Volatile var activity: FragmentActivity? = null

    private val _events = MutableSharedFlow<CoreEvent>(
        extraBufferCapacity = 64,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    val events: SharedFlow<CoreEvent> = _events

    override fun onEvent(name: String, payload: String) {
        _events.tryEmit(CoreEvent(name, payload))
    }

    // ── Fingerprint ─────────────────────────────────────────────────────

    override fun fingerprintStatus(): Int =
        when (BiometricManager.from(context).canAuthenticate(BIOMETRIC_STRONG)) {
            BiometricManager.BIOMETRIC_SUCCESS -> 0
            BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> 1
            else -> 2
        }

    override fun fingerprintSeal(plain: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            cipher.init(Cipher.ENCRYPT_MODE, key())
        } catch (_: KeyPermanentlyInvalidatedException) {
            // Fingerprints or the screen lock changed: whatever the old key
            // encrypted is lost anyway, so make a new one.
            deleteKey()
            cipher.init(Cipher.ENCRYPT_MODE, key())
        }
        return prompt(cipher, "Turn on fingerprint unlock", "Confirm it's you") { ready ->
            val data = ready.doFinal(plain.toByteArray(Charsets.UTF_8))
            encode(data) + ";" + encode(ready.iv)
        }
    }

    override fun fingerprintOpen(sealed: String): String {
        val parts = sealed.trim().split(';')
        if (parts.size != 2) return "error:missing"
        val data = Base64.decode(parts[0], Base64.NO_WRAP)
        val iv = Base64.decode(parts[1], Base64.NO_WRAP)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            val key = existingKey() ?: return "error:missing"
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
        } catch (_: KeyPermanentlyInvalidatedException) {
            return "error:missing"
        }
        return prompt(cipher, "Unlock BlackBoxus", "Use your fingerprint") { ready ->
            String(ready.doFinal(data), Charsets.UTF_8)
        }
    }

    /**
     * Shows the system prompt for [cipher] and waits for it, then runs [use]
     * with the unlocked cipher. Never call on the main thread.
     */
    private fun prompt(
        cipher: Cipher,
        title: String,
        subtitle: String,
        use: (Cipher) -> String,
    ): String {
        // No activity means the app isn't on screen (it was left, or is
        // still coming back): not a missing fingerprint, so just no prompt.
        val activity = activity ?: return "error:cancelled"
        val done = CountDownLatch(1)
        var answer = "error:cancelled"
        main.post {
            val callback = object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    answer = try {
                        "ok:" + use(result.cryptoObject?.cipher ?: cipher)
                    } catch (_: Exception) {
                        "error:missing"
                    }
                    done.countDown()
                }

                override fun onAuthenticationError(code: Int, message: CharSequence) {
                    answer = when (code) {
                        BiometricPrompt.ERROR_LOCKOUT,
                        BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> "error:locked_out"
                        BiometricPrompt.ERROR_NO_BIOMETRICS,
                        BiometricPrompt.ERROR_HW_NOT_PRESENT,
                        BiometricPrompt.ERROR_HW_UNAVAILABLE -> "error:unavailable"
                        else -> "error:cancelled"
                    }
                    done.countDown()
                }
            }
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setSubtitle(subtitle)
                .setNegativeButtonText("Use master password")
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build()
            BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback)
                .authenticate(info, BiometricPrompt.CryptoObject(cipher))
        }
        // The person has a few minutes to answer.
        return if (done.await(5, TimeUnit.MINUTES)) answer else "error:cancelled"
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    private fun existingKey(): SecretKey? = keyStore().getKey(KEY_ALIAS, null) as SecretKey?

    private fun key(): SecretKey = existingKey() ?: KeyGenerator
        .getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        .apply {
            init(
                KeyGenParameterSpec.Builder(
                    KEY_ALIAS,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                )
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .setRandomizedEncryptionRequired(true)
                    .setUserAuthenticationRequired(true)
                    .build(),
            )
        }
        .generateKey()

    private fun deleteKey() = keyStore().deleteEntry(KEY_ALIAS)

    private fun encode(bytes: ByteArray) = Base64.encodeToString(bytes, Base64.NO_WRAP)

    // ── Clipboard ───────────────────────────────────────────────────────

    private val clipboard get() = context.getSystemService(ClipboardManager::class.java)

    /** When the last secret was copied, to clear only that one. */
    @Volatile private var copiedAt = 0L

    override fun copySecret(text: String, seconds: String): Boolean {
        val board = clipboard ?: return false
        val clip = ClipData.newPlainText(LABEL, text)
        // Keeps it out of the keyboard's and the system's clipboard preview.
        clip.description.extras = PersistableBundle().apply {
            val key = if (Build.VERSION.SDK_INT >= 33) {
                ClipDescription.EXTRA_IS_SENSITIVE
            } else {
                "android.content.extra.IS_SENSITIVE"
            }
            putBoolean(key, true)
        }
        return try {
            board.setPrimaryClip(clip)
            val after = (seconds.toLongOrNull() ?: 30L).coerceIn(5L, 170L) * 1000
            val stamp = System.nanoTime()
            copiedAt = stamp
            left.edit().putBoolean(LEFT, true).apply()
            // Three clocks: the service keeps the app running until then;
            // the timer is enough while the app is open; and the alarm
            // clears it if Android closed the app altogether.
            main.postDelayed({ if (copiedAt == stamp) clearClipboard() }, after)
            runCatching { CopiedTimer.start(context, SystemClock.elapsedRealtime() + after) }
            runCatching { Away.wake(context, Away.CLEAR, after) }
            true
        } catch (_: Exception) {
            false
        }
    }

    /** Whether something copied here is still waiting to be cleared. */
    val copied: Boolean get() = copiedAt != 0L

    /** A note that a copy is waiting, never what: for after a restart. */
    private val left by lazy { context.getSharedPreferences("copied", Context.MODE_PRIVATE) }

    override fun clearClipboard() {
        if (copiedAt == 0L && !left.getBoolean(LEFT, false)) return
        copiedAt = 0L
        left.edit().remove(LEFT).apply()
        CopiedTimer.stop()
        runCatching { Away.cancelWake(context, Away.CLEAR) }
        main.post {
            try {
                // Something else copied since then isn't ours to clear. Only
                // the app in front can tell; otherwise it's cleared anyway.
                val now = clipboard?.primaryClipDescription
                if (now == null || now.label?.toString() == LABEL) clipboard?.clearPrimaryClip()
            } catch (_: Exception) {
                // Nothing to clear.
            }
        }
    }

    /** The app was closed before it could clear a copy: clear it now. */
    fun clearLeftover() {
        if (copiedAt == 0L) clearClipboard()
    }

    private companion object {
        const val LABEL = "BlackBoxus"
        const val LEFT = "left"
        const val KEYSTORE = "AndroidKeyStore"
        /** The Tauri biometric plugin's alias: keep it, or unlock stops working. */
        const val KEY_ALIAS = "tauri-plugin-biometric-key"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}
