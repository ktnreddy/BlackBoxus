package io.github.ktnreddy.blackboxus.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Type
import kotlinx.coroutines.launch
import java.util.concurrent.Executors

/** Reads QR codes from camera frames, on the phone, with ZXing. */
internal class QrReader(private val onText: (String) -> Unit) : ImageAnalysis.Analyzer {
    private val reader = MultiFormatReader().apply {
        setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true))
    }
    @Volatile private var done = false

    override fun analyze(image: ImageProxy) {
        // This runs on a camera thread, where anything thrown would close
        // the app: an odd frame from one phone's camera is skipped instead.
        image.use {
            if (done) return
            val text = try {
                read(it)
            } catch (e: Exception) {
                null
            } finally {
                reader.reset()
            }
            if (!text.isNullOrBlank()) {
                done = true
                onText(text)
            }
        }
    }

    private fun read(image: ImageProxy): String? {
        // The first plane is the brightness of each pixel, all ZXing needs.
        val plane = image.planes.firstOrNull() ?: return null
        val buffer = plane.buffer
        val stride = plane.rowStride
        val (width, height) = image.width to image.height
        // Some cameras leave the last row short of the full stride.
        if (stride < width || buffer.remaining() < stride * (height - 1) + width) return null
        val bytes = ByteArray(buffer.remaining()).also(buffer::get)
        return try {
            val rows = bytes.size / stride
            val source = PlanarYUVLuminanceSource(bytes, stride, maxOf(rows, height), 0, 0, width, height, false)
            reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
        } catch (e: com.google.zxing.ReaderException) {
            null
        } finally {
            bytes.fill(0)
        }
    }
}

/**
 * `ScanOverlay.svelte`: the camera, full screen, until a QR code is read.
 * Asks for the camera the first time; nothing it sees is kept.
 */
@Composable
fun ScanOverlay(
    onScanned: (String) -> Unit,
    onClose: (String?) -> Unit,
    /** Said when the camera isn't allowed. */
    denied: String = "BlackBoxus needs the camera to scan. You can type the setup key instead.",
) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val scanned by rememberUpdatedState(onScanned)
    var allowed by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        scope.launch { runCatching { Api.systemScreenClosed() } }
        if (granted) allowed = true else onClose(denied)
    }
    LaunchedEffect(Unit) {
        if (!allowed) {
            runCatching { Api.systemScreenOpened() }
            ask.launch(Manifest.permission.CAMERA)
        }
    }
    BackHandler { onClose(null) }

    Box(Modifier.fillMaxSize().background(Color.Black)) {
        if (allowed) {
            val executor = remember { Executors.newSingleThreadExecutor() }
            val view = remember { PreviewView(context) }
            DisposableEffect(Unit) {
                // Closed before the camera was ready (a quick Cancel): it
                // must not switch on afterwards.
                var closed = false
                val future = ProcessCameraProvider.getInstance(context)
                future.addListener({
                    if (closed) return@addListener
                    runCatching {
                        val provider = future.get()
                        val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                        val analysis = ImageAnalysis.Builder()
                            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                            // About 720p: plenty for a QR code, light on slow phones.
                            .setResolutionSelector(
                                androidx.camera.core.resolutionselector.ResolutionSelector.Builder()
                                    .setResolutionStrategy(
                                        androidx.camera.core.resolutionselector.ResolutionStrategy(
                                            android.util.Size(1280, 720),
                                            androidx.camera.core.resolutionselector.ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER,
                                        ),
                                    )
                                    .build(),
                            )
                            .build()
                            .also { a ->
                                a.setAnalyzer(executor, QrReader { text -> ContextCompat.getMainExecutor(context).execute { scanned(text) } })
                            }
                        provider.unbindAll()
                        provider.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                    }.onFailure { onClose("The camera couldn't start. You can type the setup key instead.") }
                }, ContextCompat.getMainExecutor(context))
                onDispose {
                    closed = true
                    // Only if it's ready: waiting here would freeze the screen.
                    if (future.isDone) runCatching { future.get().unbindAll() }
                    executor.shutdown()
                }
            }
            AndroidView({ view }, Modifier.fillMaxSize())
        }
        Column(
            Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                "Point the camera at the QR code the site shows",
                style = Type.body.copy(fontWeight = FontWeight.Medium, color = Color.White),
                modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(Color(0x99000000)).padding(horizontal = 16.dp, vertical = 10.dp),
            )
            Box(Modifier.size(240.dp).border(3.dp, Palette.accent, RoundedCornerShape(24.dp)))
            Row(
                Modifier.heightIn(min = 52.dp).clip(CircleShape).background(Color(0xCC151517))
                    .clickable(role = Role.Button) { onClose(null) }.padding(horizontal = 24.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                AppIconView(AppIcon.X, size = 20.dp, tint = Color.White)
                Text("Cancel", style = Type.rowMain.copy(color = Color.White))
            }
        }
    }
}
