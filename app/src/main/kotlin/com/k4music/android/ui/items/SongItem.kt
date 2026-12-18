package com.k4music.android.ui.items

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.media3.common.MediaItem
import com.k4music.app.R
import com.k4music.android.models.Song
import com.k4music.android.preferences.AppearancePreferences
import com.k4music.android.ui.components.themed.TextPlaceholder
import com.k4music.android.ui.theme.K4Motion
import com.k4music.android.ui.theme.K4Radius
import com.k4music.android.ui.theme.K4Spacing
import com.k4music.android.ui.theme.LocalReduceMotion
import com.k4music.android.utils.artistNames
import com.k4music.android.utils.medium
import com.k4music.android.utils.secondary
import com.k4music.android.utils.semiBold
import com.k4music.android.utils.songArtwork
import com.k4music.android.utils.thumbnail
import com.k4music.core.ui.LocalAppearance
import com.k4music.core.ui.shimmer
import com.k4music.core.ui.utils.px
import com.k4music.core.ui.utils.songBundle
import com.k4music.providers.innertube.Innertube
import coil3.compose.AsyncImage

private val LocalSongArtwork = intArrayOf(
    R.drawable.k4_cover_spectrum,
    R.drawable.k4_cover_bluehour,
    R.drawable.k4_cover_afterglow
)

@Composable
fun SongItem(
    song: Innertube.SongItem,
    thumbnailSize: Dp,
    modifier: Modifier = Modifier,
    showDuration: Boolean = true,
    clip: Boolean = true,
    isPlaying: Boolean = false,
    hideExplicit: Boolean = AppearancePreferences.hideExplicit
) = SongItem(
    modifier = modifier,
    thumbnailUrl = song.thumbnail?.size(thumbnailSize.px),
    title = song.info?.name,
    authors = song.authors.artistNames(),
    duration = song.durationText,
    explicit = song.explicit,
    thumbnailSize = thumbnailSize,
    showDuration = showDuration,
    clip = clip,
    isPlaying = isPlaying,
    hideExplicit = hideExplicit
)

@Composable
fun SongItem(
    song: MediaItem,
    thumbnailSize: Dp,
    modifier: Modifier = Modifier,
    onThumbnailContent: (@Composable BoxScope.() -> Unit)? = null,
    trailingContent: (@Composable () -> Unit)? = null,
    showDuration: Boolean = true,
    clip: Boolean = true,
    isPlaying: Boolean = false,
    hideExplicit: Boolean = AppearancePreferences.hideExplicit
) {
    val extras = remember(song) { song.mediaMetadata.extras?.songBundle }

    SongItem(
        modifier = modifier,
        thumbnailUrl = songArtwork(song.mediaId, song.mediaMetadata.artworkUri?.toString())?.thumbnail(thumbnailSize.px),
        title = song.mediaMetadata.title?.toString(),
        authors = com.k4music.android.utils.localFileSubtitle(song.mediaId, song.mediaMetadata.artist?.toString()),
        duration = extras?.durationText,
        explicit = extras?.explicit == true,
        thumbnailSize = thumbnailSize,
        onThumbnailContent = onThumbnailContent,
        trailingContent = trailingContent,
        showDuration = showDuration,
        clip = clip,
        isPlaying = isPlaying,
        hideExplicit = hideExplicit
    )
}

@Composable
fun SongItem(
    song: Song,
    thumbnailSize: Dp,
    modifier: Modifier = Modifier,
    index: Int? = null,
    onThumbnailContent: @Composable (BoxScope.() -> Unit)? = null,
    trailingContent: @Composable (() -> Unit)? = null,
    showDuration: Boolean = true,
    clip: Boolean = true,
    isPlaying: Boolean = false,
    hideExplicit: Boolean = AppearancePreferences.hideExplicit
) = SongItem(
    modifier = modifier,
    index = index,
    thumbnailUrl = songArtwork(song.id, song.thumbnailUrl)?.thumbnail(thumbnailSize.px),
    title = song.title,
    authors = com.k4music.android.utils.localFileSubtitle(song.id, song.artistsText),
    duration = song.durationText,
    explicit = song.explicit,
    thumbnailSize = thumbnailSize,
    onThumbnailContent = onThumbnailContent,
    trailingContent = trailingContent,
    showDuration = showDuration,
    clip = clip,
    isPlaying = isPlaying,
    hideExplicit = hideExplicit
)

@Composable
private fun SongItem(
    thumbnailUrl: String?,
    title: String?,
    authors: String?,
    duration: String?,
    explicit: Boolean,
    thumbnailSize: Dp,
    modifier: Modifier = Modifier,
    index: Int? = null,
    onThumbnailContent: @Composable (BoxScope.() -> Unit)? = null,
    trailingContent: @Composable (() -> Unit)? = null,
    showDuration: Boolean = true,
    clip: Boolean = true,
    isPlaying: Boolean = false,
    hideExplicit: Boolean = AppearancePreferences.hideExplicit
) {
    val [colorPalette, typography, _, thumbnailShape] = LocalAppearance.current
    val fallbackArtwork = LocalSongArtwork[Math.floorMod(title?.hashCode() ?: 0, LocalSongArtwork.size)]

    SongItem(
        title = title,
        authors = authors,
        duration = duration,
        explicit = explicit,
        thumbnailSize = thumbnailSize,
        thumbnailContent = {
            Box(
                modifier = Modifier
                    .clip(thumbnailShape)
                    .background(colorPalette.background1)
                    .fillMaxSize()
            ) {
                if (thumbnailUrl == null) {
                    Image(painterResource(fallbackArtwork), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                } else AsyncImage(
                    model = thumbnailUrl,
                    placeholder = painterResource(fallbackArtwork),
                    error = painterResource(fallbackArtwork),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )

                if (index != null) {
                    Box(
                        modifier = Modifier
                            .background(color = Color.Black.copy(alpha = 0.75f))
                            .fillMaxSize()
                    )
                    BasicText(
                        text = "${index + 1}",
                        style = typography.xs.semiBold.copy(color = Color.White),
                        modifier = Modifier.align(Alignment.Center)
                    )
                }
            }

            onThumbnailContent?.invoke(this)
        },
        modifier = modifier,
        trailingContent = trailingContent,
        showDuration = showDuration,
        clip = clip,
        isPlaying = isPlaying,
        hideExplicit = hideExplicit
    )
}

@Composable
private fun SongItem(
    title: String?,
    authors: String?,
    duration: String?,
    explicit: Boolean,
    thumbnailSize: Dp,
    thumbnailContent: @Composable BoxScope.() -> Unit,
    modifier: Modifier = Modifier,
    trailingContent: @Composable (() -> Unit)? = null,
    showDuration: Boolean = true,
    clip: Boolean = true,
    isPlaying: Boolean = false,
    hideExplicit: Boolean = AppearancePreferences.hideExplicit
) {
    val (palette, typography) = LocalAppearance.current
    val backgroundColor by animateColorAsState(
        if (isPlaying) palette.accent.copy(alpha = 0.12f) else Color.Transparent,
        label = "activeSong"
    )
    if (hideExplicit && explicit) return
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        // The playing-song highlight floats 8 dp inside the screen edges; the content stays at 16 dp.
        modifier = modifier.fillMaxWidth()
            .padding(horizontal = K4Spacing.sm)
            .let { if (clip) it.clip(RoundedCornerShape(K4Radius.md)) else it }
            .background(backgroundColor).padding(horizontal = K4Spacing.sm, vertical = 10.dp)
    ) {
        // Round "disc" covers, as in the PC app.
        Box(Modifier.size(thumbnailSize).clip(CircleShape), content = thumbnailContent)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (isPlaying) {
                    MiniEqualizerBars(color = palette.accent)
                }
                BasicText(
                    text = title.orEmpty(),
                    style = typography.s.semiBold.copy(color = if (isPlaying) palette.accent else palette.text),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false)
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                BasicText(
                    text = authors.orEmpty(),
                    style = typography.xs.secondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false)
                )
                if (explicit) Image(
                    painterResource(R.drawable.explicit), null,
                    colorFilter = ColorFilter.tint(palette.textSecondary),
                    modifier = Modifier.size(14.dp)
                )
            }
        }
        if (showDuration && !duration.isNullOrBlank()) BasicText(
            duration, style = typography.xxs.secondary.medium, maxLines = 1
        )
        trailingContent?.invoke()
    }
}

@Composable
fun SongItemPlaceholder(
    thumbnailSize: Dp,
    modifier: Modifier = Modifier
) = ItemContainer(
    alternative = false,
    thumbnailSize = thumbnailSize,
    modifier = modifier
) {
    val [colorPalette, _, _, thumbnailShape] = LocalAppearance.current

    Spacer(
        modifier = Modifier
            .background(color = colorPalette.shimmer, shape = thumbnailShape)
            .size(thumbnailSize)
    )

    ItemInfoContainer {
        TextPlaceholder()
        TextPlaceholder()
    }
}

/**
 * Three lightweight GPU-animated equalizer bars indicating the actively playing song.
 * Built with zero heap allocations in the draw phase.
 */
@Composable
fun MiniEqualizerBars(
    color: Color = LocalAppearance.current.colorPalette.accent,
    modifier: Modifier = Modifier
) {
    val reduced = LocalReduceMotion.current

    // Reduce motion: still bars, no transition ticking at all.
    if (reduced) {
        Canvas(modifier.size(width = 16.dp, height = 14.dp)) {
            drawEqBars(color, 0.62f, 0.57f, 0.70f)
        }
        return
    }

    val transition = rememberInfiniteTransition(label = "eqBars")
    val h1 by transition.animateFloat(
        initialValue = 0.3f,
        targetValue = 0.95f,
        animationSpec = infiniteRepeatable(
            animation = tween(300, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "h1"
    )
    val h2 by transition.animateFloat(
        initialValue = 0.9f,
        targetValue = 0.25f,
        animationSpec = infiniteRepeatable(
            animation = tween(380, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "h2"
    )
    val h3 by transition.animateFloat(
        initialValue = 0.4f,
        targetValue = 1.0f,
        animationSpec = infiniteRepeatable(
            animation = tween(260, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "h3"
    )

    Canvas(modifier.size(width = 16.dp, height = 14.dp)) {
        drawEqBars(color, h1, h2, h3)
    }
}

private fun DrawScope.drawEqBars(color: Color, vararg factors: Float) {
    val barWidth = 3.dp.toPx()
    val spacing = 2.dp.toPx()
    val totalH = size.height

    factors.forEachIndexed { i, factor ->
        val barH = (totalH * factor).coerceAtLeast(3.dp.toPx())
        val x = i * (barWidth + spacing)
        val y = totalH - barH
        drawRoundRect(
            color = color,
            topLeft = Offset(x, y),
            size = Size(barWidth, barH),
            cornerRadius = CornerRadius(barWidth / 2, barWidth / 2)
        )
    }
}
