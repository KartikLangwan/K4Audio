package com.k4music.android.utils

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HindiLyricsTest {
    @Test
    fun hindiLinesReadInRomanLetters() {
        assertEquals("tum hi ho", romanizeHindi("तुम ही हो"))
        assertEquals("zindagi", romanizeHindi("ज़िंदगी"))
        assertEquals("samajhna", romanizeHindi("समझना"))
        assertEquals("mere sapnon ki raani kab aaegi tu", romanizeHindi("मेरे सपनों की रानी कब आएगी तू"))
    }

    @Test
    fun detectsHindiScript() {
        assertTrue(hasDevanagari("दिल"))
        assertFalse(hasDevanagari("Tum hi ho"))
    }
}
