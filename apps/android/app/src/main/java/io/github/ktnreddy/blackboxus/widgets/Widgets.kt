package io.github.ktnreddy.blackboxus.widgets

import android.app.AlarmManager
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
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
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

/** Locks every device after a fingerprint ([LockAllActivity]). */
class LockAllWidget : DrawnWidget({ Widgets.drawLockAll(it) })

/** Takes something in without unlocking ([DropInActivity]). */
class DropWidget : DrawnWidget({ Widgets.drawDrop(it) })

/** Coming up: how long until a card, a passport or the like runs out. */
class ComingWidget : DrawnWidget({ Widgets.draw(it, WidgetKind.Coming) })

/** Where a card stands in My details, back to front, and its colours there. */
enum class WalletRow(val layout: Int, val card: Long, val ink: Long, val drawing: Long) {
    Back(R.layout.widget_wallet_back, 0xFF29292D, 0xFFF4F4F5, 0xFFFF8A45),
    Middle(R.layout.widget_wallet_middle, 0xFF343439, 0xFFF4F4F5, 0xFFFF8A45),
    Front(R.layout.widget_wallet_front, 0xFF414147, 0xFFFFFFFF, 0xFFFF9A5E),
}

/** A layout and the smallest space it fits in, in dp. */
data class Shape(val wide: Int, val tall: Int)

/**
 * The largest of [shapes] that fits, as Android 12 and later choose; the
 * smallest if none does.
 */
fun shapeFor(shapes: Collection<Shape>, wide: Int, tall: Int): Shape =
    shapes.filter { it.wide <= wide && it.tall <= tall }.maxByOrNull { it.wide * it.tall } ?: shapes.minBy { it.wide * it.tall }

/** The large number, and what it counts: "12", "days until your card runs out". */
fun countdown(entry: WidgetEntry, date: LocalDate, today: LocalDate): Pair<String, String> {
    val days = ChronoUnit.DAYS.between(today, date)
    val name = if (entry.card && entry.name == "Card") "your card" else entry.name
    val what = if (entry.change) "you change $name" else "$name runs out"
    return when {
        days < 0 -> "0" to if (entry.change) "Time to change $name" else "days left. ${name.replaceFirstChar(Char::uppercase)} has run out"
        days == 0L -> "0" to if (entry.change) "Change $name today" else "${name.replaceFirstChar(Char::uppercase)} runs out today"
        days < 1000 -> "$days" to "${if (days == 1L) "day" else "days"} until $what"
        else -> "${(days + 182) / 365}" to "years until $what"
    }
}

/** "9 May", with the year when it isn't this one. */
fun shortDate(date: LocalDate, today: LocalDate): String =
    date.format(DateTimeFormatter.ofPattern(if (date.year == today.year) "d MMM" else "d MMM yyyy"))

/** "Runs out 9 May 2027", or for a password, "Change by 9 May 2027". */
fun dateLine(entry: WidgetEntry, date: LocalDate, today: LocalDate): String {
    val words = if (entry.change) "Change by" else if (date < today) "Ran out" else "Runs out"
    return "$words ${date.format(DateTimeFormatter.ofPattern("d MMM yyyy"))}"
}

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
        val provider = when (kind) {
            WidgetKind.Picks -> PicksWidget::class.java
            WidgetKind.Details -> DetailsWidget::class.java
            WidgetKind.Coming -> ComingWidget::class.java
        }
        val ids = ids(context, provider)
        if (ids.isEmpty()) return
        if (kind == WidgetKind.Coming) atMidnight(context, ids)
        val account = activeId(runBlocking { runCatching { Api.status() }.getOrNull() })
        val mine = WidgetStore.read(context, kind).takeIf { it.account == account }?.entries.orEmpty()
        val shapes = when (kind) {
            WidgetKind.Picks -> {
                val logos = runBlocking { mine.associate { e -> e.key to e.logo?.let { SiteLogos.load(it) } } }
                picks(context, account != null, mine, logos)
            }
            WidgetKind.Details -> details(context, account != null, mine)
            WidgetKind.Coming -> coming(context, account != null, mine, LocalDate.now())
        }
        put(context, ids, shapes)
    }

    /** Hands [shapes] to the home screen, which picks the one that fits. */
    private fun put(context: Context, ids: IntArray, shapes: Map<Shape, RemoteViews>) {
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

    /** Quick picks: four with a search, or all eight. */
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
        fun named(entry: WidgetEntry) = cell(R.layout.widget_named_cell, entry).apply { setTextViewText(R.id.cell_name, entry.name) }
        fun vault(rows: Int) = frame(R.layout.widget_picks).apply {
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
            setViewVisibility(R.id.widget_actions, if (rows == 2 && signedIn) View.VISIBLE else View.GONE)
            // Under the picks when there's one row of them, above two.
            setViewVisibility(R.id.widget_search, if (signedIn && rows == 2) View.VISIBLE else View.GONE)
            setViewVisibility(R.id.widget_search_low, if (signedIn && rows == 1) View.VISIBLE else View.GONE)
            for (id in listOf(R.id.widget_search, R.id.widget_search_low)) {
                setOnClickPendingIntent(id, open(context, app(context, QuickActions.SEARCH)))
            }
            setOnClickPendingIntent(R.id.widget_add, open(context, app(context, QuickActions.ADD)))
            setOnClickPendingIntent(R.id.widget_make, open(context, Intent(context, NewPasswordActivity::class.java)))
        }
        return mapOf(Shape(230, 110) to vault(1), Shape(230, 286) to vault(2))
    }

    /**
     * My details: three cards in a pocket, or six in two columns. The ones
     * chosen first stand at the back, at the top.
     */
    fun details(context: Context, signedIn: Boolean, entries: List<WidgetEntry>): Map<Shape, RemoteViews> {
        val several = entries.map { it.who }.distinct().size > 1
        fun card(entry: WidgetEntry, row: WalletRow, behind: Boolean) = RemoteViews(context.packageName, row.layout).apply {
            // The one at the back has nothing behind it.
            if (row != WalletRow.Back) setViewVisibility(R.id.cell_tail, if (behind) View.VISIBLE else View.GONE)
            setImageViewResource(R.id.cell_logo, detailIcon(entry.field ?: entry.name))
            setInt(R.id.cell_logo, "setColorFilter", row.drawing.toInt())
            // There's room for one word.
            setTextViewText(R.id.cell_name, entry.name.removeSuffix(" number"))
            setTextViewText(R.id.cell_who, entry.who.orEmpty())
            // Whose it is takes the drawing's place: there isn't room for both.
            val said = several && entry.who != null
            setViewVisibility(R.id.cell_who, if (said) View.VISIBLE else View.GONE)
            setViewVisibility(R.id.cell_logo, if (said) View.GONE else View.VISIBLE)
            val whose = if (said) "${entry.name}, ${entry.who}" else entry.name
            setContentDescription(R.id.cell, context.getString(R.string.widget_copy_detail, whose))
            setOnClickPendingIntent(R.id.cell, openFrom(context, item(context, WidgetActivity.DETAIL, entry, row.name)))
        }
        fun wallet(layout: Int, columns: Int) = RemoteViews(context.packageName, layout).apply {
            empty(context, this, signedIn, entries, R.string.widget_choose_details, DetailsSetupActivity::class.java)
            val shown = entries.take(columns * WalletRow.entries.size)
            val first = if (columns == 1) shown else shown.take((shown.size + 1) / 2)
            for ((id, cards) in listOf(R.id.widget_row_1 to first, R.id.widget_row_2 to shown.drop(first.size))) {
                removeAllViews(id)
                setViewVisibility(id, if (cards.isEmpty()) View.GONE else View.VISIBLE)
                if (cards.isEmpty()) continue
                // Fewer cards than beside it: the same height, from the pocket up.
                repeat(first.size - cards.size) {
                    addView(id, RemoteViews(context.packageName, WalletRow.Back.layout).apply { setViewVisibility(R.id.cell, View.INVISIBLE) })
                }
                cards.zip(WalletRow.entries.takeLast(cards.size)).forEachIndexed { i, (e, row) -> addView(id, card(e, row, i > 0)) }
            }
        }
        return mapOf(
            Shape(110, 110) to wallet(R.layout.widget_details_low, 1), Shape(110, 140) to wallet(R.layout.widget_details, 1),
            Shape(230, 110) to wallet(R.layout.widget_details_low, 2), Shape(230, 140) to wallet(R.layout.widget_details, 2),
        )
    }

    /** The small drawing of a detail. */
    fun detailIcon(field: String) = when (field) {
        "Full name" -> R.drawable.widget_detail_name
        "Address" -> R.drawable.widget_detail_address
        "Phone" -> R.drawable.widget_detail_phone
        "Email" -> R.drawable.widget_detail_email
        "Passport number" -> R.drawable.widget_detail_passport
        "Licence number" -> R.drawable.widget_detail_licence
        else -> R.drawable.widget_detail_pan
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

    fun drawLockAll(context: Context) {
        val ids = ids(context, LockAllWidget::class.java)
        if (ids.isNotEmpty()) AppWidgetManager.getInstance(context).updateAppWidget(ids, lockAll(context))
    }

    /** Lock everywhere. It never says what's open: the server isn't told, so nobody here is. */
    fun lockAll(context: Context) = RemoteViews(context.packageName, R.layout.widget_lock_all).apply {
        setContentDescription(android.R.id.background, context.getString(R.string.widget_lock_all))
        setOnClickPendingIntent(android.R.id.background, open(context, Intent(context, LockAllActivity::class.java)))
    }

    fun drawDrop(context: Context) {
        val ids = ids(context, DropWidget::class.java)
        if (ids.isEmpty()) return
        put(context, ids, drop(context, runBlocking { runCatching { Api.dropsWaiting().count }.getOrDefault(0) }))
    }

    /** Drop in, with how many things wait to be put away. */
    fun drop(context: Context, waiting: Int): Map<Shape, RemoteViews> {
        val words = if (waiting == 0) context.getString(R.string.widget_drop_tap)
        else context.resources.getQuantityString(R.plurals.widget_drop_waiting, waiting, waiting)
        fun ask(kind: String) = open(context, Intent(context, DropInActivity::class.java).setAction(kind))
        fun frame(layout: Int) = RemoteViews(context.packageName, layout).apply {
            setTextViewText(R.id.widget_waiting, words)
            setOnClickPendingIntent(android.R.id.background, ask(DropInActivity.CHOOSE))
        }
        val wide = frame(R.layout.widget_drop_wide).apply {
            setOnClickPendingIntent(R.id.drop_note, ask(DropInActivity.NOTE))
            setOnClickPendingIntent(R.id.drop_password, ask(DropInActivity.PASSWORD))
            setOnClickPendingIntent(R.id.drop_code, ask(DropInActivity.CODE))
            setOnClickPendingIntent(R.id.drop_file, ask(DropInActivity.FILE))
        }
        // Where the home screen's rows are short, the choices take its place.
        val low = RemoteViews(wide).apply { setViewVisibility(R.id.widget_waiting, View.GONE) }
        return mapOf(Shape(110, 110) to frame(R.layout.widget_drop), Shape(230, 110) to low, Shape(230, 150) to wide)
    }

    /** Coming up on [today]: the next date in large, or the next few with a bar each. */
    fun coming(context: Context, signedIn: Boolean, entries: List<WidgetEntry>, today: LocalDate): Map<Shape, RemoteViews> {
        val dated = entries.mapNotNull { e -> e.date?.let { d -> runCatching { LocalDate.parse(d) }.getOrNull() }?.let { e to it } }
            .sortedWith(compareBy({ it.second }, { it.first.name.lowercase() }))
        val list = dated.map { it.first }
        fun RemoteViews.leads(entry: WidgetEntry, date: LocalDate) {
            setContentDescription(R.id.cell, "${countdown(entry, date, today).let { (n, words) -> "$n $words" }}. ${dateLine(entry, date, today)}")
            setOnClickPendingIntent(
                R.id.cell, open(context, app(context, QuickActions.ITEM).setData(Uri.fromParts("widget", entry.key, null))),
            )
        }
        val one = RemoteViews(context.packageName, R.layout.widget_coming_one).apply {
            empty(context, this, signedIn, list, R.string.widget_choose_coming, ComingSetupActivity::class.java)
            setViewVisibility(R.id.cell, if (dated.isEmpty()) View.GONE else View.VISIBLE)
            dated.firstOrNull()?.let { (e, date) ->
                val (number, words) = countdown(e, date, today)
                setTextViewText(R.id.cell_left, number)
                setTextViewText(R.id.cell_name, words)
                setTextViewText(R.id.cell_who, shortDate(date, today))
                leads(e, date)
            }
        }
        fun rows(most: Int) = RemoteViews(context.packageName, R.layout.widget_coming).apply {
            empty(context, this, signedIn, list, R.string.widget_choose_coming, ComingSetupActivity::class.java)
            removeAllViews(R.id.widget_rows)
            setViewVisibility(R.id.widget_rows, if (dated.isEmpty()) View.GONE else View.VISIBLE)
            for ((e, date) in dated.take(most)) {
                // Never quite empty, so it still reads as a bar.
                val left = ChronoUnit.DAYS.between(today, date).coerceIn(8, 365).toInt()
                addView(
                    R.id.widget_rows,
                    RemoteViews(context.packageName, R.layout.widget_coming_row).apply {
                        setTextViewText(R.id.cell_name, e.name)
                        setTextViewText(R.id.cell_left, shortDate(date, today))
                        setProgressBar(R.id.cell_bar, 365, left, false)
                        leads(e, date)
                    },
                )
            }
        }
        // Two of them on a home screen with short rows.
        return mapOf(Shape(110, 110) to one, Shape(230, 110) to rows(2), Shape(230, 160) to rows(3))
    }

    /** A new day changes every count: drawn again just after midnight, without waking the phone. */
    private fun atMidnight(context: Context, ids: IntArray) {
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        val again = PendingIntent.getBroadcast(
            context, 0,
            Intent(context, ComingWidget::class.java).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val midnight = LocalDate.now().plusDays(1).atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
        alarms.set(AlarmManager.RTC, midnight + 5_000, again)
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
    private fun item(context: Context, action: String, entry: WidgetEntry, row: String? = null) =
        Intent(context, WidgetActivity::class.java).setAction(action).setData(Uri.fromParts("widget", entry.key, row))

    /** Opens the app itself for a shortcut; it unlocks first (ui/QuickActions.kt). */
    private fun app(context: Context, action: String) = Intent(context, MainActivity::class.java).setAction(action)

    private fun open(context: Context, intent: Intent): PendingIntent = PendingIntent.getActivity(
        context, 0, intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /**
     * Like [open], and the home screen may add where the tapped card is, for
     * it to slide out from there. It can add nothing that matters: which
     * activity, what it does and to which entry are all set already, and
     * [WidgetActivity] reads nothing else.
     */
    private fun openFrom(context: Context, intent: Intent): PendingIntent = PendingIntent.getActivity(
        context, 0, intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0,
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

    /** Something with a date, and the day. Its own name only if that's safe to show. */
    fun dated(context: Context, vault: String, item: ItemSummary, key: String = WidgetStore.newKey()): WidgetEntry? {
        val date = item.due ?: return null
        val shown = when (item.type) {
            "card", "login" -> pick(context, vault, item, key = key)
            else -> WidgetEntry(key, vault, item.id, widgetName(item.title, "", null, context.getString(R.string.widget_something)))
        }
        return shown.copy(date = date, change = item.type == "login")
    }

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
                WidgetKind.Coming -> listOfNotNull(dated(context, vault, item))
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
    fun reconcile(context: Context) {
        WidgetKind.entries.forEach { reconcile(context, it) }
        // Another account, or none, has other things waiting.
        drawDrop(context)
    }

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
