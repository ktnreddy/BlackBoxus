package io.github.ktnreddy.blackboxus.ui

import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.ui.screens.startVault
import org.junit.Assert.assertEquals
import org.junit.Test

class StartVaultTest {
    private val vaults = listOf(
        VaultSummary("a", "Bank", owner = true),
        VaultSummary("b", "Personal", owner = true),
        VaultSummary("c", "Personal"),
    )

    @Test
    fun opensTheLastOneThenPersonalThenTheFirst() {
        assertEquals("c", startVault(vaults, "c"))
        assertEquals("b", startVault(vaults, null))
        assertEquals("b", startVault(vaults, "left"))
        assertEquals("a", startVault(vaults.filter { it.id != "b" }, null))
        assertEquals(null, startVault(emptyList(), "a"))
    }
}
