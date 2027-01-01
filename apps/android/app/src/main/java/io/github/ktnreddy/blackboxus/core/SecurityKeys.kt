package io.github.ktnreddy.blackboxus.core

import android.app.Activity
import android.util.Base64
import com.yubico.yubikit.android.YubiKitManager
import com.yubico.yubikit.android.transport.nfc.NfcConfiguration
import com.yubico.yubikit.android.transport.nfc.NfcNotAvailable
import com.yubico.yubikit.android.transport.usb.DeviceFilter
import com.yubico.yubikit.android.transport.usb.UsbConfiguration
import com.yubico.yubikit.core.YubiKeyDevice
import com.yubico.yubikit.core.application.CommandState
import com.yubico.yubikit.core.fido.CtapException
import com.yubico.yubikit.fido.client.AuthInvalidClientError
import com.yubico.yubikit.fido.client.ClientError
import com.yubico.yubikit.fido.client.PinRequiredClientError
import com.yubico.yubikit.fido.client.WebAuthnClient
import com.yubico.yubikit.fido.client.clientdata.ClientDataProvider
import com.yubico.yubikit.fido.webauthn.AuthenticatorAssertionResponse
import com.yubico.yubikit.fido.webauthn.AuthenticatorAttestationResponse
import com.yubico.yubikit.fido.webauthn.AuthenticatorSelectionCriteria
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialCreationOptions
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialDescriptor
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialParameters
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialRequestOptions
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialRpEntity
import com.yubico.yubikit.fido.webauthn.PublicKeyCredentialUserEntity
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import java.security.SecureRandom
import java.util.concurrent.Executors
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/**
 * Security keys held to the phone or plugged into it (spec section 4.9).
 * The app talks to the key itself, over NFC or USB, without Google Play
 * services. Any FIDO2 key works, not only Yubico's.
 */
object SecurityKeys {
    /** ES256, the one signature every security key makes. */
    private const val ES256 = -7
    private const val PUBLIC_KEY = "public-key"

    private fun bytes(text: String): ByteArray = Base64.decode(text, FLAGS)
    private fun text(bytes: ByteArray): String = Base64.encodeToString(bytes, FLAGS)
    private const val FLAGS = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP

    /** The new key's authenticator data, base64url. */
    suspend fun add(activity: Activity, ask: KeyAsk, pin: String?): String = withKey(activity) { client, state ->
        val made = client.makeCredential(
            ClientDataProvider.fromClientDataJson(bytes(ask.client_data)),
            PublicKeyCredentialCreationOptions(
                PublicKeyCredentialRpEntity("BlackBoxus", ask.rp_id),
                // Nothing about the account is left on the key.
                PublicKeyCredentialUserEntity("BlackBoxus", ByteArray(16).also(SecureRandom()::nextBytes), "BlackBoxus"),
                // The client data above holds the real one.
                ByteArray(32),
                listOf(PublicKeyCredentialParameters(PUBLIC_KEY, ES256)),
                null,
                ask.keys.map { PublicKeyCredentialDescriptor(PUBLIC_KEY, bytes(it)) },
                // A second step: having the key is what counts.
                AuthenticatorSelectionCriteria("cross-platform", "discouraged", "discouraged"),
                "none",
                null,
            ),
            ask.rp_id,
            pin?.toCharArray(),
            null,
            state,
        )
        text((made.response as AuthenticatorAttestationResponse).authenticatorData.bytes)
    }

    /** The key's answer for a sign-in, as JSON, given in place of a code. */
    suspend fun sign(activity: Activity, ask: KeyAsk, pin: String?): String = withKey(activity) { client, state ->
        val made = client.getAssertion(
            ClientDataProvider.fromClientDataJson(bytes(ask.client_data)),
            PublicKeyCredentialRequestOptions(
                ByteArray(32),
                null,
                ask.rp_id,
                ask.keys.map { PublicKeyCredentialDescriptor(PUBLIC_KEY, bytes(it)) },
                "discouraged",
                null,
            ),
            ask.rp_id,
            pin?.toCharArray(),
            state,
        )
        val answer = made.response as AuthenticatorAssertionResponse
        buildJsonObject {
            put("id", text(made.rawId))
            put("client_data", ask.client_data)
            put("auth_data", text(answer.authenticatorData))
            put("signature", text(answer.signature))
        }.toString()
    }

    /** Waits for a key over NFC or USB, and runs [work] with it. */
    private suspend fun withKey(activity: Activity, work: (WebAuthnClient, CommandState) -> String): String =
        withContext(Dispatchers.Main) {
            val manager = YubiKitManager(activity)
            val state = CommandState()
            val worker = Executors.newSingleThreadExecutor()
            try {
                suspendCancellableCoroutine { waiting: CancellableContinuation<String> ->
                    waiting.invokeOnCancellation { state.cancel() }
                    fun found(device: YubiKeyDevice) {
                        worker.execute {
                            if (!waiting.isActive) return@execute
                            val result = runCatching {
                                WebAuthnClient.create(device, emptyList()).use { work(it, state) }
                            }
                            if (!waiting.isActive) return@execute
                            result.onSuccess { waiting.resume(it) }.onFailure { e ->
                                // A key taken away too soon can be held up again.
                                refusal(e)?.let { waiting.resumeWithException(it) }
                            }
                        }
                    }
                    // Every maker's keys: the filter only leaves out Yubico's
                    // check of its own.
                    manager.startUsbDiscovery(UsbConfiguration().setDeviceFilter(DeviceFilter()), ::found)
                    try {
                        manager.startNfcDiscovery(NfcConfiguration().skipNdefCheck(true).timeout(5000), activity, ::found)
                    } catch (_: NfcNotAvailable) {
                        // No NFC, or it's off: USB still works.
                    }
                }
            } finally {
                manager.stopUsbDiscovery()
                manager.stopNfcDiscovery(activity)
                worker.shutdown()
            }
        }

    /** Why the key refused, or null to keep waiting. */
    internal fun refusal(e: Throwable): CoreException? = when (e) {
        is PinRequiredClientError -> CoreException("key_pin_needed", "Enter this security key's PIN.")
        is AuthInvalidClientError ->
            if (e.retries == 0) LOCKED else CoreException("key_wrong_pin", "That isn't this security key's PIN.")
        is ClientError -> when ((e.cause as? CtapException)?.ctapError) {
            CtapException.ERR_PIN_BLOCKED, CtapException.ERR_PIN_AUTH_BLOCKED -> LOCKED
            CtapException.ERR_CREDENTIAL_EXCLUDED -> CoreException("key_already_added", "This security key is already added.")
            else -> when (e.errorCode) {
                ClientError.Code.DEVICE_INELIGIBLE -> CoreException("key_failed", "This security key isn't on your account.")
                ClientError.Code.TIMEOUT -> CoreException("key_no_answer", "No security key answered. Try again, and touch it when it blinks.")
                else -> FAILED
            }
        }
        is java.io.IOException -> null
        else -> FAILED
    }

    private val LOCKED get() = CoreException(
        "key_locked", "This security key is locked after too many wrong PINs. Take it away and try again, or reset it with its maker's app.",
    )
    private val FAILED get() = CoreException("key_failed", "That security key couldn't be used. Try again, or use a code instead.")
}
