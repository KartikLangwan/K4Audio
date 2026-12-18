package com.k4music.android

import com.k4music.android.service.PlaybackSegment
import com.k4music.providers.innertube.youtubeVideoId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlaybackAndLinksTest {
    @Test
    fun videoLinksRecognizeSupportedFormsAndRejectInvalidIds() {
        val id = "dQw4w9WgXcQ"
        for (path in listOf("watch?v=$id", "shorts/$id", "live/$id", "embed/$id")) {
            assertEquals(id, youtubeVideoId("https://www.youtube.com/$path"))
        }
        assertEquals(id, youtubeVideoId("https://youtu.be/$id?t=8"))
        assertNull(youtubeVideoId("https://www.youtube.com/live/broken"))
        assertNull(youtubeVideoId("https://youtube.com.evil.example/watch?v=$id"))
        assertNull(youtubeVideoId("https://user@www.youtube.com/watch?v=$id"))
        assertNull(youtubeVideoId("https://www.youtube.com/watch#v=$id"))
    }

    @Test
    fun segmentCanBeMarkedAndClearedWithoutThePlayerScreen() {
        val marker = PlaybackSegment.next(null, 1_000)
        assertEquals(PlaybackSegment(1_000), marker)
        assertNull(PlaybackSegment.next(marker, 1_300))
        val loop = PlaybackSegment.next(marker, 4_000)
        assertEquals(PlaybackSegment(1_000, 4_000), loop)
        assertNull(PlaybackSegment.next(loop, 2_500))
    }
}
