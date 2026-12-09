package io.crates.keyring

import android.content.Context

/**
 * Gives the Keystore store in the Rust library (android-native-keyring-store)
 * the app's context. Its name and package are fixed by that library's
 * exported function; call [initializeNdkContext] before [Core.start].
 */
class Keyring {
    companion object {
        external fun initializeNdkContext(context: Context)
    }
}
