package io.github.ktnreddy.blackboxus.autofill

/** Choosing from a form's drop-down lists: a card's expiry, an address's country. */
object Options {
  /**
   * Which choice of a drop-down list matches [value]: a month as "03",
   * "3", "Mar" or "March"; a year as "2027" or "27"; anything else by its
   * text (a country by name or code).
   */
  fun find(part: String, value: String, options: List<String>): Int? {
    val clean = options.map { it.trim().lowercase() }
    fun exact(vararg wanted: String): Int? =
      wanted.firstNotNullOfOrNull { w -> clean.indexOf(w.lowercase()).takeIf { it >= 0 } }
    return when (part) {
      "month" -> {
        val n = value.toIntOrNull() ?: return null
        val names = java.text.DateFormatSymbols(java.util.Locale.ENGLISH)
        exact("%02d".format(n), "$n", names.shortMonths.getOrNull(n - 1) ?: "", names.months.getOrNull(n - 1) ?: "")
          ?: clean.indexOfFirst { it.startsWith("%02d".format(n)) || it.startsWith("$n ") || it.startsWith("$n -") }
            .takeIf { it >= 0 }
      }
      "year" -> exact(value, value.takeLast(2))
      else -> exact(value) ?: clean.indexOfFirst { it.isNotEmpty() && (it.startsWith(value.lowercase()) || value.lowercase().startsWith(it)) }
        .takeIf { it >= 0 && value.length >= 2 }
    }
  }
}
