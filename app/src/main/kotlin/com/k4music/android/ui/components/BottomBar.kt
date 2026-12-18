package com.k4music.android.ui.components

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import android.view.HapticFeedbackConstants
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.k4music.android.preferences.AppearancePreferences
import com.k4music.android.ui.components.themed.HorizontalDivider
import com.k4music.android.ui.theme.GlassLevel
import com.k4music.android.ui.theme.brandBrush
import com.k4music.android.ui.theme.k4GlassSurface
import com.k4music.app.R
import com.k4music.core.ui.Dimensions
import com.k4music.core.ui.LocalAppearance

enum class RootDestination(@param:StringRes val title: Int, @param:DrawableRes val icon: Int) {
    Home(R.string.home, R.drawable.home),
    Discover(R.string.discover, R.drawable.globe),
    Search(R.string.search, R.drawable.search),
    Library(R.string.library, R.drawable.library)
}

/** The app's persistent bottom navigation; it also paints the area behind the system bar. */
@Composable
fun BottomBar(
    selected: RootDestination?,
    onSelect: (RootDestination) -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = LocalAppearance.current.colorPalette
    val view = LocalView.current
    val liquidGlass = AppearancePreferences.liquidGlass

    // Shell glass over the backdrop (no blur); liquidGlass off keeps today's opaque background1.
    Column(
        modifier.fillMaxWidth().k4GlassSurface(
            accent = palette.accent,
            dark = palette.isDark,
            shape = RectangleShape,
            level = GlassLevel.Shell,
            sheen = liquidGlass && AppearancePreferences.glassSheen,
            alphaOverride = if (liquidGlass) null else 1f,
            baseColor = palette.background1
        )
    ) {
        HorizontalDivider(color = palette.text.copy(alpha = if (palette.isDark) 0.10f else 0.16f))
        NavigationBar(
            containerColor = Color.Transparent,
            windowInsets = WindowInsets(0, 0, 0, 0),
            modifier = Modifier
                .fillMaxWidth()
                .height(Dimensions.items.navigationBarHeight)
        ) {
            RootDestination.entries.forEach { destination ->
                val isSelected = destination == selected
                NavigationBarItem(
                    selected = isSelected,
                    onClick = {
                        view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
                        onSelect(destination)
                    },
                    // The selected tab sits in the K4 ribbon gradient, like the PC app's navigation pill.
                    icon = {
                        Box(
                            Modifier
                                .then(if (isSelected) Modifier.background(brandBrush(palette.accent), CircleShape) else Modifier)
                                .padding(horizontal = 18.dp, vertical = 5.dp)
                        ) {
                            Icon(
                                painterResource(destination.icon), null, Modifier.size(22.dp),
                                tint = if (isSelected) Color.White else palette.textSecondary
                            )
                        }
                    },
                    label = {
                        Text(
                            text = stringResource(destination.title),
                            maxLines = 1,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium
                        )
                    },
                    colors = NavigationBarItemDefaults.colors(
                        selectedIconColor = palette.accent,
                        selectedTextColor = palette.text,
                        indicatorColor = Color.Transparent,
                        unselectedIconColor = palette.textSecondary,
                        unselectedTextColor = palette.textSecondary
                    )
                )
            }
        }
        Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.systemBars))
    }
}
