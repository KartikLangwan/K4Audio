package com.k4music.android.k4

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KnownStreamsCacheTest {
    @Test
    fun knownStreamsCacheStaysBoundedAndEvictsLeastRecentlyUsedEntry() {
        val api = JioSaavnApi()
        val field = JioSaavnApi::class.java.getDeclaredField("knownStreams").apply {
            isAccessible = true
        }

        @Suppress("UNCHECKED_CAST")
        val cache = field.get(api) as MutableMap<String, String>
        repeat(128) { index -> cache["track-$index"] = "https://cdn.example/$index" }

        assertEquals(128, cache.size)
        assertEquals("https://cdn.example/0", cache["track-0"]) // refreshes this entry's LRU position
        cache["track-128"] = "https://cdn.example/128"

        assertEquals(128, cache.size)
        assertEquals("https://cdn.example/0", cache["track-0"])
        assertNull(cache["track-1"])
        assertEquals("https://cdn.example/128", cache["track-128"])
    }
}
