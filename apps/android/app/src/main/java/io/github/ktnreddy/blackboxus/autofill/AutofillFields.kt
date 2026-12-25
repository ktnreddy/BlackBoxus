package io.github.ktnreddy.blackboxus.autofill

import android.app.assist.AssistStructure
import android.text.InputType
import android.view.View
import android.view.autofill.AutofillId

/**
 * A field of a card or address form: where it is, and the choices it
 * offers when it's a drop-down list (an expiry month, a country).
 */
class PartField(val id: AutofillId, val options: List<String>? = null)

/** The fields of a sign-in form, and who is showing it. */
class SignInForm(
  /** The app showing the form. */
  val packageName: String,
  val username: AutofillId?,
  val password: AutofillId?,
  /**
   * The page being filled (`https://example.com`), only when a browser we
   * know says so. Any app can claim a web domain for its own fields, so
   * other apps get no automatic matching.
   */
  val page: String?,
  /** A card form's fields, by part: number, name, expiry, month, year, code. */
  val card: Map<String, PartField> = emptyMap(),
  /** An address form's fields, by part: name, street, city, postal_code… */
  val address: Map<String, PartField> = emptyMap(),
) {
  val ids: List<AutofillId> get() = listOfNotNull(username, password)
}

/** The fields one site shows, in a page or a frame inside it. */
internal class SiteForm(val site: String?) {
  var username: AutofillId? = null
  var password: AutofillId? = null
  var lastText: AutofillId? = null
  var focused = false
  val card = mutableMapOf<String, PartField>()
  val address = mutableMapOf<String, PartField>()

  /** Whether there's anything here to fill. */
  val usable: Boolean get() = username != null || password != null || "number" in card || address.size >= 2
}

/** What a page and the frames inside it show, kept apart by site. */
internal class SiteForms {
  private val all = LinkedHashMap<String?, SiteForm>()

  fun of(site: String?): SiteForm = all.getOrPut(site) { SiteForm(site) }

  /** The form being used: the one with the cursor, else the first that asks
   *  for a password, else the first with anything to fill. */
  fun chosen(): SiteForm {
    val usable = all.values.filter { it.usable }
    return usable.firstOrNull { it.focused }
      ?: usable.firstOrNull { it.password != null }
      ?: usable.firstOrNull()
      ?: all.values.firstOrNull { it.site != null }
      ?: SiteForm(null)
  }
}

/** Finds the username and password fields in what another app shows. */
object AutofillFields {
  private enum class Kind { USERNAME, PASSWORD, OTHER, NONE }

  /**
   * Browsers whose web domains are trusted. Most of them (Chrome among
   * them) report the page's domain but not its scheme. A page that says
   * it's `http` is treated as `http`, so a login saved for `https` isn't
   * offered there; one that doesn't say is taken as `https`, as every
   * password manager on Android does, since otherwise nothing could be
   * filled in those browsers. The login is still only filled after it's
   * picked.
   */
  private val BROWSERS = setOf(
    "com.android.chrome", "com.chrome.beta", "com.chrome.dev", "com.chrome.canary",
    "org.chromium.chrome", "org.mozilla.firefox", "org.mozilla.firefox_beta",
    "org.mozilla.fenix", "org.mozilla.focus", "org.mozilla.klar",
    "com.brave.browser", "com.brave.browser_beta", "com.brave.browser_nightly",
    "com.microsoft.emmx", "com.microsoft.emmx.beta", "com.vivaldi.browser",
    "com.opera.browser", "com.opera.browser.beta", "com.opera.gx",
    "com.sec.android.app.sbrowser", "com.sec.android.app.sbrowser.beta",
    "com.duckduckgo.mobile.android", "com.kiwibrowser.browser", "com.ecosia.android",
    "org.torproject.torbrowser", "app.vanadium.browser", "com.google.android.apps.chrome",
    "us.spotco.fennec_dos", "org.ironfoxoss.ironfox", "io.github.forkmaintainers.iceraven",
  )

  /** Whether [app] is a browser: its logins belong to sites, not to it. */
  fun isBrowser(app: String): Boolean = app in BROWSERS

  fun find(structure: AssistStructure): SignInForm {
    val packageName = structure.activityComponent.packageName
    val trusted = packageName in BROWSERS
    // A page can hold frames from other sites, an advert for one. Each
    // site's fields are kept apart, so a login for the page is never put
    // into another site's frame, nor what's typed there saved for the page.
    val forms = SiteForms()

    fun visit(node: AssistStructure.ViewNode, outer: String?) {
      val host = node.webDomain?.trim()?.lowercase()
      val site = when {
        !trusted -> null
        host.isNullOrEmpty() -> outer
        else -> (if (node.webScheme.equals("http", ignoreCase = true)) "http" else "https") + "://" + host
      }
      val form = forms.of(site)
      if (node.isFocused) form.focused = true
      val id = node.autofillId
      val shown = id != null && node.visibility == View.VISIBLE && node.isEnabled
      val list = node.autofillType == View.AUTOFILL_TYPE_LIST
      // Card and address fields first: a card's name or an address's email
      // isn't a username.
      val cardPart = if (shown) cardPartOf(node) else null
      if (id != null && cardPart != null && (node.autofillType == View.AUTOFILL_TYPE_TEXT || list)) {
        form.card.getOrPut(cardPart) { PartField(id, node.autofillOptions?.map { it.toString() }) }
      } else if (id != null && shown && (node.autofillType == View.AUTOFILL_TYPE_TEXT || list)) {
        addressPartOf(node)?.let { part ->
          form.address.getOrPut(part) { PartField(id, node.autofillOptions?.map { it.toString() }) }
        }
      }
      if (id != null && cardPart == null && node.autofillType == View.AUTOFILL_TYPE_TEXT &&
        node.visibility == View.VISIBLE && node.isEnabled
      ) {
        when (kindOf(node)) {
          Kind.PASSWORD -> if (form.password == null) {
            form.password = id
            // A form with no marked username: the text field just before
            // the password usually is one.
            if (form.username == null) form.username = form.lastText
          }
          Kind.USERNAME -> if (form.username == null && form.password == null) form.username = id
          Kind.OTHER -> if (form.password == null) form.lastText = id
          Kind.NONE -> {}
        }
      }
      for (i in 0 until node.childCount) visit(node.getChildAt(i), site)
    }
    for (i in 0 until structure.windowNodeCount) visit(structure.getWindowNodeAt(i).rootViewNode, null)

    val form = forms.chosen()
    // An address form has more than an email or phone number, and no
    // password: on a sign-in form, those fields are the account's.
    val isAddress = form.password == null && form.address.keys.count { it != "email" && it != "phone" } >= 2
    // A card form has its number.
    val isCard = "number" in form.card
    return SignInForm(
      packageName,
      // A card or address form's own fields are never filled as a login.
      form.username?.takeUnless { u -> (isAddress && form.address.values.any { it.id == u }) },
      form.password,
      form.site,
      card = if (isCard) form.card else emptyMap(),
      address = if (isAddress) form.address else emptyMap(),
    )
  }

  /** The words a field is known by: its HTML attributes, its ID and hint. */
  private fun wordsOf(node: AssistStructure.ViewNode): Pair<Map<String, String>, String> {
    val html = node.htmlInfo
    val attrs = html?.attributes.orEmpty().associate { (it.first ?: "").lowercase() to (it.second ?: "").lowercase() }
    val words = listOfNotNull(attrs["name"], attrs["id"], node.idEntry, node.hint?.toString())
      .joinToString(" ").lowercase()
    return attrs to words
  }

  /** Which part of a payment card a field asks for, if it's a card field. */
  private fun cardPartOf(node: AssistStructure.ViewNode): String? {
    val hints = node.autofillHints?.map { it.lowercase() }.orEmpty()
    for (h in hints) {
      when {
        h == "creditcardnumber" -> return "number"
        h == "creditcardexpirationdate" -> return "expiry"
        h == "creditcardexpirationmonth" -> return "month"
        h == "creditcardexpirationyear" -> return "year"
        h == "creditcardsecuritycode" -> return "code"
        h == "creditcardholdername" || h == "personname" && hints.any { "creditcard" in it } -> return "name"
      }
    }
    val (attrs, words) = wordsOf(node)
    when (attrs["autocomplete"]?.substringAfterLast(' ')) {
      "cc-number" -> return "number"
      "cc-exp" -> return "expiry"
      "cc-exp-month" -> return "month"
      "cc-exp-year" -> return "year"
      "cc-csc" -> return "code"
      "cc-name" -> return "name"
    }
    return when {
      Regex("card.?num|cc.?num|cardnumber|creditcard").containsMatchIn(words) -> "number"
      Regex("\\b(cvv|cvc|csc|cvn)\\b|security.?code|card.?code").containsMatchIn(words) -> "code"
      Regex("exp.*month|cc.?month").containsMatchIn(words) -> "month"
      Regex("exp.*year|cc.?year").containsMatchIn(words) -> "year"
      Regex("expir|cc.?exp").containsMatchIn(words) -> "expiry"
      Regex("card.?holder|name.?on.?card|cc.?name").containsMatchIn(words) -> "name"
      else -> null
    }
  }

  /** Which part of an address a field asks for, if it's an address field. */
  private fun addressPartOf(node: AssistStructure.ViewNode): String? {
    val hints = node.autofillHints?.map { it.lowercase() }.orEmpty()
    for (h in hints) {
      when (h) {
        "name", "personname" -> return "name"
        "persongivenname" -> return "given_name"
        "personfamilyname" -> return "family_name"
        "emailaddress" -> return "email"
        "phone", "phonenumber", "phonenational" -> return "phone"
        "postaladdress", "postaladdressstreetaddress" -> return "street"
        "postaladdressextendedaddress", "postaladdressapartment" -> return "line2"
        "postaladdresslocality" -> return "city"
        "postaladdressregion" -> return "region"
        "postalcode", "postaladdresspostalcode" -> return "postal_code"
        "postaladdresscountry" -> return "country"
      }
    }
    val (attrs, words) = wordsOf(node)
    when (attrs["autocomplete"]?.split(' ')?.lastOrNull()) {
      "name" -> return "name"
      "given-name" -> return "given_name"
      "family-name" -> return "family_name"
      "email" -> return "email"
      "tel", "tel-national" -> return "phone"
      "street-address", "address-line1" -> return "street"
      "address-line2" -> return "line2"
      "address-level2" -> return "city"
      "address-level1" -> return "region"
      "postal-code" -> return "postal_code"
      "country", "country-name" -> return "country"
      "organization" -> return "company"
    }
    return when {
      Regex("first.?name|given.?name|fname").containsMatchIn(words) -> "given_name"
      Regex("last.?name|surname|family.?name|lname").containsMatchIn(words) -> "family_name"
      Regex("full.?name|\\bname\\b").containsMatchIn(words) && "user" !in words -> "name"
      Regex("address.?(line)?.?2|apartment|\\bflat\\b|suite").containsMatchIn(words) -> "line2"
      Regex("street|address.?(line)?.?1|\\baddress\\b").containsMatchIn(words) && "email" !in words -> "street"
      Regex("\\bcity\\b|\\btown\\b|locality").containsMatchIn(words) -> "city"
      Regex("\\bstate\\b|region|province|county").containsMatchIn(words) -> "region"
      Regex("post.?code|postal|\\bzip\\b|pin.?code").containsMatchIn(words) -> "postal_code"
      Regex("country").containsMatchIn(words) -> "country"
      Regex("phone|mobile|\\btel\\b").containsMatchIn(words) -> "phone"
      Regex("e.?mail").containsMatchIn(words) -> "email"
      else -> null
    }
  }

  /** The text typed into the field [id], if it is in [structure]. */
  fun textOf(structure: AssistStructure, id: AutofillId): String? {
    fun visit(node: AssistStructure.ViewNode): String? {
      if (node.autofillId == id) {
        val value = node.autofillValue
        if (value != null && value.isText) return value.textValue.toString()
      }
      for (i in 0 until node.childCount) visit(node.getChildAt(i))?.let { return it }
      return null
    }
    for (i in 0 until structure.windowNodeCount) {
      visit(structure.getWindowNodeAt(i).rootViewNode)?.let { return it }
    }
    return null
  }

  private fun kindOf(node: AssistStructure.ViewNode): Kind {
    val hints = node.autofillHints?.map { it.lowercase() }.orEmpty()
    if (hints.any { "password" in it }) return Kind.PASSWORD
    if (hints.any { "username" in it || "email" in it }) return Kind.USERNAME

    val html = node.htmlInfo
    if (html != null && html.tag.equals("input", ignoreCase = true)) {
      val attrs = html.attributes.orEmpty().associate { (it.first ?: "").lowercase() to (it.second ?: "").lowercase() }
      val type = attrs["type"] ?: "text"
      val auto = attrs["autocomplete"].orEmpty()
      if (type == "password" || "password" in auto) return Kind.PASSWORD
      if (type !in setOf("text", "email", "tel", "")) return Kind.NONE
      if (type == "email" || "username" in auto || "email" in auto) return Kind.USERNAME
      val named = (attrs["name"].orEmpty() + " " + attrs["id"].orEmpty())
      if (listOf("user", "email", "login", "account").any { it in named }) return Kind.USERNAME
      return Kind.OTHER
    }

    val input = node.inputType
    val cls = input and InputType.TYPE_MASK_CLASS
    val variation = input and InputType.TYPE_MASK_VARIATION
    if (cls == InputType.TYPE_CLASS_TEXT && variation in setOf(
        InputType.TYPE_TEXT_VARIATION_PASSWORD,
        InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
        InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
      )
    ) {
      return Kind.PASSWORD
    }
    if (cls == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD) {
      return Kind.PASSWORD
    }
    if (cls == InputType.TYPE_CLASS_TEXT && variation in setOf(
        InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
        InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS,
      )
    ) {
      return Kind.USERNAME
    }
    val words = listOfNotNull(node.idEntry, node.hint?.toString()).joinToString(" ").lowercase()
    if ("password" in words || "passwd" in words) return Kind.PASSWORD
    if (listOf("user", "email", "login").any { it in words }) return Kind.USERNAME
    return if (cls == InputType.TYPE_CLASS_TEXT || input == 0) Kind.OTHER else Kind.NONE
  }
}
