package com.k4music.android.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.k4music.android.preferences.AppearancePreferences
import com.k4music.android.ui.theme.GlassLevel
import com.k4music.android.ui.theme.k4GlassSurface
import com.k4music.core.ui.LocalAppearance

/**
 * The app's card surface, delegating to the one [k4GlassSurface] implementation.
 * [backgroundAlpha] below 1f overrides the level's fill alpha; 1f (the default) uses the level.
 * [elevation] above 0dp adds a shadow (shell surfaces only, per the redesign plan).
 * With liquidGlass off this renders as the old opaque background1 panel.
 */
@Composable
fun GlassPanel(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(20.dp),
    elevation: Dp = 0.dp,
    backgroundAlpha: Float = 1f,
    borderAlpha: Float = 0.06f,
    level: GlassLevel = GlassLevel.Shell,
    content: @Composable () -> Unit
) {
    val palette = LocalAppearance.current.colorPalette
    val liquidGlass = AppearancePreferences.liquidGlass
    val alphaOverride = when {
        !liquidGlass -> 1f
        backgroundAlpha < 1f -> backgroundAlpha.coerceIn(0f, 1f)
        else -> null
    }
    val rimScale = (borderAlpha / 0.16f).coerceIn(0f, 1f)
    val withElevation = if (elevation > 0.dp) modifier.shadow(elevation, shape) else modifier
    Box(
        modifier = withElevation.k4GlassSurface(
            accent = palette.accent,
            dark = palette.isDark,
            shape = shape,
            level = level,
            sheen = liquidGlass && AppearancePreferences.glassSheen,
            alphaOverride = alphaOverride,
            baseColor = palette.background1,
            rimScale = rimScale
        )
    ) { content() }
}
