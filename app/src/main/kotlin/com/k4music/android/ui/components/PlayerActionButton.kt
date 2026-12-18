package com.k4music.android.ui.components

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import android.view.HapticFeedbackConstants
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.ui.platform.LocalView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.k4music.app.R
import com.k4music.android.ui.theme.K4Motion
import com.k4music.android.ui.theme.LocalReduceMotion
import com.k4music.android.ui.theme.brandBrush
import com.k4music.core.ui.LocalAppearance

@Composable
fun PressFeedbackIconButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit
) {
    val palette = LocalAppearance.current.colorPalette
    val reduced = LocalReduceMotion.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val background by animateColorAsState(
        if (pressed) palette.accent.copy(alpha = 0.30f) else Color.Transparent,
        tween(70), label = "player press"
    )
    val pressScale by animateFloatAsState(
        if (pressed) 0.98f else 1f,
        K4Motion.spec(K4Motion.fast, reduced), label = "player press scale"
    )
    val view = LocalView.current
    IconButton(
        onClick = {
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
            onClick()
        },
        modifier = modifier.graphicsLayer {
            scaleX = pressScale
            scaleY = pressScale
        },
        interactionSource = interaction,
        colors = IconButtonDefaults.iconButtonColors(containerColor = background),
        content = content
    )
}

/** Every player action has the same visible press feedback, including momentary actions. */
@Composable
fun PlayerActionButton(
    @DrawableRes icon: Int,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    toggle: Boolean = false,
    filled: Boolean = false,
    loading: Boolean = false,
    enabled: Boolean = true,
    buttonSize: Dp = 48.dp,
    iconSize: Dp = 24.dp,
    tint: Color = Color.Unspecified
) {
    val palette = LocalAppearance.current.colorPalette
    val reduced = LocalReduceMotion.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val pressScale by animateFloatAsState(
        if (pressed && enabled) (if (filled) 0.94f else 0.98f) else 1f,
        K4Motion.spec(K4Motion.fast, reduced), label = "action press scale"
    )
    // Filled = the play button: the K4 ribbon gradient (as on PC), darkened while pressed.
    val background by animateColorAsState(
        if (pressed && enabled) {
            if (filled) Color.Black.copy(alpha = 0.18f) else palette.accent
        } else if (filled) Color.Transparent else if (active) palette.accent.copy(alpha = 0.14f) else Color.Transparent,
        tween(70), label = "action background"
    )
    val foreground by animateColorAsState(
        if (filled) Color.White
        else if (pressed && enabled) palette.onAccent
        else if (tint != Color.Unspecified) tint else if (active) palette.accent else palette.text,
        tween(70), label = "action foreground"
    )
    val loadingLabel = stringResource(R.string.loading_music)
    val view = LocalView.current
    IconButton(
        onClick = {
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
            onClick()
        },
        enabled = enabled,
        interactionSource = interaction,
        colors = IconButtonDefaults.iconButtonColors(containerColor = background, contentColor = foreground),
        modifier = modifier
            .size(buttonSize)
            .then(if (filled) Modifier.background(brandBrush(palette.accent), CircleShape) else Modifier)
            .graphicsLayer {
                scaleX = pressScale
                scaleY = pressScale
            }
            .semantics { if (toggle) selected = active }
    ) {
        if (loading) CircularProgressIndicator(
            Modifier.size(iconSize).semantics { contentDescription = loadingLabel },
            color = foreground, strokeWidth = 2.dp
        ) else AnimatedContent(
            targetState = icon,
            transitionSpec = {
                (fadeIn(K4Motion.spec(140, reduced)) + scaleIn(K4Motion.spec(140, reduced), initialScale = 0.9f)) togetherWith fadeOut(K4Motion.spec(90, reduced))
            },
            label = "action icon"
        ) { currentIcon ->
            Icon(painterResource(currentIcon), label, Modifier.size(iconSize), tint = foreground)
        }
    }
}
