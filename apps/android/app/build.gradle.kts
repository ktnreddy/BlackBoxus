import java.util.Properties
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// The release signing key, described in keystore.properties next to
// settings.gradle.kts (never committed; see docs/android.md). It must be
// the key earlier versions were signed with, so the app updates in place.
// Without it, release builds come out unsigned.
val keystoreProperties = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

/** The workspace's version, so the app and the Rust code agree. */
val workspaceVersion: String = rootProject.file("../../Cargo.toml").readLines()
    .first { it.startsWith("version = ") }
    .substringAfter('"').substringBefore('"')

android {
    namespace = "io.github.ktnreddy.blackboxus"
    // API 37.2: the Compose libraries need its additions to compile against.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    ndkVersion = "29.0.14206865"

    defaultConfig {
        // The same as the earlier app's, so this one installs over it and
        // keeps its data.
        applicationId = "io.github.ktnreddy.blackboxus"
        // Android 9: the oldest that can clear the clipboard.
        minSdk = 28
        targetSdk = 37
        val (major, minor, patch) = workspaceVersion.split('.').map { it.toInt() }
        versionCode = major * 1_000_000 + minor * 1_000 + patch
        versionName = workspaceVersion
        // Only the chips the Rust library is built for (targets, below);
        // other phones are told the app doesn't fit, rather than crashing.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }

    signingConfigs {
        if (keystoreProperties.containsKey("storeFile")) {
            create("release") {
                storeFile = file(keystoreProperties.getProperty("storeFile"))
                storePassword = keystoreProperties.getProperty("password")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("password")
            }
        }
    }

    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
        }
        getByName("release") {
            manifestPlaceholders["usesCleartextTraffic"] = "false"
            signingConfigs.findByName("release")?.let { signingConfig = it }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    testOptions {
        // Robolectric renders the screens on this computer (ScreensTest).
        unitTests.isIncludeAndroidResources = true
        unitTests.all {
            // The bridge built for this computer, for the JNI tests.
            it.dependsOn("buildRustHost")
            // ScreensTest writes its pictures, rather than comparing them.
            it.systemProperty("roborazzi.test.record", "true")
            // A machine that can't download Robolectric's Android jars while
            // testing sets robolectricJars to a folder holding them.
            providers.gradleProperty("robolectricJars").orNull?.let { dir ->
                it.systemProperty("robolectric.offline", "true")
                it.systemProperty("robolectric.dependency.dir", dir)
            }
            it.systemProperty(
                "java.library.path",
                layout.buildDirectory.dir("rustHost").get().asFile.path,
            )
        }
    }
}

// ── The Rust bridge ─────────────────────────────────────────────────────

/** Builds the Rust bridge (apps/android/bridge) with cargo and the NDK. */
abstract class CargoBuild : DefaultTask() {
    /** Rust targets by Android ABI, with the NDK compiler for each. Empty:
     *  this computer, for the JNI tests. */
    @get:Input abstract val targets: MapProperty<String, String>
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val crates: DirectoryProperty
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val bridge: DirectoryProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE)
    abstract val lockfile: RegularFileProperty
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:Internal abstract val cargoTarget: DirectoryProperty
    /** The libraries, one folder per ABI (or the library alone). */
    @get:OutputDirectory abstract val outputDir: DirectoryProperty
    @get:Inject abstract val exec: ExecOperations
    @get:Inject abstract val files: FileSystemOperations

    @TaskAction
    fun build() {
        val out = outputDir.get().asFile
        val targetDir = cargoTarget.get().asFile
        if (targets.get().isEmpty()) {
            cargo(emptyMap(), emptyList())
            files.copy {
                from(File(targetDir, "mobile/libblackboxus.so"))
                into(out)
            }
            return
        }
        val bin = ndk.get().asFile.resolve("toolchains/llvm/prebuilt/linux-x86_64/bin")
        for ((abi, spec) in targets.get()) {
            val (target, clang) = spec.split(' ')
            val name = target.replace('-', '_')
            cargo(
                mapOf(
                    "CC_$name" to "$bin/$clang-clang",
                    "AR_$name" to "$bin/llvm-ar",
                    "CARGO_TARGET_${name.uppercase()}_LINKER" to "$bin/$clang-clang",
                ),
                listOf("--target", target),
            )
            files.copy {
                from(File(targetDir, "$target/mobile/libblackboxus.so"))
                into(File(out, abi))
            }
        }
    }

    private fun cargo(env: Map<String, String>, extra: List<String>) {
        exec.exec {
            workingDir = workspace.get().asFile
            environment(env)
            commandLine(
                listOf(
                    "cargo", "build", "--locked", "--profile", "mobile", "-p", "blackboxus-android",
                    "--target-dir", cargoTarget.get().asFile.path,
                ) + extra,
            )
        }
    }
}

val workspaceDir = rootProject.layout.projectDirectory.dir("../..")

fun CargoBuild.common() {
    workspace.set(workspaceDir)
    crates.set(workspaceDir.dir("crates"))
    bridge.set(workspaceDir.dir("apps/android/bridge"))
    lockfile.set(workspaceDir.file("Cargo.lock"))
    cargoTarget.set(layout.buildDirectory.dir("rust"))
}

val buildRust = tasks.register<CargoBuild>("buildRust") {
    description = "Builds the Rust bridge for every ABI with the NDK."
    common()
    ndk.set(androidComponents.sdkComponents.ndkDirectory)
    targets.set(
        mapOf(
            "arm64-v8a" to "aarch64-linux-android aarch64-linux-android28",
            "armeabi-v7a" to "armv7-linux-androideabi armv7a-linux-androideabi28",
            "x86_64" to "x86_64-linux-android x86_64-linux-android28",
        ),
    )
    outputDir.set(layout.buildDirectory.dir("jniLibs"))
}

tasks.register<CargoBuild>("buildRustHost") {
    description = "Builds the Rust bridge for this computer, for the JNI tests."
    common()
    targets.set(emptyMap())
    outputDir.set(layout.buildDirectory.dir("rustHost"))
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRust, CargoBuild::outputDir)
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.autofill)
    implementation(libs.androidx.credentials)
    // Moving passwords and passkeys to and from other apps on the phone
    // (Credential Exchange), through the system.
    implementation(libs.androidx.credentials.providerevents)
    implementation(libs.androidx.credentials.providerevents.play)
    // Scanning a one-time code's QR code: CameraX shows the camera, ZXing
    // reads the code on the phone. No Google Play services.
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.view)
    implementation(libs.zxing.core)
    // Security keys over NFC and USB, for two-step login. Any maker's.
    implementation(libs.yubikit.android)
    implementation(libs.yubikit.fido)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui.tooling.preview)
    debugImplementation(libs.compose.ui.tooling)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test.junit4)
    debugImplementation(libs.compose.ui.test.manifest)
}
