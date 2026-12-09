package io.github.ktnreddy.blackboxus.passkeys

import android.os.Build
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.provider.BeginCreateCredentialRequest
import androidx.credentials.provider.BeginCreateCredentialResponse
import androidx.credentials.provider.BeginCreatePasswordCredentialRequest
import androidx.credentials.provider.BeginCreatePublicKeyCredentialRequest
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.CreateEntry
import androidx.credentials.provider.CredentialProviderService
import androidx.credentials.provider.ProviderClearCredentialStateRequest
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import java.util.concurrent.Executors
import kotlinx.coroutines.runBlocking

/**
 * BlackBoxus in Android's Credential Manager (Android 14 and later):
 * passkeys and passwords offered in the system's sign-in sheet, and new
 * passkeys and passwords saved. The person turns it on in Settings ›
 * Passwords, passkeys & autofill.
 *
 * Android asks first which entries to show (the "begin" calls here,
 * answered quickly, without a screen); choosing one opens
 * [CredentialActivity], which unlocks if needed, checks the person is
 * present, and does the work.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class CredentialService : CredentialProviderService() {
    private val worker = Executors.newSingleThreadExecutor()

    /** The signed-in account's email, or null if no one is signed in. */
    private fun account(): String? = runCatching { runBlocking { Api.status() } }.getOrNull()?.account?.email

    override fun onBeginCreateCredentialRequest(
        request: BeginCreateCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginCreateCredentialResponse, CreateCredentialException>,
    ) {
        worker.execute {
            try {
                if (request is BeginCreatePublicKeyCredentialRequest && request.candidateQueryData.getBoolean(Credentials.CONDITIONAL)) {
                    // A passkey upgrade: offered only when it would be made
                    // without asking (the password was just filled here),
                    // since nothing may be shown.
                    callback.onResult(upgradeEntry(request))
                    return@execute
                }
                val email = account()
                val wanted = request is BeginCreatePublicKeyCredentialRequest || request is BeginCreatePasswordCredentialRequest
                if (email == null || !wanted) {
                    callback.onResult(BeginCreateCredentialResponse())
                    return@execute
                }
                val entry = CreateEntry.Builder(email, Credentials.pending(this, Credentials.CREATE))
                    .setDescription(getString(R.string.passkeys_create_entry))
                    .build()
                callback.onResult(BeginCreateCredentialResponse.Builder().addCreateEntry(entry).build())
            } catch (e: Exception) {
                callback.onError(androidx.credentials.exceptions.CreateCredentialUnknownException(e.message))
            }
        }
    }

    private fun upgradeEntry(request: BeginCreatePublicKeyCredentialRequest): BeginCreateCredentialResponse {
        val email = account() ?: return BeginCreateCredentialResponse()
        val caller = Credentials.caller(this, request.callingAppInfo) ?: return BeginCreateCredentialResponse()
        val answer = Credentials.ask(
            org.json.JSONObject()
                .put("kind", "passkey_upgrade")
                .put("request", request.requestJson)
                .put("caller", caller)
                .put("check", true),
        )
        if (!answer.optBoolean("ok")) return BeginCreateCredentialResponse()
        val entry = CreateEntry.Builder(email, Credentials.pending(this, Credentials.UPGRADE))
            .setDescription(getString(R.string.passkeys_create_entry))
            .build()
        return BeginCreateCredentialResponse.Builder().addCreateEntry(entry).build()
    }

    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) {
        worker.execute {
            try {
                when {
                    account() == null -> callback.onResult(BeginGetCredentialResponse())
                    !Credentials.unlocked() -> callback.onResult(Credentials.lockedResponse(this))
                    else -> callback.onResult(Credentials.entries(this, request))
                }
            } catch (e: Exception) {
                callback.onError(GetCredentialUnknownException(e.message))
            }
        }
    }

    // Nothing kept between sign-ins, so nothing to clear.
    override fun onClearCredentialStateRequest(
        request: ProviderClearCredentialStateRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<Void?, ClearCredentialException>,
    ) {
        callback.onResult(null)
    }

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }
}
