package io.github.ktnreddy.blackboxus.ui

import android.graphics.Rect
import androidx.camera.core.ImageInfo
import androidx.camera.core.ImageProxy
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import io.github.ktnreddy.blackboxus.ui.screens.QrReader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer

/** The scanner's frame reader: reads codes, and never throws on odd frames. */
class QrReaderTest {
  private class Frame(w: Int, h: Int, stride: Int, bytes: ByteArray) : ImageProxy {
    var closed = false
    override fun close() { closed = true }
    override val cropRect: Rect = Rect()
    override fun setCropRect(rect: Rect?) {}
    override val format = 35
    override val height = h
    override val width = w
    private val plane = object : ImageProxy.PlaneProxy {
      override val rowStride = stride
      override val pixelStride = 1
      override val buffer: ByteBuffer = ByteBuffer.wrap(bytes)
    }
    override fun getPlanes(): Array<ImageProxy.PlaneProxy> = arrayOf(plane)
    override fun getImageInfo(): ImageInfo = throw UnsupportedOperationException()
    override fun getImage(): android.media.Image? = null
  }

  /** A QR code of [text], as a camera's brightness plane with [pad] spare bytes a row. */
  private fun frame(text: String, pad: Int = 0, shortLastRow: Boolean = false): Frame {
    val size = 400
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size)
    val stride = size + pad
    val length = if (shortLastRow) stride * (size - 1) + size else stride * size
    val bytes = ByteArray(length) { i ->
      val (x, y) = i % stride to i / stride
      if (x < size && matrix.get(x, y)) 0 else 0xFF.toByte()
    }
    return Frame(size, size, stride, bytes)
  }

  private fun read(f: Frame): String? {
    var got: String? = null
    QrReader { got = it }.analyze(f)
    assertTrue("frames are always closed", f.closed)
    return got
  }

  @Test
  fun aCodeIsRead() {
    val link = "otpauth://totp/GitHub:maya?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"
    assertEquals(link, read(frame(link)))
    assertEquals(link, read(frame(link, pad = 64)))
    assertEquals(link, read(frame(link, pad = 64, shortLastRow = true)))
  }

  @Test
  fun oddFramesAreSkippedNotThrown() {
    assertEquals(null, read(Frame(400, 400, 400, ByteArray(10))))
    assertEquals(null, read(Frame(400, 400, 300, ByteArray(400 * 400))))
    assertEquals(null, read(Frame(400, 400, 400, ByteArray(400 * 400) { (it * 31).toByte() })))
    assertEquals(null, read(Frame(0, 0, 0, ByteArray(0))))
  }
}
