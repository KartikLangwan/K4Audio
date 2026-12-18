package com.k4music.android.ui.theme

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.k4music.android.preferences.GlassBlurLevel

object K4Spacing {
    val xs = 4.dp
    val sm = 8.dp
    val md = 16.dp
    val lg = 24.dp
    val xl = 32.dp
    val screen = md
    val settingsRow = 60.dp
    val settingsRowCompact = 50.dp
}

object K4Radius {
    val sm = 12.dp
    val md = 18.dp
    val lg = 24.dp
    val xl = 28.dp
}

object GlassBlur {
    val subtle = 12.dp
    val standard = 20.dp
}

/** Radius for the player artwork/lyrics background blur, chosen by the Blur level setting (API 31+ only). */
val GlassBlurLevel.artworkBlurRadius: Dp
    get() = when (this) {
        GlassBlurLevel.Subtle -> GlassBlur.subtle
        GlassBlurLevel.Standard -> GlassBlur.standard
    }

enum class GlassLevel {
    Shell,
    Nested
}

object K4Motion {
    const val fast = 120
    const val base = 180
    const val slow = 220

    fun spec(durationMillis: Int, reduced: Boolean): FiniteAnimationSpec<Float> =
        if (reduced) snap() else tween(durationMillis, easing = FastOutSlowInEasing)

    fun spec(reduced: Boolean): FiniteAnimationSpec<Float> = spec(base, reduced)
}

object K4Type {
    val trackingLabel = 0.4.sp
}
