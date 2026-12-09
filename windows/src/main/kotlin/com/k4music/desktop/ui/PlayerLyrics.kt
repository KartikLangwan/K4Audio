package com.k4music.desktop.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.k4music.desktop.AppLog
import com.k4music.desktop.data.LyricsRepository
import com.k4music.desktop.prefs.Settings
import com.k4music.desktop.res.Res
import com.k4music.desktop.res.desktop_synced
import com.k4music.desktop.res.edit_lyrics
import com.k4music.desktop.res.lyrics_not_available
import com.k4music.desktop.res.lyrics_refresh_failed
import com.k4music.desktop.res.pencil
import com.k4music.desktop.res.refetch_lyrics
import com.k4music.desktop.res.sync
import com.k4music.providers.lrclib.LrcParser
import com.k4music.providers.lrclib.toLrcFile
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource
import kotlin.math.abs

/**
 * Lyrics for the full player: big centred lines, the sung line bright and sharp, the others fading and
 * blurring with distance; a click on a line seeks to it. Small tools (refetch, edit, synced) sit top right.
 */
@Composable
fun PlayerLyrics(modifier: Modifier = Modifier) {
    val player = LocalPlayer.current
    val track = player.state.collectAsState().value.current
    var synced by remember { mutableStateOf(Settings.isShowingSynchronizedLyrics) }
    var version by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()
    val lyrics by produceState<LyricsRepository.Result?>(null, track?.id, version) {
        value = null
        value = track?.let { LyricsRepository.get(it) } ?: LyricsRepository.Result("", "")
    }
    val editTitle = stringResource(Res.string.edit_lyrics)
    val failed = stringResource(Res.string.lyrics_refresh_failed)
    val white = Color.White

    Box(modifier.fillMaxSize()) {
        val result = lyrics
        when {
            result == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = white, strokeWidth = 2.5.dp) }
            synced && result.synced.isNotBlank() -> SyncedLyricLines(result.synced)
            result.fixed.isNotBlank() || result.synced.isNotBlank() -> Text(
                result.fixed.ifBlank { LrcParser.parse(result.synced)?.toLrcFile()?.lines?.values?.joinToString("\n").orEmpty() },
                color = white, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, lineHeight = 34.sp,
                modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 48.dp)
            )
            else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(stringResource(Res.string.lyrics_not_available), color = white.copy(alpha = 0.66f), fontSize = 18.sp)
            }
        }
        if (track != null) Row(
            Modifier.align(Alignment.TopEnd), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            ToolButton(Res.drawable.sync, stringResource(Res.string.refetch_lyrics)) {
                scope.launch {
                    try { LyricsRepository.refetch(track); version++ }
                    catch (error: kotlinx.coroutines.CancellationException) { throw error }
                    catch (error: Exception) {
                        AppLog.w("Lyrics", "Refresh failed; saved lyrics retained", error)
                        AppDialogs.show(failed)
                    }
                }
            }
            ToolButton(Res.drawable.pencil, editTitle) {
                val current = lyrics
                AppDialogs.current = AppDialogs.Dialog.Text(editTitle, current?.fixed.orEmpty(), multiline = true) { text ->
                    LyricsRepository.put(track, LyricsRepository.Result(text, current?.synced.orEmpty())); version++
                }
            }
            Text(
                stringResource(Res.string.desktop_synced), color = if (synced) Color(0xFF15161B) else white.copy(alpha = 0.78f),
                fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
                modifier = Modifier.clip(CircleShape).background(if (synced) white.copy(alpha = 0.92f) else white.copy(alpha = 0.12f))
                    .clickable { synced = !synced; Settings.isShowingSynchronizedLyrics = synced }.padding(horizontal = 12.dp, vertical = 6.dp)
            )
        }
    }
}

@Composable
private fun ToolButton(icon: org.jetbrains.compose.resources.DrawableResource, label: String, onClick: () -> Unit) {
    Box(Modifier.size(32.dp).clip(CircleShape).clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), label, Modifier.size(16.dp).alpha(0.8f), tint = Color.White)
    }
}

@Composable
private fun SyncedLyricLines(raw: String, compact: Boolean = false) {
    val player = LocalPlayer.current
    val lines = remember(raw) {
        LrcParser.parse(raw)?.toLrcFile()?.lines?.toSortedMap()?.entries?.filter { it.value.isNotBlank() }?.map { it.key to it.value }.orEmpty()
    }
    val position = player.position.collectAsState()
    // Recomposes only when the sung line changes, not on every position tick.
    val active by remember(lines) { derivedStateOf { lines.indexOfLast { it.first <= (position.value * 1000).toLong() + 300 } } }
    val listState = rememberLazyListState()
    val calm = Settings.reducedMotion
    LaunchedEffect(active, lines) {
        val target = active.coerceAtLeast(0)
        if (calm) listState.scrollToItem(target) else listState.animateScrollToItem(target)
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // Padding puts the first line at the vertical middle, so the sung line scrolls to the middle.
        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(top = maxHeight / 2 - (if (compact) 12.dp else 40.dp), bottom = maxHeight / 2, start = 12.dp, end = 12.dp),
            verticalArrangement = Arrangement.spacedBy(if (compact) 4.dp else 10.dp),
            modifier = Modifier.fillMaxSize()
        ) {
            itemsIndexed(lines) { index, (at, line) ->
                val distance = if (active < 0) index + 1 else abs(index - active)
                // Only the lines right next to the sung one are blurred; far lines are just faded (blur filters are costly in software mode).
                val blur by animateDpAsState(if (calm || distance > 2) 0.dp else (distance * (if (compact) 0.9f else 1.8f)).dp, tween(350), label = "lyricBlur")
                val alpha by animateFloatAsState(
                    when (distance) { 0 -> 1f; 1 -> 0.66f; 2 -> 0.48f; else -> 0.34f }, tween(300), label = "lyricAlpha"
                )
                Text(
                    line, color = Color.White, fontSize = if (compact) 14.sp else 28.sp, lineHeight = if (compact) 19.sp else 36.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().clickable(interactionSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, indication = null) { player.seek(at / 1000.0) }
                        .then(if (blur > 0.1.dp) Modifier.blur(blur, BlurredEdgeTreatment.Unbounded) else Modifier)
                        .alpha(alpha).padding(horizontal = 8.dp, vertical = if (compact) 2.dp else 6.dp)
                )
            }
        }
    }
}

/** A few lines of synced lyrics for the music island: the sung line in the middle, the rest fading out above and below. */
@Composable
fun MiniLyrics(modifier: Modifier = Modifier) {
    val player = LocalPlayer.current
    val track = player.state.collectAsState().value.current
    val lyrics by produceState<LyricsRepository.Result?>(null, track?.id) {
        value = null
        value = track?.let { LyricsRepository.get(it) } ?: LyricsRepository.Result("", "")
    }
    val result = lyrics
    Box(
        modifier.graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }.drawWithContent {
            drawContent()
            drawRect(
                Brush.verticalGradient(0f to Color.Transparent, 0.22f to Color.Black, 0.78f to Color.Black, 1f to Color.Transparent),
                blendMode = BlendMode.DstIn
            )
        },
        contentAlignment = Alignment.Center
    ) {
        when {
            result == null -> CircularProgressIndicator(Modifier.size(18.dp), color = Color.White, strokeWidth = 2.dp)
            result.synced.isNotBlank() -> SyncedLyricLines(result.synced, compact = true)
            else -> Text(
                if (result.fixed.isNotBlank()) "Lyrics are not synced" else stringResource(Res.string.lyrics_not_available),
                color = Color.White.copy(alpha = 0.6f), fontSize = 13.sp, textAlign = TextAlign.Center
            )
        }
    }
}
