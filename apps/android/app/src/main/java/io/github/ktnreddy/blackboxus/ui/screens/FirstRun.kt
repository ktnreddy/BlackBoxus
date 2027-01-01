package io.github.ktnreddy.blackboxus.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Created
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.AreaField
import io.github.ktnreddy.blackboxus.ui.BigButton
import io.github.ktnreddy.blackboxus.ui.ButtonKind
import io.github.ktnreddy.blackboxus.ui.Colors
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.FieldSize
import io.github.ktnreddy.blackboxus.ui.FlowLede
import io.github.ktnreddy.blackboxus.ui.FlowScreen
import io.github.ktnreddy.blackboxus.ui.FlowStep
import io.github.ktnreddy.blackboxus.ui.FlowTitle
import io.github.ktnreddy.blackboxus.ui.FlowTop
import io.github.ktnreddy.blackboxus.ui.LinkButton
import io.github.ktnreddy.blackboxus.ui.NewPassword
import io.github.ktnreddy.blackboxus.ui.Note
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch

/** The steps after the welcome screen. */
enum class FirstRunStep { Email, Password, SignIn, FromDevice, Recover, RecoverPassword }

private typealias Step = FirstRunStep

private val EMAIL = Regex("^[^\\s@]+@[^\\s@]+\\.[^\\s@]+$")

/** `FirstRun.svelte`: welcome, sign-up, sign-in and recovery, before there is an account. */
@Composable
fun FirstRun(
    notice: String,
    onCreated: (Created) -> Unit,
    onSignedIn: (AppStatus) -> Unit,
    onRecovered: (Created) -> Unit,
    /** The accounts already on this phone, when this one is added to them. */
    accounts: List<io.github.ktnreddy.blackboxus.core.AccountChoice> = emptyList(),
    onBackToAccount: (AppStatus) -> Unit = {},
    /** Steps already taken, for previews and tests. */
    startAt: List<FirstRunStep> = emptyList(),
) {
    val steps = remember { mutableStateListOf<Step>().apply { addAll(startAt) } }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf(false) }
    var secretKey by remember { mutableStateOf("") }
    /** The master password, kept while the two-step code is asked for. */
    var heldPassword by remember { mutableStateOf<String?>(null) }
    var code by remember { mutableStateOf("") }
    var recoveryKey by remember { mutableStateOf("") }
    var byContact by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    /** An address sign-up found already has an account. */
    var emailTaken by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val emailOk = EMAIL.matches(email.trim())

    fun go(step: Step) {
        error = ""
        steps.add(step)
    }
    fun back() {
        if (steps.isNotEmpty()) steps.removeAt(steps.lastIndex)
        error = ""
    }
    BackHandler(enabled = steps.isNotEmpty() && !busy) { back() }

    /** Asking the server whether the address is free, at step 1. */
    var checking by remember { mutableStateOf(false) }

    /**
     * Step 1's Continue: a taken address is said here, before a password
     * is chosen. Offline or past the server's limit, sign-up carries on
     * and creating the account still catches it.
     */
    fun continueWithEmail() {
        val address = email.trim()
        if (!emailOk || emailTaken == address || checking) return
        checking = true
        scope.launch {
            val free = try {
                Api.emailAvailable(address)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                null
            }
            checking = false
            if (free == false) emailTaken = address else if (email.trim() == address) go(Step.Password)
        }
    }

    fun create() {
        if (!ok || busy) return
        busy = true
        error = ""
        scope.launch {
            try {
                val created = Api.createAccount(email.trim(), password, confirm)
                password = ""
                confirm = ""
                onCreated(created)
            } catch (e: Exception) {
                if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "email_taken") {
                    // Shown with the email, where it can be changed or used
                    // to sign in; the password chosen for it is dropped.
                    password = ""
                    confirm = ""
                    back()
                    emailTaken = email.trim()
                } else {
                    error = errorMessage(e)
                }
            } finally {
                busy = false
            }
        }
    }
    /** [answer]: a security key's, in place of the code. */
    fun send(answer: String?) {
        val asking = heldPassword != null
        if (busy || !emailOk || secretKey.isBlank() || (answer == null && if (asking) code.isBlank() else password.isEmpty())) return
        busy = true
        error = ""
        val (key, pw) = secretKey to (heldPassword ?: password)
        password = ""
        scope.launch {
            try {
                onSignedIn(Api.signIn(email.trim(), key, pw, answer ?: code.takeIf { asking }))
                secretKey = ""
                heldPassword = null
                code = ""
            } catch (e: Exception) {
                if (needsCode(e)) {
                    // Held until the code is in, then dropped.
                    heldPassword = pw
                } else {
                    error = errorMessage(e)
                    if ((e as? io.github.ktnreddy.blackboxus.core.CoreException)?.code == "wrong_code") code = ""
                    else if (asking) heldPassword = null
                }
            } finally {
                busy = false
            }
        }
    }
    fun signIn() = send(null)
    fun recover() {
        if (busy || !emailOk || recoveryKey.isBlank() || !ok) return
        busy = true
        error = ""
        val (key, pw, again) = Triple(recoveryKey, password, confirm)
        password = ""
        confirm = ""
        scope.launch {
            try {
                onRecovered(Api.recoverAccount(email.trim(), key, pw, again))
                recoveryKey = ""
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    AnimatedContent(
        targetState = steps.lastOrNull(),
        transitionSpec = {
            val forward = (targetState?.ordinal ?: -1) >= (initialState?.ordinal ?: -1)
            val dir = if (forward) 1 else -1
            (slideInHorizontally(tween(260)) { it / 4 * dir } + fadeIn(tween(200)))
                .togetherWith(slideOutHorizontally(tween(260)) { -it / 4 * dir } + fadeOut(tween(160)))
        },
        label = "first run",
    ) { step ->
        when (step) {
            null -> Welcome(notice, accounts, onBackToAccount, onCreate = { go(Step.Email) }, onSignIn = { go(Step.SignIn) })

            Step.Email -> FlowScreen(
                top = FlowTop.Steps(1, ::back),
                mainTop = 28.dp,
                footGap = 14.dp,
                footAlign = Alignment.CenterHorizontally,
                foot = {
                    val usable = emailOk && emailTaken != email.trim() && !checking
                    BigButton(if (checking) "Checking…" else "Continue", ::continueWithEmail, enabled = usable, flow = true)
                    Text("Next: your master password, then your Emergency Kit", style = Type.label)
                },
            ) {
                FlowStep("Step 1 of 4")
                FlowTitle("What's your email?")
                FlowLede(
                    "It finds your account when you sign in. It's the only thing our server can read.",
                    Modifier.padding(bottom = 18.dp),
                )
                Field(
                    email, { email = it }, label = "Email", placeholder = "you@example.com", size = FieldSize.Big,
                    keyboard = KeyboardType.Email, imeAction = ImeAction.Go,
                    onDone = ::continueWithEmail,
                )
                if (emailTaken != null && emailTaken == email.trim()) {
                    ErrorText("There's already an account with this email. Use another address, or sign in to it.")
                    LinkButton("Sign in instead", {
                        emailTaken = null
                        steps.clear()
                        go(Step.SignIn)
                    }, Modifier.fillMaxWidth())
                }
            }

            Step.Password -> FlowScreen(
                top = FlowTop.Steps(2, if (busy) null else ::back),
                mainTop = 24.dp,
                foot = {
                    BigButton(
                        if (busy) "Creating your account…" else "Continue",
                        ::create, enabled = ok && !busy, flow = true,
                    )
                },
            ) {
                FlowStep("Step 2 of 4")
                FlowTitle("Choose a master password")
                FlowLede("Long beats clever. Nobody, including us, can reset it for you.", Modifier.padding(bottom = 8.dp))
                NewPassword(email, password, { password = it }, confirm, { confirm = it }, { ok = it }, enabled = !busy)
                Text(
                    "Tip: four or five random words are easy to remember and hard to guess.",
                    style = Type.label.copy(lineHeight = 1.5.em),
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
                ErrorText(error)
            }

            Step.SignIn -> FlowScreen(
                top = FlowTop.Back(::back),
                footGap = 6.dp,
                foot = {
                    BigButton(
                        if (busy) "Signing in…" else "Sign in", ::signIn,
                        enabled = !busy && emailOk && secretKey.isNotBlank() &&
                            (if (heldPassword != null) code.isNotBlank() else password.isNotEmpty()),
                        flow = true,
                    )
                    LinkButton("No Emergency Kit to hand? Use a signed-in device", { go(Step.FromDevice) }, Modifier.fillMaxWidth(), enabled = !busy)
                    LinkButton("Forgot your master password?", { go(Step.Recover) }, Modifier.fillMaxWidth(), enabled = !busy)
                },
            ) {
                FlowTitle("Sign in on this phone")
                FlowLede(
                    "You'll need your Emergency Kit. The Secret Key in it is typed only once on this phone.",
                    Modifier.padding(bottom = 4.dp),
                )
                if (heldPassword != null) {
                    CodeField(code, { code = it }, enabled = !busy, onKey = ::send, onDone = ::signIn)
                } else {
                    Field(email, { email = it }, label = "Email", placeholder = "you@example.com", keyboard = KeyboardType.Email, enabled = !busy)
                    Field(password, { password = it }, label = "Master password", password = true, enabled = !busy)
                    Field(
                        secretKey, { secretKey = it }, label = "Secret Key, from your Emergency Kit",
                        placeholder = "A3K7-QH2M-…", mono = true, enabled = !busy,
                        capitalization = KeyboardCapitalization.Characters,
                        imeAction = ImeAction.Go, onDone = ::signIn,
                    )
                }
                ErrorText(error)
            }

            Step.FromDevice -> DeviceCodeStep(::back, onSignedIn)

            Step.Recover -> FlowScreen(
                top = FlowTop.Back(::back),
                foot = if (byContact) {
                    null
                } else {
                    {
                        BigButton(
                            "Continue", { if (recoveryKey.isNotBlank() && emailOk) go(Step.RecoverPassword) },
                            enabled = emailOk && recoveryKey.isNotBlank(), flow = true,
                        )
                    }
                },
            ) {
                FlowTitle("Forgot your master password?")
                FlowLede(
                    "Nobody can reset it for you, but there are two ways back in if you set them up.",
                    Modifier.padding(bottom = 6.dp),
                )
                RecoverChoice(AppIcon.Key, "Use my recovery key", "Works straight away", !byContact) { byContact = false }
                RecoverChoice(
                    AppIcon.Users, "Ask my trusted contact",
                    "They can read your vaults after the waiting period you chose", byContact,
                ) { byContact = true }
                if (byContact) {
                    Note(
                        "Ask them to open BlackBoxus, go to Settings › Account › Trusted contact and ask for access. When the " +
                            "waiting period ends, they can read your vaults and help you move your passwords to a new account.",
                        Modifier.padding(top = 10.dp),
                    )
                } else {
                    if (!emailOk) {
                        Field(email, { email = it }, label = "Email", placeholder = "you@example.com", keyboard = KeyboardType.Email, modifier = Modifier.padding(top = 10.dp))
                    }
                    AreaField(
                        recoveryKey, { recoveryKey = it }, label = "Recovery key",
                        placeholder = "Type the words or characters from your recovery key", minLines = 3,
                        modifier = if (emailOk) Modifier.padding(top = 10.dp) else Modifier,
                    )
                }
            }

            Step.RecoverPassword -> FlowScreen(
                top = FlowTop.Back(::back),
                foot = {
                    BigButton(if (busy) "Recovering…" else "Set the new password", ::recover, enabled = !busy && ok, flow = true)
                },
            ) {
                FlowTitle("Choose a new master password")
                FlowLede(
                    "Your vaults stay as they are. Other devices are signed out, and you'll get a new recovery key.",
                    Modifier.padding(bottom = 8.dp),
                )
                NewPassword(
                    email, password, { password = it }, confirm, { confirm = it }, { ok = it },
                    enabled = !busy, label = "New master password",
                )
                ErrorText(error)
            }
        }
    }
}

@Composable
private fun Welcome(
    notice: String,
    accounts: List<io.github.ktnreddy.blackboxus.core.AccountChoice>,
    onBackToAccount: (AppStatus) -> Unit,
    onCreate: () -> Unit,
    onSignIn: () -> Unit,
) {
    var choosing by remember { mutableStateOf(false) }
    if (choosing) AccountsSheet(accounts, onBackToAccount) { choosing = false }
    FlowScreen(
        top = FlowTop.None,
        glow = true,
        mainTop = 96.dp,
        gap = 20.dp,
        foot = {
            BigButton("Create an account", onCreate, flow = true)
            BigButton("I already have one", onSignIn, kind = ButtonKind.Ghost, flow = true)
            if (accounts.isNotEmpty()) LinkButton("Back to my other account" + if (accounts.size > 1) "s" else "", { choosing = true }, Modifier.fillMaxWidth())
        },
    ) {
        Image(
            painterResource(R.drawable.logo),
            contentDescription = "BlackBoxus",
            modifier = Modifier.size(64.dp).clip(RoundedCornerShape(18.dp)),
        )
        Text(
            buildAnnotatedString {
                append("Your passwords, ")
                withStyle(SpanStyle(color = Palette.accent)) { append("sealed.") }
            },
            style = Type.flowTitle.copy(fontSize = 52.sp, lineHeight = 1.02.em, letterSpacing = (-0.04).em),
            modifier = Modifier.padding(top = 24.dp),
        )
        Text(
            "Everything is encrypted on this phone before it goes anywhere. Not even we can read it.",
            style = Type.lede.copy(fontSize = 17.sp, lineHeight = 1.55.em),
        )
        if (notice.isNotEmpty()) Note(notice, warn = true)
        Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Fact(AppIcon.Lock, "Only you hold the keys")
            Fact(AppIcon.Shield, "Catches a server that lies")
            Fact(AppIcon.Api, "Free and open source")
        }
    }
}

@Composable
private fun Fact(icon: AppIcon, text: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        AppIconView(icon, size = 20.dp, tint = Palette.accent)
        Text(text, style = Type.value.copy(color = Palette.soft))
    }
}

/** `.rc-choice`: one way back in, outlined in orange when chosen. */
@Composable
private fun RecoverChoice(icon: AppIcon, main: String, sub: String, on: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel)
            .border(1.dp, if (on) Colors.accentLine else Palette.hair, shape)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(18.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(48.dp).clip(RoundedCornerShape(14.dp))
                .background(if (on) Color(0x24FF6A1A) else Palette.panel2),
            contentAlignment = Alignment.Center,
        ) {
            AppIconView(icon, size = 24.dp, tint = if (on) Palette.accentSoft else Palette.soft)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(main, style = Type.rowMain.copy(fontSize = 17.sp))
            Text(sub, style = Type.label)
        }
    }
}
