package io.github.ktnreddy.blackboxus.autofill

import android.view.View
import android.view.autofill.AutofillId
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = android.app.Application::class)
class SiteFormsTest {
  private fun id(): AutofillId = View(ApplicationProvider.getApplicationContext()).autofillId

  @Test
  fun aFrameFromAnotherSiteNeverGetsThePagesLogin() {
    val forms = SiteForms()
    val (user, stolen) = id() to id()
    // The page asks for a username; an advert in it for a password.
    forms.of("https://bank.example").username = user
    forms.of("https://ads.example").password = stolen
    val advert = forms.chosen()
    assertEquals("https://ads.example", advert.site)
    assertNull(advert.username)

    forms.of("https://bank.example").focused = true
    val page = forms.chosen()
    assertEquals("https://bank.example", page.site)
    assertEquals(user, page.username)
    assertNull(page.password)
  }

  @Test
  fun nothingToFillKeepsThePage() {
    val forms = SiteForms()
    forms.of(null).focused = true
    forms.of("https://news.example")
    assertEquals("https://news.example", forms.chosen().site)
    assertNull(SiteForms().chosen().site)
  }
}
