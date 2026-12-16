package io.github.ktnreddy.blackboxus.autofill

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The password screen of a two-screen sign-in. */
class SplitSignInTest {
  @Test
  fun theTypedUsernameComesFirst() {
    val saved = listOf("alex@work.com", "maya@example.com", "sam")
    assertEquals(
      listOf("maya@example.com", "alex@work.com", "sam"),
      SplitSignIn.typedFirst(saved, " Maya@Example.com ") { it },
    )
  }

  @Test
  fun nothingTypedKeepsTheOrder() {
    val saved = listOf("b", "a")
    assertEquals(saved, SplitSignIn.typedFirst(saved, null) { it })
    assertEquals(saved, SplitSignIn.typedFirst(saved, "  ") { it })
    assertEquals(saved, SplitSignIn.typedFirst(saved, "nobody") { it })
  }

  @Test
  fun anEmptyUsernameNeverMatches() {
    assertFalse(SplitSignIn.same("", ""))
    assertTrue(SplitSignIn.same("Sam", "sam"))
  }
}
