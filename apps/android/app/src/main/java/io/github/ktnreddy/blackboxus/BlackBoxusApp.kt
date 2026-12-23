package io.github.ktnreddy.blackboxus

import android.app.Application
import io.crates.keyring.Keyring
import io.github.ktnreddy.blackboxus.core.AndroidPlatform
import io.github.ktnreddy.blackboxus.core.Away
import io.github.ktnreddy.blackboxus.core.Core
import io.github.ktnreddy.blackboxus.widgets.CodesWidget

/** Starts the shared Rust code once per process, before any screen. */
class BlackBoxusApp : Application() {
    lateinit var platform: AndroidPlatform
        private set

    /** Whether the Rust side started; the screens show an error if not. */
    var started = false
        private set

    override fun onCreate() {
        super.onCreate()
        platform = AndroidPlatform(this)
        // Loading the library first (Core's init), then giving the Keystore
        // store the context before anything is read.
        Core.load()
        Keyring.initializeNdkContext(this)
        // The data folder the earlier app used: dataDir, not filesDir.
        started = Core.start(dataDir.path, platform)
        Core.started = started
        if (started) {
            registerActivityLifecycleCallbacks(
                Away(this).apply { beforeLeaving = { CodesWidget.reconcile(this@BlackBoxusApp) } },
            )
        }
    }
}
