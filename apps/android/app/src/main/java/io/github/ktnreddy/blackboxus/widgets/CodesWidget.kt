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

/**
 * The one-time codes widget: up to four accounts, by logo and name. A tap
 * asks for the fingerprint and shows the code in a sheet over the home
 * screen ([WidgetActivity]). The widget itself never holds a code: the
 * home screen draws it, where nothing of ours can hide it.
 */
class CodesWidget : AppWidgetProvider() {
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

    companion object {
        private fun ids(context: Context): IntArray = runCatching {
            AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, CodesWidget::class.java))
        }.getOrNull() ?: IntArray(0)

        /** Whether it's on a home screen. */
        fun placed(context: Context): Boolean = ids(context).isNotEmpty()

        /** Draws every copy of the widget again. Not on the main thread. */
        fun draw(context: Context) {
            val ids = ids(context)
            if (ids.isEmpty()) return
            val status = runBlocking { runCatching { Api.status() }.getOrNull() }
            val account = activeId(status)
            val mine = WidgetStore.read(context).takeIf { it.account == account }?.entries.orEmpty()
            val logos = runBlocking { mine.associate { e -> e.key to e.logo?.let { SiteLogos.load(it) } } }
            AppWidgetManager.getInstance(context).updateAppWidget(ids, views(context, account != null, mine, logos))
        }

        fun activeId(status: AppStatus?): String? = status?.accounts?.firstOrNull { it.active }?.id

        /** The widget with [entries] on it. */
        fun views(context: Context, signedIn: Boolean, entries: List<WidgetEntry>, logos: Map<String, DrawnLogo?>): RemoteViews {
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
            views.setViewVisibility(R.id.widget_empty, if (entries.isEmpty()) View.VISIBLE else View.GONE)
            views.setTextViewText(R.id.widget_empty, context.getString(if (signedIn) R.string.widget_choose else R.string.widget_signed_out))
            val setup = if (signedIn) {
                Intent(context, WidgetSetupActivity::class.java)
            } else {
                Intent(context, io.github.ktnreddy.blackboxus.MainActivity::class.java)
            }
            views.setOnClickPendingIntent(R.id.widget_empty, open(context, setup))
            return views
        }

        private fun cell(context: Context, entry: WidgetEntry, logo: DrawnLogo?): RemoteViews =
            RemoteViews(context.packageName, R.layout.widget_code_cell).apply {
                setTextViewText(R.id.cell_name, entry.name)
                setImageViewBitmap(R.id.cell_logo, badge(context, entry.name, logo))
                setContentDescription(R.id.cell, context.getString(R.string.widget_get, entry.name))
                val intent = Intent(context, WidgetActivity::class.java).setAction(WidgetActivity.CODE)
                    // In the address, so each entry's tap is its own.
                    .setData(Uri.fromParts("widget", entry.key, null))
                setOnClickPendingIntent(R.id.cell, open(context, intent))
            }

        private fun open(context: Context, intent: Intent): PendingIntent = PendingIntent.getActivity(
            context, 0, intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** The same badge as in the app (ui/Sheet.kt's LetterBadge), as a picture. */
        fun badge(context: Context, name: String, logo: DrawnLogo?): Bitmap {
            val size = (36 * context.resources.displayMetrics.density).toInt().coerceIn(36, 160)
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
            } else {
                paint.color = tintFor(name).toArgb()
                paint.textAlign = Paint.Align.CENTER
                paint.textSize = s * 0.47f
                paint.typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
                canvas.drawText(name.take(1).uppercase(), s / 2, s / 2 - (paint.ascent() + paint.descent()) / 2, paint)
            }
            return made
        }

        /** What [item] shows on the widget. */
        fun entry(context: Context, vault: String, item: ItemSummary, key: String = WidgetStore.newKey()) = WidgetEntry(
            key, vault, item.id, widgetName(item.title, usernameOf(item), item.site, context.getString(R.string.widget_login)), item.logo,
        )

        /** A login's second line is its username, or its website without one. */
        private fun usernameOf(item: ItemSummary): String {
            val site = item.site ?: return item.subtitle
            return if ('@' !in item.subtitle && site in item.subtitle) "" else item.subtitle
        }

        /** Whether [item] can be on the widget. */
        fun fits(item: ItemSummary) = item.has_code && item.trashed_ms == null && item.archived_ms == null

        /** Puts [entries] of [account] on the widget. Not on the main thread. */
        fun save(context: Context, account: String, entries: List<WidgetEntry>) {
            WidgetStore.write(context, WidgetEntries(account, numbered(entries.take(WidgetStore.MOST))))
            draw(context)
        }

        /**
         * Brings the widget in line with the vaults: signed out or in as
         * someone else, it's emptied; with the vaults open, logins deleted
         * or left without a code are taken off and new names are taken
         * over. Not on the main thread.
         */
        fun reconcile(context: Context) {
            val kept = WidgetStore.read(context)
            if (kept.entries.isEmpty()) return
            val status = runBlocking { runCatching { Api.status() }.getOrNull() } ?: return
            val active = activeId(status)
            if (active != kept.account) {
                // While another account is being added none is in use; the
                // widget waits, unless this one is no longer on the phone.
                if (active != null || status.accounts.none { it.id == kept.account }) {
                    WidgetStore.write(context, WidgetEntries())
                }
                draw(context)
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
                    items[e.vault]?.firstOrNull { it.id == e.item && fits(it) }?.let { entry(context, e.vault, it, e.key) }
                },
            )
            if (now != kept.entries) {
                WidgetStore.write(context, WidgetEntries(kept.account, now))
                draw(context)
            }
        }
    }
}
