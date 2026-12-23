package io.github.ktnreddy.blackboxus.ui

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.os.Build
import android.service.quicksettings.TileService
import android.widget.RemoteViews
import io.github.ktnreddy.blackboxus.MainActivity
import io.github.ktnreddy.blackboxus.R

/** Opens the app on one of the icon's shortcuts, which asks to unlock first. */
private fun open(context: Context, action: String): Intent =
    Intent(context, MainActivity::class.java).setAction(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

private fun pending(context: Context, action: String): PendingIntent = PendingIntent.getActivity(
    context, action.hashCode(), open(context, action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
)

/**
 * The home screen widget: search the vaults, or make a password. Other
 * people see a home screen, so it holds nothing from the vaults.
 */
class HomeWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val views = RemoteViews(context.packageName, R.layout.widget)
        views.setOnClickPendingIntent(R.id.widget_search, pending(context, QuickActions.SEARCH))
        views.setOnClickPendingIntent(R.id.widget_generate, pending(context, QuickActions.GENERATE))
        manager.updateAppWidget(ids, views)
    }
}

/** The Quick Settings tile: opens the app ready to search. */
class SearchTile : TileService() {
    @SuppressLint("StartActivityAndCollapseDeprecated")
    override fun onClick() {
        // On the lock screen Android asks to unlock the phone first.
        unlockAndRun {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startActivityAndCollapse(pending(this, QuickActions.SEARCH))
            } else {
                @Suppress("DEPRECATION")
                startActivityAndCollapse(open(this, QuickActions.SEARCH))
            }
        }
    }
}
