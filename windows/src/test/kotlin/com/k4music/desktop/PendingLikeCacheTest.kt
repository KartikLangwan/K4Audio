package com.k4music.desktop

import com.k4music.desktop.data.PendingLikeCache
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PendingLikeCacheTest {
    @Test fun `rapid taps use the last intended value until the flow catches up`() {
        val pending = PendingLikeCache(ttlNanos = 2_000)
        assertTrue(pending.toggle("song", currentValue = false, nowNanos = 100))
        assertFalse(pending.toggle("song", currentValue = false, nowNanos = 101))
        // After the TTL, use the latest observed database value again.
        assertFalse(pending.toggle("song", currentValue = true, nowNanos = 2_102))
    }

    @Test fun `pending intent storage is bounded and uses the flow after eviction`() {
        val pending = PendingLikeCache(capacity = 2, ttlNanos = 10_000)
        assertTrue(pending.toggle("first", currentValue = false, nowNanos = 1))
        pending.toggle("second", currentValue = false, nowNanos = 2)
        pending.toggle("third", currentValue = false, nowNanos = 3)
        // The first entry was evicted; the latest DB value is now the fallback.
        assertFalse(pending.toggle("first", currentValue = true, nowNanos = 4))
    }

    @Test fun `simultaneous toggles for one song are applied atomically`() {
        val pending = PendingLikeCache(ttlNanos = 10_000)
        val pool = Executors.newFixedThreadPool(8)
        val start = CountDownLatch(1)
        try {
            val toggles = (0 until 100).map {
                pool.submit<Boolean> {
                    start.await()
                    pending.toggle("song", currentValue = false, nowNanos = 100)
                }
            }
            start.countDown()
            assertEquals(50, toggles.count { it.get(5, TimeUnit.SECONDS) })
        } finally {
            pool.shutdownNow()
        }
    }
}
