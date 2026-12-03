package io.github.ktnreddy.blackboxus

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.ui.BlackBoxusUi

/** The app's one activity; the screens are Compose. */
class MainActivity : FragmentActivity() {
    private val app get() = application as BlackBoxusApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // No screenshots or recents previews of vault contents.
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        enableEdgeToEdge()
        setContent { BlackBoxusUi(app) }
    }

    override fun onStart() {
        super.onStart()
        if (app.started) Thread { Core.invoke("app_back", "{}") }.start()
    }

    override fun onStop() {
        // Leaving the app, not a prompt over it: the keys are erased or the
        // vaults lock, as chosen in Settings.
        if (app.started) Thread { Core.invoke("app_left", "{}") }.start()
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        app.platform.activity = this
    }

    override fun onPause() {
        if (app.platform.activity === this) app.platform.activity = null
        super.onPause()
    }
}
