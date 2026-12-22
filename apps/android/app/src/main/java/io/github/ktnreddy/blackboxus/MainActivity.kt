package io.github.ktnreddy.blackboxus

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.ui.BlackBoxusUi
import io.github.ktnreddy.blackboxus.ui.QuickActions
import kotlinx.coroutines.launch

/** The app's one activity; the screens are Compose. */
class MainActivity : FragmentActivity() {
    private val app get() = application as BlackBoxusApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        hideOverlays()
        // Keeps vault contents out of screenshots and the recent-apps view
        // until the setting says otherwise (read once the app is ready).
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        if (app.started) {
            lifecycleScope.launch {
                runCatching { Api.settings() }.onSuccess { applyScreenshots(this@MainActivity, it.allow_screenshots) }
            }
        }
        enableEdgeToEdge()
        if (savedInstanceState == null) QuickActions.take(intent)
        setContent { BlackBoxusUi(app) }
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        QuickActions.take(intent)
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
        // Set first, so a fingerprint prompt asked for as the app comes
        // back finds it.
        app.platform.activity = this
        super.onResume()
    }

    companion object {
        /**
         * Allows or blocks screenshots, screen recording and the recent-apps
         * preview of the app (Settings › Allow screenshots). The fill and
         * save sheets over other apps always block them.
         */
        fun applyScreenshots(context: android.content.Context, allowed: Boolean) {
            val window = (context as? android.app.Activity)?.window ?: return
            if (allowed) {
                window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            } else {
                window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
            }
        }
    }

    override fun onPause() {
        if (app.platform.activity === this) app.platform.activity = null
        super.onPause()
    }
}
