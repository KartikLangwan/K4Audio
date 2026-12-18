package com.k4music.android.k4

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SpotifyApiTest {
    private val trackId = "0VjIjW4GlUZAMYd2vXMi3b"
    private val otherId = "abcdefghijklmnopqrstuv"

    @Test
    fun parsesSpotifyUrlsAndUrisAndRejectsUnrelatedLinks() {
        assertEquals(
            SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("https://open.spotify.com/track/$trackId?si=xyz")
        )
        assertEquals(
            SpotifyLink(SpotifyLink.Kind.ALBUM, otherId),
            SpotifyApi.parseLink("https://open.spotify.com/intl-de/album/$otherId")
        )
        assertEquals(
            SpotifyLink(SpotifyLink.Kind.PLAYLIST, otherId),
            SpotifyApi.parseLink("https://open.spotify.com/embed/playlist/$otherId")
        )
        assertEquals(
            SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("spotify:track:$trackId")
        )
        assertEquals(
            SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("https://play.spotify.com/track/$trackId")
        )

        assertNull(SpotifyApi.parseLink("https://www.youtube.com/watch?v=$trackId"))
        assertNull(SpotifyApi.parseLink("https://example.com/track/$trackId"))
        assertNull(SpotifyApi.parseLink("https://open.spotify.com/search/Kesariya"))
        assertNull(SpotifyApi.parseLink("https://open.spotify.com/track/short"))
        assertNull(SpotifyApi.parseLink("spotify:episode:$trackId"))
        assertNull(SpotifyApi.parseLink(""))
    }

    private fun embed(entityJson: String) =
        """<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":$entityJson}}}}}</script></html>"""

    @Test
    fun playlistEmbedKeepsTrackMetadataAndLargestCoverAndSkipsInvalidRows() {
        val html = embed(
            """{"type":"playlist","name":"Test Mix","coverArt":{"sources":[{"url":"https://i.scdn.co/small","width":300},{"url":"https://i.scdn.co/large","width":640}]},"trackList":[
              {"uri":"spotify:track:$trackId","title":"Blinding Lights","subtitle":"The Weeknd","duration":200040},
              {"uri":"spotify:episode:$otherId","title":"Podcast","subtitle":"Not a song","duration":1},
              {"uri":"spotify:track:$otherId","title":"   ","subtitle":"Blank title"},
              {"title":"Missing URI","subtitle":"Nobody"}
            ]}"""
        )

        val collection = SpotifyApi.parseEmbed(html) ?: error("expected playlist collection")
        assertEquals("Test Mix", collection.name)
        assertEquals("https://i.scdn.co/large", collection.thumbnail)
        assertEquals(1, collection.songs.size)
        val song = collection.songs.single()
        assertEquals("spotify_$trackId", song.id)
        assertEquals("Blinding Lights", song.title)
        assertEquals("The Weeknd", song.artist)
        assertEquals("Test Mix", song.album)
        assertEquals(200_040L, song.durationMs)
        assertEquals("spotify:$trackId", song.contentUri)
        assertEquals("spotify:$trackId", song.spotifyMediaKey())
        assertTrue(isSpotifyKey(song.spotifyMediaKey()))
    }

    @Test
    fun trackEmbedUsesAlbumAndArtistArray() {
        val html = embed(
            """{"type":"track","title":"Blinding Lights","uri":"spotify:track:$trackId","artists":[{"name":"The Weeknd"}],"duration":200040,"album":{"name":"After Hours"},"coverArt":{"sources":[{"url":"https://i.scdn.co/cover","width":640}]}}"""
        )

        val song = SpotifyApi.parseEmbed(html)?.songs?.single() ?: error("expected one track")
        assertEquals("Blinding Lights", song.title)
        assertEquals("The Weeknd", song.artist)
        assertEquals("After Hours", song.album)
        assertEquals("https://i.scdn.co/cover", song.artworkUri)
    }

    @Test
    fun previewUrlAcceptsOnlyHttpsSpotifyCdnHosts() {
        val allowed = embed(
            """{"type":"track","audioPreview":{"url":"https://p.scdn.co/mp3-preview/abc123"}}"""
        )
        assertEquals("https://p.scdn.co/mp3-preview/abc123", SpotifyApi.parsePreviewUrl(allowed))

        listOf(
            "http://p.scdn.co/preview.mp3",
            "https://evil.example/preview.mp3",
            "https://scdn.co.evil.example/preview.mp3",
            "https://user@p.scdn.co/preview.mp3"
        ).forEach { url ->
            val html = embed("""{"type":"track","audioPreview":{"url":"$url"}}""")
            assertNull("unexpected accepted preview URL: $url", SpotifyApi.parsePreviewUrl(html))
        }
        assertNull(SpotifyApi.parsePreviewUrl("<html>no embed data</html>"))
    }

    @Test
    fun malformedAndEmptyEmbedPagesReturnNull() {
        assertNull(SpotifyApi.parseEmbed("<html>no next data</html>"))
        assertNull(SpotifyApi.parseEmbed(embed("""{"type":"playlist","name":"Empty","trackList":[]}""")))
        assertNull(SpotifyApi.parseEmbed("""<script id="__NEXT_DATA__">{broken</script>"""))
    }

    @Test
    fun embedClampsNegativeDurationsFromExternalJson() {
        val html = embed("""{"type":"track","title":"Song","uri":"spotify:track:$trackId","duration":-5}""")
        val song = SpotifyApi.parseEmbed(html)?.songs?.single() ?: error("expected one track")
        assertEquals(0L, song.durationMs)
    }

    @Test
    fun spotifyMediaKeyPrefersPreservedPlaybackIdentity() {
        val song = K4Song(
            id = "spotify_$trackId",
            title = "Track",
            artist = "Artist",
            album = "Album",
            durationMs = 1_000,
            contentUri = "spotify:$trackId",
            artworkUri = null,
            playbackKey = "spotify:legacy-key"
        )

        assertEquals("spotify:legacy-key", song.spotifyMediaKey())
        assertEquals("spotify:$trackId", song.copy(playbackKey = null).spotifyMediaKey())
    }
}
