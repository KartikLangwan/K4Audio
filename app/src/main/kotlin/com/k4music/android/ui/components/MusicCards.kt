package com.k4music.android.ui.components

import com.k4music.android.preferences.AppearancePreferences
import com.k4music.android.ui.theme.GlassLevel
import com.k4music.android.ui.theme.K4Radius
import com.k4music.android.ui.theme.K4Spacing
import com.k4music.android.ui.theme.brandBrush
import com.k4music.android.ui.theme.k4GlassSurface
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.k4music.app.R
import com.k4music.core.ui.LocalAppearance

private val ArtworkShape = RoundedCornerShape(K4Radius.sm)
private val LocalCoverArt = intArrayOf(
    R.drawable.k4_cover_spectrum,
    R.drawable.k4_cover_bluehour,
    R.drawable.k4_cover_afterglow
)

@Composable
fun MusicArtwork(
    url: Any?,
    modifier: Modifier = Modifier,
    @DrawableRes icon: Int = R.drawable.musical_notes,
    shape: androidx.compose.ui.graphics.Shape = ArtworkShape,
    fallbackSeed: Int = url?.hashCode() ?: 0
) {
    val palette = LocalAppearance.current.colorPalette
    val fallbackArt = if (icon != R.drawable.musical_notes) icon else LocalCoverArt[Math.floorMod(fallbackSeed, LocalCoverArt.size)]
    Box(modifier.clip(shape).background(palette.background2), contentAlignment = Alignment.Center) {
        if (url == null) {
            if (icon != R.drawable.musical_notes) Icon(painterResource(icon), null, Modifier.size(28.dp), tint = palette.textDisabled)
            else Image(painterResource(fallbackArt), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else AsyncImage(
            model = url,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            placeholder = painterResource(fallbackArt),
            error = painterResource(fallbackArt),
            modifier = Modifier.fillMaxSize()
        )
    }
}

@Composable
fun MusicSectionTitle(
    title: String,
    modifier: Modifier = Modifier,
    action: String? = null,
    subtitle: String? = null,
    onAction: () -> Unit = {}
) {
    val palette = LocalAppearance.current.colorPalette
    Row(
        modifier.fillMaxWidth().padding(top = K4Spacing.md, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                color = palette.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            if (subtitle != null) Text(
                subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = palette.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        if (action != null) TextButton(onClick = onAction) {
            Text(action, color = palette.textSecondary, style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
fun FeaturedMusicCard(
    eyebrow: String, title: String, subtitle: String, artwork: Any?, action: String,
    onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true,
    @DrawableRes actionIcon: Int = R.drawable.play
) {
    val palette = LocalAppearance.current.colorPalette
    val liquidGlass = AppearancePreferences.liquidGlass
    Row(
        modifier
            .fillMaxWidth()
            .k4GlassSurface(
                palette.accent, palette.isDark, radius = K4Radius.md,
                level = GlassLevel.Nested,
                sheen = liquidGlass && AppearancePreferences.glassSheen,
                alphaOverride = if (liquidGlass) null else 1f
            )
            .padding(K4Spacing.md),
        horizontalArrangement = Arrangement.spacedBy(K4Spacing.md),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(eyebrow, style = MaterialTheme.typography.labelSmall, color = palette.accent, fontWeight = FontWeight.SemiBold)
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                color = palette.text,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = palette.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(4.dp))
            Button(
                onClick,
                enabled = enabled,
                // The K4 gradient behind a see-through button, like every Play button in the app.
                colors = ButtonDefaults.buttonColors(containerColor = Color.Transparent, contentColor = Color.White),
                shape = CircleShape,
                modifier = Modifier.background(brandBrush(palette.accent), CircleShape)
            ) {
                Icon(painterResource(actionIcon), null, Modifier.size(18.dp))
                Text(action, Modifier.padding(start = 6.dp), maxLines = 1)
            }
        }
        MusicArtwork(artwork, Modifier.size(112.dp), shape = RoundedCornerShape(K4Radius.md), fallbackSeed = title.hashCode())
    }
}

/** A square artwork card for horizontal shelves; the playing song is outlined in the accent. */
@Composable
fun MusicTile(
    title: String,
    subtitle: String,
    artwork: Any?,
    playing: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    enabled: Boolean = true,
    size: Dp = 140.dp,
    disc: Boolean = false
) {
    val palette = LocalAppearance.current.colorPalette
    // disc: a round cover with a centre hole, the PC app's "Recently played" look.
    val shape = if (disc) CircleShape else ArtworkShape
    Column(
        Modifier
            .width(size)
            .clip(RoundedCornerShape(K4Radius.sm))
            .combinedClickable(enabled = enabled, role = Role.Button, onClick = onClick, onLongClick = onLongClick),
        verticalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        Box(contentAlignment = Alignment.Center) {
            MusicArtwork(
                artwork,
                Modifier
                    .size(size)
                    .border(if (playing) 2.dp else 0.dp, if (playing) palette.accent else Color.Transparent, shape),
                shape = shape,
                fallbackSeed = title.hashCode()
            )
            if (disc) Box(Modifier.size(size * 0.12f).clip(CircleShape).background(palette.background0))
            if (playing) Box(
                Modifier
                    .align(Alignment.BottomEnd)
                    .padding(8.dp)
                    .size(28.dp)
                    .clip(CircleShape)
                    .background(palette.accent),
                contentAlignment = Alignment.Center
            ) {
                MusicBars(color = palette.onAccent, modifier = Modifier.height(12.dp))
            }
        }
        Text(
            title,
            style = MaterialTheme.typography.titleSmall,
            color = if (playing) palette.accent else palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 4.dp)
        )
        if (subtitle.isNotBlank()) Text(
            subtitle,
            style = MaterialTheme.typography.bodySmall,
            color = palette.textSecondary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

/** A compact quick-access tile for the Home grid. */
@Composable
fun MusicShortcut(title: String, @DrawableRes icon: Int, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val palette = LocalAppearance.current.colorPalette
    val liquidGlass = AppearancePreferences.liquidGlass
    Row(
        modifier
            .k4GlassSurface(
                palette.accent, palette.isDark, radius = K4Radius.md,
                level = GlassLevel.Nested,
                sheen = liquidGlass && AppearancePreferences.glassSheen,
                alphaOverride = if (liquidGlass) null else 1f
            )
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 62.dp)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Box(
            Modifier
                .size(36.dp)
                .clip(RoundedCornerShape(K4Radius.sm))
                .background(palette.accent.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center
        ) {
            Icon(painterResource(icon), null, Modifier.size(18.dp), tint = palette.accent)
        }
        Text(
            title,
            style = MaterialTheme.typography.labelLarge,
            color = palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
fun BrowseCategoryCard(title: String, subtitle: String, color: Color, onClick: () -> Unit, modifier: Modifier = Modifier, @DrawableRes art: Int? = null) {
    val palette = LocalAppearance.current.colorPalette
    Box(
        modifier
            .clip(RoundedCornerShape(K4Radius.md))
            .background(palette.background1)
            .background(Brush.linearGradient(listOf(color.copy(alpha = .38f), color.copy(alpha = .06f))))
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 92.dp)
    ) {
        // A small shaded picture in the corner (webp, ~3 KB), tilted like a sticker.
        if (art != null) Image(
            painterResource(art), null,
            Modifier.align(Alignment.BottomEnd).padding(end = 4.dp, bottom = 2.dp).size(46.dp).rotate(14f)
        )
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = palette.text, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (subtitle.isNotBlank()) Text(subtitle, Modifier.padding(end = if (art != null) 36.dp else 0.dp), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
fun MusicEmptyState(title: String, message: String, @DrawableRes icon: Int = R.drawable.musical_notes, action: String? = null, onAction: () -> Unit = {}) {
    val palette = LocalAppearance.current.colorPalette
    Column(
        Modifier.fillMaxWidth().padding(horizontal = K4Spacing.lg, vertical = K4Spacing.xl),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        if (icon == R.drawable.musical_notes) Image(painterResource(R.drawable.art_music), null, Modifier.size(72.dp))
        else Box(
            Modifier.size(64.dp).clip(CircleShape).background(palette.accent.copy(alpha = 0.14f)),
            contentAlignment = Alignment.Center
        ) {
            Icon(painterResource(icon), null, Modifier.size(28.dp), tint = palette.accent)
        }
        Text(title, style = MaterialTheme.typography.titleMedium, color = palette.text, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
        Text(message, style = MaterialTheme.typography.bodySmall, color = palette.textSecondary, textAlign = TextAlign.Center)
        if (action != null) Button(
            onClick = onAction,
            colors = ButtonDefaults.buttonColors(containerColor = palette.accent, contentColor = palette.onAccent),
            shape = CircleShape,
            modifier = Modifier.padding(top = 6.dp)
        ) {
            Text(action)
        }
    }
}

/** Placeholder for a horizontal shelf of [MusicTile]s while it loads. */
@Composable
fun ShelfSkeleton(modifier: Modifier = Modifier, count: Int = 3, size: Dp = 140.dp) {
    val palette = LocalAppearance.current.colorPalette
    ShimmerHost(modifier) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            repeat(count) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(Modifier.size(size).clip(ArtworkShape).background(palette.background2))
                    Box(Modifier.width(size * 0.8f).height(12.dp).clip(CircleShape).background(palette.background2))
                    Box(Modifier.width(size * 0.5f).height(10.dp).clip(CircleShape).background(palette.background2))
                }
            }
        }
    }
}
