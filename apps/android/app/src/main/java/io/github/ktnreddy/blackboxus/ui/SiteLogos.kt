package io.github.ktnreddy.blackboxus.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp
import io.github.ktnreddy.blackboxus.core.Api
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A site logo ready to draw: the outline, the tile and the logo's colour. */
class DrawnLogo(val vector: ImageVector, val tile: Color?, val ink: Color)

/**
 * The site logos shown next to items. They ship inside the app (the core
 * has them); nothing is fetched from the internet. Each is asked for once.
 */
object SiteLogos {
    private val drawn = HashMap<String, DrawnLogo?>()
    private val lock = Mutex()

    fun cached(name: String?): DrawnLogo? = name?.let { synchronized(drawn) { drawn[it] } }

    suspend fun load(name: String): DrawnLogo? = lock.withLock {
        synchronized(drawn) { if (drawn.containsKey(name)) return@withLock drawn[name] }
        val logo = runCatching { Api.siteLogos(listOf(name))[name] }.getOrNull()
        val made = logo?.let {
            DrawnLogo(
                ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
                    .addPath(PathParser().parsePathString(it.path).toNodes(), fill = SolidColor(Color.Black))
                    .build(),
                it.tile?.let(::colour),
                colour(it.ink),
            )
        }
        synchronized(drawn) { drawn[name] = made }
        made
    }

    private fun colour(hex: String) = Color(android.graphics.Color.parseColor(hex))
}

/** The logo for [name], drawn once it's ready; null for none. */
@Composable
fun rememberSiteLogo(name: String?): State<DrawnLogo?> =
    produceState(SiteLogos.cached(name), name) {
        value = name?.let { SiteLogos.load(it) }
    }
