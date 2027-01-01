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
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import io.github.ktnreddy.blackboxus.MainActivity
import io.github.ktnreddy.blackboxus.R
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.AppStatus
import io.github.ktnreddy.blackboxus.core.ItemSummary
import io.github.ktnreddy.blackboxus.ui.DrawnLogo
import io.github.ktnreddy.blackboxus.ui.QuickActions
import io.github.ktnreddy.blackboxus.ui.SiteLogos
import io.github.ktnreddy.blackboxus.ui.tintFor
import kotlinx.coroutines.runBlocking

/** Draws a widget off the main thread; what each shows is in [Widgets]. */
abstract class DrawnWidget(private val draw: (Context) -> Unit) : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = later(context)

    /** Resized: Android 12 and later pick the layout themselves. */
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        if (Build.VERSION.SDK_INT < 31) later(context)
    }

    private fun later(context: Context) {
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
 * Quick picks: up to eight chosen logins, one-time codes and cards. It
 * grows from a single logo to a small way into the vault, with search and
 * a new login. A tap asks for the fingerprint, then opens a sheet over the
 * home screen that copies ([WidgetActivity]).
 */
class PicksWidget : DrawnWidget({ Widgets.draw(it, WidgetKind.Picks) })

/** My details: copies one detail at a time, for filling in forms. */
class DetailsWidget : DrawnWidget({ Widgets.draw(it, WidgetKind.Details) })

/** One button: a tap makes a password in a sheet ([NewPasswordActivity]). */
class NewPasswordWidget : DrawnWidget({ Widgets.drawNewPassword(it) })

/** A layout and the smallest space it fits in, in dp. */
data class Shape(val wide: Int, val tall: Int)

/**
 * The largest of [shapes] that fits, as Android 12 and later choose; the
 * smallest if none does.
 */
fun shapeFor(shapes: Collection<Shape>, wide: Int, tall: Int): Shape =
    shapes.filter { it.wide <= wide && it.tall <= tall }.maxByOrNull { it.wide * it.tall } ?: shapes.minBy { it.wide * it.tall }

/**
 * What the widgets show. None ever holds a password, code, username, card
 * number or the like: the home screen draws them, where nothing of ours
 * can hide it.
 */
object Widgets {
    private fun ids(context: Context, provider: Class<out DrawnWidget>): IntArray = runCatching {
        AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, provider))
    }.getOrNull() ?: IntArray(0)

    /** Whether it's on a home screen. */
    fun placed(context: Context, provider: Class<out DrawnWidget>): Boolean = ids(context, provider).isNotEmpty()

    /** Draws every copy of a widget again. Not on the main thread. */
    fun draw(context: Context, kind: WidgetKind) {
        val ids = ids(context, if (kind == WidgetKind.Picks) PicksWidget::class.java else DetailsWidget::class.java)
        if (ids.isEmpty()) return
        val account = activeId(runBlocking { runCatching { Api.status() }.getOrNull() })
        val mine = WidgetStore.read(context, kind).takeIf { it.account == account }?.entries.orEmpty()
        val shapes = if (kind == WidgetKind.Picks) {
            val logos = runBlocking { mine.associate { e -> e.key to e.logo?.let { SiteLogos.load(it) } } }
            picks(context, account != null, mine, logos)
        } else {
            details(context, account != null, mine)
        }
        val manager = AppWidgetManager.getInstance(context)
        if (Build.VERSION.SDK_INT >= 31) {
            manager.updateAppWidget(ids, RemoteViews(shapes.mapKeys { (s, _) -> SizeF(s.wide.toFloat(), s.tall.toFloat()) }))
        } else {
            for (id in ids) {
                val options = manager.getAppWidgetOptions(id)
                // Upright, a widget is its least width and its most height.
                val shape = shapeFor(
                    shapes.keys, options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250),
                    options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 150),
                )
                manager.updateAppWidget(id, shapes.getValue(shape))
            }
        }
    }

    fun activeId(status: AppStatus?): String? = status?.accounts?.firstOrNull { it.active }?.id

    /** Quick picks in every size. */
    fun picks(context: Context, signedIn: Boolean, entries: List<WidgetEntry>, logos: Map<String, DrawnLogo?>): Map<Shape, RemoteViews> {
        // One picture each, shared by all the sizes.
        val pictures = entries.associate { it.key to badge(context, it, logos[it.key], 48) }
        fun cell(layout: Int, entry: WidgetEntry) = RemoteViews(context.packageName, layout).apply {
            setImageViewBitmap(R.id.cell_logo, pictures.getValue(entry.key))
            setContentDescription(R.id.cell, context.getString(if (entry.code) R.string.widget_get else R.string.widget_open, entry.name))
            setOnClickPendingIntent(R.id.cell, open(context, item(context, WidgetActivity.PICK, entry)))
        }
        fun frame(layout: Int) = RemoteViews(context.packageName, layout).also {
            empty(context, it, signedIn, entries, R.string.widget_choose_picks, PicksSetupActivity::class.java)
        }
        fun strip(most: Int) = frame(R.layout.widget_strip).apply {
            row(R.id.widget_row_1, entries.take(most).map { cell(R.layout.widget_strip_cell, it) })
        }
        fun named(entry: WidgetEntry) = cell(R.layout.widget_named_cell, entry).apply { setTextViewText(R.id.cell_name, entry.name) }
        fun vault(rows: Int, buttons: Boolean) = frame(R.layout.widget_picks).apply {
            for (r in 0..1) {
                val four = if (r < rows) entries.drop(r * 4).take(4) else emptyList()
                // Blank ones keep a short row in line with a full one.
                val blanks = if (four.isEmpty() || (r == 0 && entries.size < 4)) 0 else 4 - four.size
                row(
                    if (r == 0) R.id.widget_row_1 else R.id.widget_row_2,
                    four.map(::named) + List(blanks) {
                        RemoteViews(context.packageName, R.layout.widget_named_cell).apply { setViewVisibility(R.id.cell, View.INVISIBLE) }
                    },
                )
            }
            setViewVisibility(R.id.widget_actions, if (buttons && signedIn) View.VISIBLE else View.GONE)
            setViewVisibility(R.id.widget_search, if (signedIn) View.VISIBLE else View.GONE)
            setOnClickPendingIntent(R.id.widget_search, open(context, app(context, QuickActions.SEARCH)))
            setOnClickPendingIntent(R.id.widget_add, open(context, app(context, QuickActions.ADD)))
            setOnClickPendingIntent(R.id.widget_make, open(context, Intent(context, NewPasswordActivity::class.java)))
        }
        val grid = frame(R.layout.widget_grid).apply {
            for (r in 0..1) {
                row(if (r == 0) R.id.widget_row_1 else R.id.widget_row_2, entries.drop(r * 2).take(2).map { cell(R.layout.widget_grid_cell, it) })
            }
        }
        return mapOf(
            Shape(56, 56) to strip(1),
            Shape(110, 56) to strip(2),
            Shape(210, 56) to strip(4),
            Shape(126, 126) to grid,
            Shape(230, 146) to vault(1, buttons = false),
            Shape(230, 226) to vault(2, buttons = false),
            Shape(276, 286) to vault(2, buttons = true),
        )
    }

    /** My details in every size. */
    fun details(context: Context, signedIn: Boolean, entries: List<WidgetEntry>): Map<Shape, RemoteViews> {
        val several = entries.map { it.who }.distinct().size > 1
        fun line(layout: Int, entry: WidgetEntry) = RemoteViews(context.packageName, layout).apply {
            setTextViewText(R.id.cell_name, entry.name)
            setTextViewText(R.id.cell_who, entry.who.orEmpty())
            setViewVisibility(R.id.cell_who, if (several && entry.who != null) View.VISIBLE else View.GONE)
            val whose = if (several && entry.who != null) "${entry.name}, ${entry.who}" else entry.name
            setContentDescription(R.id.cell, context.getString(R.string.widget_copy_detail, whose))
            setOnClickPendingIntent(R.id.cell, open(context, item(context, WidgetActivity.DETAIL, entry)))
        }
        fun list(columns: Int, most: Int) = RemoteViews(context.packageName, R.layout.widget_details).apply {
            empty(context, this, signedIn, entries, R.string.widget_choose_details, DetailsSetupActivity::class.java)
            removeAllViews(R.id.widget_rows)
            setViewVisibility(R.id.widget_rows, if (entries.isEmpty()) View.GONE else View.VISIBLE)
            for (pair in entries.take(most).chunked(columns)) {
                val row = RemoteViews(context.packageName, R.layout.widget_details_row)
                pair.forEach { row.addView(R.id.widget_row_1, line(R.layout.widget_detail_cell, it)) }
                if (pair.size < columns) {
                    row.addView(
                        R.id.widget_row_1,
                        RemoteViews(context.packageName, R.layout.widget_detail_cell).apply { setViewVisibility(R.id.cell, View.INVISIBLE) },
                    )
                }
                addView(R.id.widget_rows, row)
            }
        }
        val one = RemoteViews(context.packageName, R.layout.widget_strip).apply {
            empty(context, this, signedIn, entries, R.string.widget_choose_details, DetailsSetupActivity::class.java)
            row(R.id.widget_row_1, entries.take(1).map { line(R.layout.widget_detail_one, it) })
        }
        return mapOf(
            Shape(110, 56) to one,
            Shape(130, 124) to list(1, 2),
            Shape(130, 164) to list(1, 3),
            Shape(130, 290) to list(1, 6),
            Shape(250, 124) to list(2, 4),
            Shape(250, 164) to list(2, 6),
            Shape(250, 208) to list(2, 8),
        )
    }

    private fun RemoteViews.row(id: Int, cells: List<RemoteViews>) {
        removeAllViews(id)
        setViewVisibility(id, if (cells.isEmpty()) View.GONE else View.VISIBLE)
        cells.forEach { addView(id, it) }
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
        views.setOnClickPendingIntent(R.id.widget_empty, open(context, Intent(context, if (signedIn) chooser else MainActivity::class.java)))
    }

    /** Opens the sheet for [entry]: its key in the address, so each tap is its own. */
    private fun item(context: Context, action: String, entry: WidgetEntry) =
        Intent(context, WidgetActivity::class.java).setAction(action).setData(Uri.fromParts("widget", entry.key, null))

    /** Opens the app itself for a shortcut; it unlocks first (ui/QuickActions.kt). */
    private fun app(context: Context, action: String) = Intent(context, MainActivity::class.java).setAction(action)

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
        val whole = canvas.save()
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
        canvas.restoreToCount(whole)
        if (entry.code) {
            // A clock in the corner tells a code from its login.
            val r = s * 0.21f
            paint.color = 0xFF151517.toInt()
            canvas.drawCircle(s - r, s - r, r, paint)
            context.getDrawable(R.drawable.widget_clock)?.run {
                val edge = (r * 0.72f).toInt()
                val middle = (s - r).toInt()
                setBounds(middle - edge, middle - edge, middle + edge, middle + edge)
                draw(canvas)
            }
        }
        return made
    }

    /** What [item] shows on a widget. A card's own name could give its number away. */
    fun pick(context: Context, vault: String, item: ItemSummary, code: Boolean = false, key: String = WidgetStore.newKey()): WidgetEntry =
        if (item.type == "card") {
            WidgetEntry(key, vault, item.id, context.getString(R.string.widget_card), card = true)
        } else {
            WidgetEntry(
                key, vault, item.id, widgetName(item.title, usernameOf(item), item.site, context.getString(R.string.widget_login)), item.logo,
                code = code,
            )
        }

    /** One detail of an address; the address's own label says whose it is. */
    fun detail(context: Context, vault: String, item: ItemSummary, field: String, key: String = WidgetStore.newKey()) = WidgetEntry(
        key, vault, item.id, field, field = field,
        who = widgetName(item.title, "", null, context.getString(R.string.widget_someone)),
    )

    /** A login's second line is its username, or its website without one. */
    private fun usernameOf(item: ItemSummary): String {
        val site = item.site ?: return item.subtitle
        return if ('@' !in item.subtitle && site in item.subtitle) "" else item.subtitle
    }

    private fun inUse(item: ItemSummary) = item.trashed_ms == null && item.archived_ms == null

    /** Everything in [vault] that can be on a widget. */
    suspend fun choices(context: Context, kind: WidgetKind, vault: String): List<Pair<ItemSummary, WidgetEntry>> =
        Api.listItems(vault).filter(::inUse).flatMap { item ->
            when (kind) {
                WidgetKind.Picks -> when (item.type) {
                    "login" -> listOfNotNull(
                        pick(context, vault, item), if (item.has_code) pick(context, vault, item, code = true) else null,
                    )
                    "card" -> listOf(pick(context, vault, item))
                    else -> emptyList()
                }
                WidgetKind.Details -> if (item.type != "identity") emptyList()
                else detailsOf(Api.getItem(vault, item.id)).map { detail(context, vault, item, it) }
            }.map { item to it }
        }

    /** The same thing on the widget, whatever it's called now. */
    fun same(a: WidgetEntry, b: WidgetEntry) = a.vault == b.vault && a.item == b.item && a.code == b.code && a.field == b.field

    /** Puts [entries] of [account] on the widget. Not on the main thread. */
    fun save(context: Context, kind: WidgetKind, account: String, entries: List<WidgetEntry>) {
        WidgetStore.write(context, kind, WidgetEntries(account, numbered(entries.take(kind.most))))
        draw(context, kind)
    }

    /**
     * Brings the widgets in line with the vaults: signed out or in as
     * someone else, they're emptied; with the vaults open, what was
     * deleted is taken off and new names are taken over. Not on the main
     * thread.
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
        val now = mutableListOf<WidgetEntry>()
        val there = HashMap<String, List<WidgetEntry>>()
        for (id in kept.entries.map { it.vault }.toSet()) {
            if (vaults.none { it.id == id }) continue
            // Couldn't be read: nothing is taken off for that.
            there[id] = runBlocking { runCatching { choices(context, kind, id) }.getOrNull() }?.map { it.second } ?: return
        }
        for (e in kept.entries) there[e.vault]?.firstOrNull { same(it, e) }?.let { now += it.copy(key = e.key) }
        val named = numbered(now)
        if (named != kept.entries) {
            WidgetStore.write(context, kind, WidgetEntries(kept.account, named))
            draw(context, kind)
        }
    }
}
