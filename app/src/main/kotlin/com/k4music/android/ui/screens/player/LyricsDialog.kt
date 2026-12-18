package com.k4music.android.ui.screens.player

import android.os.Build
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.k4music.android.Database
import com.k4music.android.LocalPlayerServiceBinder
import com.k4music.android.preferences.AppearancePreferences
import com.k4music.android.preferences.PlayerPreferences
import com.k4music.android.ui.modifiers.PinchDirection
import com.k4music.android.ui.modifiers.onSwipe
import com.k4music.android.ui.modifiers.pinchToToggle
import com.k4music.android.ui.theme.LocalReduceMotion
import com.k4music.android.ui.theme.artworkBlurRadius
import com.k4music.android.utils.FullScreenState
import com.k4music.android.utils.forceSeekToNext
import com.k4music.android.utils.forceSeekToPrevious
import com.k4music.android.utils.thumbnail
import com.k4music.android.utils.windowState
import com.k4music.core.ui.LocalAppearance
import com.k4music.core.ui.utils.px
import coil3.compose.AsyncImage

@Composable
fun LyricsDialog(
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) = Dialog(onDismissRequest = onDismiss) {
    val currentOnDismiss by rememberUpdatedState(onDismiss)

    FullScreenState(shown = PlayerPreferences.lyricsShowSystemBars)

    val [colorPalette, _, _, thumbnailShape] = LocalAppearance.current

    val player = LocalPlayerServiceBinder.current?.player ?: return@Dialog
    val [window, error] = windowState()

    val reduced = LocalReduceMotion.current
    // Real blur is only safe on API 31+; below that the artwork gets a dark scrim instead
    // (mirrors Thumbnail.kt). Radius comes from the Blur level setting.
    val blurSupported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val blurRadius = AppearancePreferences.glassBlurLevel.artworkBlurRadius

    LaunchedEffect(window, error) {
        if (window == null || error != null) currentOnDismiss()
    }

    window ?: return@Dialog

    AnimatedContent(
        targetState = window,
        transitionSpec = {
            if (initialState.mediaItem.mediaId == targetState.mediaItem.mediaId)
                return@AnimatedContent ContentTransform(
                    targetContentEnter = EnterTransition.None,
                    initialContentExit = ExitTransition.None
                )

            val direction = if (targetState.firstPeriodIndex > initialState.firstPeriodIndex)
                AnimatedContentTransitionScope.SlideDirection.Left
            else AnimatedContentTransitionScope.SlideDirection.Right

            val slideSpec: FiniteAnimationSpec<IntOffset> = if (reduced) snap() else tween(500)

            ContentTransform(
                targetContentEnter = slideIntoContainer(
                    towards = direction,
                    animationSpec = slideSpec
                ),
                initialContentExit = slideOutOfContainer(
                    towards = direction,
                    animationSpec = slideSpec
                ),
                sizeTransform = null
            )
        },
        label = ""
    ) { currentWindow ->
        BoxWithConstraints(
            modifier = modifier
                .padding(all = 36.dp)
                .padding(vertical = 32.dp)
                .clip(thumbnailShape)
                .fillMaxSize()
                .background(colorPalette.background1)
                .pinchToToggle(
                    direction = PinchDirection.In,
                    threshold = 0.9f,
                    onPinch = { onDismiss() }
                )
                .onSwipe(
                    onSwipeLeft = {
                        player.forceSeekToNext()
                    },
                    onSwipeRight = {
                        player.seekToDefaultPosition()
                        player.forceSeekToPrevious()
                    }
                )
        ) {
            if (currentWindow.mediaItem.mediaMetadata.artworkUri != null) {
                AsyncImage(
                    model = currentWindow.mediaItem.mediaMetadata.artworkUri?.thumbnail((maxHeight - 64.dp).px),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .fillMaxSize()
                        .background(colorPalette.background0)
                        .then(if (blurSupported) Modifier.blur(radius = blurRadius) else Modifier)
                )

                // API < 31: Modifier.blur no-ops, so dim the artwork for lyric contrast instead.
                if (!blurSupported) Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.55f))
                )
            }

            Lyrics(
                mediaId = currentWindow.mediaItem.mediaId,
                isDisplayed = true,
                onDismiss = { },
                mediaMetadataProvider = currentWindow.mediaItem::mediaMetadata,
                durationProvider = player::getDuration,
                ensureSongInserted = { Database.insert(currentWindow.mediaItem) },
                onMenuLaunch = onDismiss,
                modifier = Modifier.height(maxHeight),
                shouldKeepScreenAwake = false, // otherwise the keepScreenOn flag resets after dialog closes
                shouldUpdateLyrics = false
            )
        }
    }
}
