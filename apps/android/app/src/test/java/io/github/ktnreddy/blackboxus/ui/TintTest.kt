package io.github.ktnreddy.blackboxus.ui

import org.junit.Assert.assertEquals
import org.junit.Test

/** Badge colours match the earlier app's (tint.ts), so names keep theirs. */
class TintTest {
    @Test
    fun hashesMatchTheWebApp() {
        // Values from tint.ts, run in Node.
        assertEquals(2133168099L, tintHash("GitHub"))
        assertEquals(68913790L, tintHash("Gmail"))
        assertEquals(158564549L, tintHash("Bank of 🦊"))
        assertEquals(97L, tintHash("a"))
        assertEquals(Colors.tints[6], tintFor("GitHub"))
        assertEquals(Colors.tints[1], tintFor("Gmail"))
    }
}
