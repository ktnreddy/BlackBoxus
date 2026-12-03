package io.github.ktnreddy.blackboxus.ui

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import io.github.ktnreddy.blackboxus.core.Api
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A site logo ready to show: the picture, and whether its tile is white. */
class DrawnLogo(val image: ImageBitmap, val light: Boolean)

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
                    DrawnLogo(it.asImageBitmap(), logo.tile != "dark")
                }
            }
        }.getOrNull()
        synchronized(drawn) { drawn[name] = made }
        made
    }
}

/** The logo for [name], once it's ready; null for none. */
@Composable
fun rememberSiteLogo(name: String?): State<DrawnLogo?> =
    produceState(SiteLogos.cached(name), name) {
        value = name?.let { SiteLogos.load(it) }
    }
