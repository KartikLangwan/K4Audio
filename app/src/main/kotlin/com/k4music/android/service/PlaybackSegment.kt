package com.k4music.android.service

data class PlaybackSegment(val startMs: Long, val endMs: Long? = null) {
    companion object {
        fun next(segment: PlaybackSegment?, positionMs: Long): PlaybackSegment? = when {
            positionMs < 0 -> segment
            segment == null -> PlaybackSegment(positionMs)
            segment.endMs == null && positionMs - segment.startMs > 500 -> segment.copy(endMs = positionMs)
            else -> null
        }
    }
}
