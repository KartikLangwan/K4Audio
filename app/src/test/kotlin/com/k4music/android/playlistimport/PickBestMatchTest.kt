package com.k4music.android.playlistimport

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PickBestMatchTest {
    private fun pick(candidates: List<Candidate<String>>, durationMs: Long? = 200_000) =
        pickBestMatch("Song", "Artist", durationMs, candidates)?.payload

    @Test
    fun closestDurationWinsBeforeSearchOrder() {
        assertEquals(
            "exact",
            pick(
                listOf(
                    Candidate("Song", "Artist", 205_000, "off5s"),
                    Candidate("Song", "Artist", 200_000, "exact")
                )
            )
        )
    }

    @Test
    fun knownDurationWinsOverUnknownAtEqualScore() {
        assertEquals(
            "known",
            pick(
                listOf(
                    Candidate("Song", "Artist", null, "unknown"),
                    Candidate("Song", "Artist", 209_000, "known")
                )
            )
        )
    }

    @Test
    fun searchOrderBreaksOtherwiseEqualTies() {
        assertEquals(
            "first",
            pick(
                listOf(
                    Candidate("Song", "Artist", 200_000, "first"),
                    Candidate("Song", "Artist", 200_000, "second")
                )
            )
        )
    }

    @Test
    fun wrongRecordingEditionAndFarDurationAreRejected() {
        assertNull(pick(listOf(Candidate("Song (Live)", "Artist", 200_000, "live"))))
        assertNull(pick(listOf(Candidate("Song", "Artist", 215_000, "drifted"))))
    }
}
