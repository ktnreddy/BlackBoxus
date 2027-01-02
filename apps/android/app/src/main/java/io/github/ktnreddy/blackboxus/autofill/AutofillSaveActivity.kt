package io.github.ktnreddy.blackboxus.autofill

import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.TextView
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.hideOverlays
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * Asks before saving a login typed into another app, after the person
 * chose "Save" in Android's prompt, as a sheet over that app. The Rust
 * side of the app does the saving, so BlackBoxus must be running and
 * unlocked; if it isn't, the person is sent to unlock it, brought back
 * here ([BackAfterUnlock]), and the save goes through.
 */
class AutofillSaveActivity : Activity() {
  private val worker = Executors.newSingleThreadExecutor()
  private val main = Handler(Looper.getMainLooper())
  private lateinit var name: EditText
  private lateinit var status: TextView
  private lateinit var save: Button
  private var busy = false
  private lateinit var unlock: BackAfterUnlock

  /** Where the login can go; null until the vaults are open. */
  private var to: JSONObject? = null
  /** The vault chosen, when there's more than one for a new login. */
  private var into: String? = null
  private lateinit var vault: TextView
  private lateinit var vaultRow: View
  private lateinit var vaultNote: TextView

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    hideOverlays()
    window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
    val pending = PendingSave.get()
    if (pending == null) {
      finish()
      return
    }
    unlock = BackAfterUnlock(this, worker) { trySave() }
    Sheet.show(this)
    // Not closed by a stray tap above it: what was typed would be lost.
    setFinishOnTouchOutside(false)
    buildScreen(pending)
    askWhere(pending)
  }

  override fun onResume() {
    super.onResume()
    if (::unlock.isInitialized) unlock.checkNow()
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
    if (::unlock.isInitialized) unlock.stop()
    worker.shutdownNow()
    super.onDestroy()
  }

  private fun dp(value: Int): Int =
    TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).toInt()

  private fun text(size: Float, color: Int, value: String = ""): TextView = TextView(this).apply {
    setTextSize(TypedValue.COMPLEX_UNIT_SP, size)
    setTextColor(color)
    text = value
  }

  private fun rounded(color: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = dp(14).toFloat()
  }

  private fun full(top: Int = 0) =
    LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
      topMargin = dp(top)
    }

  private fun buildScreen(pending: PendingSave) {
    val root = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(dp(20), dp(12), dp(20), dp(20))
    }
    root.addView(Sheet.handle(this), LinearLayout.LayoutParams(dp(36), dp(4)).apply {
      gravity = android.view.Gravity.CENTER_HORIZONTAL
      bottomMargin = dp(12)
    })
    root.addView(
      text(24f, TEXT, getString(R.string.save_title)).apply {
        typeface = Typeface.create("sans-serif-light", Typeface.NORMAL)
      },
    )
    val where = if (pending.page != null) {
      getString(R.string.save_for_site, pending.page.substringAfter("://"))
    } else {
      getString(R.string.save_for_app, pending.title)
    }
    root.addView(text(15f, SOFT, where), full(6))

    root.addView(text(13f, SOFT, getString(R.string.save_name)), full(20))
    name = EditText(this).apply {
      setText(pending.title)
      setTextColor(TEXT)
      isSingleLine = true
      inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS
      importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
      background = rounded(PANEL)
      setPadding(dp(14), dp(12), dp(14), dp(12))
    }
    root.addView(name, full(6))

    if (pending.username.isNotEmpty()) {
      root.addView(text(13f, SOFT, getString(R.string.save_username)), full(14))
      root.addView(
        text(16f, TEXT, pending.username).apply {
          background = rounded(PANEL)
          setPadding(dp(14), dp(12), dp(14), dp(12))
        },
        full(6),
      )
    }
    root.addView(
      text(13f, SOFT, getString(R.string.save_password, pending.password.size)),
      full(14),
    )
    // Which vault, once they're open: a dropdown, or where it is already.
    vault = text(16f, TEXT).apply {
      background = rounded(PANEL)
      setPadding(dp(14), dp(12), dp(14), dp(12))
      compoundDrawablePadding = dp(8)
      setCompoundDrawablesRelativeWithIntrinsicBounds(0, 0, R.drawable.ic_choose, 0)
      setOnClickListener { chooseVault() }
    }
    vaultRow = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      addView(text(13f, SOFT, getString(R.string.save_vault)))
      addView(vault, full(6))
      visibility = View.GONE
    }
    root.addView(vaultRow, full(14))
    vaultNote = text(13f, SOFT).apply { visibility = View.GONE }
    root.addView(vaultNote, full(8))
    root.addView(text(13f, MUTED, getString(R.string.save_explain)), full(14))

    status = text(14f, WARN).apply {
      visibility = View.GONE
      background = rounded(WARN_BG)
      setPadding(dp(12), dp(10), dp(12), dp(10))
    }
    root.addView(status, full(16))

    save = Button(this).apply {
      text = getString(R.string.save_button)
      isAllCaps = false
      setTextColor(Color.BLACK)
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
      background = rounded(ACCENT)
      setOnClickListener { trySave() }
    }
    root.addView(save, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(52)).apply { topMargin = dp(16) })
    root.addView(
      Button(this).apply {
        text = getString(R.string.save_not_now)
        isAllCaps = false
        setTextColor(SOFT)
        setBackgroundColor(Color.TRANSPARENT)
        setOnClickListener {
          PendingSave.clear()
          finish()
        }
      },
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(48)).apply { topMargin = dp(6) },
    )
    // Stops asking here for good; undone in Settings › Never save.
    root.addView(
      Button(this).apply {
        text = getString(if (pending.page != null) R.string.save_never_site else R.string.save_never_app)
        isAllCaps = false
        setTextColor(SOFT)
        setBackgroundColor(Color.TRANSPARENT)
        setOnClickListener {
          val ask = org.json.JSONObject()
            .put("kind", "never_save_add")
            .put("app", pending.packageName)
            .put("page", pending.page ?: org.json.JSONObject.NULL)
          background {
            AutofillBroker.ask(ask, TIMEOUT_MS)
            runOnUiThread {
              android.widget.Toast.makeText(applicationContext, R.string.save_never_done, android.widget.Toast.LENGTH_SHORT).show()
              PendingSave.clear()
              finish()
            }
          }
        }
      },
      LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(44)),
    )
    setContentView(Sheet.wrap(this, root))
  }

  private fun say(message: String, color: Int = WARN) {
    status.text = message
    status.setTextColor(color)
    status.visibility = View.VISIBLE
  }

  /** The parts of a question about this login that say what it's for. On the worker. */
  private fun about(pending: PendingSave, title: String): JSONObject {
    // Saved in an app that's proven to be a website's own: the login
    // gets that site's address, so it's offered there too.
    val page = pending.page ?: AppLinks.verified(this, pending.packageName).firstOrNull()?.let { "https://$it" }
    val question = JSONObject()
      .put("title", title)
      .put("username", pending.username)
      .put("page", page ?: JSONObject.NULL)
    // Saved in an app: kept under it too, so it's offered there next time.
    if (pending.page == null && !AutofillFields.isBrowser(pending.packageName)) {
      question.put("app", AppLinks.identity(this, pending.packageName))
    }
    return question
  }

  private fun title(pending: PendingSave) = name.text.toString().trim().ifEmpty { pending.title }

  /** Finds out which vaults there are, if they're open, then goes on. */
  private fun askWhere(pending: PendingSave, then: (() -> Unit)? = null) {
    val title = title(pending)
    background {
      val answer = AutofillBroker.ask(about(pending, title).put("kind", "save_to"), TIMEOUT_MS)
      main.post {
        if (isFinishing) return@post
        if (answer != null && !answer.has("error")) {
          showWhere(answer)
        }
        then?.invoke()
      }
    }
  }

  private fun vaults(): List<JSONObject> = to?.optJSONArray("vaults")?.let { all -> List(all.length()) { all.getJSONObject(it) } }.orEmpty()

  /** Whether the person picks the vault: a new login, and more than one. */
  private fun toChoose() = to?.isNull("update") != false && vaults().size > 1

  private fun showWhere(now: JSONObject) {
    to = now
    if (!now.isNull("update")) {
      into = null
      vaultRow.visibility = View.GONE
      vaultNote.text = getString(R.string.save_to_update, now.optString("update"))
      vaultNote.visibility = View.VISIBLE
      return
    }
    if (vaults().none { it.optString("id") == into }) into = if (now.isNull("chosen")) null else now.optString("chosen")
    val chosen = vaults().firstOrNull { it.optString("id") == into }
    val label = chosen?.optString("name") ?: getString(R.string.save_to_choose)
    vault.text = label
    vault.contentDescription = getString(R.string.save_to_label, label)
    vaultRow.visibility = if (toChoose()) View.VISIBLE else View.GONE
    val shared = chosen?.optBoolean("shared") == true
    if (shared) vaultNote.text = getString(R.string.save_to_shared, label)
    vaultNote.visibility = if (shared) View.VISIBLE else View.GONE
  }

  private fun chooseVault() {
    PopupMenu(this, vault).apply {
      vaults().forEachIndexed { i, v -> menu.add(0, i, i, v.optString("name")) }
      setOnMenuItemClickListener { picked ->
        into = vaults().getOrNull(picked.itemId)?.optString("id")
        to?.let(::showWhere)
        true
      }
    }.show()
  }

  /** Hands the login to the app to save, once it's known where. */
  private fun trySave() {
    if (busy) return
    val pending = PendingSave.get()
    if (pending == null) {
      say(getString(R.string.save_expired))
      save.isEnabled = false
      return
    }
    if (!AutofillBroker.connected()) {
      locked()
      return
    }
    save.setOnClickListener { trySave() }
    // Just unlocked: saved by itself when there's nothing to choose.
    if (to == null) {
      busy = true
      save.isEnabled = false
      askWhere(pending) {
        busy = false
        save.isEnabled = true
        save.text = getString(R.string.save_button)
        when {
          to == null -> locked()
          toChoose() -> say(getString(R.string.save_to_ask), OK)
          else -> trySave()
        }
      }
      return
    }
    if (toChoose() && into == null) return chooseVault()
    busy = true
    save.isEnabled = false
    save.text = getString(R.string.save_saving)
    val title = title(pending)
    val chosen = into.takeIf { toChoose() }
    background {
      val question = about(pending, title)
        .put("kind", "save")
        .put("password", String(pending.password))
        .put("vault", chosen ?: JSONObject.NULL)
      val answer = AutofillBroker.ask(question, TIMEOUT_MS)
      main.post {
        busy = false
        save.isEnabled = true
        save.text = getString(R.string.save_button)
        if (isFinishing) return@post
        saved(answer)
      }
    }
  }

  private fun saved(answer: JSONObject?) {
    when {
      answer == null || answer.optString("error") == "locked" -> locked()
      answer.has("error") -> say(
        getString(R.string.save_failed, answer.optString("message", answer.optString("error"))),
      )
      else -> {
        PendingSave.clear()
        val vault = answer.optString("vault_name", "BlackBoxus")
        val done = if (answer.optBoolean("updated")) R.string.save_updated else R.string.save_saved
        say(getString(done, vault), OK)
        save.isEnabled = false
        main.postDelayed({ if (!isFinishing) finish() }, 1200)
      }
    }
  }

  /** The app is closed or locked: send the person to unlock it. */
  private fun locked() {
    to = null
    say(getString(if (unlock.waiting) R.string.autofill_waiting else R.string.save_locked))
    save.text = getString(R.string.autofill_open)
    save.isEnabled = true
    save.setOnClickListener { unlock.unlock() }
  }

  private companion object {
    /** Saving talks to the server, so it may take a while. */
    const val TIMEOUT_MS = 30_000L
    val PANEL = Color.rgb(24, 24, 27)
    val TEXT = Color.rgb(244, 244, 245)
    val SOFT = Color.rgb(161, 161, 170)
    val MUTED = Color.rgb(113, 113, 122)
    val ACCENT = Color.rgb(255, 106, 26)
    val WARN = Color.rgb(253, 186, 116)
    // Plain text, not a generic success green.
    val OK = Color.rgb(244, 244, 245)
    val WARN_BG = Color.argb(36, 255, 106, 26)
  }
}
