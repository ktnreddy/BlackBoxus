package io.github.ktnreddy.blackboxus.autofill

/**
 * Sign-ins split across two screens: the username on the first, the
 * password on the next. Android hands the first screen's form to the
 * second one's request (`SaveInfo.FLAG_DELAY_SAVE`), so the login whose
 * username was just typed can be offered first.
 */
object SplitSignIn {
  /** Whether [saved] is the username [typed], compared the way people type it. */
  fun same(saved: String, typed: String): Boolean =
    typed.isNotBlank() && saved.trim().equals(typed.trim(), ignoreCase = true)

  /** [items] with those whose username is [typed] first, otherwise in order. */
  fun <T> typedFirst(items: List<T>, typed: String?, username: (T) -> String): List<T> {
    if (typed.isNullOrBlank()) return items
    val (match, rest) = items.partition { same(username(it), typed) }
    return match + rest
  }
}
