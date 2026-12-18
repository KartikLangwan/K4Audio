package com.k4music.desktop

import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class AppLogRedactionTest {
    @Test
    fun urlQueriesAndTokensNeverReachTheLog() {
        val marker = "privacy-scan-${System.nanoTime()}"
        val error = IOException("GET https://cdn.example/audio?token=SECRET-$marker&expire=1 refused")

        AppLog.e("Test", "Could not play $marker from saavn:https://saavn.example/song?token=SECRET-$marker&query=$marker", error)

        val logged = AppLog.file.readText()
        assertTrue(logged.contains("Could not play $marker"), "the message itself stays readable")
        assertTrue(logged.contains("java.io.IOException: GET https://cdn.example/audio?"), "the frames stay readable")
        assertFalse(logged.contains("SECRET-$marker"), "a URL token never reaches the log")
        assertFalse(logged.contains("&expire=1"), "a URL query never reaches the log")
        assertFalse(logged.contains("query=$marker"), "a legacy saavn id's query never reaches the log")
    }
}
