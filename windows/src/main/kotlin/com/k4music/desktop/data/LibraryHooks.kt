package com.k4music.desktop.data

import com.k4music.android.models.Event
import com.k4music.android.models.Lyrics
import com.k4music.desktop.AppLog
import com.k4music.desktop.player.PlayerController
import com.k4music.desktop.player.Track
import com.k4music.desktop.player.toTrack
import com.k4music.providers.innertube.Innertube
import com.k4music.providers.innertube.models.bodies.ContinuationBody
import com.k4music.providers.innertube.models.bodies.NextBody
import com.k4music.desktop.player.RadioSeed
import com.k4music.providers.innertube.requests.nextPage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.cancelAndJoin

/** Connects playback to the library: songs played are saved, history and play time recorded. */
@OptIn(ExperimentalCoroutinesApi::class)
object LibraryHooks {
    private const val MIN_LISTEN_MS = 10_000L
    private val scopeJob = SupervisorJob()
    private val scope = CoroutineScope(scopeJob + Dispatchers.IO)
    private val writeJob = SupervisorJob()
    // Room writes are serialized; in particular two quick like toggles must not commit out of order.
    private val writes = CoroutineScope(writeJob + Dispatchers.IO.limitedParallelism(1))

    /** Called after playback has stopped emitting history and before Room closes. */
    suspend fun flush() {
        writeJob.children.toList().forEach { it.join() }
    }

    /** Stops the eager favorites observer and drains writes before the database closes. */
    suspend fun close() {
        scopeJob.cancelAndJoin()
        flush()
        writeJob.cancelAndJoin()
    }

    /** Ids of liked songs, kept current so menus and the player bar never wait on the database. */
    val liked: kotlinx.coroutines.flow.StateFlow<Set<String>> = Db.library.favorites()
        .map { songs -> songs.mapTo(HashSet()) { it.id } }
        .stateIn(scope, kotlinx.coroutines.flow.SharingStarted.Eagerly, emptySet())

    /** Last click per song (value, time) until the favorites flow catches up, so fast double clicks apply in order. */
    private val pendingLikes = PendingLikeCache()

    fun toggleLike(track: Track) {
        // The database flow lags a click, so a click within 2 s inverts the last intended value; after that
        // the flow is the truth again (it may have changed elsewhere, or a write may have failed).
        val like = pendingLikes.toggle(track.id, track.id in liked.value)
        writes.launch { safely { Db.library.toggleLike(track, like) } }
    }

    fun attach(player: PlayerController) {
        player.onTrackStarted = { track -> writes.launch { safely { Db.library.insert(track) } } }
        player.onPlayed = { track, ms ->
            if (ms >= MIN_LISTEN_MS) writes.launch {
                safely {
                    Db.library.insert(track)
                    Db.library.insert(Event(songId = track.id, timestamp = System.currentTimeMillis(), playTime = ms))
                    Db.library.incrementTotalPlayTimeMs(track.id, ms)
                }
            }
        }
        // Radio: when the queue ends with repeat off, continue with songs related to the last one.
        player.onQueueEnding = { last ->
            if (last.isLocal || last.isSaavn) emptyList() else Radio(RadioSeed(videoId = last.id)).next()
        }
        player.radioSource = { seed -> Radio(seed)::next }
        LyricsRepository.store = object : LyricsRepository.Store {
            override suspend fun load(songId: String) = runCatching {
                Db.library.lyrics(songId).first()?.let { LyricsRepository.Result(it.fixed.orEmpty(), it.synced.orEmpty()) }
            }.getOrNull()

            override suspend fun save(track: Track, result: LyricsRepository.Result) {
                safely {
                    Db.library.insert(track)
                    Db.library.upsert(Lyrics(songId = track.id, fixed = result.fixed, synced = result.synced))
                }
            }
        }
    }

    private suspend fun safely(block: suspend () -> Unit) {
        runCatching { block() }.onFailure { AppLog.w("Library", "Library update failed", it) }
    }
}

/**
 * YouTube Music's endless "radio" for a seed (same requests as Android's YouTubeRadio):
 * the first call returns the automix page (~25 songs), later calls its continuations.
 */
private class Radio(private val seed: RadioSeed) {
    private var playlistId = seed.playlistId
    private var params = seed.params
    private var playlistSetVideoId = seed.playlistSetVideoId
    private var continuation: String? = null
    private var started = false

    suspend fun next(): List<Track> {
        if (started && continuation == null) return emptyList()
        // A failed fetch (network blip) changes nothing: the next call simply tries again.
        val page = (if (!started) {
            Innertube.nextPage(
                NextBody(videoId = seed.videoId, playlistId = playlistId, params = params, playlistSetVideoId = playlistSetVideoId)
            )?.getOrNull()?.also { result ->
                playlistId = result.playlistId
                params = result.params
                playlistSetVideoId = result.playlistSetVideoId
            }?.itemsPage
        } else Innertube.nextPage(ContinuationBody(continuation = continuation!!))?.getOrNull()) ?: return emptyList()
        started = true
        continuation = page.continuation?.takeUnless { it == continuation }
        return page.items.orEmpty().mapNotNull { it.toTrack() }
    }
}
