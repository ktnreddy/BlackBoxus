package io.github.ktnreddy.blackboxus.widgets

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.net.Uri
import android.view.View
import android.widget.RemoteViews
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.ui.DrawnLogo
import io.github.ktnreddy.blackboxus.ui.SiteLogos
import io.github.ktnreddy.blackboxus.ui.tintFor
import kotlinx.coroutines.runBlocking

/** Draws a widget off the main thread; what each shows is in [Widgets]. */
abstract class DrawnWidget(private val draw: (Context) -> Unit) : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val pending = goAsync()
        Thread {
            try {
                draw(context.applicationContext)
            } finally {
                pending.finish()
            }
        }.start()
    }
}

/**
 * The one-time codes widget: up to four accounts, by logo and name. A tap
 * asks for the fingerprint and shows the code in a sheet over the home
 * screen ([WidgetActivity]).
 */
class CodesWidget : DrawnWidget({ Widgets.draw(it, WidgetKind.Codes) })

/**
 * The favourites widget: up to five logins and cards, as logos. A tap asks
 * for the fingerprint and opens a sheet that copies their username,
 * password or card number.
 */
class FavouritesWidget : DrawnWidget({ Widgets.draw(it, WidgetKind.Favourites) })

/** One button: a tap makes a password in a sheet ([NewPasswordActivity]). */
class NewPasswordWidget : DrawnWidget({ Widgets.drawNewPassword(it) })

/**
 * What the widgets show. None ever holds a password, code, username or
 * card number: the home screen draws them, where nothing of ours can hide
 * it.
 */
object Widgets {
    private fun ids(context: Context, provider: Class<out DrawnWidget>): IntArray = runCatching {
        AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, provider))
    }.getOrNull() ?: IntArray(0)

    /** Whether it's on a home screen. */
    fun placed(context: Context, provider: Class<out DrawnWidget>): Boolean = ids(context, provider).isNotEmpty()

    private fun provider(kind: WidgetKind) = when (kind) {
        WidgetKind.Codes -> CodesWidget::class.java
        WidgetKind.Favourites -> FavouritesWidget::class.java
    }

    /** Draws every copy of a widget again. Not on the main thread. */
    fun draw(context: Context, kind: WidgetKind) {
        val ids = ids(context, provider(kind))
        if (ids.isEmpty()) return
        val status = runBlocking { runCatching { Api.status() }.getOrNull() }
        val account = activeId(status)
        val mine = WidgetStore.read(context, kind).takeIf { it.account == account }?.entries.orEmpty()
        val logos = runBlocking { mine.associate { e -> e.key to e.logo?.let { SiteLogos.load(it) } } }
        AppWidgetManager.getInstance(context).updateAppWidget(
            ids,
            when (kind) {
                WidgetKind.Codes -> codes(context, account != null, mine, logos)
                WidgetKind.Favourites -> favourites(context, account != null, mine, logos)
            },
        )
    }

    fun activeId(status: AppStatus?): String? = status?.accounts?.firstOrNull { it.active }?.id

    /** The one-time codes widget with [entries] on it. */
    fun codes(context: Context, signedIn: Boolean, entries: List<WidgetEntry>, logos: Map<String, DrawnLogo?>): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_codes)
        val rows = listOf(R.id.widget_row_1, R.id.widget_row_2)
        rows.forEachIndexed { r, row ->
            val pair = entries.drop(r * 2).take(2)
            views.removeAllViews(row)
            views.setViewVisibility(row, if (pair.isEmpty()) View.GONE else View.VISIBLE)
            pair.forEach { views.addView(row, cell(context, it, logos[it.key])) }
            // Keeps a single account as wide as the others.
            if (pair.size == 1 && entries.size > 1) {
                views.addView(row, RemoteViews(context.packageName, R.layout.widget_code_cell).apply { setViewVisibility(R.id.cell, View.INVISIBLE) })
            }
        }
        empty(context, views, signedIn, entries, R.string.widget_choose, WidgetSetupActivity::class.java)
        return views
    }

    /** The favourites widget with [entries] on it. */
    fun favourites(context: Context, signedIn: Boolean, entries: List<WidgetEntry>, logos: Map<String, DrawnLogo?>): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_favourites)
        views.removeAllViews(R.id.widget_row_1)
        views.setViewVisibility(R.id.widget_row_1, if (entries.isEmpty()) View.GONE else View.VISIBLE)
        for (entry in entries) {
            val cell = RemoteViews(context.packageName, R.layout.widget_favourite_cell)
            cell.setImageViewBitmap(R.id.cell_logo, badge(context, entry, logos[entry.key], 48))
            cell.setContentDescription(R.id.cell, context.getString(R.string.widget_open, entry.name))
            cell.setOnClickPendingIntent(R.id.cell, open(context, item(context, WidgetActivity.ITEM, entry)))
            views.addView(R.id.widget_row_1, cell)
        }
        empty(context, views, signedIn, entries, R.string.widget_choose_favourites, FavouritesSetupActivity::class.java)
        return views
    }

    fun drawNewPassword(context: Context) {
        val ids = ids(context, NewPasswordWidget::class.java)
        if (ids.isNotEmpty()) AppWidgetManager.getInstance(context).updateAppWidget(ids, newPassword(context))
    }

    /** The new password button. */
    fun newPassword(context: Context) = RemoteViews(context.packageName, R.layout.widget_new_password).apply {
        setOnClickPendingIntent(android.R.id.background, open(context, Intent(context, NewPasswordActivity::class.java)))
    }

    /** What a widget without any items says, and where it leads. */
    private fun empty(context: Context, views: RemoteViews, signedIn: Boolean, entries: List<WidgetEntry>, choose: Int, chooser: Class<*>) {
        views.setViewVisibility(R.id.widget_empty, if (entries.isEmpty()) View.VISIBLE else View.GONE)
        views.setTextViewText(R.id.widget_empty, context.getString(if (signedIn) choose else R.string.widget_signed_out))
        val setup = if (signedIn) {
            Intent(context, chooser)
        } else {
            Intent(context, io.github.ktnreddy.blackboxus.MainActivity::class.java)
        }
        views.setOnClickPendingIntent(R.id.widget_empty, open(context, setup))
    }

    private fun cell(context: Context, entry: WidgetEntry, logo: DrawnLogo?): RemoteViews =
        RemoteViews(context.packageName, R.layout.widget_code_cell).apply {
            setTextViewText(R.id.cell_name, entry.name)
            setImageViewBitmap(R.id.cell_logo, badge(context, entry, logo, 36))
            setContentDescription(R.id.cell, context.getString(R.string.widget_get, entry.name))
            setOnClickPendingIntent(R.id.cell, open(context, item(context, WidgetActivity.CODE, entry)))
        }

    /** Opens the sheet for [entry]: its key in the address, so each tap is its own. */
    private fun item(context: Context, action: String, entry: WidgetEntry) =
        Intent(context, WidgetActivity::class.java).setAction(action).setData(Uri.fromParts("widget", entry.key, null))

    private fun open(context: Context, intent: Intent): PendingIntent = PendingIntent.getActivity(
        context, 0, intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** The same badge as in the app (ui/Sheet.kt's LetterBadge), as a picture. */
    fun badge(context: Context, entry: WidgetEntry, logo: DrawnLogo?, dp: Int): Bitmap {
        val size = (dp * context.resources.displayMetrics.density).toInt().coerceIn(36, 216)
        val s = size.toFloat()
        val made = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(made)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val tile = RectF(0f, 0f, s, s)
        val radius = s / 3
        paint.color = when (logo?.light) {
            true -> logo.fill?.takeIf { logo.full }?.toArgb() ?: Color.WHITE
            else -> 0xFF2A2A2E.toInt()
        }
        canvas.drawRoundRect(tile, radius, radius, paint)
        if (logo != null) {
            canvas.clipPath(Path().apply { addRoundRect(tile, radius, radius, Path.Direction.CW) })
            val side = if (logo.full) s else s * 0.62f
            val at = (s - side) / 2
            canvas.drawBitmap(logo.image.asAndroidBitmap(), null, RectF(at, at, at + side, at + side), paint)
        } else if (entry.card) {
            context.getDrawable(R.drawable.widget_card)?.run {
                val edge = (s * 0.26f).toInt()
                setBounds(edge, edge, size - edge, size - edge)
                draw(canvas)
            }
        } else {
            val name = entry.name
            paint.color = tintFor(name).toArgb()
            paint.textAlign = Paint.Align.CENTER
            paint.textSize = s * 0.47f
            paint.typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            canvas.drawText(name.take(1).uppercase(), s / 2, s / 2 - (paint.ascent() + paint.descent()) / 2, paint)
        }
        return made
    }

    /** What [item] shows on a widget. A card's own name could give its number away. */
    fun entry(context: Context, vault: String, item: ItemSummary, key: String = WidgetStore.newKey()): WidgetEntry =
        if (item.type == "card") {
            WidgetEntry(key, vault, item.id, context.getString(R.string.widget_card), card = true)
        } else {
            WidgetEntry(key, vault, item.id, widgetName(item.title, usernameOf(item), item.site, context.getString(R.string.widget_login)), item.logo)
        }

    /** A login's second line is its username, or its website without one. */
    private fun usernameOf(item: ItemSummary): String {
        val site = item.site ?: return item.subtitle
        return if ('@' !in item.subtitle && site in item.subtitle) "" else item.subtitle
    }

    /** Whether [item] can be on the widget. */
    fun fits(kind: WidgetKind, item: ItemSummary) = item.trashed_ms == null && item.archived_ms == null && when (kind) {
        WidgetKind.Codes -> item.has_code
        WidgetKind.Favourites -> item.type == "login" || item.type == "card"
    }

    /** Puts [entries] of [account] on the widget. Not on the main thread. */
    fun save(context: Context, kind: WidgetKind, account: String, entries: List<WidgetEntry>) {
        WidgetStore.write(context, kind, WidgetEntries(account, numbered(entries.take(kind.most))))
        draw(context, kind)
    }

    /**
     * Brings the widgets in line with the vaults: signed out or in as
     * someone else, they're emptied; with the vaults open, items deleted
     * or left without a code are taken off and new names are taken
     * over. Not on the main thread.
     */
    fun reconcile(context: Context) = WidgetKind.entries.forEach { reconcile(context, it) }

    fun reconcile(context: Context, kind: WidgetKind) {
        val kept = WidgetStore.read(context, kind)
        if (kept.entries.isEmpty()) return
        val status = runBlocking { runCatching { Api.status() }.getOrNull() } ?: return
        val active = activeId(status)
        if (active != kept.account) {
            // While another account is being added none is in use; the
            // widget waits, unless this one is no longer on the phone.
            if (active != null || status.accounts.none { it.id == kept.account }) {
                WidgetStore.write(context, kind, WidgetEntries())
            }
            draw(context, kind)
            return
        }
        if (status.locked) return
        val vaults = runBlocking { runCatching { Api.localVaults().vaults }.getOrNull() } ?: return
        val items = HashMap<String, List<ItemSummary>>()
        for (id in kept.entries.map { it.vault }.toSet()) {
            if (vaults.none { it.id == id }) continue
            // Couldn't be read: nothing is taken off for that.
            items[id] = runBlocking { runCatching { Api.listItems(id) }.getOrNull() } ?: return
        }
        val now = numbered(
            kept.entries.mapNotNull { e ->
                items[e.vault]?.firstOrNull { it.id == e.item && fits(kind, it) }?.let { entry(context, e.vault, it, e.key) }
            },
        )
        if (now != kept.entries) {
            WidgetStore.write(context, kind, WidgetEntries(kept.account, now))
            draw(context, kind)
        }
    }
}
