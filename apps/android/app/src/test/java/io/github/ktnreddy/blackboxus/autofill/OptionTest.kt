package io.github.ktnreddy.blackboxus.autofill

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Picking a card's expiry or an address's country from a drop-down list. */
class OptionTest {
  private fun pick(part: String, value: String, vararg options: String) =
    Options.find(part, value, options.toList())

  @Test
  fun monthsAreFoundHoweverTheListNamesThem() {
    assertEquals(3, pick("month", "03", "Month", "01", "02", "03"))
    assertEquals(3, pick("month", "03", "MM", "1", "2", "3"))
    assertEquals(12, pick("month", "12", "", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"))
    assertEquals(2, pick("month", "02", "Month", "January", "February"))
    assertEquals(2, pick("month", "02", "Month", "01 - January", "02 - February"))
  }

  @Test
  fun yearsAreFoundWithTwoOrFourDigits() {
    assertEquals(2, pick("year", "2027", "Year", "2026", "2027"))
    assertEquals(2, pick("year", "2027", "YY", "26", "27"))
    assertNull(pick("year", "2031", "Year", "2026", "2027"))
  }

  @Test
  fun countriesAreFoundByName() {
    assertEquals(2, pick("country", "India", "Choose", "Germany", "India"))
    assertEquals(1, pick("country", "United Kingdom", "Choose", "United Kingdom (UK)"))
    assertNull(pick("country", "Narnia", "Germany", "India"))
  }
}
