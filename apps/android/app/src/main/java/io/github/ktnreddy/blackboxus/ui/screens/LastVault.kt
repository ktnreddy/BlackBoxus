package io.github.ktnreddy.blackboxus.ui.screens

import android.content.Context
import io.github.ktnreddy.blackboxus.core.VaultSummary

/** The vault last open on this phone: only its random ID, no secret. */
internal object LastVault {
    private fun prefs(context: Context) = context.getSharedPreferences("vaults", Context.MODE_PRIVATE)

    fun get(context: Context): String? = prefs(context).getString("last", null)

    fun set(context: Context, id: String) = prefs(context).edit().putString("last", id).apply()
}

/**
 * The vault to open first: the one last open here, else the account's own
 * "Personal", else the first in the list (its own ones come first).
 */
internal fun startVault(vaults: List<VaultSummary>, last: String?): String? =
    (vaults.firstOrNull { it.id == last } ?: vaults.firstOrNull { it.owner && it.name == "Personal" } ?: vaults.firstOrNull())?.id
