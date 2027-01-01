package io.github.ktnreddy.blackboxus.ui

import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.screens.startVault
import org.junit.Assert.assertEquals
import org.junit.Test

class StartVaultTest {
    private val vaults = listOf(
        VaultSummary("a", "Bank", owner = true, mine = true),
        VaultSummary("b", "Personal", owner = true, mine = true),
        VaultSummary("c", "Personal"),
    )

    @Test
    fun opensTheLastOneThenPersonalThenTheFirst() {
        assertEquals("c", startVault(vaults, "c"))
        assertEquals("b", startVault(vaults, null))
        assertEquals("b", startVault(vaults, "left"))
        assertEquals("a", startVault(vaults.filter { it.id != "b" }, null))
        // Being made an owner of someone else's "Personal" doesn't make it one's own.
        val given = VaultSummary("d", "Personal", owner = true)
        assertEquals("b", startVault(listOf(given) + vaults, null))
        assertEquals(null, startVault(emptyList(), "a"))
    }
}
