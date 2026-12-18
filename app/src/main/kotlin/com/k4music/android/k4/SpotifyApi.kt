package com.k4music.android.k4

import com.k4music.providers.utils.useCancellable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.longOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

/**
 * Spotify catalogue, without an account or API key.
 *
 * Spotify's public web search is a JS shell (no server data), so this engine is link-driven
 * like the playlist importer: `open.spotify.com` embed pages for tracks, albums and playlists
 * are server-rendered and carry every track's `spotify:track:<id>`, title, artist and duration.
 * Songs enter the player under `spotify:` keys (the JioSaavn pattern); playback resolves the
 * same recording on JioSaavn/YouTube Music at play time (see the platform bridges).
 */
const val SPOTIFY_KEY_PREFIX = "spotify:"

fun isSpotifyKey(key: String?) = key?.startsWith(SPOTIFY_KEY_PREFIX) == true

fun K4Song.spotifyMediaKey(): String = playbackKey ?: contentUri.takeIf { it.startsWith(SPOTIFY_KEY_PREFIX) }
    ?: SPOTIFY_KEY_PREFIX + id.removePrefix("spotify_")

data class SpotifyLink(val kind: Kind, val id: String) {
    enum class Kind(val segment: String) { TRACK("track"), ALBUM("album"), PLAYLIST("playlist") }
}

data class SpotifyCollection(val name: String, val thumbnail: String?, val songs: List<K4Song>)

class SpotifyApi(client: OkHttpClient? = null) {
    private val http: OkHttpClient = client ?: OkHttpClient.Builder()
        .connectTimeout(5, TimeUnit.SECONDS)
        .readTimeout(10, TimeUnit.SECONDS)
        .callTimeout(15, TimeUnit.SECONDS)
        .build()

    /**
     * Spotify's own audio for [trackId]: the embed page's `audioPreview.url` (~30 s MP3 from
     * `p.scdn.co`). This is the only audio Spotify serves publicly — full-track playback needs a
     * Premium account — so bridges use it as a last resort behind the full-song matches.
     */
    suspend fun previewUrl(trackId: String): String? {
        if (!ID.matches(trackId)) return null
        val html = try {
            withContext(Dispatchers.IO) {
                http.newCall(
                    Request.Builder()
                        .url("https://open.spotify.com/embed/track/$trackId")
                        .header("User-Agent", UA)
                        .build()
                ).useCancellable { response -> if (response.isSuccessful) response.body.string() else null }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            null
        } ?: return null
        return parsePreviewUrl(html)
    }

    /** The collection at [link] (track = one song), or null when the link/page is unusable. */
    suspend fun fetchCollection(link: String): SpotifyCollection? {
        val parsed = parseLink(link) ?: return null
        val html = try {
            withContext(Dispatchers.IO) {
                http.newCall(
                    Request.Builder()
                        .url("https://open.spotify.com/embed/${parsed.kind.segment}/${parsed.id}")
                        .header("User-Agent", UA)
                        .build()
                ).useCancellable { response -> if (response.isSuccessful) response.body.string() else null }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            null
        } ?: return null
        return parseEmbed(html)
    }

    companion object {
        private const val UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"

        private val ID = Regex("[A-Za-z0-9]{22}")
        private val URI_LINK = Regex("""^spotify:(track|album|playlist):([A-Za-z0-9]{22})$""")
        private val URL_LINK = Regex(
            """(?:open|play)\.spotify\.com/(?:intl-[A-Za-z-]+/)?(?:embed/)?(track|album|playlist)/([A-Za-z0-9]{22})"""
        )
        private val TRACK_URI = Regex("""^spotify:track:([A-Za-z0-9]{22})$""")
        private val NEXT_DATA = Regex("""<script id="__NEXT_DATA__"[^>]*>(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)

        fun parseLink(text: String): SpotifyLink? {
            val clean = text.trim()
            val match = URI_LINK.matchEntire(clean) ?: URL_LINK.find(clean) ?: return null
            val kind = SpotifyLink.Kind.entries.firstOrNull { it.segment == match.groupValues[1] } ?: return null
            return SpotifyLink(kind, match.groupValues[2].takeIf(ID::matches) ?: return null)
        }

        /** Reads a track/album/playlist embed page; null when it is an error page or carries no tracks. */
        fun parseEmbed(html: String): SpotifyCollection? {
            val json = NEXT_DATA.find(html)?.groupValues?.get(1) ?: return null
            val entity = runCatching {
                Json.parseToJsonElement(json).jsonObject["props"]!!.jsonObject["pageProps"]!!.jsonObject["state"]!!
                    .jsonObject["data"]!!.jsonObject["entity"]!!.jsonObject
            }.getOrNull() ?: return null

            val name = entity.str("name") ?: entity.str("title") ?: "Spotify"
            val cover = ((entity["coverArt"] as? JsonObject)?.get("sources") as? JsonArray)
                ?.maxByOrNull { ((it as? JsonObject)?.get("width") as? JsonPrimitive)?.intOrNull ?: 0 }
                ?.let { (it as? JsonObject)?.str("url") }

            val entries = entity["trackList"] as? JsonArray
            val singles = if (entries == null) listOf(entity) else entries.filterIsInstance<JsonObject>()
            // A single-track embed names its album; a collection's tracks take the collection name.
            val albumOf = { entry: JsonObject ->
                (entry["album"] as? JsonObject)?.str("name") ?: if (entries == null) "" else name
            }
            val songs = singles.mapNotNull { entry ->
                val trackId = entry.str("uri")?.let(TRACK_URI::matchEntire)?.groupValues?.get(1) ?: return@mapNotNull null
                val title = entry.str("title") ?: entry.str("name") ?: return@mapNotNull null
                if (title.isBlank()) return@mapNotNull null
                val artist = entry.str("subtitle")
                    ?: (entry["artists"] as? JsonArray)
                        ?.mapNotNull { (it as? JsonObject)?.str("name") }
                        ?.joinToString(", ")
                        ?.takeIf { it.isNotBlank() }
                    ?: ""
                K4Song(
                    id = "spotify_$trackId",
                    title = title,
                    artist = artist.replace('\u00A0', ' '),
                    album = albumOf(entry),
                    durationMs = (entry["duration"] as? JsonPrimitive)?.longOrNull?.takeIf { it >= 0 } ?: 0L,
                    contentUri = SPOTIFY_KEY_PREFIX + trackId,
                    artworkUri = cover
                )
            }
            if (songs.isEmpty()) return null
            return SpotifyCollection(name = name, thumbnail = cover, songs = songs)
        }

        private fun JsonObject.str(key: String): String? =
            (this[key] as? JsonPrimitive)?.contentOrNull?.trim()?.takeIf { it.isNotBlank() }

        /** The embed entity's preview url, only from Spotify's own audio CDN. */
        fun parsePreviewUrl(html: String): String? {
            val json = NEXT_DATA.find(html)?.groupValues?.get(1) ?: return null
            val entity = runCatching {
                Json.parseToJsonElement(json).jsonObject["props"]!!.jsonObject["pageProps"]!!.jsonObject["state"]!!
                    .jsonObject["data"]!!.jsonObject["entity"]!!.jsonObject
            }.getOrNull() ?: return null
            val url = (entity["audioPreview"] as? JsonObject)?.str("url") ?: return null
            return url.takeIf(::isSpotifyPreviewUrl)
        }

        /** True only for HTTPS audio hosted by Spotify's preview CDN. */
        fun isSpotifyPreviewUrl(url: String): Boolean = runCatching {
            val uri = java.net.URI(url)
            uri.scheme.equals("https", ignoreCase = true) &&
                (uri.host?.lowercase()?.endsWith(".scdn.co") == true) &&
                uri.userInfo == null && (uri.port == -1 || uri.port == 443)
        }.getOrDefault(false)
    }
}
