package com.k4music.core.data.utils

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RedactedStackTraceTest {
    @Test fun queryStringsAndTokensAreCutOff() {
        val error = IllegalStateException(
            "GET https://cdn.example/videoplayback?expire=1&signature=SECRET&ip=1.2.3.4 refused"
        )
        val logged = error.redactedStackTrace()

        assertTrue(logged.contains("https://cdn.example/videoplayback?"))
        assertFalse(logged.contains("signature=SECRET"))
        assertFalse(logged.contains("expire=1"))
        assertFalse(logged.contains("ip=1.2.3.4"))
    }

    @Test fun aUserQueryRidingInAUrlIsNeverLogged() {
        val error = IllegalStateException(
            "search https://music.example/search?q=my+secret+song+title failed"
        )
        val logged = error.redactedStackTrace()

        assertTrue(logged.contains("https://music.example/search?"))
        assertFalse(logged.contains("my+secret+song+title"))
    }

    @Test fun messageAndFramesStayReadable() {
        val error = java.io.IOException("No playable stream")
        val logged = error.redactedStackTrace()

        assertTrue(logged.contains("java.io.IOException: No playable stream"))
        assertTrue(logged.contains("\tat "))
        assertTrue(logged.contains("RedactedStackTraceTest"))
    }

    @Test fun proseQuestionsAndTextOutsideUrlsAreUntouched() {
        val error = IllegalStateException("What? Nothing matched the pattern?x")
        val logged = error.redactedStackTrace()

        assertTrue(logged.contains("What? Nothing matched the pattern"))
        assertFalse(logged.contains("pattern?x"))
    }
}
