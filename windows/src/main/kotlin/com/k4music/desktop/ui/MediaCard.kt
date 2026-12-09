package com.k4music.desktop.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.CircleShape

/** Album / playlist / artist tile. Artists are round; hovering lifts the art slightly. */
@Composable
fun MediaCard(
    title: String,
    subtitle: String?,
    image: String?,
    modifier: Modifier = Modifier,
    circle: Boolean = false,
    disc: Boolean = false,
    actions: (() -> List<MenuAction>)? = null,
    onClick: () -> Unit
) {
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val pressed by interaction.collectIsPressedAsState()
    // Hover lifts the art, a press sinks it; both with a little spring.
    val scale by animateFloatAsState(
        if (!microMotion()) 1f else if (pressed) 0.98f else if (hovered) 1.05f else 1f,
        androidx.compose.animation.core.spring(dampingRatio = 0.85f, stiffness = 380f), label = "cardScale"
    )
    if (actions != null) {
        MenuHost(actions, modifier, tint = androidx.compose.ui.graphics.Color.White) { more ->
            Box {
                MediaCard(title, subtitle, image, Modifier.fillMaxWidth(), circle, disc, null, onClick)
                // The ⋯ button sits over the corner of the cover.
                Box(Modifier.align(Alignment.TopEnd).padding(14.dp).clip(androidx.compose.foundation.shape.CircleShape).background(androidx.compose.ui.graphics.Color.Black.copy(alpha = 0.55f))) {
                    more()
                }
            }
        }
        return
    }
    Column(
        modifier
            .clip(RoundedCornerShape(12.dp))
            .hoverable(interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(6.dp),
        horizontalAlignment = if (circle) Alignment.CenterHorizontally else Alignment.Start
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(1f).graphicsLayer { scaleX = scale; scaleY = scale }, contentAlignment = Alignment.Center) {
            Artwork(image, 160.dp, Modifier.fillMaxSize(), corner = if (circle) 999.dp else 16.dp, person = circle)
        }
        Text(
            title,
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            textAlign = if (circle) TextAlign.Center else TextAlign.Start,
            modifier = Modifier.padding(top = 8.dp)
        )
        if (!subtitle.isNullOrBlank()) Text(
            subtitle,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = if (circle) TextAlign.Center else TextAlign.Start
        )
    }
}
