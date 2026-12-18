package com.k4music.android.k4

import com.k4music.android.playlistimport.Candidate
import com.k4music.android.playlistimport.pickBestMatch
import com.k4music.android.utils.networkResult
import com.k4music.providers.innertube.Innertube
import com.k4music.providers.innertube.models.NavigationEndpoint
import com.k4music.providers.innertube.models.Thumbnail
import com.k4music.providers.innertube.models.bodies.PlayerBody
import com.k4music.providers.innertube.models.bodies.SearchBody
import com.k4music.providers.innertube.requests.wholeSongPlayer
import com.k4music.providers.innertube.requests.searchPage
import com.k4music.providers.innertube.utils.from
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Spotify <-> merged-app bridge, the JioSaavn pattern again: a Spotify song enters the pipeline
 * as a normal [Innertube.SongItem] whose media key is `spotify:<track id>`. The player's resolving
 * data source recognises the prefix and resolves the same recording — YouTube Music first, then
 * JioSaavn, then Spotify's own preview — instead of asking YouTube for the key itself.
 */
private val spotifyApi by lazy { SpotifyApi() }

/** Songs at a Spotify track/album/playlist link. Never throws (cancellation propagates). */
suspend fun spotifySongsFromLink(link: String): List<K4Song> = try {
    spotifyApi.fetchCollection(link)?.songs.orEmpty()
} catch (error: CancellationException) {
    throw error
} catch (_: Exception) {
    emptyList()
}

private const val SPOTIFY_RACE_GRACE_MS = 1_500L
private const val SPOTIFY_RACE_BUDGET_MS = 6_500L

/** A playable stream url for a Spotify key, plus the matched YouTube video when YouTube Music won. */
data class SpotifyResolution(val url: String, val youtubeVideoId: String? = null)

/**
 * The same recording as a playable stream, or null. Order: YouTube Music, then JioSaavn, then
 * Spotify's own preview. The two full-song searches run in parallel (YouTube gets a short grace
 * period to win; after that whichever is ready plays), and the preview fetch runs alongside from
 * the start so the last resort costs no extra wait. First plays are network-bound (~1–6 s);
 * repeat plays hit the resolver's url cache. Streaming only for the preview: callers pass
 * [allowPreview] = false for downloads so a preview is never saved as a complete song. A YouTube
 * Music win carries its video id so the player can run the yt-dlp full-link backstop on it.
 */
@OptIn(ExperimentalCoroutinesApi::class)
suspend fun resolveSpotifyStream(
    key: String,
    title: String,
    artist: String,
    durationMs: Long?,
    quality: String = "320",
    allowPreview: Boolean = true
): SpotifyResolution? {
    if (title.isBlank() && !allowPreview) return null
    try {
        return withContext(Dispatchers.IO) {
            coroutineScope {
                val trackId = key.removePrefix(SPOTIFY_KEY_PREFIX).takeIf { it.length == 22 }
                val preview = async {
                    if (allowPreview && trackId != null) {
                        try {
                            spotifyApi.previewUrl(trackId)
                        } catch (error: CancellationException) {
                            throw error
                        } catch (_: Exception) {
                            null
                        }
                    } else null
                }
                val youtube = async {
                    try {
                        youtubeMatchUrl(title, artist, durationMs)
                    } catch (error: CancellationException) {
                        throw error
                    } catch (_: Exception) {
                        null
                    }
                }
                val saavn = async {
                    if (title.isBlank()) null
                    else try {
                        findSaavnStream(title, artist, durationMs, quality)?.let { SpotifyResolution(it) }
                    } catch (error: CancellationException) {
                        throw error
                    } catch (_: Exception) {
                        null
                    }
                }
                try {
                    val fullSong = withTimeoutOrNull(SPOTIFY_RACE_BUDGET_MS) {
                        val earlyYoutube = withTimeoutOrNull(SPOTIFY_RACE_GRACE_MS) { youtube.await() }
                        if (earlyYoutube != null) return@withTimeoutOrNull earlyYoutube

                        var youtubeDone = youtube.isCompleted
                        var saavnDone = saavn.isCompleted
                        while (!youtubeDone || !saavnDone) {
                            // If both completed together, preserve the preferred YouTube source.
                            if (!youtubeDone && youtube.isCompleted) {
                                val result = youtube.await()
                                youtubeDone = true
                                if (result != null) return@withTimeoutOrNull result
                            }
                            if (!saavnDone && saavn.isCompleted) {
                                val result = saavn.await()
                                saavnDone = true
                                if (result != null) return@withTimeoutOrNull result
                            }

                            if (youtubeDone && saavnDone) break
                            val (fromYoutube, result) = select<Pair<Boolean, SpotifyResolution?>> {
                                if (!youtubeDone) youtube.onAwait { true to it }
                                if (!saavnDone) saavn.onAwait { false to it }
                            }
                            if (fromYoutube) youtubeDone = true else saavnDone = true
                            if (result != null) return@withTimeoutOrNull result
                        }
                        null
                    }
                    if (fullSong != null) fullSong else {
                        // Once the full-song budget expires, don't leave either catalogue search running
                        // while waiting for Spotify's preview.
                        youtube.cancel()
                        saavn.cancel()
                        // Bounded by SpotifyApi's 15 s call timeout from the race start; cutting it to the race budget would lose the last-resort preview.
                        preview.await()?.let { SpotifyResolution(it) }
                    }
                } finally {
                    youtube.cancel()
                    saavn.cancel()
                    preview.cancel()
                }
            }
        }
    } catch (error: CancellationException) {
        throw error
    } catch (_: Exception) {
        return null
    }
}

/** The same recording on YouTube Music as a direct stream url and its video id, or null. */
private suspend fun youtubeMatchUrl(title: String, artist: String, durationMs: Long?): SpotifyResolution? {
    if (title.isBlank()) return null
    val candidates = try {
        Innertube.searchPage(
            body = SearchBody(query = "$title $artist".trim(), params = Innertube.SearchFilter.Song.value),
            fromMusicShelfRendererContent = Innertube.SongItem.Companion::from
        )?.getOrNull()?.items.orEmpty().mapNotNull { item ->
            val id = runCatching { item.key }.getOrNull() ?: return@mapNotNull null
            Candidate(
                title = item.info?.name.orEmpty(),
                artist = item.authors?.joinToString("") { it.name.orEmpty() }.orEmpty(),
                durationMs = item.durationText?.let(::parseClockToMs)?.takeIf { it > 0 },
                payload = id
            )
        }
    } catch (error: CancellationException) {
        throw error
    } catch (_: Exception) {
        emptyList()
    }
    val best = pickBestMatch(title, artist, durationMs, candidates) ?: return null
    val body = networkResult { Innertube.wholeSongPlayer(PlayerBody(videoId = best.payload)) }.getOrNull() ?: return null
    val url = body.streamingData?.adaptiveFormats
        ?.filter { it.mimeType.startsWith("audio/") && !it.url.isNullOrBlank() }
        ?.maxByOrNull { it.bitrate ?: 0L }
        ?.url
        ?: return null
    return SpotifyResolution(url = url, youtubeVideoId = best.payload)
}

/** K4Song -> the item shape the existing search list, menus and player expect. */
fun K4Song.toSpotifySongItem(): Innertube.SongItem = Innertube.SongItem(
    info = Innertube.Info(
        name = title,
        endpoint = NavigationEndpoint.Endpoint.Watch(videoId = spotifyMediaKey())
    ),
    authors = if (artist.isBlank()) null else listOf(
        Innertube.Info(name = artist, endpoint = null)
    ),
    album = null,
    durationText = formatDurationMs(durationMs),
    explicit = false,
    thumbnail = artworkUri?.let { Thumbnail(url = it, height = null, width = null) }
)
