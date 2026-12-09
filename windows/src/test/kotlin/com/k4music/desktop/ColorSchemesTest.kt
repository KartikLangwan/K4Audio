package com.k4music.desktop

import androidx.compose.ui.graphics.Color
import com.k4music.desktop.ui.ColorSchemes
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ColorSchemesTest {
    @Test
    fun `bundled schemes load and know whether they are dark`() {
        val all = ColorSchemes.builtIn.associateBy { it.id }
        assertEquals(11, all.size)
        assertTrue(all.getValue("nord-dark").dark)
        assertFalse(all.getValue("nord-light").dark)
        assertFalse(all.getValue("catppuccin-latte").dark)
        assertEquals("Nord dark", all.getValue("nord-dark").displayName)
    }

    @Test
    fun `reads a spicetify color ini with comments, spaces and optional hash`() {
        val ini = """
            ; a comment
            [my-theme]
            text               = FFFFFF
            main               = #101010
            selected row       = cdcdcd
            button             = 00e089 ; trailing comment
            bad                = nothex

            [empty]
            nothing = here
        """.trimIndent()
        val schemes = ColorSchemes.parse(ini)
        assertEquals(listOf("my-theme"), schemes.map { it.id })
        val s = schemes.single()
        assertEquals(Color(0xFF101010), s.main)
        assertEquals(Color(0xFF00E089), s.button)
        assertEquals(Color(0xFFCDCDCD), s.selectedRow)
        assertEquals(s.main, s.sidebar) // missing keys fall back to main
    }

    @Test
    fun `text that is not a colour file gives nothing`() {
        assertTrue(ColorSchemes.parse("hello world\nno sections").isEmpty())
    }
}
