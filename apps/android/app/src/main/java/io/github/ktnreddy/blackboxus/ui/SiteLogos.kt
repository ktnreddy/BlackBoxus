package io.github.ktnreddy.blackboxus.ui

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import io.github.ktnreddy.blackboxus.core.Api
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * A site logo ready to show: the picture, whether its tile is white, and
 * whether it fills the whole tile (a logo that is itself a square, like
 * Netflix's, rather than a small square inside a white one).
 */
class DrawnLogo(val image: ImageBitmap, val light: Boolean, val full: Boolean = false, val fill: Color? = null)

/**
 * The site logos shown next to items. They ship inside the app and the
 * core draws them; nothing is fetched from the internet. Each is asked
 * for once.
 */
object SiteLogos {
    // Big enough for the item page's 60 dp tile on a dense screen.
    private const val SIZE = 160
    private val drawn = HashMap<String, DrawnLogo?>()
    private val lock = Mutex()

    fun cached(name: String?): DrawnLogo? = name?.let { synchronized(drawn) { drawn[it] } }

    suspend fun load(name: String): DrawnLogo? = lock.withLock {
        synchronized(drawn) { if (drawn.containsKey(name)) return@withLock drawn[name] }
        val made = runCatching {
            Api.siteLogos(listOf(name), SIZE)[name]?.let { logo ->
                val bytes = Base64.decode(logo.png, Base64.DEFAULT)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.let {
                    DrawnLogo(it.asImageBitmap(), logo.tile != "dark", logo.tile == "full", logo.fill?.let(::hexColor))
                }
            }
        }
        // "No logo for this site" is kept; a failure isn't, so the next
        // showing tries again instead of keeping the letter until a restart.
        if (made.isSuccess) synchronized(drawn) { drawn[name] = made.getOrNull() }
        made.getOrNull()
    }
}

/** The logo for [name], once it's ready; null for none. */
@Composable
fun rememberSiteLogo(name: String?): State<DrawnLogo?> =
    produceState(SiteLogos.cached(name), name) {
        value = name?.let { SiteLogos.load(it) }
    }

/** "#rrggbb" as a colour; null if it isn't one. */
private fun hexColor(hex: String): Color? =
    hex.removePrefix("#").takeIf { it.length == 6 }?.toLongOrNull(16)?.let { Color(0xFF000000 or it) }
