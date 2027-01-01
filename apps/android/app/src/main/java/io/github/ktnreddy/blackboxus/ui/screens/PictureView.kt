package io.github.ktnreddy.blackboxus.ui.screens

import android.graphics.ImageDecoder
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import io.github.ktnreddy.blackboxus.core.Picture
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.IconButton
import io.github.ktnreddy.blackboxus.ui.Type
import java.nio.ByteBuffer

/** A picture ready to draw. */
class ShownPicture(val name: String, val image: ImageBitmap)

/** The longest side drawn: sharp when zoomed, without filling the memory. */
private const val MAX_SIDE = 3000

/** Whether a file's name is one of a picture Android can show. */
internal fun isPicture(name: String) =
    name.substringAfterLast('.', "").lowercase() in setOf("png", "jpg", "jpeg", "gif", "webp", "heic", "heif")

/** Null for one Android can't draw. Turned the way it was taken. */
internal fun decodePicture(picture: Picture): ShownPicture? = runCatching {
    val bytes = Base64.decode(picture.data, Base64.DEFAULT)
    val image = ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, info, _ ->
        val side = maxOf(info.size.width, info.size.height)
        if (side > MAX_SIDE) {
            val by = MAX_SIDE.toFloat() / side
            decoder.setTargetSize(maxOf(1, (info.size.width * by).toInt()), maxOf(1, (info.size.height * by).toInt()))
        }
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        decoder.memorySizePolicy = ImageDecoder.MEMORY_POLICY_LOW_RAM
    }
    ShownPicture(picture.name, image.asImageBitmap())
}.getOrNull()

/** An attached picture over the whole screen: pinch or double tap to zoom. */
@Composable
internal fun PictureView(picture: ShownPicture, onClose: () -> Unit) = Dialog(
    onClose,
    // No screenshots of it either.
    DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, securePolicy = SecureFlagPolicy.SecureOn),
) { PictureScreen(picture, onClose) }

@Composable
internal fun PictureScreen(picture: ShownPicture, onClose: () -> Unit) {
    var scale by remember { mutableFloatStateOf(1f) }
    var at by remember { mutableStateOf(Offset.Zero) }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        Image(
            picture.image, picture.name,
            Modifier.fillMaxSize().clipToBounds()
                .pointerInput(Unit) {
                    detectTransformGestures { _, pan, zoom, _ ->
                        scale = (scale * zoom).coerceIn(1f, 8f)
                        // Never dragged out of sight.
                        val (x, y) = size.width * (scale - 1) / 2 to size.height * (scale - 1) / 2
                        at = Offset((at.x + pan.x).coerceIn(-x, x), (at.y + pan.y).coerceIn(-y, y))
                    }
                }
                .pointerInput(Unit) {
                    detectTapGestures(onDoubleTap = {
                        scale = if (scale > 1f) 1f else 2.5f
                        at = Offset.Zero
                    })
                }
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                    translationX = at.x
                    translationY = at.y
                },
        )
        Row(
            Modifier.fillMaxWidth().background(Color(0x99000000)).statusBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(AppIcon.X, "Close", onClose)
            Text(picture.name, style = Type.body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = 12.dp))
        }
    }
}
