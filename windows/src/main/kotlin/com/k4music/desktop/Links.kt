package com.k4music.desktop

import com.k4music.desktop.k4.toSpotifyTrack
import com.k4music.desktop.player.PlayerController
import com.k4music.desktop.player.toTrack
import com.k4music.desktop.ui.Navigator
import com.k4music.desktop.ui.Screen
import com.k4music.providers.innertube.Innertube
import com.k4music.providers.innertube.requests.song
import com.k4music.providers.innertube.youtubeLink
import com.k4music.providers.innertube.youtubeVideoId
import com.k4music.desktop.res.connection_retry_message
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/** YouTube / YouTube Music links (pasted, dropped, or passed to a second launch), as on Android. */
object Links {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var pending: kotlinx.coroutines.Job? = null

    internal fun youtubeUri(text: String): java.net.URI? = youtubeLink(text)

    /** Opens [text] when it is a YouTube or Spotify link; false otherwise. */
    @Synchronized fun open(text: String, navigator: Navigator, player: PlayerController): Boolean {
        if (com.k4music.android.k4.SpotifyApi.parseLink(text) != null) {
            pending?.cancel()
            val version = player.queueVersion
            pending = scope.launch {
                try {
                    val tracks = com.k4music.desktop.k4.spotifySongsFromLink(text).map { it.toSpotifyTrack() }
                    if (tracks.isEmpty()) error("Song unavailable")
                    if (player.queueVersion == version) player.play(tracks)
                } catch (error: kotlinx.coroutines.CancellationException) { throw error }
                catch (error: Exception) {
                    AppLog.w("Links", "Could not open Spotify link", error)
                    com.k4music.desktop.ui.AppDialogs.show(org.jetbrains.compose.resources.getString(com.k4music.desktop.res.Res.string.connection_retry_message))
                }
            }
            return true
        }
        val uri = youtubeUri(text) ?: return false
        val params = uri.rawQuery.orEmpty().split('&')
            .mapNotNull { p -> p.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap()
        val segments = uri.path.orEmpty().trim('/').split('/')
        val videoId = youtubeVideoId(text)
        when {
            videoId != null -> {
                pending?.cancel()
                val version = player.queueVersion
                pending = scope.launch {
                    try {
                        val track = Innertube.song(videoId)?.getOrThrow()?.toTrack() ?: error("Song unavailable")
                        player.playIfUnchanged(track, version)
                    } catch (error: kotlinx.coroutines.CancellationException) { throw error }
                    catch (error: Exception) {
                        AppLog.w("Links", "Could not open song link", error)
                        com.k4music.desktop.ui.AppDialogs.show(org.jetbrains.compose.resources.getString(com.k4music.desktop.res.Res.string.connection_retry_message))
                    }
                }
            }
            segments.firstOrNull() == "playlist" -> params["list"]?.let { pending?.cancel(); navigator.go(Screen.Playlist("VL$it")) } ?: return false
            segments.firstOrNull() == "channel" -> segments.getOrNull(1)?.let { pending?.cancel(); navigator.go(Screen.Artist(it)) } ?: return false
            else -> return false
        }
        return true
    }
}
