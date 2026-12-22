package io.github.ktnreddy.blackboxus.passkeys

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.annotation.RequiresApi
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.credentials.CreatePasswordRequest
import androidx.credentials.CreatePasswordResponse
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.GetCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PasswordCredential
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.CreateCredentialCancellationException
import androidx.credentials.exceptions.CreateCredentialUnknownException
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.exceptions.domerrors.InvalidStateError
import androidx.credentials.exceptions.publickeycredential.CreatePublicKeyCredentialDomException
import androidx.credentials.provider.PendingIntentHandler
import androidx.credentials.provider.ProviderCreateCredentialRequest
import androidx.credentials.providerevents.IntentHandler
import androidx.credentials.providerevents.exception.ImportCredentialsCancellationException
import androidx.credentials.providerevents.exception.ImportCredentialsNoExportOptionException
import androidx.credentials.providerevents.transfer.ImportCredentialsResponse
import androidx.credentials.providerevents.transfer.ProviderImportCredentialsRequest
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import io.github.ktnreddy.blackboxus.BlackBoxusApp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.hideOverlays
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.BlackBoxusTheme
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.Gap
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import io.github.ktnreddy.blackboxus.ui.screens.Dropdown
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * The sheet Android opens over the app or page when someone picks
 * BlackBoxus in its sign-in or save sheet ([CredentialService]).
 *
 * It unlocks in place when the vaults are locked (fingerprint, or the
 * master password), asks for the fingerprint, face or device PIN before a
 * passkey is used or made (WebAuthn's "user verification"; unlocking here
 * counts), then answers and closes. The person never leaves the page.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
open class CredentialActivity : FragmentActivity() {
    private val app get() = application as BlackBoxusApp

    /** What the sheet shows. */
    private sealed interface Step {
        data object Working : Step
        data class Unlock(val email: String, val fingerprint: Boolean, val error: String? = null) : Step
        data class Confirm(
            val passkey: Boolean,
            val site: String,
            val account: String,
            val vaults: List<VaultSummary>,
            val error: String? = null,
        ) : Step
        data class Failed(val message: String) : Step
        /** Another app asks for everything, to import it. */
        data class Export(val app: String, val error: String? = null) : Step
    }

    private var step by mutableStateOf<Step>(Step.Working)
    private var busy by mutableStateOf(false)
    private var askedFingerprint = false
    /** The vaults were unlocked here: that already checked the person. */
    private var verified = false
    private var unlockedHere = false
    private var answered = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        hideOverlays()
        // Nothing here may appear in screenshots or the recent-apps list.
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        // A passkey upgrade shows nothing: it's made, or quietly not.
        if (intent.action == Credentials.UPGRADE) {
            lifecycleScope.launch { upgrade() }
            return
        }
        setContent { BlackBoxusTheme { Sheet() } }
        lifecycleScope.launch { begin() }
    }

    override fun onResume() {
        super.onResume()
        app.platform.activity = this
    }

    override fun onPause() {
        if (app.platform.activity === this) app.platform.activity = null
        super.onPause()
    }

    override fun onDestroy() {
        // Back in the other app, not in BlackBoxus: the vaults lock (or the
        // keys are erased) as chosen in Settings, as when leaving the app.
        if (unlockedHere && isFinishing) Thread { Core.invoke("app_left", "{}") }.start()
        super.onDestroy()
    }

    // ----- The work -----------------------------------------------------

    private suspend fun status(): AppStatus? = withContext(Dispatchers.IO) { runCatching { Api.status() }.getOrNull() }

    /** Unlocks first if needed, then does what was chosen. */
    private suspend fun begin() {
        val now = status()
        when {
            now?.account == null -> fail(getString(R.string.passkeys_signed_out))
            now.locked -> step = Step.Unlock(
                now.account.email,
                now.hello.available && now.hello.enabled && !now.hello.needs_password,
            )
            else -> carryOn()
        }
    }

    private suspend fun carryOn() {
        // Reached from outside the app: it may only ever export.
        if (this is TransferExportActivity) return confirmExport()
        when (intent.action) {
            Credentials.UNLOCK -> finishUnlock()
            Credentials.CREATE -> confirmCreate()
            Credentials.GET_PASSKEY -> usePasskey()
            Credentials.GET_PASSWORD -> usePassword()
            else -> fail(getString(R.string.passkeys_failed))
        }
    }

    /** After unlocking from the sign-in sheet: Android's list, now filled. */
    private suspend fun finishUnlock() {
        val request = PendingIntentHandler.retrieveBeginGetCredentialRequest(intent) ?: return fail(getString(R.string.passkeys_failed))
        val response = withContext(Dispatchers.IO) { Credentials.entries(this@CredentialActivity, request) }
        val result = Intent()
        PendingIntentHandler.setBeginGetCredentialResponse(result, response)
        done(result)
    }

    /** Adds a passkey to the login whose password was just filled, with no screen. */
    private suspend fun upgrade() {
        val result = Intent()
        val request = createRequest()
        val r = request?.callingRequest as? CreatePublicKeyCredentialRequest
        val caller = request?.let { Credentials.caller(this, it.callingAppInfo) }
        val answer = if (r == null || caller == null) null else withContext(Dispatchers.IO) {
            Credentials.ask(
                JSONObject()
                    .put("kind", "passkey_upgrade")
                    .put("request", r.requestJson)
                    .put("caller", caller)
                    .put("client_data_hash", r.clientDataHash?.let(Credentials::b64url) ?: JSONObject.NULL),
            )
        }
        if (answer != null && !answer.has("error")) {
            PendingIntentHandler.setCreateCredentialResponse(result, CreatePublicKeyCredentialResponse(answer.getString("response")))
            val site = runCatching { JSONObject(r!!.requestJson).optJSONObject("rp")?.optString("id") }.getOrNull().orEmpty()
            android.widget.Toast.makeText(
                applicationContext,
                if (site.isEmpty()) getString(R.string.passkeys_upgraded_plain) else getString(R.string.passkeys_upgraded, site),
                android.widget.Toast.LENGTH_SHORT,
            ).show()
            done(result)
        } else {
            PendingIntentHandler.setCreateCredentialException(result, CreateCredentialCancellationException())
            done(result, ok = false)
        }
    }

    private fun createRequest(): ProviderCreateCredentialRequest? = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent)

    /** What a new passkey or password is for, then the person confirms. */
    private suspend fun confirmCreate() {
        val request = createRequest() ?: return fail(getString(R.string.passkeys_failed))
        val caller = Credentials.caller(this, request.callingAppInfo) ?: return fail(getString(R.string.passkeys_unknown_caller))
        val vaults = withContext(Dispatchers.IO) { runCatching { Api.localVaults().vaults }.getOrDefault(emptyList()) }
            .filter { it.writable }
        if (vaults.isEmpty()) return fail(getString(R.string.passkeys_no_vault))
        step = when (val r = request.callingRequest) {
            is CreatePublicKeyCredentialRequest -> {
                val options = runCatching { JSONObject(r.requestJson) }.getOrNull() ?: return fail(getString(R.string.passkeys_failed))
                val rp = options.optJSONObject("rp")
                val user = options.optJSONObject("user")
                val site = rp?.optString("id")?.ifEmpty { null } ?: Credentials.page(caller)?.removePrefix("https://") ?: ""
                Step.Confirm(true, site, user?.optString("name").orEmpty(), vaults)
            }
            is CreatePasswordRequest -> Step.Confirm(false, siteOrApp(caller), r.id, vaults)
            else -> return fail(getString(R.string.passkeys_failed))
        }
    }

    /** A web page's site, or the app's name. */
    private fun siteOrApp(caller: JSONObject): String =
        Credentials.page(caller)?.removePrefix("https://")
            ?: runCatching {
                val pm = packageManager
                pm.getApplicationLabel(pm.getApplicationInfo(caller.getString("package"), 0)).toString()
            }.getOrDefault(caller.optString("package"))

    private fun save(vault: VaultSummary) {
        val request = createRequest() ?: return
        val caller = Credentials.caller(this, request.callingAppInfo) ?: return
        val confirm = step as? Step.Confirm ?: return
        busy = true
        lifecycleScope.launch {
            if (confirm.passkey && !verify(getString(R.string.passkeys_verify_create, confirm.site))) {
                busy = false
                return@launch
            }
            val result = Intent()
            when (val r = request.callingRequest) {
                is CreatePublicKeyCredentialRequest -> {
                    val answer = withContext(Dispatchers.IO) {
                        Credentials.ask(
                            JSONObject()
                                .put("kind", "passkey_create")
                                .put("request", r.requestJson)
                                .put("caller", caller)
                                .put("client_data_hash", r.clientDataHash?.let(Credentials::b64url) ?: JSONObject.NULL)
                                .put("vault", vault.id),
                        )
                    }
                    when (answer.optString("error")) {
                        "" -> PendingIntentHandler.setCreateCredentialResponse(
                            result,
                            CreatePublicKeyCredentialResponse(answer.getString("response")),
                        )
                        "exists" -> PendingIntentHandler.setCreateCredentialException(
                            result,
                            CreatePublicKeyCredentialDomException(InvalidStateError(), getString(R.string.passkeys_exists)),
                        )
                        else -> {
                            busy = false
                            step = confirm.copy(error = createError(answer))
                            return@launch
                        }
                    }
                }
                is CreatePasswordRequest -> {
                    val answer = withContext(Dispatchers.IO) {
                        Credentials.ask(
                            JSONObject()
                                .put("kind", "save")
                                .put("title", confirm.site)
                                .put("username", r.id)
                                .put("password", r.password)
                                .put("page", Credentials.page(caller) ?: JSONObject.NULL),
                        )
                    }
                    if (answer.has("error")) {
                        busy = false
                        step = confirm.copy(error = createError(answer))
                        return@launch
                    }
                    PendingIntentHandler.setCreateCredentialResponse(result, CreatePasswordResponse())
                }
                else -> return@launch
            }
            done(result)
        }
    }

    private fun createError(answer: JSONObject): String = when (answer.optString("error")) {
        "no_match" -> getString(R.string.passkeys_not_this_site)
        "unsupported" -> getString(R.string.passkeys_unsupported)
        "read_only" -> getString(R.string.passkeys_read_only)
        "locked" -> getString(R.string.passkeys_locked)
        else -> answer.optString("message").ifEmpty { getString(R.string.passkeys_failed) }
    }

    /** Signs in with the chosen passkey, after checking the person. */
    private suspend fun usePasskey() {
        val request = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent) ?: return fail(getString(R.string.passkeys_failed))
        val option = request.credentialOptions.filterIsInstance<GetPublicKeyCredentialOption>().firstOrNull()
            ?: return fail(getString(R.string.passkeys_failed))
        val caller = Credentials.caller(this, request.callingAppInfo) ?: return fail(getString(R.string.passkeys_unknown_caller))
        val site = runCatching { JSONObject(option.requestJson).optString("rpId") }.getOrNull().orEmpty()
            .ifEmpty { Credentials.page(caller)?.removePrefix("https://").orEmpty() }
        if (!verify(getString(R.string.passkeys_verify_use, site))) {
            val result = Intent()
            PendingIntentHandler.setGetCredentialException(result, GetCredentialCancellationException())
            return done(result, ok = false)
        }
        step = Step.Working
        val answer = withContext(Dispatchers.IO) {
            Credentials.ask(
                JSONObject()
                    .put("kind", "passkey_get")
                    .put("request", option.requestJson)
                    .put("caller", caller)
                    .put("client_data_hash", option.clientDataHash?.let(Credentials::b64url) ?: JSONObject.NULL)
                    .put("vault", intent.getStringExtra(Credentials.EXTRA_VAULT).orEmpty())
                    .put("item", intent.getStringExtra(Credentials.EXTRA_ITEM).orEmpty()),
            )
        }
        if (answer.has("error")) return fail(createError(answer))
        val result = Intent()
        PendingIntentHandler.setGetCredentialResponse(result, GetCredentialResponse(PublicKeyCredential(answer.getString("response"))))
        done(result)
    }

    /** Hands over the chosen login's username and password. */
    private suspend fun usePassword() {
        val request = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent) ?: return fail(getString(R.string.passkeys_failed))
        val caller = Credentials.caller(this, request.callingAppInfo)
        val page = Credentials.page(caller) ?: return fail(getString(R.string.passkeys_not_this_site))
        val answer = withContext(Dispatchers.IO) {
            Credentials.ask(
                JSONObject()
                    .put("kind", "fill")
                    .put("vault", intent.getStringExtra(Credentials.EXTRA_VAULT).orEmpty())
                    .put("item", intent.getStringExtra(Credentials.EXTRA_ITEM).orEmpty())
                    .put("page", page),
            )
        }
        if (answer.has("error")) return fail(createError(answer))
        val result = Intent()
        PendingIntentHandler.setGetCredentialResponse(
            result,
            GetCredentialResponse(PasswordCredential(answer.optString("username"), answer.getString("password"))),
        )
        done(result)
    }

    /**
     * Checks the person is present: the fingerprint or face, or the
     * device's PIN or pattern. Unlocking in this sheet already did.
     */
    private suspend fun verify(title: String): Boolean {
        if (verified) return true
        val allowed = BIOMETRIC_STRONG or DEVICE_CREDENTIAL
        if (BiometricManager.from(this).canAuthenticate(allowed) != BiometricManager.BIOMETRIC_SUCCESS) {
            fail(getString(R.string.passkeys_no_screen_lock))
            return false
        }
        return suspendCancellableCoroutine { done ->
            val prompt = BiometricPrompt(
                this,
                ContextCompat.getMainExecutor(this),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        verified = true
                        if (done.isActive) done.resume(true)
                    }
                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        if (done.isActive) done.resume(false)
                    }
                },
            )
            prompt.authenticate(
                BiometricPrompt.PromptInfo.Builder()
                    .setTitle(title)
                    .setSubtitle(getString(R.string.passkeys_verify_subtitle))
                    .setAllowedAuthenticators(allowed)
                    .build(),
            )
        }
    }

    private fun unlockWithPassword(password: String) {
        val current = step as? Step.Unlock ?: return
        if (busy || password.isEmpty()) return
        busy = true
        lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { Api.unlock(password) } }
            busy = false
            result.onSuccess { unlocked() }.onFailure { step = current.copy(error = errorMessage(it)) }
        }
    }

    private fun unlockWithFingerprint() {
        val current = step as? Step.Unlock ?: return
        if (busy) return
        busy = true
        lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { Api.unlockWithFingerprint() } }
            busy = false
            result.onSuccess { unlocked() }.onFailure { e ->
                // Closing the prompt isn't an error: the button stays.
                if ((e as? CoreException)?.code != "hello_cancelled") step = current.copy(error = errorMessage(e))
            }
        }
    }

    private suspend fun unlocked() {
        unlockedHere = true
        verified = true
        step = Step.Working
        carryOn()
    }

    private fun fail(message: String) {
        step = Step.Failed(message)
    }

    private fun done(result: Intent, ok: Boolean = true) {
        answered = true
        setResult(if (ok) Activity.RESULT_OK else Activity.RESULT_CANCELED, result)
        finish()
    }

    /** Closed without an answer: the site hears the person cancelled. */
    private fun cancel() {
        if (answered) return finish()
        if (this is TransferExportActivity) {
            // Android reads why from the extras, and only on RESULT_OK.
            answered = true
            IntentHandler.setImportCredentialsException(intent, ImportCredentialsCancellationException("Cancelled"))
            setResult(Activity.RESULT_OK, intent)
            return finish()
        }
        val result = Intent()
        when (intent.action) {
            Credentials.CREATE, Credentials.UPGRADE ->
                PendingIntentHandler.setCreateCredentialException(result, CreateCredentialCancellationException())
            Credentials.GET_PASSKEY, Credentials.GET_PASSWORD ->
                PendingIntentHandler.setGetCredentialException(result, GetCredentialCancellationException())
        }
        done(result, ok = false)
    }

    // ----- Giving everything to another app (Credential Exchange) -------

    private fun exportRequest(): ProviderImportCredentialsRequest? =
        IntentHandler.retrieveProviderImportCredentialsRequest(intent)

    /**
     * Android's transfer screen asks for an export on behalf of the app
     * the person picked BlackBoxus in. Only Android itself may ask, with
     * the secret ID it was given ([Transfer.offer]).
     */
    private fun confirmExport() {
        val request = exportRequest() ?: return fail(getString(R.string.transfer_failed))
        val asker = callingActivity?.packageName ?: callingPackage
        if (request.credId != Transfer.entryId(this) || asker != "com.google.android.gms") {
            return refuseExport()
        }
        val app = request.callingAppInfo.packageName
        val name = runCatching {
            packageManager.getApplicationLabel(packageManager.getApplicationInfo(app, 0)).toString()
        }.getOrDefault(app)
        step = Step.Export(name)
    }

    private fun refuseExport() {
        answered = true
        IntentHandler.setImportCredentialsException(intent, ImportCredentialsNoExportOptionException("Not allowed"))
        setResult(Activity.RESULT_OK, intent)
        finish()
    }

    private fun export() {
        val request = exportRequest() ?: return
        val current = step as? Step.Export ?: return
        busy = true
        lifecycleScope.launch {
            // Always asked here, even after unlocking: this hands over every
            // password at once.
            verified = false
            if (!verify(getString(R.string.transfer_verify, current.app))) {
                busy = false
                return@launch
            }
            val result = withContext(Dispatchers.IO) { runCatching { Api.exportTransfer() } }
            result.onSuccess { out ->
                answered = true
                IntentHandler.setImportCredentialsResponse(this@CredentialActivity, request.uri, intent, ImportCredentialsResponse(out.json))
                setResult(Activity.RESULT_OK, intent)
                finish()
            }.onFailure {
                busy = false
                step = current.copy(error = errorMessage(it))
            }
        }
    }

    // ----- The screen ---------------------------------------------------

    @Composable
    private fun Sheet() {
        BackHandler { cancel() }
        Box(
            Modifier.fillMaxSize().background(Color(0x99000000))
                .clickable(remember { MutableInteractionSource() }, null) { if (!busy) cancel() },
            contentAlignment = Alignment.BottomCenter,
        ) {
            Column(
                Modifier.widthIn(max = 560.dp).fillMaxWidth()
                    .background(Palette.panel, RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                    .clickable(remember { MutableInteractionSource() }, null) {}
                    .navigationBarsPadding().imePadding()
                    .padding(start = 24.dp, end = 24.dp, top = 28.dp, bottom = 20.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                when (val s = step) {
                    Step.Working -> {
                        Text(getString(R.string.app_name), style = Type.rowMain)
                        Text(getString(R.string.passkeys_working), style = Type.note)
                        Gap(12.dp)
                    }
                    is Step.Unlock -> UnlockPart(s)
                    is Step.Confirm -> ConfirmPart(s)
                    is Step.Export -> {
                        Text(getString(R.string.transfer_title, s.app), style = Type.rowMain)
                        Text(getString(R.string.transfer_body, s.app), style = Type.note)
                        ErrorText(s.error)
                        Gap(6.dp)
                        BigButton(getString(R.string.transfer_give), ::export, Modifier.fillMaxWidth(), enabled = !busy)
                        BigButton(getString(R.string.passkeys_not_now), ::cancel, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost, enabled = !busy)
                    }
                    is Step.Failed -> {
                        Text(getString(R.string.app_name), style = Type.rowMain)
                        Text(s.message, style = Type.note)
                        Gap(8.dp)
                        BigButton(getString(R.string.passkeys_close), ::cancel, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost)
                    }
                }
            }
        }
    }

    @Composable
    private fun UnlockPart(s: Step.Unlock) {
        var password by remember { mutableStateOf("") }
        Text(getString(R.string.passkeys_unlock_title), style = Type.rowMain)
        Text(getString(R.string.passkeys_unlock_as, s.email), style = Type.small)
        Gap(6.dp)
        if (s.fingerprint) {
            BigButton(getString(R.string.autofill_use_fingerprint), ::unlockWithFingerprint, Modifier.fillMaxWidth(), enabled = !busy)
            // Asked for once by itself; after that, on a tap.
            LaunchedEffect(Unit) {
                if (!askedFingerprint) {
                    askedFingerprint = true
                    unlockWithFingerprint()
                }
            }
        }
        ErrorText(s.error)
        Field(
            password,
            { password = it },
            Modifier.fillMaxWidth(),
            placeholder = getString(R.string.autofill_master_password),
            password = true,
            imeAction = ImeAction.Done,
            onDone = { unlockWithPassword(password).also { password = "" } },
        )
        BigButton(
            getString(R.string.autofill_unlock),
            { unlockWithPassword(password).also { password = "" } },
            Modifier.fillMaxWidth(),
            kind = if (s.fingerprint) ButtonKind.Ghost else ButtonKind.Primary,
            enabled = !busy && password.isNotEmpty(),
        )
    }

    @Composable
    private fun ConfirmPart(s: Step.Confirm) {
        var chosen by remember { mutableStateOf(s.vaults.firstOrNull { it.owner } ?: s.vaults.first()) }
        Text(
            getString(if (s.passkey) R.string.passkeys_save_passkey else R.string.passkeys_save_password),
            style = Type.rowMain,
        )
        Text(
            if (s.account.isEmpty()) getString(R.string.passkeys_for, s.site) else getString(R.string.passkeys_for_as, s.site, s.account),
            style = Type.note,
        )
        if (s.vaults.size > 1) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(getString(R.string.passkeys_in_vault), style = Type.label)
                Dropdown(
                    label = getString(R.string.passkeys_in_vault),
                    shown = chosen.name,
                    options = s.vaults.map { it.id to it.name },
                    on = false,
                    onPick = { id -> s.vaults.firstOrNull { it.id == id }?.let { chosen = it } },
                )
            }
        }
        ErrorText(s.error)
        Gap(6.dp)
        BigButton(getString(R.string.passkeys_save), { save(chosen) }, Modifier.fillMaxWidth(), enabled = !busy)
        BigButton(getString(R.string.passkeys_not_now), ::cancel, Modifier.fillMaxWidth(), kind = ButtonKind.Ghost, enabled = !busy)
    }
}

/**
 * The same sheet, reachable from Android's transfer screen when another
 * app imports from BlackBoxus. It only ever exports, after unlocking and
 * the fingerprint or screen lock, and only when Android itself asks.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class TransferExportActivity : CredentialActivity()
