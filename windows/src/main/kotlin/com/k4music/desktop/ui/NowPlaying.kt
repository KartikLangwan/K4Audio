package com.k4music.desktop.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.k4music.desktop.data.Db
import com.k4music.desktop.data.LibraryHooks
import com.k4music.desktop.player.PlayerController
import com.k4music.desktop.player.Track
import com.k4music.desktop.player.formatDuration
import com.k4music.desktop.player.toTrack
import com.k4music.desktop.prefs.RepeatMode
import com.k4music.desktop.prefs.Settings
import com.k4music.desktop.res.Res
import com.k4music.desktop.res.close
import com.k4music.desktop.res.desktop_close_player
import com.k4music.desktop.res.heart
import com.k4music.desktop.res.heart_outline
import com.k4music.desktop.res.like
import com.k4music.desktop.res.list
import com.k4music.desktop.res.lyrics
import com.k4music.desktop.res.next_track
import com.k4music.desktop.res.pause
import com.k4music.desktop.res.play
import com.k4music.desktop.res.play_skip_back
import com.k4music.desktop.res.play_skip_forward
import com.k4music.desktop.res.previous_track
import com.k4music.desktop.res.repeat
import com.k4music.desktop.res.repeat_on
import com.k4music.desktop.res.repeat_one
import com.k4music.desktop.res.shuffle
import com.k4music.desktop.res.text
import com.k4music.desktop.res.up_next
import com.k4music.desktop.res.volume_up
import kotlinx.coroutines.delay
import com.k4music.desktop.res.arrow_up
import com.k4music.desktop.res.chevron_down
import com.k4music.desktop.res.desktop_move_down
import com.k4music.desktop.res.desktop_move_up
import com.k4music.desktop.res.remove_circle_outline
import com.k4music.desktop.res.remove_from_queue
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter

private enum class PlayerView { Lyrics, List, Cover }
private enum class ListTab { Recent, UpNext }

private val White = Color.White

/**
 * Full-window player. Square cover with the controls on the left, and on the right live lyrics or the
 * Recently played / Up next lists; the pill at the bottom right switches to a cover-only view with a
 * big clock. The backdrop is the cover itself, enlarged and soft.
 */
@Composable
fun NowPlaying(initialPanel: SidePanel?, onClose: () -> Unit) {
    val player = LocalPlayer.current
    val state by player.state.collectAsState()
    val track = state.current
    var view by remember { mutableStateOf(if (initialPanel == SidePanel.Queue) PlayerView.List else PlayerView.Lyrics) }
    var listTab by remember { mutableStateOf(if (initialPanel == SidePanel.Queue) ListTab.UpNext else ListTab.Recent) }
    val tint = rememberArtworkColor(track?.thumbnailUrl)

    // The player covers the whole window and swallows leftover pointer events so the page below never reacts.
    BoxWithConstraints(
        Modifier.fillMaxSize().pointerInput(Unit) {
            awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
        }
    ) {
        PlayerBackdrop(track?.thumbnailUrl, tint)

        // Cover size: what is left of the height after the title, seek bar, transport and volume rows.
        val art = minOf(maxHeight - 400.dp, maxWidth * 0.36f, 640.dp).coerceAtLeast(150.dp)
        val sidePad = (maxWidth * 0.06f).coerceIn(32.dp, 120.dp)
        val coverOnlySize = minOf(maxHeight - 460.dp, maxWidth * 0.34f, 560.dp).coerceAtLeast(150.dp)

        AnimatedContent(
            targetState = view == PlayerView.Cover,
            modifier = Modifier.fillMaxSize(),
            transitionSpec = { fadeIn(tween(260)) togetherWith fadeOut(tween(200)) },
            label = "playerLayout"
        ) { coverOnly ->
            if (coverOnly) {
                Column(
                    Modifier.fillMaxSize().padding(top = 120.dp, bottom = 40.dp),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center
                ) {
                    CoverAndControls(player, state.playing, state.buffering, state.durationSeconds, track, coverOnlySize)
                }
            } else {
                Row(
                    Modifier.fillMaxSize().padding(start = sidePad, end = sidePad, top = 84.dp, bottom = 40.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    CoverAndControls(player, state.playing, state.buffering, state.durationSeconds, track, art)
                    Box(Modifier.weight(1f).fillMaxHeight().padding(start = (sidePad * 0.9f).coerceAtLeast(32.dp))) {
                        AnimatedContent(
                            targetState = view, modifier = Modifier.fillMaxSize(),
                            transitionSpec = { fadeIn(tween(240)) togetherWith fadeOut(tween(160)) },
                            label = "playerPane"
                        ) { pane ->
                            if (pane == PlayerView.List) PlayerList(listTab) { listTab = it } else PlayerLyrics()
                        }
                    }
                }
            }
        }

        // Close, clock and view switcher float over everything.
        Box(
            Modifier.padding(start = 40.dp, top = 32.dp).size(34.dp).clip(CircleShape)
                .background(Color.Black.copy(alpha = 0.30f))
                .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClose),
            contentAlignment = Alignment.Center
        ) {
            Icon(painterResource(Res.drawable.close), stringResource(Res.string.desktop_close_player), Modifier.size(15.dp), tint = White)
        }
        PlayerClock(
            big = view == PlayerView.Cover,
            modifier = Modifier.align(if (view == PlayerView.Cover) Alignment.TopCenter else Alignment.TopEnd)
                .padding(top = if (view == PlayerView.Cover) 28.dp else 34.dp, end = if (view == PlayerView.Cover) 0.dp else 56.dp)
        )
        Row(
            Modifier.align(Alignment.BottomEnd).padding(end = 40.dp, bottom = 28.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            LoopChip(player)
            AudioOutputButton(player)
            ViewSwitcher(view) { view = it }
        }
    }
}

/** The cover itself, soft and enlarged, under a dark wash; crossfades between songs. */
@Composable
private fun PlayerBackdrop(url: String?, tint: Color) {
    Box(Modifier.fillMaxSize().background(Color(0xFF0C0D12)))
    Crossfade(url, animationSpec = tween(800), modifier = Modifier.fillMaxSize(), label = "backdrop") { current ->
        if (current != null) {
            SoftCover(current, Modifier.fillMaxSize())
        } else {
            Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(tint.copy(alpha = 0.55f), Color(0xFF0C0D12)))))
        }
    }
    // The cover's colour washed over it, so a dark cover (black dots, text) never leaves black holes.
    Box(Modifier.fillMaxSize().background(tint.copy(alpha = 0.42f)))
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.18f), Color.Black.copy(alpha = 0.34f), Color.Black.copy(alpha = 0.55f)))))
}

/** Square cover with title, seek bar, transport and volume under it, all as wide as the cover. */
@Composable
private fun CoverAndControls(
    player: PlayerController, playing: Boolean, buffering: Boolean, duration: Double, track: Track?, art: Dp
) {
    Column(Modifier.width(art), horizontalAlignment = Alignment.CenterHorizontally) {
        // Pauses "sink" the cover a little, like a record settling; playing lifts it back.
        val lift by animateFloatAsState(
            if (playing || Settings.reducedMotion) 1f else 0.94f,
            spring(dampingRatio = 0.7f, stiffness = Spring.StiffnessLow), label = "coverLift"
        )
        Crossfade(track?.thumbnailUrl, animationSpec = tween(450), label = "cover") { url ->
            Artwork(
                url, art,
                Modifier.size(art).graphicsLayer { scaleX = lift; scaleY = lift }
                    .shadow(34.dp, RoundedCornerShape(22.dp), ambientColor = Color.Black, spotColor = Color.Black)
                    .border(1.dp, White.copy(alpha = 0.12f), RoundedCornerShape(22.dp)),
                corner = 22.dp, person = false
            )
        }
        Box(Modifier.fillMaxWidth().padding(top = 22.dp)) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 36.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    track?.title.orEmpty(), color = White, fontSize = 22.sp, fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis
                )
                Text(
                    listOfNotNull(track?.artists, track?.album?.takeIf { it != track.title }).joinToString(" · "),
                    color = White.copy(alpha = 0.66f), fontSize = 15.sp, textAlign = TextAlign.Center,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp)
                )
            }
            if (track != null) PlayerHeart(track, Modifier.align(Alignment.CenterEnd))
        }
        PlayerSeek(player, duration, track != null, Modifier.padding(top = 18.dp))
        PlayerTransport(player, playing, buffering, track != null)
        PlayerVolume(player, Modifier.padding(top = 14.dp))
    }
}

@Composable
private fun PlayerHeart(track: Track, modifier: Modifier = Modifier) {
    val liked by LibraryHooks.liked.collectAsState()
    val isLiked = track.id in liked
    Box(
        modifier.size(34.dp).clip(CircleShape).clickable(role = androidx.compose.ui.semantics.Role.Button) { LibraryHooks.toggleLike(track) },
        contentAlignment = Alignment.Center
    ) {
        Icon(
            painterResource(if (isLiked) Res.drawable.heart else Res.drawable.heart_outline), stringResource(Res.string.like),
            Modifier.size(20.dp), tint = if (isLiked) Color(0xFFFF5C7A) else White.copy(alpha = 0.72f)
        )
    }
}

/** Elapsed on the left, time remaining on the right; only this reads the position ticks. */
@Composable
internal fun PlayerSeek(player: PlayerController, duration: Double, enabled: Boolean, modifier: Modifier = Modifier) {
    val position by player.position.collectAsState()
    var dragging by remember { mutableStateOf<Float?>(null) }
    val shown = dragging?.let { it * duration } ?: position
    val fraction = if (duration > 0) (shown / duration).toFloat().coerceIn(0f, 1f) else 0f
    Column(modifier.fillMaxWidth()) {
        GlassSlider(
            fraction, enabled = enabled && duration > 0, onChange = { dragging = it },
            onCommit = { player.seek(it * duration); dragging = null }
        )
        Row(Modifier.fillMaxWidth().padding(top = 2.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(formatDuration((shown * 1000).toLong()), color = White.copy(alpha = 0.62f), fontSize = 11.sp)
            Text("-" + formatDuration(((duration - shown).coerceAtLeast(0.0) * 1000).toLong()), color = White.copy(alpha = 0.62f), fontSize = 11.sp)
        }
    }
}

@Composable
private fun PlayerTransport(player: PlayerController, playing: Boolean, buffering: Boolean, enabled: Boolean) {
    val shuffle = Settings.shuffleEnabled
    val repeat = Settings.repeatMode
    Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        TransportButton(Res.drawable.shuffle, stringResource(Res.string.shuffle), 20.dp, if (shuffle) 1f else 0.45f, true) { player.setShuffle(!shuffle) }
        TransportButton(Res.drawable.play_skip_back, stringResource(Res.string.previous_track), 30.dp, 1f, enabled) { player.previous() }
        Box(Modifier.size(64.dp).clip(CircleShape).clickable(enabled = enabled, role = androidx.compose.ui.semantics.Role.Button) { player.togglePlay() }, contentAlignment = Alignment.Center) {
            if (buffering) CircularProgressIndicator(Modifier.size(30.dp), color = White, strokeWidth = 2.5.dp)
            else Icon(
                painterResource(if (playing) Res.drawable.pause else Res.drawable.play),
                stringResource(if (playing) Res.string.pause else Res.string.play), Modifier.size(42.dp), tint = White.copy(alpha = if (enabled) 1f else 0.4f)
            )
        }
        TransportButton(Res.drawable.play_skip_forward, stringResource(Res.string.next_track), 30.dp, 1f, enabled) { player.next() }
        TransportButton(
            when (repeat) { RepeatMode.Off -> Res.drawable.repeat; RepeatMode.All -> Res.drawable.repeat_on; RepeatMode.One -> Res.drawable.repeat_one },
            "Repeat", 20.dp, if (repeat != RepeatMode.Off) 1f else 0.45f, true
        ) { player.cycleRepeat() }
    }
}

@Composable
private fun TransportButton(icon: DrawableResource, label: String, size: Dp, alpha: Float, enabled: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(44.dp).clip(CircleShape).clickable(enabled = enabled, role = androidx.compose.ui.semantics.Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center
    ) { Icon(painterResource(icon), label, Modifier.size(size), tint = White.copy(alpha = alpha)) }
}

@Composable
private fun PlayerVolume(player: PlayerController, modifier: Modifier = Modifier) {
    val muted = Settings.muted
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Icon(
            painterResource(Res.drawable.volume_up), null,
            Modifier.size(14.dp).alpha(if (muted) 0.9f else 0.55f).clip(CircleShape).clickable { player.setMuted(!muted) }, tint = White
        )
        GlassSlider(
            if (muted) 0f else Settings.volume / 100f, enabled = true, knob = true, modifier = Modifier.weight(1f),
            onChange = { player.setVolume((it * 100).toInt()); if (muted) player.setMuted(false) }, onCommit = {}
        )
        Icon(painterResource(Res.drawable.volume_up), null, Modifier.size(18.dp).alpha(0.8f), tint = White)
    }
}

/** A thin white slider that thickens under the pointer; click or drag anywhere on it. */
@Composable
internal fun GlassSlider(
    value: Float, enabled: Boolean, onChange: (Float) -> Unit, onCommit: (Float) -> Unit,
    modifier: Modifier = Modifier, knob: Boolean = false
) {
    val change by androidx.compose.runtime.rememberUpdatedState(onChange)
    val commit by androidx.compose.runtime.rememberUpdatedState(onCommit)
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()
    var pressed by remember { mutableStateOf(false) }
    val thick by animateFloatAsState(if (hovered || pressed) 7f else 4f, tween(120), label = "sliderThick")
    Box(
        modifier.fillMaxWidth().height(20.dp)
            .hoverable(hover)
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown()
                    pressed = true
                    var last = (down.position.x / size.width).coerceIn(0f, 1f)
                    change(last); down.consume()
                    while (true) {
                        val move = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        last = (move.position.x / size.width).coerceIn(0f, 1f)
                        if (!move.pressed) { move.consume(); break }
                        change(last); move.consume()
                    }
                    pressed = false
                    commit(last)
                }
            },
        contentAlignment = Alignment.CenterStart
    ) {
        val v = value.coerceIn(0f, 1f)
        Box(Modifier.fillMaxWidth().height(thick.dp).clip(CircleShape).background(White.copy(alpha = 0.24f))) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(v).background(White.copy(alpha = if (enabled) 0.95f else 0.4f)))
        }
        if (knob && enabled) BoxWithConstraints(Modifier.fillMaxWidth()) {
            Box(Modifier.padding(start = ((maxWidth - 12.dp) * v)).size(12.dp).clip(CircleShape).background(White))
        }
    }
}

/** "17:26  Tue, Dec 8" – the time of day on the player; bigger in the cover view. */
@Composable
private fun PlayerClock(big: Boolean, modifier: Modifier = Modifier) {
    val now by produceState(LocalDateTime.now()) {
        while (true) {
            value = LocalDateTime.now()
            delay(((60 - value.second) * 1000L).coerceAtLeast(500L))
        }
    }
    Row(modifier, verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(if (big) 10.dp else 8.dp)) {
        Text(now.format(TimeFormat), color = White, fontSize = if (big) 38.sp else 15.sp, fontWeight = FontWeight.Bold)
        Text(now.format(DateFormat), color = White.copy(alpha = 0.78f), fontSize = if (big) 16.sp else 14.sp, modifier = Modifier.padding(bottom = if (big) 5.dp else 0.dp))
    }
}

private val TimeFormat: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm")
private val DateFormat: DateTimeFormatter = DateTimeFormatter.ofPattern("EEE, MMM d", java.util.Locale.ENGLISH)

/** Pill with the three views: lyrics, lists, cover only. */
@Composable
private fun ViewSwitcher(view: PlayerView, onView: (PlayerView) -> Unit) {
    Row(
        Modifier.clip(CircleShape).background(Color.Black.copy(alpha = 0.30f)).border(BorderStroke(1.dp, White.copy(alpha = 0.08f)), CircleShape).padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        ViewButton(view == PlayerView.Lyrics, stringResource(Res.string.lyrics), onClick = { onView(PlayerView.Lyrics) }) { c -> Icon(painterResource(Res.drawable.text), null, Modifier.size(16.dp), tint = c) }
        ViewButton(view == PlayerView.List, stringResource(Res.string.up_next), onClick = { onView(PlayerView.List) }) { c -> Icon(painterResource(Res.drawable.list), null, Modifier.size(16.dp), tint = c) }
        ViewButton(view == PlayerView.Cover, "Cover", onClick = { onView(PlayerView.Cover) }) { c -> PictureGlyph(c) }
    }
}

@Composable
private fun ViewButton(selected: Boolean, label: String, onClick: () -> Unit, icon: @Composable (Color) -> Unit) {
    val bg by androidx.compose.animation.animateColorAsState(if (selected) White.copy(alpha = 0.92f) else Color.Transparent, tween(180), label = "viewBg")
    Box(
        Modifier.size(width = 40.dp, height = 30.dp).clip(CircleShape).background(bg)
            .clickable(onClickLabel = label, role = androidx.compose.ui.semantics.Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center
    ) { icon(if (selected) Color(0xFF15161B) else White.copy(alpha = 0.78f)) }
}

/** A small picture icon (frame, sun, hill) for the cover-only view. */
@Composable
private fun PictureGlyph(color: Color) {
    Canvas(Modifier.size(16.dp)) {
        val s = Stroke(1.6.dp.toPx())
        drawRoundRect(color, Offset(1f, 2f), Size(size.width - 2f, size.height - 4f), CornerRadius(3.dp.toPx()), style = s)
        drawCircle(color, 1.8.dp.toPx(), Offset(size.width * 0.34f, size.height * 0.38f))
        val hill = androidx.compose.ui.graphics.Path().apply {
            moveTo(size.width * 0.12f, size.height * 0.80f); lineTo(size.width * 0.42f, size.height * 0.55f)
            lineTo(size.width * 0.62f, size.height * 0.72f); lineTo(size.width * 0.74f, size.height * 0.60f); lineTo(size.width * 0.9f, size.height * 0.80f)
        }
        drawPath(hill, color, style = s)
    }
}

/** Right-hand lists: what played lately, or the queue. */
@Composable
private fun PlayerList(tab: ListTab, onTab: (ListTab) -> Unit) {
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            if (tab == ListTab.Recent) "Recently played" else stringResource(Res.string.up_next),
            color = White, fontSize = 24.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 4.dp)
        )
        Text(
            if (tab == ListTab.Recent) "What played on this PC lately" else "What plays after this",
            color = White.copy(alpha = 0.62f), fontSize = 13.sp, modifier = Modifier.padding(top = 2.dp, bottom = 10.dp)
        )
        Row(Modifier.padding(bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ListChip("Recent", tab == ListTab.Recent) { onTab(ListTab.Recent) }
            ListChip(stringResource(Res.string.up_next), tab == ListTab.UpNext) { onTab(ListTab.UpNext) }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (tab == ListTab.Recent) RecentlyPlayed() else Box(
                Modifier.fillMaxSize().clip(RoundedCornerShape(22.dp)).background(Color.Black.copy(alpha = 0.22f))
            ) { UpNextList() }
        }
    }
}

@Composable
private fun ListChip(label: String, selected: Boolean, onClick: () -> Unit) {
    Text(
        label, color = if (selected) Color(0xFF15161B) else White.copy(alpha = 0.78f), fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.clip(CircleShape).background(if (selected) White.copy(alpha = 0.92f) else White.copy(alpha = 0.10f))
            .clickable(onClick = onClick).padding(horizontal = 14.dp, vertical = 6.dp)
    )
}

@Composable
private fun RecentlyPlayed() {
    val player = LocalPlayer.current
    val playback by player.state.collectAsState()
    val history by Db.library.history(40).collectAsState(initial = emptyList())
    val baseActions = songActions()
    if (history.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text("Your recent listening will show here.", color = White.copy(alpha = 0.66f), textAlign = TextAlign.Center)
        }
        return
    }
    LazyColumn(Modifier.fillMaxSize()) {
        itemsIndexed(history, key = { _, song -> song.id }) { index, song ->
            val track: Track = remember(song) { song.toTrack() }
            val current = playback.current?.id == track.id
            MenuHost({ baseActions(track) }, Modifier.fillMaxWidth(), tint = White.copy(alpha = 0.78f)) { more ->
            Column(Modifier.fillMaxWidth()) {
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
                        .background(if (current) White.copy(alpha = 0.10f) else Color.Transparent)
                        .clickable { player.play(listOf(track)) }.padding(horizontal = 4.dp, vertical = 9.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                    Artwork(track.thumbnailUrl, 54.dp, Modifier.size(54.dp), corner = 9.dp, person = false)
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(track.title, color = White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                        Text(track.artists.orEmpty(), color = White.copy(alpha = 0.62f), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                    }
                    Box(Modifier.width(54.dp), contentAlignment = Alignment.Center) { more() }
                }
                if (index < history.lastIndex) Box(Modifier.fillMaxWidth().height(1.dp).background(White.copy(alpha = 0.08f)))
            }
            }
        }
    }
}

/** What plays next, in the same centred-row style as Recently played; a click plays that song, hovering shows a remove button. */
@Composable
private fun UpNextList() {
    val player = LocalPlayer.current
    val playback by player.state.collectAsState()
    val queue = playback.queue
    val baseActions = songActions()
    val removeLabel = stringResource(Res.string.remove_from_queue)
    val upLabel = stringResource(Res.string.desktop_move_up)
    val downLabel = stringResource(Res.string.desktop_move_down)
    val reorder = rememberReorderState { from, to -> player.move(from, to) }
    if (queue.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text("Nothing is queued.", color = White.copy(alpha = 0.66f), textAlign = TextAlign.Center)
        }
        return
    }
    val listState = androidx.compose.foundation.lazy.rememberLazyListState()
    androidx.compose.runtime.LaunchedEffect(playback.index) { if (playback.index >= 0) listState.animateScrollToItem((playback.index - 1).coerceAtLeast(0)) }
    LazyColumn(Modifier.fillMaxSize(), state = listState) {
        itemsIndexed(queue, key = { i, t -> "$i-${t.id}" }) { index, track ->
            val current = index == playback.index
            val hover = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
            val hovered by hover.collectIsHoveredAsState()
            val queueActions = {
                buildList {
                    if (index != player.state.value.index) add(MenuAction(removeLabel, Res.drawable.remove_circle_outline) { player.removeAt(index) })
                    if (index > 0) add(MenuAction(upLabel, Res.drawable.arrow_up) { player.move(index, index - 1) })
                    if (index in 0 until player.state.value.queue.lastIndex) add(MenuAction(downLabel, Res.drawable.chevron_down) { player.move(index, index + 1) })
                }
            }
            MenuHost({ baseActions(track) + queueActions() }, Modifier.fillMaxWidth().reorderItem(reorder, index), tint = White.copy(alpha = 0.78f)) { more ->
            Column(Modifier.fillMaxWidth()) {
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
                        .background(if (current) White.copy(alpha = 0.10f) else Color.Transparent)
                        .hoverable(hover)
                        .clickable { player.playAt(index) }.padding(horizontal = 4.dp, vertical = 9.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Box(Modifier.width(24.dp), contentAlignment = Alignment.Center) {
                        if (queue.size > 1) ReorderHandle(reorder, index, queue.size, tint = White.copy(alpha = 0.7f))
                    }
                    Artwork(track.thumbnailUrl, 54.dp, Modifier.size(54.dp), corner = 9.dp, person = false)
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(track.title, color = White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                        Text(track.artists.orEmpty(), color = White.copy(alpha = 0.62f), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                    }
                    Box(Modifier.width(40.dp), contentAlignment = Alignment.Center) { more() }
                }
                if (index < queue.lastIndex) Box(Modifier.fillMaxWidth().height(1.dp).background(White.copy(alpha = 0.08f)))
            }
            }
        }
    }
}

/** A-B loop (Spicetify's "Loopy loop"): click to mark A, again to mark B and loop, again to clear. Key: B. */
@Composable
private fun LoopChip(player: PlayerController) {
    val (a, b) = player.abLoop.collectAsState().value
    val active = a != null
    val label = when {
        a == null -> "A–B"
        b == null -> "A " + formatDuration((a * 1000).toLong()) + " → B"
        else -> formatDuration((a * 1000).toLong()) + " – " + formatDuration((b * 1000).toLong())
    }
    Text(
        label, color = if (active) Color(0xFF15161B) else White.copy(alpha = 0.78f), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
        modifier = Modifier.clip(CircleShape)
            .background(if (active) White.copy(alpha = 0.92f) else Color.Black.copy(alpha = 0.30f))
            .clickable(onClickLabel = "A-B loop", role = androidx.compose.ui.semantics.Role.Button) { player.cycleAbLoop() }
            .padding(horizontal = 14.dp, vertical = 8.dp)
    )
}
