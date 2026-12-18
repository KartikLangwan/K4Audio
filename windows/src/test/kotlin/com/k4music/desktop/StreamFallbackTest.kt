package com.k4music.desktop

import com.k4music.desktop.k4.StreamFallback
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class StreamFallbackTest {
    @Test fun cancelledOneOffFallbackIsNotKeptForTheNextPlay() {
        val id = "cancelled-one-off-fixture"
        StreamFallback.force(id, pin = false)
        try {
            assertTrue(StreamFallback.isForced(id))
            StreamFallback.cancelled(id)
            assertFalse(StreamFallback.isForced(id))
        } finally {
            StreamFallback.resolved(id, null)
        }
    }

    @Test fun cancellationKeepsAnExplicitlyPinnedFallback() {
        val id = "cancelled-pinned-fixture"
        StreamFallback.force(id, pin = true)
        try {
            StreamFallback.cancelled(id)
            assertTrue(StreamFallback.isForced(id))
        } finally {
            StreamFallback.resolved(id, null)
        }
    }
}
