package com.k4music.desktop.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp
import com.k4music.desktop.prefs.Settings

/**
 * Liquid glass, kept cheap on purpose: the app draws in software mode, where blur filters are slow, so the
 * glass look is made of things that cost almost nothing: a soft sheen across the top-left of a panel, a light
 * edge that fades round it, and a faint tint of the playing cover. No blur anywhere.
 */

/** The playing cover's colour, for tinting panels (provided once at the top of the window). */
val LocalPanelTint = compositionLocalOf { Color.Unspecified }

/** How the window is being drawn right now (read from the window once it exists). */
object Graphics {
    /** "Direct3D", "OpenGL", "Software"... */
    var name by androidx.compose.runtime.mutableStateOf("Starting...")
    /** True when drawing on the CPU: heavier effects ease off by themselves so the interface stays fluid. */
    var software by androidx.compose.runtime.mutableStateOf(false)
}

/** 0..1, how strongly panels shine (Settings → Appearance → Panels). 0 means flat. Eases off when drawing on the CPU. */
fun glassLevel(): Float =
    if (Settings.glassmorphism) Settings.glassStrength.coerceIn(0, 100) / 100f * (if (Graphics.software) 0.6f else 1f) else 0f

/** Whether small motions (press, hover, page change) play. */
fun microMotion(): Boolean = Settings.microAnimations && !Settings.reducedMotion

/** A 1 dp light edge, bright at the top-left and fading, like light catching the rim of glass. */
@Composable
fun glassRim(): BorderStroke? {
    val level = glassLevel()
    if (level <= 0f || Settings.oledBlack) return null
    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    val colors = if (dark) listOf(
        Color.White.copy(alpha = 0.08f + 0.34f * level), Color.White.copy(alpha = 0.03f), Color.White.copy(alpha = 0.05f + 0.14f * level)
    ) else listOf(
        Color.White.copy(alpha = 0.95f), Color.Black.copy(alpha = 0.05f * level), Color.Black.copy(alpha = 0.04f + 0.06f * level)
    )
    return BorderStroke(1.dp, Brush.linearGradient(colors, start = Offset.Zero, end = Offset(600f, 600f)))
}

/** A soft sheen over the top-left of a panel, clipped to [shape]; one gradient, drawn over the content. */
@Composable
fun Modifier.glassSheen(shape: Shape): Modifier {
    val level = glassLevel()
    if (level <= 0f) return this
    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    val strength = (if (dark) 0.15f else 0.45f) * level
    return this.clip(shape).drawWithContent {
        drawContent()
        drawRect(
            Brush.linearGradient(
                0f to Color.White.copy(alpha = strength), 0.62f to Color.Transparent,
                start = Offset.Zero, end = Offset(size.width * 0.65f, size.height)
            )
        )
    }
}

/** The window's panels: rounded glass over the backdrop. */
@Composable
fun GlassPanel(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val shape = panelShape()
    Surface(shape = shape, color = panelColor(), border = panelBorder(), modifier = modifier.glassSheen(shape), content = content)
}

/** Presses sink a little and spring back; does nothing when small animations are off. */
@Composable
fun Modifier.pressScale(interaction: InteractionSource, pressed: Float = 0.96f): Modifier {
    if (!microMotion()) return this
    val down by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (down) pressed else 1f, spring(dampingRatio = 0.55f, stiffness = 700f), label = "press")
    return this.graphicsLayer { scaleX = scale; scaleY = scale }
}
