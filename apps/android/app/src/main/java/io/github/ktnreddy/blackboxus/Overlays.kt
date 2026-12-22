package io.github.ktnreddy.blackboxus

import android.app.Activity
import android.os.Build

/**
 * Hides other apps' windows while this one shows, so none can cover it to
 * trick a tap or ask for the master password in its place (Android 12 and
 * later; the system's own windows stay).
 */
fun Activity.hideOverlays() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) window.setHideOverlayWindows(true)
}
