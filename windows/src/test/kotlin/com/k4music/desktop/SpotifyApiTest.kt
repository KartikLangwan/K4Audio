package com.k4music.desktop

import com.k4music.android.k4.SpotifyApi
import com.k4music.android.k4.SpotifyLink
import com.k4music.android.k4.isSpotifyKey
import com.k4music.android.k4.spotifyMediaKey
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SpotifyApiTest {
    private val trackId = "0VjIjW4GlUZAMYd2vXMi3b"
    private val albumId = "abcdefghijklmnopqrstuv"

    @Test fun linksParse() {
        assertEquals(SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("https://open.spotify.com/track/$trackId?si=xyz"))
        assertEquals(SpotifyLink(SpotifyLink.Kind.ALBUM, albumId),
            SpotifyApi.parseLink("https://open.spotify.com/intl-de/album/$albumId"))
        assertEquals(SpotifyLink(SpotifyLink.Kind.PLAYLIST, albumId),
            SpotifyApi.parseLink("https://open.spotify.com/embed/playlist/$albumId"))
        assertEquals(SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("spotify:track:$trackId"))
        assertEquals(SpotifyLink(SpotifyLink.Kind.TRACK, trackId),
            SpotifyApi.parseLink("https://play.spotify.com/track/$trackId"))
        assertNull(SpotifyApi.parseLink("https://www.youtube.com/watch?v=$trackId"))
        assertNull(SpotifyApi.parseLink("https://open.spotify.com/search/Kesariya"))
        assertNull(SpotifyApi.parseLink("https://open.spotify.com/track/short"))
        assertNull(SpotifyApi.parseLink("spotify:episode:$trackId"))
        assertNull(SpotifyApi.parseLink(""))
    }

    private fun embed(entityJson: String) =
        """<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":$entityJson}}}}}</script></html>"""

    @Test fun playlistEmbedParsesTracks() {
        val html = embed(
            """{"type":"playlist","name":"Test Mix","id":"x","uri":"spotify:playlist:$albumId",
               "coverArt":{"sources":[{"url":"https://i.scdn.co/small","width":300,"height":300},{"url":"https://i.scdn.co/big","width":640,"height":640}]},
               "trackList":[
                 {"uri":"spotify:track:$trackId","title":"Blinding Lights","subtitle":"The Weeknd","duration":200040,"isExplicit":false},
                 {"title":"No uri, skipped","subtitle":"Nobody","duration":1000}
               ]}"""
        )
        val collection = SpotifyApi.parseEmbed(html) ?: error("no collection")
        assertEquals("Test Mix", collection.name)
        assertEquals("https://i.scdn.co/big", collection.thumbnail)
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

    @Test fun trackEmbedParsesSingleSong() {
        val html = embed(
            """{"type":"track","name":"Blinding Lights","title":"Blinding Lights","id":"$trackId",
               "uri":"spotify:track:$trackId","artists":[{"name":"The Weeknd","uri":"spotify:artist:1Xyo4u8uXC1ZmMpatF05PJ"}],
               "duration":200040,"isExplicit":false,
               "album":{"name":"After Hours"},
               "coverArt":{"sources":[{"url":"https://i.scdn.co/cover","width":640,"height":640}]}}"""
        )
        val collection = SpotifyApi.parseEmbed(html) ?: error("no collection")
        val song = collection.songs.single()
        assertEquals("Blinding Lights", song.title)
        assertEquals("The Weeknd", song.artist)
        assertEquals("After Hours", song.album)
        assertEquals("https://i.scdn.co/cover", song.artworkUri)
    }

    @Test fun previewUrlParsesOnlyScdn() {
        val good = embed(
            """{"type":"track","name":"Blinding Lights","uri":"spotify:track:$trackId",
               "audioPreview":{"format":"MP3_96","url":"https://p.scdn.co/mp3-preview/abc123"}}"""
        )
        assertEquals("https://p.scdn.co/mp3-preview/abc123", SpotifyApi.parsePreviewUrl(good))
        val evil = embed(
            """{"type":"track","name":"Blinding Lights","uri":"spotify:track:$trackId",
               "audioPreview":{"format":"MP3_96","url":"https://evil.example.com/preview.mp3"}}"""
        )
        assertNull(SpotifyApi.parsePreviewUrl(evil))
        val none = embed("""{"type":"track","name":"No Preview","uri":"spotify:track:$trackId"}""")
        assertNull(SpotifyApi.parsePreviewUrl(none))
    }

    @Test fun errorPagesParseToNull() {
        assertNull(SpotifyApi.parseEmbed("<html>no next data</html>"))
        assertNull(SpotifyApi.parseEmbed(embed("""{"type":"playlist","name":"Empty","trackList":[]}""")))
    }
}
