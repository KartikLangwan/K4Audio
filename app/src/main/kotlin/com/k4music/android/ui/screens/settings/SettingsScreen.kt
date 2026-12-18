@file:Suppress("TooManyFunctions")

package com.k4music.android.ui.screens.settings

import androidx.activity.compose.BackHandler

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.annotation.StringRes
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.k4music.android.LocalPlayerAwareWindowInsets
import com.k4music.android.preferences.AppearancePreferences
import com.k4music.app.R
import com.k4music.android.ui.components.themed.Header
import com.k4music.android.ui.components.themed.NumberFieldDialog
import com.k4music.android.ui.components.themed.Scaffold
import com.k4music.android.ui.components.themed.Slider
import com.k4music.android.ui.components.themed.Switch
import com.k4music.android.ui.components.themed.ValueSelectorDialog
import com.k4music.android.ui.screens.GlobalRoutes
import com.k4music.android.ui.screens.Route
import com.k4music.android.ui.theme.GlassLevel
import com.k4music.android.ui.theme.K4Motion
import com.k4music.android.ui.theme.K4Radius
import com.k4music.android.ui.theme.K4Spacing
import com.k4music.android.ui.theme.LocalReduceMotion
import com.k4music.android.utils.color
import com.k4music.android.utils.secondary
import com.k4music.android.utils.semiBold
import com.k4music.compose.persist.PersistMapCleanup
import com.k4music.compose.routing.RouteHandler
import com.k4music.core.ui.LocalAppearance
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.collections.immutable.ImmutableList
import kotlinx.collections.immutable.toImmutableList

internal object SettingsGroupKeys {
    const val AppearanceMotion = "appearance_motion"
    const val AppearanceColors = "appearance_colors"
    const val AppearanceShapes = "appearance_shapes"
    const val AppearanceText = "appearance_text"
    const val AppearanceLockscreen = "appearance_lockscreen"
    const val AppearanceGlass = "appearance_glass"
    const val PlayerInterface = "player_interface"

    // Mirrors of the literal groupKey values declared in the page files
    // (CacheSettings.kt, DatabaseSettings.kt, OtherSettings.kt); the pages
    // keep their own private literals, so keep these in sync with them.
    const val CacheStorage = "cache_storage"
    const val DatabaseBackup = "database_backup"
    const val DatabaseRestore = "database_restore"
    const val DatabaseTransfer = "database_transfer"
    const val DatabasePrivacyHistory = "database_privacy_history"
    const val OtherLibrary = "other_library"
    const val OtherPrivacy = "other_privacy"
    const val OtherAdvanced = "other_advanced"
}

private data class SettingsHighlightRequest(
    val id: Int,
    @StringRes val label: Int,
    val groupKey: String?,
    val onConsumed: (Int) -> Unit
)

private val LocalSettingsHighlightRequest = staticCompositionLocalOf<SettingsHighlightRequest?> { null }
private val LocalSettingsScrollState = staticCompositionLocalOf<ScrollState?> { null }
private val LocalSettingsTabIndex = staticCompositionLocalOf { -1 }

// Root-space Y of the scrolling viewport in SettingsCategoryScreen; the scroll-to-group
// math must subtract it or the target overshoots by the top bar + status bar height.
private val LocalSettingsViewportTop = staticCompositionLocalOf { 0f }

@Route
@Composable
fun SettingsScreen() {
    val saveableStateHolder = rememberSaveableStateHolder()
    val [tabIndex, onTabChanged] = rememberSaveable { mutableIntStateOf(0) }
    var pendingHighlightLabel by rememberSaveable { mutableIntStateOf(0) }
    var pendingHighlightGroupKey by rememberSaveable { mutableStateOf<String?>(null) }
    var pendingHighlightId by rememberSaveable { mutableIntStateOf(0) }
    val highlightRequest = remember(pendingHighlightLabel, pendingHighlightGroupKey, pendingHighlightId) {
        if (pendingHighlightLabel == 0) null else SettingsHighlightRequest(
            id = pendingHighlightId,
            label = pendingHighlightLabel,
            groupKey = pendingHighlightGroupKey,
            onConsumed = { consumedId ->
                if (pendingHighlightId == consumedId) {
                    pendingHighlightLabel = 0
                    pendingHighlightGroupKey = null
                }
            }
        )
    }

    PersistMapCleanup("settings/")

    RouteHandler {
        GlobalRoutes()

        Content {
            BackHandler(enabled = tabIndex > 0) { onTabChanged(0) }
            Scaffold(
                key = "settings",
                topIconButtonId = R.drawable.chevron_back,
                onTopIconButtonClick = { if (tabIndex > 0) onTabChanged(0) else pop() },
                tabIndex = tabIndex,
                onTabChange = onTabChanged,
                tabColumnContent = {
                    tab(0, R.string.settings, R.drawable.settings, canHide = false)
                    tab(1, R.string.appearance, R.drawable.color_palette, canHide = false)
                    tab(2, R.string.player, R.drawable.play, canHide = false)
                    tab(3, R.string.cache, R.drawable.download, canHide = false)
                    tab(4, R.string.settings_backup_title, R.drawable.server, canHide = false)
                    tab(5, R.string.other, R.drawable.shapes, canHide = false)
                    tab(6, R.string.user_guide, R.drawable.help_outline, canHide = false)
                    tab(7, R.string.about, R.drawable.information, canHide = false)
                }
            ) { currentTabIndex ->
                CompositionLocalProvider(
                    LocalSettingsTabIndex provides currentTabIndex,
                    LocalSettingsHighlightRequest provides highlightRequest
                ) {
                    saveableStateHolder.SaveableStateProvider(currentTabIndex) {
                        when (currentTabIndex) {
                            0 -> SettingsDashboard(
                                onCategory = onTabChanged,
                                onSettingHit = { hit ->
                                    pendingHighlightLabel = hit.label
                                    pendingHighlightGroupKey = hit.groupKey
                                    pendingHighlightId += 1
                                }
                            )
                            1 -> AppearanceSettings()
                            2 -> PlayerSettings()
                            3 -> CacheSettings()
                            4 -> DatabaseSettings()
                            5 -> OtherSettings()
                            6 -> UserGuide()
                            7 -> About()
                        }
                    }
                }
            }
        }
    }
}

@Composable
inline fun <reified T : Enum<T>> EnumValueSelectorSettingsEntry(
    title: String,
    selectedValue: T,
    noinline onValueSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    isEnabled: Boolean = true,
    noinline valueText: @Composable (T) -> String = { it.name },
    noinline trailingContent: (@Composable () -> Unit)? = null
) = ValueSelectorSettingsEntry(
    title = title,
    selectedValue = selectedValue,
    values = enumValues<T>().toList().toImmutableList(),
    onValueSelect = onValueSelect,
    modifier = modifier,
    isEnabled = isEnabled,
    valueText = valueText,
    trailingContent = trailingContent
)

@Composable
fun <T> ValueSelectorSettingsEntry(
    title: String,
    selectedValue: T,
    values: ImmutableList<T>,
    onValueSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    text: String? = null,
    isEnabled: Boolean = true,
    usePadding: Boolean = true,
    valueText: @Composable (T) -> String = { it.toString() },
    trailingContent: (@Composable () -> Unit)? = null
) {
    var isShowingDialog by remember { mutableStateOf(false) }

    if (isShowingDialog) ValueSelectorDialog(
        onDismiss = { isShowingDialog = false },
        title = title,
        selectedValue = selectedValue,
        values = values,
        onValueSelect = onValueSelect,
        valueText = valueText
    )

    SettingsEntry(
        modifier = modifier,
        title = title,
        text = text ?: valueText(selectedValue),
        onClick = { isShowingDialog = true },
        isEnabled = isEnabled,
        trailingContent = trailingContent,
        usePadding = usePadding
    )
}

@Composable
fun SwitchSettingsEntry(
    title: String,
    text: String?,
    isChecked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    isEnabled: Boolean = true,
    usePadding: Boolean = true
) = SettingsEntry(
    modifier = modifier,
    title = title,
    text = text,
    onClick = { onCheckedChange(!isChecked) },
    isEnabled = isEnabled,
    toggleState = isChecked,
    usePadding = usePadding
) {
    Switch(isChecked = isChecked)
}

@Composable
fun SliderSettingsEntry(
    title: String,
    text: String,
    state: Float,
    range: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    onSlide: (Float) -> Unit = { },
    onSlideComplete: () -> Unit = { },
    toDisplay: @Composable (Float) -> String = { it.toString() },
    steps: Int = 0,
    isEnabled: Boolean = true,
    usePadding: Boolean = true,
    showTicks: Boolean = steps != 0
) = Column(modifier = modifier) {
    SettingsEntry(
        title = title,
        text = "$text (${toDisplay(state)})",
        onClick = null,
        isEnabled = isEnabled,
        usePadding = usePadding
    )

    Slider(
        state = state,
        setState = onSlide,
        onSlideComplete = onSlideComplete,
        range = range,
        steps = steps,
        showTicks = showTicks,
        modifier = Modifier
            .height(48.dp)
            .alpha(if (isEnabled) 1f else 0.5f)
            .let { if (usePadding) it.padding(horizontal = 16.dp) else it }
            .fillMaxWidth(),
        enabled = isEnabled
    )
}

@Composable
inline fun IntSettingsEntry(
    title: String,
    text: String,
    currentValue: Int,
    crossinline setValue: (Int) -> Unit,
    range: IntRange,
    modifier: Modifier = Modifier,
    defaultValue: Int = 0,
    isEnabled: Boolean = true,
    usePadding: Boolean = true
) {
    var isShowingDialog by remember { mutableStateOf(false) }

    if (isShowingDialog) NumberFieldDialog(
        onDismiss = { isShowingDialog = false },
        onAccept = {
            setValue(it)
            isShowingDialog = false
        },
        initialValue = currentValue,
        defaultValue = defaultValue,
        convert = { it.toIntOrNull() },
        range = range
    )

    SettingsEntry(
        modifier = modifier,
        title = title,
        text = text,
        onClick = { isShowingDialog = true },
        isEnabled = isEnabled,
        usePadding = usePadding
    )
}

@Composable
fun SettingsEntry(
    title: String,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
    text: String? = null,
    isEnabled: Boolean = true,
    usePadding: Boolean = true,
    role: Role = Role.Button,
    toggleState: Boolean? = null,
    trailingContent: @Composable (() -> Unit)? = null
) {
    val (colorPalette, typography) = LocalAppearance.current
    val context = LocalContext.current
    val highlightRequest = LocalSettingsHighlightRequest.current
    val requestLabel = highlightRequest?.label?.let { stringResource(it) }
    val systemFontLabel = stringResource(R.string.use_system_font)
    val matchesHit = highlightRequest?.let { request ->
        requestLabel == title || (request.label == R.string.font && systemFontLabel == title)
    } == true
    val reduceMotion = LocalReduceMotion.current
    val highlightAlpha by animateFloatAsState(
        targetValue = if (matchesHit) 1f else 0f,
        animationSpec = K4Motion.spec(K4Motion.fast, reduceMotion),
        label = "settings-row-highlight"
    )

    Row(
        horizontalArrangement = Arrangement.spacedBy(K4Spacing.md),
        verticalAlignment = Alignment.CenterVertically,
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = if (AppearancePreferences.compactRows) K4Spacing.settingsRowCompact else K4Spacing.settingsRow)
            .clip(RoundedCornerShape(K4Radius.sm))
            .drawWithContent {
                drawContent()
                if (highlightAlpha > 0f) drawRect(color = colorPalette.accent.copy(alpha = 0.14f * highlightAlpha))
            }
            .let {
                when {
                    onClick == null -> it
                    toggleState != null -> it.toggleable(
                        value = toggleState,
                        enabled = isEnabled,
                        role = Role.Switch,
                        onValueChange = { onClick() }
                    )
                    else -> it.clickable(enabled = isEnabled, role = role, onClick = onClick)
                }
            }
            .alpha(if (isEnabled) 1f else 0.5f)
            .let { if (usePadding) it.padding(horizontal = K4Spacing.md) else it }
            .padding(vertical = K4Spacing.sm)
    ) {
        Column(modifier = Modifier.weight(1f)) {
            BasicText(
                text = title,
                style = typography.s.semiBold.copy(color = colorPalette.text)
            )

            if (text != null) BasicText(
                text = text,
                style = typography.xs.secondary,
                modifier = Modifier.padding(top = K4Spacing.xs)
            )
        }

        trailingContent?.invoke()
    }
}

@Composable
fun SettingsDescription(
    text: String,
    modifier: Modifier = Modifier,
    important: Boolean = false
) {
    val (colorPalette, typography) = LocalAppearance.current

    BasicText(
        text = text,
        style = if (important) typography.xxs.semiBold.color(colorPalette.red)
        else typography.xxs.secondary,
        modifier = modifier
            .padding(horizontal = 16.dp, vertical = 8.dp)
    )
}

@Composable
fun SettingsEntryGroupText(
    title: String,
    modifier: Modifier = Modifier
) {
    val (colorPalette, typography) = LocalAppearance.current

    BasicText(
        text = title,
        style = typography.xs.semiBold.copy(colorPalette.accent),
        modifier = modifier
            .padding(horizontal = 16.dp, vertical = 6.dp)
            .semantics { text = AnnotatedString(text = title) }
    )
}

@Composable
fun SettingsGroupSpacer(modifier: Modifier = Modifier) = Spacer(modifier = modifier.height(16.dp))

@Composable
fun SettingsCategoryScreen(
    title: String,
    modifier: Modifier = Modifier,
    description: String? = null,
    scrollState: ScrollState? = rememberScrollState(),
    content: @Composable ColumnScope.() -> Unit
) {
    val (colorPalette, typography) = LocalAppearance.current
    var viewportTop by remember { mutableFloatStateOf(0f) }

    CompositionLocalProvider(
        LocalSettingsScrollState provides scrollState,
        LocalSettingsViewportTop provides viewportTop
    ) {
        Column(
            modifier = modifier
                .background(
                    androidx.compose.ui.graphics.Brush.verticalGradient(
                        listOf(
                            colorPalette.background0,
                            colorPalette.accent.copy(alpha = 0.03f),
                            colorPalette.background0
                        )
                    )
                )
                .fillMaxSize()
                .onGloballyPositioned { viewportTop = it.positionInRoot().y }
                .let { if (scrollState != null) it.verticalScroll(state = scrollState) else it }
                .padding(
                    LocalPlayerAwareWindowInsets.current
                        .only(WindowInsetsSides.Vertical + WindowInsetsSides.End)
                        .asPaddingValues()
                )
        ) {
            Header(title = title) {
                description?.let { description ->
                    BasicText(
                        text = description,
                        style = typography.s.secondary
                    )
                    SettingsGroupSpacer()
                }
            }

            content()
        }
    }
}

@Composable
fun SettingsGroup(
    title: String,
    modifier: Modifier = Modifier,
    description: String? = null,
    important: Boolean = false,
    trailingContent: @Composable (() -> Unit)? = null,
    collapsible: Boolean = false,
    groupKey: String = title,
    content: @Composable ColumnScope.() -> Unit
) {
    val context = LocalContext.current
    val tabIndex = LocalSettingsTabIndex.current
    val resolvedGroupKey = resolveSettingsGroupKey(title, groupKey, tabIndex, context)
    var expanded by rememberSaveable(resolvedGroupKey) { mutableStateOf(!collapsible) }
    var groupTop by remember(resolvedGroupKey) { mutableStateOf<Float?>(null) }
    var flashActive by remember(resolvedGroupKey) { mutableStateOf(false) }
    val highlightRequest = LocalSettingsHighlightRequest.current
    val isPendingTarget = isSettingsGroupHighlightTarget(resolvedGroupKey, highlightRequest)
    val scrollState = LocalSettingsScrollState.current
    val viewportTop = LocalSettingsViewportTop.current
    val density = LocalDensity.current
    val reduceMotion = LocalReduceMotion.current
    val accent = LocalAppearance.current.colorPalette.accent
    val flashAlpha by animateFloatAsState(
        targetValue = if (flashActive) 1f else 0f,
        animationSpec = K4Motion.spec(K4Motion.fast, reduceMotion),
        label = "settings-group-highlight"
    )
    val groupStateDescription = stringResource(
        if (expanded) R.string.ui_fix_state_expanded else R.string.ui_fix_state_collapsed
    )

    LaunchedEffect(highlightRequest?.id, isPendingTarget, collapsible) {
        val request = highlightRequest
        if (request != null && isPendingTarget) {
            try {
                if (collapsible) {
                    expanded = true
                    // Let expandVertically settle so scroll.maxValue is final when clamping.
                    if (!reduceMotion) delay(220)
                }
                val top = snapshotFlow { groupTop }.first { it != null } ?: return@LaunchedEffect
                val scroll = scrollState
                if (scroll != null) {
                    val desiredTop = with(density) { K4Spacing.md.toPx() }
                    // Subtract the viewport's own root Y: `top` is measured in root space.
                    val target = (scroll.value + top - viewportTop - desiredTop)
                        .toInt()
                        .coerceIn(0, scroll.maxValue)
                    scroll.animateScrollTo(target)
                }
                flashActive = true
                delay(760)
                flashActive = false
            } finally {
                // Consume even when cancelled (tab left mid-flash) so it never replays on
                // revisit; the id guard inside onConsumed makes superseded requests no-ops.
                request.onConsumed(request.id)
            }
        }
    }

    val shape = RoundedCornerShape(K4Radius.md)
    com.k4music.android.ui.components.GlassPanel(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = K4Spacing.sm, vertical = K4Spacing.xs)
            .onGloballyPositioned { groupTop = it.positionInRoot().y }
            .clip(shape)
            .drawWithContent {
                drawContent()
                if (flashAlpha > 0f) drawRect(color = accent.copy(alpha = 0.16f * flashAlpha))
            },
        shape = shape,
        level = GlassLevel.Nested,
        borderAlpha = 0.12f
    ) {
        Column(modifier = Modifier.padding(vertical = K4Spacing.sm)) {
            val headerModifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = K4Spacing.xs, vertical = 2.dp)
                .let {
                    if (collapsible) it
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button) { expanded = !expanded }
                        .semantics { stateDescription = groupStateDescription }
                    else it
                }
            Row(
                modifier = headerModifier,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    SettingsEntryGroupText(title = title)

                    description?.let { description ->
                        SettingsDescription(
                            text = description,
                            important = important
                        )
                    }
                }

                trailingContent?.invoke()
                if (collapsible) {
                    androidx.compose.material3.Icon(
                        painter = androidx.compose.ui.res.painterResource(
                            if (expanded) R.drawable.chevron_up else R.drawable.chevron_down
                        ),
                        contentDescription = null,
                        tint = LocalAppearance.current.colorPalette.accent,
                        modifier = Modifier.padding(end = K4Spacing.xs)
                    )
                }
            }

            if (collapsible) AnimatedVisibility(
                visible = expanded,
                enter = fadeIn(K4Motion.spec(reduceMotion)) +
                    expandVertically(if (reduceMotion) snap() else tween(K4Motion.base)),
                exit = fadeOut(K4Motion.spec(reduceMotion)) +
                    shrinkVertically(if (reduceMotion) snap() else tween(K4Motion.base))
            ) {
                Column(content = content)
            } else {
                Column(content = content)
            }
        }
    }
}

private fun resolveSettingsGroupKey(title: String, groupKey: String, tabIndex: Int, context: android.content.Context): String {
    if (groupKey != title) return groupKey
    return when (title) {
        context.getString(R.string.colors) -> SettingsGroupKeys.AppearanceColors
        context.getString(R.string.shapes) -> SettingsGroupKeys.AppearanceShapes
        context.getString(R.string.text) -> SettingsGroupKeys.AppearanceText
        context.getString(R.string.lockscreen) -> SettingsGroupKeys.AppearanceLockscreen
        context.getString(R.string.settings_glass_title) -> SettingsGroupKeys.AppearanceGlass
        context.getString(R.string.appearance) -> SettingsGroupKeys.AppearanceMotion
        context.getString(R.string.player) -> if (tabIndex == 1) SettingsGroupKeys.PlayerInterface else groupKey
        else -> groupKey
    }
}

private fun isSettingsGroupHighlightTarget(groupKey: String, request: SettingsHighlightRequest?): Boolean {
    val targetKey = request?.groupKey ?: return false
    return groupKey == targetKey ||
        (groupKey == SettingsGroupKeys.AppearanceMotion && targetKey.startsWith("appearance_"))
}
