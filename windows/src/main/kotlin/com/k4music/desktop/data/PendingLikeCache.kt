package com.k4music.desktop.data

import com.k4music.desktop.BoundedCache

/** Recent intended like state, so fast taps invert the previous tap before Room's flow catches up. */
internal class PendingLikeCache(
    capacity: Int = 512,
    private val ttlNanos: Long = 2_000_000_000L
) {
    private data class Value(val liked: Boolean, val atNanos: Long)

    init { require(ttlNanos > 0) }

    private val values = BoundedCache<String, Value>(capacity)

    @Synchronized
    fun toggle(id: String, currentValue: Boolean, nowNanos: Long = System.nanoTime()): Boolean {
        val recent = values[id]?.takeIf {
            val age = nowNanos - it.atNanos
            age in 0L until ttlNanos
        }?.liked
        val intended = !(recent ?: currentValue)
        values[id] = Value(intended, nowNanos)
        return intended
    }
}
