# The Rust side calls these by name through JNI (apps/android/bridge).
-keep class io.github.ktnreddy.blackboxus.core.Core { native <methods>; }
-keep interface io.github.ktnreddy.blackboxus.core.Platform { *; }
-keep class * implements io.github.ktnreddy.blackboxus.core.Platform { *; }
-keep class io.crates.keyring.Keyring$Companion { native <methods>; }
-keep class io.crates.keyring.Keyring { *; }
