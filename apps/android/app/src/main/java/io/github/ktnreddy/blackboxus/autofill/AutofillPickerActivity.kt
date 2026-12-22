package io.github.ktnreddy.blackboxus.autofill

import io.github.ktnreddy.blackboxus.R
import android.app.assist.AssistStructure
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.service.autofill.Dataset
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.autofill.AutofillManager
import android.view.autofill.AutofillValue
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.RemoteViews
import android.widget.TextView
import android.widget.Toast
import androidx.fragment.app.FragmentActivity
import io.github.ktnreddy.blackboxus.BlackBoxusApp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.core.CoreException
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.hideOverlays
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * Fills a login into another app.
 *
 * Opened with a login ([EXTRA_VAULT], [EXTRA_ITEM]) when the person tapped
 * it under the field: it fills straight away, without showing a list.
 * Opened without one ("Fill with BlackBoxus"), it lists logins to choose
 * from, as a sheet over the app. In a browser, only logins for the page's
 * site are listed; in other apps the person searches for the login.
 *
 * Logins come from the Rust side of the app, which runs in this process.
 * If it's locked, this sheet unlocks it in place, with the fingerprint or
 * the master password, so the person never leaves the page they're
 * signing in to (as on iPhone). Only when no one is signed in yet does it
 * send them to the app, and bring them back once they have
 * ([BackAfterUnlock]).
 */
class AutofillPickerActivity : FragmentActivity() {
  private val worker = Executors.newSingleThreadExecutor()
  private val main = Handler(Looper.getMainLooper())
  private lateinit var form: SignInForm
  private lateinit var list: LinearLayout
  private lateinit var status: TextView
  private var logins: List<JSONObject> = emptyList()
  private var busy = false
  private lateinit var unlock: BackAfterUnlock
  /** The login tapped under the field, to fill without showing a list. */
  private var direct: JSONObject? = null
  /** Unlocked from this sheet: the app's away rules apply again on leaving. */
  private var unlockedHere = false
  /** The fingerprint is asked for once by itself; after that, on a tap. */
  private var askedFingerprint = false
  private val app get() = application as BlackBoxusApp
  /** Filling a card ([MODE_CARD]) or an address ([MODE_ADDRESS]); null for a login. */
  private var mode: String? = null
  /** For a page with no logins: the saved site it looks like, if any. */
  private var lookalike: String? = null
  /** For an app: the sites it's proven to belong to (Digital Asset Links). */
  private var appSites: List<String> = emptyList()
  private lateinit var note: TextView

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    hideOverlays()
    // Keeps the list out of screenshots and the recent-apps preview.
    window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
    setResult(RESULT_CANCELED)
    val structure = structureOf(intent)
    if (structure == null) {
      finish()
      return
    }
    form = AutofillFields.find(structure)
    mode = intent.getStringExtra(EXTRA_MODE)?.takeIf { it == MODE_CARD || it == MODE_ADDRESS }
    unlock = BackAfterUnlock(this, worker) { start() }
    val vault = intent.getStringExtra(EXTRA_VAULT)
    val item = intent.getStringExtra(EXTRA_ITEM)
    if (vault != null && item != null) {
      direct = JSONObject().put("vault", vault).put("item", item)
    }
    Sheet.show(this)
    buildScreen()
    start()
  }

  override fun onResume() {
    super.onResume()
    // The fingerprint prompt shows over whichever of our screens is in front.
    app.platform.activity = this
    unlock.checkNow()
  }

  override fun onPause() {
    if (app.platform.activity === this) app.platform.activity = null
    super.onPause()
  }

  /**
   * Runs [work] on the worker thread, unless this screen has already gone
   * (a fingerprint answer arriving just after it closed): handing work to
   * a stopped worker would otherwise close the app.
   */
  private fun background(work: () -> Unit) {
    try {
      worker.execute(work)
    } catch (e: java.util.concurrent.RejectedExecutionException) {
      // Closed: nothing left to do it for.
    }
  }

  override fun onDestroy() {
    unlock.stop()
    worker.shutdownNow()
    // The person is back in the other app, not in BlackBoxus: the vaults
    // lock (or the keys are erased) as chosen in Settings, just as when
    // they leave the app itself.
    if (unlockedHere) Thread { Core.invoke("app_left", "{}") }.start()
    super.onDestroy()
  }

  /** Fills the tapped login, or lists logins to choose from. */
  private fun start() {
    val login = direct
    if (login != null) {
      status.text = getString(R.string.autofill_filling)
      status.visibility = View.VISIBLE
      list.removeAllViews()
      fill(login)
    } else {
      load()
    }
  }

  @Suppress("DEPRECATION")
  private fun structureOf(intent: Intent): AssistStructure? =
    if (Build.VERSION.SDK_INT >= 33) {
      intent.getParcelableExtra(AutofillManager.EXTRA_ASSIST_STRUCTURE, AssistStructure::class.java)
    } else {
      intent.getParcelableExtra(AutofillManager.EXTRA_ASSIST_STRUCTURE)
    }

  private fun dp(value: Int): Int =
    TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).toInt()

  private fun text(size: Float, color: Int, value: String = ""): TextView = TextView(this).apply {
    setTextSize(TypedValue.COMPLEX_UNIT_SP, size)
    setTextColor(color)
    text = value
  }

  private fun buildScreen() {
    val root = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(dp(20), dp(12), dp(20), dp(20))
    }
    root.addView(Sheet.handle(this), LinearLayout.LayoutParams(dp(36), dp(4)).apply {
      gravity = Gravity.CENTER_HORIZONTAL
      bottomMargin = dp(12)
    })
    val header = LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL
      gravity = Gravity.CENTER_VERTICAL
    }
    header.addView(
      text(
        22f,
        TEXT,
        getString(
          when (mode) {
            MODE_CARD -> R.string.autofill_card_title
            MODE_ADDRESS -> R.string.autofill_address_title
            else -> R.string.autofill_title
          },
        ),
      ).apply { typeface = Typeface.create("sans-serif-light", Typeface.NORMAL) },
      LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
    )
    header.addView(
      Button(this).apply {
        text = getString(R.string.autofill_cancel)
        setTextColor(ACCENT)
        setBackgroundColor(Color.TRANSPARENT)
        isAllCaps = false
        setOnClickListener { finish() }
      },
    )
    root.addView(header)

    val where = if (form.page != null) {
      getString(R.string.autofill_for_site, form.page!!.substringAfter("://"))
    } else {
      getString(R.string.autofill_for_app, form.packageName)
    }
    root.addView(text(14f, SOFT, where).apply { setPadding(0, dp(4), 0, dp(12)) })

    // A warning or a note about where this is going: the app can't be
    // checked, it's proven to be a site's own, or the page is a look-alike.
    note = text(13f, WARN).apply {
      background = rounded(WARN_BG)
      setPadding(dp(12), dp(10), dp(12), dp(10))
      visibility = View.GONE
    }
    root.addView(
      note,
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
        bottomMargin = dp(12)
      },
    )
    if (form.page == null && mode == null) {
      showNote(getString(R.string.autofill_app_warning))
      root.addView(
        EditText(this).apply {
          hint = getString(R.string.autofill_search)
          setHintTextColor(MUTED)
          setTextColor(TEXT)
          isSingleLine = true
          inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
          // The search box itself is never offered for autofill.
          importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
          background = rounded(PANEL)
          setPadding(dp(14), dp(12), dp(14), dp(12))
          addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) = show(s?.toString().orEmpty())
          })
        },
        LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
          bottomMargin = dp(8)
        },
      )
    }

    status = text(14f, SOFT, getString(loadingText())).apply { setPadding(0, dp(12), 0, dp(12)) }
    root.addView(status)
    list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
    root.addView(list)
    setContentView(Sheet.wrap(this, root))
  }

  private fun loadingText(): Int = when (mode) {
    MODE_CARD -> R.string.autofill_card_loading
    MODE_ADDRESS -> R.string.autofill_address_loading
    else -> R.string.autofill_loading
  }

  private fun showNote(message: String?) {
    note.text = message.orEmpty()
    note.visibility = if (message.isNullOrEmpty()) View.GONE else View.VISIBLE
  }

  private fun rounded(color: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = dp(14).toFloat()
  }

  /** Asks the app for the logins to list. */
  private fun load() {
    if (!AutofillBroker.connected()) {
      locked()
      return
    }
    status.text = getString(loadingText())
    status.visibility = View.VISIBLE
    val question = when (mode) {
      MODE_CARD -> JSONObject().put("kind", "cards")
      MODE_ADDRESS -> JSONObject().put("kind", "addresses")
      else -> JSONObject().put("kind", "logins").put("page", form.page ?: JSONObject.NULL).also {
        // In an app, its own logins are listed first.
        if (form.page == null && !AutofillFields.isBrowser(form.packageName)) {
          it.put("app", AppLinks.identity(this, form.packageName))
        }
      }
    }
    background {
      val answer = AutofillBroker.ask(question, TIMEOUT_MS)
      // An app's sign-in screen: which websites it's proven to belong to,
      // so their logins come first. Checked once per sheet.
      if (mode == null && form.page == null && appSites.isEmpty() && answer != null && !answer.has("error")) {
        appSites = AppLinks.verified(this, form.packageName)
      }
      main.post { if (!isFinishing) listed(answer) }
    }
  }

  /** Whether a login's site is one of [appSites], or under one. */
  private fun forAppSite(login: JSONObject): Boolean {
    val site = login.optString("site").lowercase()
    return site.isNotEmpty() && appSites.any { site == it || site.endsWith(".$it") || it.endsWith(".$site") }
  }

  private fun listed(answer: JSONObject?) {
    if (answer == null || answer.has("error")) {
      locked()
      return
    }
    val array = answer.optJSONArray(
      when (mode) {
        MODE_CARD -> "cards"
        MODE_ADDRESS -> "addresses"
        else -> "logins"
      },
    )
    logins = (0 until (array?.length() ?: 0)).mapNotNull { array?.optJSONObject(it) }
    lookalike = answer.optString("lookalike").takeIf { it.isNotEmpty() && answer.opt("lookalike") != JSONObject.NULL }
    when {
      lookalike != null && form.page != null ->
        showNote(getString(R.string.autofill_lookalike, form.page!!.substringAfter("://"), lookalike))
      appSites.isNotEmpty() -> {
        note.setTextColor(SOFT)
        note.background = rounded(PANEL)
        showNote(getString(R.string.autofill_app_linked, appSites.first()))
      }
    }
    show("")
  }

  /**
   * The vaults are locked: unlock them here when someone is signed in,
   * otherwise send the person to the app to sign in.
   */
  private fun locked() {
    if (unlock.waiting) return openApp()
    status.text = getString(R.string.autofill_loading)
    status.visibility = View.VISIBLE
    list.removeAllViews()
    background {
      val now = runCatching { runBlocking { Api.status() } }.getOrNull()
      main.post {
        if (isFinishing) return@post
        when {
          now == null || now.account == null -> openApp()
          !now.locked -> start()
          else -> unlockHere(now)
        }
      }
    }
  }

  /** The unlock form, in this sheet: fingerprint first when it's set up. */
  private fun unlockHere(now: AppStatus) {
    val hello = now.hello
    val fingerprint = hello.available && hello.enabled && !hello.needs_password
    status.text = getString(R.string.autofill_unlock_here, now.account?.email ?: "")
    status.visibility = View.VISIBLE
    list.removeAllViews()
    val error = text(14f, ERROR).apply { visibility = View.GONE; setPadding(0, 0, 0, dp(8)) }
    val password = EditText(this).apply {
      hint = getString(R.string.autofill_master_password)
      setHintTextColor(MUTED)
      setTextColor(TEXT)
      isSingleLine = true
      inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
      imeOptions = EditorInfo.IME_ACTION_DONE
      // Never offered for autofill itself, by us or another manager.
      importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
      background = rounded(PANEL)
      setPadding(dp(14), dp(14), dp(14), dp(14))
    }
    fun failed(message: String) {
      error.text = message
      error.visibility = View.VISIBLE
      busy = false
    }
    fun unlocked() {
      busy = false
      unlockedHere = true
      start()
    }
    fun withPassword() {
      val typed = password.text.toString()
      if (busy || typed.isEmpty()) return
      busy = true
      password.text.clear()
      error.visibility = View.GONE
      background {
        val result = runCatching { runBlocking { Api.unlock(typed) } }
        main.post {
          if (isFinishing) return@post
          result.onSuccess { unlocked() }.onFailure { failed(errorMessage(it)) }
        }
      }
    }
    fun withFingerprint() {
      if (busy) return
      busy = true
      error.visibility = View.GONE
      background {
        val result = runCatching { runBlocking { Api.unlockWithFingerprint() } }
        main.post {
          if (isFinishing) return@post
          result.onSuccess { unlocked() }.onFailure { e ->
            // Closing the prompt isn't an error: the button stays.
            if ((e as? CoreException)?.code == "hello_cancelled") busy = false else failed(errorMessage(e))
          }
        }
      }
    }
    password.setOnEditorActionListener { _, action, _ ->
      if (action == EditorInfo.IME_ACTION_DONE) {
        withPassword()
        true
      } else {
        false
      }
    }
    if (fingerprint) {
      list.addView(
        button(getString(R.string.autofill_use_fingerprint), accent = true) { withFingerprint() },
        LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(52)).apply { bottomMargin = dp(16) },
      )
    }
    list.addView(error)
    list.addView(
      password,
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) },
    )
    list.addView(
      button(getString(R.string.autofill_unlock), accent = !fingerprint) { withPassword() },
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(52)),
    )
    if (fingerprint && !askedFingerprint) {
      askedFingerprint = true
      main.post { withFingerprint() }
    } else if (!fingerprint) {
      password.requestFocus()
    }
  }

  /** A full-width button, orange or quiet. */
  private fun button(label: String, accent: Boolean, onClick: () -> Unit) = Button(this).apply {
    text = label
    isAllCaps = false
    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
    setTextColor(if (accent) Color.BLACK else TEXT)
    background = rounded(if (accent) ACCENT else PANEL_RAISED)
    setOnClickListener { onClick() }
  }

  /** No one is signed in here: sign in in the app, then come back. */
  private fun openApp() {
    status.text = getString(if (unlock.waiting) R.string.autofill_waiting else R.string.autofill_locked)
    status.visibility = View.VISIBLE
    list.removeAllViews()
    list.addView(
      Button(this).apply {
        text = getString(R.string.autofill_open)
        isAllCaps = false
        setTextColor(Color.BLACK)
        background = rounded(ACCENT)
        setOnClickListener { unlock.unlock() }
      },
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(52)),
    )
  }

  private fun show(query: String) {
    val q = query.trim().lowercase()
    val shown = logins.filter {
      q.isEmpty() || it.optString("title").lowercase().contains(q) ||
        it.optString("username").lowercase().contains(q)
    }.sortedByDescending { appSites.isNotEmpty() && forAppSite(it) }
    list.removeAllViews()
    status.text = when {
      logins.isEmpty() && mode == MODE_CARD -> getString(R.string.autofill_no_cards)
      logins.isEmpty() && mode == MODE_ADDRESS -> getString(R.string.autofill_no_addresses)
      logins.isEmpty() && form.page != null ->
        getString(R.string.autofill_none_for_site, form.page!!.substringAfter("://"))
      logins.isEmpty() -> getString(R.string.autofill_none)
      shown.isEmpty() -> getString(R.string.autofill_no_results)
      else -> ""
    }
    status.visibility = if (status.text.isEmpty()) View.GONE else View.VISIBLE
    for (login in shown) list.addView(row(login))
  }

  private fun row(login: JSONObject): View {
    val title = login.optString("title")
    val first = when (mode) {
      MODE_CARD -> listOf(
        login.optString("last4").takeIf(String::isNotEmpty)?.let { getString(R.string.autofill_card_line, it) }.orEmpty(),
        login.optString("expiry"),
      ).filter(String::isNotEmpty).joinToString(" · ")
      MODE_ADDRESS -> login.optString("line").ifEmpty { login.optString("name") }
      else -> login.optString("username")
    }
    val sub = listOf(first, login.optString("vault_name"))
      .filter { it.isNotEmpty() }
      .joinToString(" · ")
    return LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(dp(14), dp(12), dp(14), dp(12))
      background = rounded(PANEL)
      isClickable = true
      isFocusable = true
      layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
        bottomMargin = dp(8)
      }
      addView(text(16f, TEXT, title).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END })
      if (sub.isNotEmpty()) {
        addView(text(13f, SOFT, sub).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END })
      }
      setOnClickListener { fill(login) }
    }
  }

  /** Gets the picked login's username and password and hands them back. */
  private fun fill(login: JSONObject) {
    if (busy) return
    if (!AutofillBroker.connected()) {
      locked()
      return
    }
    busy = true
    val question = JSONObject()
      .put("kind", when (mode) { MODE_CARD -> "fill_card"; MODE_ADDRESS -> "fill_address"; else -> "fill" })
      .put("vault", login.optString("vault"))
      .put("item", login.optString("item"))
    if (mode == null) question.put("page", form.page ?: JSONObject.NULL)
    background {
      val answer = AutofillBroker.ask(question, TIMEOUT_MS)
      // A login with a one-time code: the code goes on the clipboard, ready
      // for the next screen, as other password managers do. Cleared from
      // the clipboard like anything else copied in the app.
      val copied = mode == null && answer != null && !answer.has("error") &&
        AutofillBroker.ask(
          JSONObject()
            .put("kind", "copy_code")
            .put("vault", login.optString("vault"))
            .put("item", login.optString("item"))
            .put("page", form.page ?: JSONObject.NULL),
          TIMEOUT_MS,
        )?.optBoolean("copied") == true
      main.post {
        busy = false
        if (isFinishing) return@post
        when {
          answer == null || answer.optString("error") == "locked" -> locked()
          answer.has("error") -> {
            // Gone, or not for this site: let the person choose instead.
            direct = null
            load()
          }
          mode != null -> finishWithParts(login.optString("title"), answer)
          else -> {
            if (copied) Toast.makeText(applicationContext, R.string.autofill_code_copied, Toast.LENGTH_SHORT).show()
            finishWith(login.optString("title"), answer.optString("username"), answer.optString("password"))
          }
        }
      }
    }
  }

  private fun finishWith(title: String, username: String, password: String) {
    val label = RemoteViews(packageName, android.R.layout.simple_list_item_1)
    label.setTextViewText(android.R.id.text1, title)
    @Suppress("DEPRECATION")
    val dataset = Dataset.Builder(label)
    var any = false
    form.username?.let {
      if (username.isNotEmpty()) {
        @Suppress("DEPRECATION")
        dataset.setValue(it, AutofillValue.forText(username))
        any = true
      }
    }
    form.password?.let {
      if (password.isNotEmpty()) {
        @Suppress("DEPRECATION")
        dataset.setValue(it, AutofillValue.forText(password))
        any = true
      }
    }
    if (!any) {
      status.text = getString(R.string.autofill_nothing)
      status.visibility = View.VISIBLE
      return
    }
    setResult(RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, dataset.build()))
    finish()
  }

  /** Fills a card's or an address's parts into the fields that ask for them. */
  private fun finishWithParts(title: String, answer: JSONObject) {
    val label = RemoteViews(packageName, android.R.layout.simple_list_item_1)
    label.setTextViewText(android.R.id.text1, title)
    @Suppress("DEPRECATION")
    val dataset = Dataset.Builder(label)
    var any = false
    for ((part, field) in if (mode == MODE_CARD) form.card else form.address) {
      val value = answer.optString(part).takeIf { it.isNotEmpty() } ?: continue
      val filled = if (field.options != null) {
        Options.find(part, value, field.options)?.let { AutofillValue.forList(it) }
      } else {
        AutofillValue.forText(value)
      }
      if (filled != null) {
        @Suppress("DEPRECATION")
        dataset.setValue(field.id, filled)
        any = true
      }
    }
    if (!any) {
      status.text = getString(R.string.autofill_nothing)
      status.visibility = View.VISIBLE
      return
    }
    setResult(RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, dataset.build()))
    finish()
  }

  companion object {
    /** Which kind of thing to fill: a card or an address; a login if absent. */
    const val EXTRA_MODE = "io.github.ktnreddy.blackboxus.autofill.MODE"
    const val MODE_CARD = "card"
    const val MODE_ADDRESS = "address"

    /** The login to fill straight away, when it was tapped under the field. */
    const val EXTRA_VAULT = "io.github.ktnreddy.blackboxus.autofill.VAULT"
    const val EXTRA_ITEM = "io.github.ktnreddy.blackboxus.autofill.ITEM"

    /** How long to wait for the app before saying it's closed. */
    const val TIMEOUT_MS = 4000L
    val PANEL = Color.rgb(24, 24, 27)
    val TEXT = Color.rgb(244, 244, 245)
    val SOFT = Color.rgb(161, 161, 170)
    val MUTED = Color.rgb(113, 113, 122)
    val ACCENT = Color.rgb(255, 106, 26)
    val PANEL_RAISED = Color.rgb(39, 39, 42)
    val ERROR = Color.rgb(252, 165, 165)
    val WARN = Color.rgb(253, 186, 116)
    val WARN_BG = Color.argb(36, 255, 106, 26)
  }
}
