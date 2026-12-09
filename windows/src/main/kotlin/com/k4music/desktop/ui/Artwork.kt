package com.k4music.desktop.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.compose.AsyncImage
import coil3.disk.DiskCache
import coil3.memory.MemoryCache
import coil3.network.ktor3.KtorNetworkFetcherFactory
import coil3.request.ImageRequest
import coil3.request.crossfade
import com.k4music.desktop.AppPaths
import com.k4music.desktop.prefs.Settings
import com.k4music.desktop.res.Res
import com.k4music.desktop.res.k4_cover_afterglow
import com.k4music.desktop.res.k4_cover_bluehour
import com.k4music.desktop.res.k4_cover_spectrum
import com.k4music.desktop.res.person
import okio.Path.Companion.toOkioPath
import org.jetbrains.compose.resources.painterResource

private val LocalCoverArt = listOf(Res.drawable.k4_cover_spectrum, Res.drawable.k4_cover_bluehour, Res.drawable.k4_cover_afterglow)

/** One image loader for the app: memory cache plus a 256 MB disk cache in K4 Audio's local folder. */
fun k4ImageLoader(context: PlatformContext) = ImageLoader.Builder(context)
    .components { add(KtorNetworkFetcherFactory()) }
    .memoryCache { MemoryCache.Builder().maxSizePercent(context, 0.10).build() }
    .diskCache { DiskCache.Builder().directory(AppPaths.imageCache.toOkioPath()).maxSizeBytes(256L * 1024 * 1024).build() }
    .crossfade(true)
    .build()

/**
 * Square cover art or circular artist avatar with placeholder while loading or when there is none.
 * [person]: an artist (person placeholder, glow ring); false for round song "discs".
 */
@Composable
fun Artwork(url: String?, size: Dp, modifier: Modifier = Modifier, corner: Dp = 8.dp, person: Boolean = corner >= 100.dp) {
    val isCircle = corner >= 100.dp
    val shape = if (isCircle) CircleShape else RoundedCornerShape(corner * (Settings.cornerRadius.coerceIn(4, 40) / 22f))
    val colors = MaterialTheme.colorScheme
    val targetPixels = with(LocalDensity.current) { size.roundToPx().coerceAtLeast(1) }
    val fallback = LocalCoverArt[Math.floorMod(url?.hashCode() ?: 0, LocalCoverArt.size)]
    val request = remember(url, targetPixels) {
        url?.let { ImageRequest.Builder(PlatformContext.INSTANCE).data(it).size(targetPixels).build() }
    }
    val glowBorder = if (person && Settings.artistGlow) {
        Modifier.border(
            2.dp,
            Brush.sweepGradient(
                listOf(
                    colors.primary.copy(alpha = 0.85f),
                    colors.tertiary.copy(alpha = 0.55f),
                    colors.primary.copy(alpha = 0.85f)
                )
            ),
            CircleShape
        )
    } else Modifier

    Box(
        modifier
            .then(glowBorder)
            .clip(shape)
            .background(colors.surfaceContainerHigh),
        contentAlignment = Alignment.Center
    ) {
        if (person) {
            Icon(
                painterResource(Res.drawable.person),
                null,
                tint = colors.onSurfaceVariant.copy(alpha = 0.5f),
                modifier = Modifier.padding(size / 3).fillMaxSize()
            )
        } else if (url == null) {
            Image(painterResource(fallback), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        if (request != null) AsyncImage(
            model = request,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            placeholder = if (person) painterResource(Res.drawable.person) else painterResource(fallback),
            error = if (person) painterResource(Res.drawable.person) else painterResource(fallback),
            modifier = Modifier.fillMaxSize()
        )
    }
}
