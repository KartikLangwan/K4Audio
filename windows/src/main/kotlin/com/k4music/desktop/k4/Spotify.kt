package com.k4music.desktop.k4

import com.k4music.android.k4.K4Song
import com.k4music.android.k4.SPOTIFY_KEY_PREFIX
import com.k4music.android.k4.SpotifyApi
import com.k4music.android.k4.spotifyMediaKey
import com.k4music.desktop.player.Track
import com.k4music.desktop.player.formatDuration
import kotlinx.coroutines.CancellationException

// Ported from app/.../k4/SpotifyBridge.kt; parsing lives in the shared SpotifyApi.

private val spotifyApi by lazy { SpotifyApi() }

/** Songs at a Spotify track/album/playlist link. Never throws (cancellation propagates). */
suspend fun spotifySongsFromLink(link: String): List<K4Song> = try {
    spotifyApi.fetchCollection(link)?.songs.orEmpty()
} catch (error: CancellationException) {
    throw error
} catch (_: Exception) {
    emptyList()
}

/** Spotify's own ~30 s preview url for a `spotify:` key, or null. Streaming last resort only. */
suspend fun spotifyPreviewUrl(key: String): String? = try {
    spotifyApi.previewUrl(key.removePrefix(SPOTIFY_KEY_PREFIX))
} catch (error: CancellationException) {
    throw error
} catch (_: Exception) {
    null
}

fun K4Song.toSpotifyTrack() = Track(
    id = spotifyMediaKey(),
    title = title,
    artists = artist.takeIf { it.isNotBlank() },
    album = album.takeIf { it.isNotBlank() },
    durationText = durationMs.takeIf { it > 0 }?.let(::formatDuration),
    thumbnailUrl = artworkUri
)
