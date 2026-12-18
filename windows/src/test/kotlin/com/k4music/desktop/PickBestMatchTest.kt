package com.k4music.desktop

import com.k4music.android.playlistimport.Candidate
import com.k4music.android.playlistimport.pickBestMatch
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class PickBestMatchTest {
    private fun pick(candidates: List<Candidate<String>>, durationMs: Long? = 200_000) =
        pickBestMatch("Song", "Artist", durationMs, candidates)?.payload

    @Test fun exactDurationBeatsEarlierFiveSecondsOff() {
        // Same score (artist + duration both ok): the closer duration wins, not search order.
        assertEquals("exact", pick(listOf(
            Candidate("Song", "Artist", 205_000, "off5s"),
            Candidate("Song", "Artist", 200_000, "exact"),
        )))
    }

    @Test fun knownDurationBeatsUnknownAtEqualScore() {
        // Both miss the 6 s duration bonus; a known 9 s-off duration still beats an unknown one.
        assertEquals("known", pick(listOf(
            Candidate("Song", "Artist", null, "unknown"),
            Candidate("Song", "Artist", 209_000, "known"),
        )))
    }

    @Test fun wrongEditionAndFarDurationStillReject() {
        // A live recording is a different song, however close the duration.
        assertNull(pick(listOf(Candidate("Song (Live)", "Artist", 200_000, "live"))))
        // 15 s of drift rejects outright, artist match or not.
        assertNull(pick(listOf(Candidate("Song", "Artist", 215_000, "drifted"))))
    }
}
