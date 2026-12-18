package com.k4music.android.ui.screens.settings

import android.content.Context
import com.k4music.android.ui.screens.audioRoute

import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.k4music.android.Brand
import com.k4music.android.LocalPlayerAwareWindowInsets
import com.k4music.android.preferences.PlayerPreferences
import com.k4music.android.ui.components.GlassPanel
import com.k4music.android.ui.theme.GlassLevel
import com.k4music.android.ui.theme.K4Motion
import com.k4music.android.ui.theme.K4Radius
import com.k4music.android.ui.theme.K4Spacing
import com.k4music.android.ui.theme.LocalReduceMotion
import com.k4music.app.BuildConfig
import com.k4music.app.R
import com.k4music.core.ui.LocalAppearance
import com.k4music.core.ui.utils.isAtLeastAndroid13

data class SettingsHit(
    @StringRes val label: Int,
    val keywords: String,
    val tab: Int,
    val groupKey: String?
)

// Built per composition with a Context: most groups are keyed by literals
// (SettingsGroupKeys.*, matched exactly), but Player, About and the Appearance
// "Songs" group are keyed by their localized SettingsGroup title, so those hit
// keys must resolve through context.getString at the same locale as the page.
private fun settingsHitIndex(context: Context): List<SettingsHit> = listOf(
    // Appearance (tab 1)
    SettingsHit(R.string.color_source, "color source theme source dynamic material you", 1, SettingsGroupKeys.AppearanceColors),
    SettingsHit(R.string.theme_accents, "accent color palette preset custom", 1, SettingsGroupKeys.AppearanceColors),
    SettingsHit(R.string.color_mode, "color mode theme system light dark", 1, SettingsGroupKeys.AppearanceColors),
    SettingsHit(R.string.darkness, "darkness amoled pure black", 1, SettingsGroupKeys.AppearanceColors),
    SettingsHit(R.string.thumbnail_roundness, "thumbnail roundness shape corners", 1, SettingsGroupKeys.AppearanceShapes),
    // `language` exists only on Android 13+ and `show_song_cover` only below it
    // (AppearanceSettings.kt); a dead hit would scroll nowhere and never consume.
    if (isAtLeastAndroid13) SettingsHit(R.string.language, "language locale translation", 1, SettingsGroupKeys.AppearanceText) else null,
    SettingsHit(R.string.font, "font typography typeface poppins system", 1, SettingsGroupKeys.AppearanceText),
    SettingsHit(R.string.apply_font_padding, "font padding text baseline", 1, SettingsGroupKeys.AppearanceText),
    if (!isAtLeastAndroid13) SettingsHit(R.string.show_song_cover, "lock screen cover artwork album art", 1, SettingsGroupKeys.AppearanceLockscreen) else null,
    SettingsHit(R.string.settings_liquid_glass, "glass liquid translucent panels", 1, SettingsGroupKeys.AppearanceGlass),
    SettingsHit(R.string.settings_blur_level, "glass blur level subtle standard", 1, SettingsGroupKeys.AppearanceGlass),
    SettingsHit(R.string.settings_sheen, "glass sheen shine diagonal light", 1, SettingsGroupKeys.AppearanceGlass),
    SettingsHit(R.string.settings_reduce_motion, "reduce motion animation transition", 1, SettingsGroupKeys.AppearanceGlass),
    SettingsHit(R.string.settings_compact_rows, "compact rows shorter settings", 1, SettingsGroupKeys.AppearanceGlass),
    SettingsHit(R.string.previous_button_while_collapsed, "previous button collapsed mini player", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.show_like_button, "like button heart player", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.seek_bar_style, "seek bar style progress waveform", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.seek_bar_quality, "seek bar quality wavy", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.swipe_to_remove_item, "swipe remove queue item", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.lyrics_keep_screen_awake, "lyrics keep screen awake display", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.lyrics_show_system_bars, "lyrics status navigation system bars", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.pip, "picture in picture pip player", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.auto_open_player, "auto open player launch playback", 1, SettingsGroupKeys.PlayerInterface),
    SettingsHit(R.string.swipe_to_hide_song, "swipe hide song list remove gesture", 1, context.getString(R.string.songs)),
    SettingsHit(R.string.swipe_to_hide_song_confirm, "swipe hide song confirm confirmation ask", 1, context.getString(R.string.songs)),
    SettingsHit(R.string.hide_explicit, "hide explicit clean filter cover", 1, context.getString(R.string.songs)),
    // Player: playback + audio (tab 2)
    SettingsHit(R.string.smart_fallback, "smart fallback playback stream recovery", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.persistent_queue, "persistent queue playback remember", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.resume_on_open, "resume open playback queue continue", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.resume_playback, "resume playback device connected headphones bluetooth", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.stop_when_closed, "stop closed exit app service", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.pause_minimum_volume, "pause minimum volume quiet", 2, context.getString(R.string.settings_t3_playback)),
    SettingsHit(R.string.audio_quality, "audio quality bitrate format hifi", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.skip_silence, "skip silence gapless quiet", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.minimum_silence_length, "minimum silence length duration threshold", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.loudness_normalization, "loudness normalization volume level gain", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.loudness_base_gain, "loudness base gain db decibel normalization", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.audio_effects, "eq equalizer effects bass boost virtualizer audio", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.sponsor_block, "sponsorblock sponsor block skip segments ads", 2, context.getString(R.string.audio)),
    SettingsHit(R.string.audio_focus, "audio focus interruption other apps pause", 2, context.getString(R.string.audio)),
    // Cache (tab 3); one hit covers both max size rows (image + song cache)
    SettingsHit(R.string.max_size, "max size cache limit storage image song disk", 3, SettingsGroupKeys.CacheStorage),
    SettingsHit(R.string.pause_song_cache, "pause song cache stop caching offline", 3, SettingsGroupKeys.CacheStorage),
    // Database: backup / restore / transfer / privacy & history (tab 4)
    SettingsHit(R.string.backup, "backup save export db database file", 4, SettingsGroupKeys.DatabaseBackup),
    SettingsHit(R.string.restore, "restore import backup database file", 4, SettingsGroupKeys.DatabaseRestore),
    SettingsHit(R.string.transfer_send, "send library pc transfer scan qr code computer", 4, SettingsGroupKeys.DatabaseTransfer),
    SettingsHit(R.string.transfer_enter_code_title, "enter code pc transfer pair link", 4, SettingsGroupKeys.DatabaseTransfer),
    SettingsHit(R.string.pause_playback_history, "pause history playback listening", 4, SettingsGroupKeys.DatabasePrivacyHistory),
    SettingsHit(R.string.reset_quick_picks, "reset quick picks recommendations clear", 4, SettingsGroupKeys.DatabasePrivacyHistory),
    SettingsHit(R.string.pause_playback_time, "pause playtime statistics top list", 4, SettingsGroupKeys.DatabasePrivacyHistory),
    SettingsHit(R.string.reset_blacklist, "reset blacklist blocked artists clear", 4, SettingsGroupKeys.DatabasePrivacyHistory),
    // Other: library / privacy / advanced (tab 5)
    SettingsHit(R.string.auto_sync_playlists, "auto sync playlists background", 5, SettingsGroupKeys.OtherLibrary),
    SettingsHit(R.string.top_list_length, "top list length history most played amount", 5, SettingsGroupKeys.OtherLibrary),
    SettingsHit(R.string.quick_picks_source, "quick picks source recommendations", 5, SettingsGroupKeys.OtherLibrary),
    SettingsHit(R.string.quick_picks_cache, "cache quick picks offline recommendations", 5, SettingsGroupKeys.OtherLibrary),
    SettingsHit(R.string.pause_search_history, "pause search history privacy", 5, SettingsGroupKeys.OtherPrivacy),
    SettingsHit(R.string.clear_search_history, "clear search history delete", 5, SettingsGroupKeys.OtherPrivacy),
    SettingsHit(R.string.max_dynamic_thumbnail_size, "thumbnail size dynamic resolution image", 5, SettingsGroupKeys.OtherAdvanced),
    SettingsHit(R.string.ignore_battery_optimizations, "battery optimizations service background", 5, SettingsGroupKeys.OtherAdvanced),
    SettingsHit(R.string.invincible_service, "invincible service battery persistent", 5, SettingsGroupKeys.OtherAdvanced),
    SettingsHit(R.string.need_help, "help dontkillmyapp battery killed", 5, SettingsGroupKeys.OtherAdvanced),
    SettingsHit(R.string.android_auto, "android auto car", 5, SettingsGroupKeys.OtherAdvanced),
    // Group-level actions inside Advanced (no SettingsEntry row of their own)
    SettingsHit(R.string.upgrade_yt_dlp, "update yt-dlp upgrade extractor troubleshoot", 5, SettingsGroupKeys.OtherAdvanced),
    SettingsHit(R.string.show_logs, "logs logcat debug report share", 5, SettingsGroupKeys.OtherAdvanced),
    // About (tab 7)
    SettingsHit(R.string.website, "website homepage site link", 7, context.getString(R.string.creator)),
    SettingsHit(R.string.instagram, "instagram social follow", 7, context.getString(R.string.creator)),
    SettingsHit(R.string.github, "github source code repository open", 7, context.getString(R.string.creator)),
    SettingsHit(R.string.crash_log, "crash log report error diagnostics", 7, context.getString(R.string.diagnostics)),
    SettingsHit(R.string.settings_t2b_vitune, "vitune upstream credits open source", 7, context.getString(R.string.open_source_credits))
).filterNotNull()

private val faq = listOf(
    R.string.faq_q_playstore to R.string.faq_a_playstore,
    R.string.faq_q_update to R.string.faq_a_update,
    R.string.faq_q_backup to R.string.faq_a_backup,
    R.string.faq_q_music_folder to R.string.faq_a_music_folder,
    R.string.faq_q_downloads to R.string.faq_a_downloads,
    R.string.faq_q_download_how to R.string.faq_a_download_how,
    R.string.faq_q_import to R.string.faq_a_import,
    R.string.faq_q_quality to R.string.faq_a_quality,
    R.string.faq_q_unplayable to R.string.faq_a_unplayable,
    R.string.faq_q_contact to R.string.faq_a_contact
)

private class Category(val title: Int, val subtitle: Int, val icon: Int, val open: () -> Unit)

@Composable
fun SettingsDashboard(
    onCategory: (Int) -> Unit,
    onSettingHit: (SettingsHit) -> Unit = {}
) {
    val palette = LocalAppearance.current.colorPalette
    val bottom = LocalPlayerAwareWindowInsets.current.asPaddingValues().calculateBottomPadding()
    val context = LocalContext.current
    val reduceMotion = LocalReduceMotion.current
    var openFaq by rememberSaveable { mutableIntStateOf(-1) }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    val hitIndex = remember(context) { settingsHitIndex(context) }
    val hitLabels = hitIndex.map { stringResource(it.label) }
    val matchingHits = if (searchQuery.isBlank()) emptyList() else hitIndex.filterIndexed { index, hit ->
        hitLabels[index].contains(searchQuery.trim(), ignoreCase = true) ||
            hit.keywords.contains(searchQuery.trim(), ignoreCase = true)
    }
    // Tab categories open in place; Audio effects is its own screen.
    val sections = listOf(
        R.string.settings_section_sound to listOf(
            Category(R.string.player, R.string.settings_playback_summary, R.drawable.play) { onCategory(2) },
            Category(R.string.audio_effects, R.string.audio_effects_settings_description, R.drawable.equalizer) { audioRoute.global() }
        ),
        R.string.settings_section_look to listOf(
            Category(R.string.appearance, R.string.settings_appearance_summary, R.drawable.color_palette) { onCategory(1) }
        ),
        R.string.settings_section_library to listOf(
            Category(R.string.settings_backup_title, R.string.settings_backup_summary, R.drawable.server) { onCategory(4) },
            Category(R.string.cache, R.string.settings_storage_summary, R.drawable.download) { onCategory(3) }
        ),
        R.string.settings_section_more to listOf(
            Category(R.string.other, R.string.settings_system_summary, R.drawable.shapes) { onCategory(5) },
            Category(R.string.user_guide, R.string.settings_help_summary, R.drawable.help_outline) { onCategory(6) },
            Category(R.string.about, R.string.settings_about_summary, R.drawable.information) { onCategory(7) }
        )
    )

    LazyColumn(
        contentPadding = PaddingValues(K4Spacing.md, K4Spacing.sm, K4Spacing.md, bottom + K4Spacing.md),
        verticalArrangement = Arrangement.spacedBy(K4Spacing.sm)
    ) {
        item(key = "settings-search") {
            GlassPanel(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(K4Radius.md),
                level = GlassLevel.Nested
            ) {
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    modifier = Modifier.fillMaxWidth().padding(K4Spacing.xs),
                    singleLine = true,
                    placeholder = { Text(stringResource(R.string.settings_search_hint)) }
                )
            }
        }

        if (searchQuery.isNotBlank()) {
            item(key = "settings-search-results") {
                GlassPanel(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(K4Radius.md),
                    level = GlassLevel.Nested
                ) {
                    Column {
                        if (matchingHits.isEmpty()) {
                            SettingsEntry(
                                title = stringResource(R.string.settings_search_no_results),
                                onClick = null
                            )
                        } else {
                            matchingHits.take(8).forEachIndexed { index, hit ->
                                if (index > 0) HorizontalDivider(color = palette.textDisabled.copy(alpha = 0.18f))
                                SettingsEntry(
                                    title = stringResource(hit.label),
                                    onClick = {
                                        onCategory(hit.tab)
                                        onSettingHit(hit)
                                    }
                                )
                            }
                        }
                    }
                }
            }
        } else {
            item(key = "hero") { Hero(onPlayer = { onCategory(2) }) }
            sections.forEach { (header, categories) ->
                item(key = header) {
                    Column(verticalArrangement = Arrangement.spacedBy(K4Spacing.sm)) {
                        SectionLabel(stringResource(header))
                        GlassPanel(
                            Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(K4Radius.md),
                            level = GlassLevel.Nested
                        ) {
                            Column {
                                categories.forEachIndexed { index, category ->
                                    if (index > 0) HorizontalDivider(
                                        modifier = Modifier.padding(start = 70.dp),
                                        color = palette.textDisabled.copy(alpha = 0.18f)
                                    )
                                    CategoryRow(category)
                                }
                            }
                        }
                    }
                }
            }
            item(key = "faq-title") { SectionLabel(stringResource(R.string.faq_title)) }
            itemsIndexed(faq, key = { _, (q, _) -> "faq-$q" }) { index, (question, answer) ->
                val open = openFaq == index
                GlassPanel(
                    modifier = Modifier.fillMaxWidth().clickable { openFaq = if (open) -1 else index },
                    shape = RoundedCornerShape(K4Radius.md),
                    level = GlassLevel.Nested
                ) {
                    Column(Modifier.fillMaxWidth().padding(horizontal = K4Spacing.md, vertical = 14.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text(
                                stringResource(question),
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.weight(1f)
                            )
                            Icon(
                                painterResource(if (open) R.drawable.chevron_up else R.drawable.chevron_down),
                                null,
                                Modifier.size(18.dp),
                                tint = if (open) palette.accent else palette.textSecondary
                            )
                        }
                        AnimatedVisibility(
                            visible = open,
                            enter = fadeIn(K4Motion.spec(reduceMotion)) +
                                expandVertically(if (reduceMotion) snap() else tween(K4Motion.base)),
                            exit = fadeOut(K4Motion.spec(reduceMotion)) +
                                shrinkVertically(if (reduceMotion) snap() else tween(K4Motion.base))
                        ) {
                            Text(
                                stringResource(answer),
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.textSecondary,
                                modifier = Modifier.padding(top = 10.dp)
                            )
                        }
                    }
                }
            }
            item(key = "brand") {
                GlassPanel(
                    Modifier.fillMaxWidth().padding(top = K4Spacing.xs),
                    shape = RoundedCornerShape(K4Radius.md),
                    level = GlassLevel.Nested
                ) {
                    Column(Modifier.padding(K4Spacing.md), verticalArrangement = Arrangement.spacedBy(K4Spacing.xs)) {
                        Text(Brand.CREATOR, style = MaterialTheme.typography.bodySmall, color = palette.accent)
                        Text("@${Brand.INSTAGRAM_HANDLE}", style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                    }
                }
            }
        }
    }
}

@Composable
private fun SectionLabel(text: String) = Text(
    text.uppercase(),
    style = MaterialTheme.typography.labelMedium,
    fontWeight = FontWeight.SemiBold,
    color = LocalAppearance.current.colorPalette.accent,
    modifier = Modifier.padding(start = 6.dp, top = 10.dp)
)

/** App identity plus the one playback switch people most need to see at a glance. */
@Composable
private fun Hero(onPlayer: () -> Unit) {
    val palette = LocalAppearance.current.colorPalette
    val fallbackOn = PlayerPreferences.smartFallback
    GlassPanel(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(26.dp),
        level = GlassLevel.Nested
    ) {
        Box(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(26.dp))
                .background(
                    Brush.linearGradient(
                        listOf(
                            palette.accent.copy(alpha = 0.38f),
                            palette.accent.copy(alpha = 0.10f),
                            palette.background1.copy(alpha = 0.65f)
                        )
                    )
                )
                .padding(20.dp)
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    // The K4 logo, as in the Home header and the PC app.
                    androidx.compose.foundation.Image(
                        painterResource(R.drawable.k4_logo),
                        null,
                        Modifier.size(44.dp).clip(RoundedCornerShape(12.dp))
                    )
                    Column {
                        Text(Brand.APP_NAME, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, color = palette.text)
                        Text("v${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                    }
                }
                Text(stringResource(R.string.settings_headline), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = palette.text, modifier = Modifier.padding(top = 8.dp))
                Text(stringResource(R.string.settings_description), style = MaterialTheme.typography.bodyMedium, color = palette.textSecondary)
                com.k4music.android.ui.components.themed.CheckUpdateButton(Modifier.padding(top = 6.dp))
                androidx.compose.material3.Surface(
                    onClick = onPlayer,
                    shape = CircleShape,
                    color = (if (fallbackOn) palette.accent else palette.textDisabled).copy(alpha = 0.16f),
                    modifier = Modifier.padding(top = 6.dp)
                ) {
                    Row(Modifier.padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Box(Modifier.size(8.dp).clip(CircleShape).background(if (fallbackOn) Color(0xFF3DDC84) else palette.textDisabled))
                        Text(
                            stringResource(if (fallbackOn) R.string.settings_fallback_on else R.string.settings_fallback_off),
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.text
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CategoryRow(category: Category) {
    val palette = LocalAppearance.current.colorPalette
    androidx.compose.material3.Surface(onClick = category.open, color = Color.Transparent, contentColor = palette.text) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            androidx.compose.material3.Surface(shape = RoundedCornerShape(12.dp), color = palette.accent.copy(alpha = .14f)) {
                Icon(painterResource(category.icon), null, Modifier.padding(9.dp).size(22.dp), tint = palette.accent)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(category.title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text(stringResource(category.subtitle), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
            }
            Icon(painterResource(R.drawable.chevron_forward), null, Modifier.size(18.dp), tint = palette.textSecondary)
        }
    }
}
