# Android UI redesign plan (from read-only planner, 2026-12-14)

Goal: liquid-glass look, lighter animations, decluttered screens, rebuilt Settings. NOTHING may be lost: preference KEYS never change (additive keys only), no logic edits in backup/restore/transfer/troubleshooting code.

## Facts
- `ui/components/GlassPanel.kt` is NOT glass: opaque `palette.background1` + hairline; `elevation`/`backgroundAlpha` are `@Suppress("unused")` and ignored (callers pass values like Queue.kt:242, About.kt:70, PlaybackError.kt:52, SettingsScreen.kt:390).
- Real glass impl: `Modifier.k4GlassSurface` in `ui/theme/K4Theme.kt:121-152` (alpha fill + cached wash + gradient rim, drawWithCache, no blur); used by MusicCards.kt, MiniPlayer (Player.kt:587).
- Backdrop: `k4Backdrop` (2 cached radial gradients) applied once in `themed/Scaffold.kt`.
- Tokens are stubs: `ui/theme/Tokens.kt` (K4Radius sm8/md12/lg16 only).
- Settings shell: `SettingsScreen.kt` (tabIndex 0..7; SettingsEntry/SwitchSettingsEntry/ValueSelectorSettingsEntry/SliderSettingsEntry/IntSettingsEntry, SettingsGroup card), `SettingsDashboard.kt` (sections Sound/Look/Library/More + FAQ + hero). Rebuild = regroup + search + collapse, NOT a new navigation model.
- No glass/motion prefs exist on Android yet. Tauri has them (windows-tauri/ui/src/main.ts applySettings, style.css) - mirror the design tokens, not the 13 colour schemes.
- minSdk 24, compile/target 37. Build: `export ANDROID_HOME=$PWD/.tools/android-sdk GRADLE_USER_HOME=$PWD/.tools/gradle-home; ./gradlew.bat :app:assembleDebug --no-daemon --console=plain` (never edit local.properties; do not run two gradle builds at once). No emulator -> no screenshots.

## Tokens (extend `Tokens.kt` in place)
- `K4Spacing{xs4, sm8, md16, lg24, xl32}`; screen padding 16dp.
- `K4Radius{sm12, md18, lg24, xl28}` (xl only player/mini); pill = CircleShape.
- Settings row min height 60dp (50dp when compactRows).
- `GlassBlur{subtle=12dp, standard=20dp}`.
- `K4Motion{fast120, base180, slow220}` + helper `K4Motion.spec(reduced)` collapsing to snap()/0ms when `reduceMotion` pref OR system `ANIMATOR_DURATION_SCALE==0` (read once in K4Theme, cached).
- Easing: FastOutSlowInEasing; spring only for sheets/switch.
- Elevation: Modifier.shadow only on non-scrolling shell (MiniPlayer, Queue bar, dialogs).

## Motion rules
- Press/micro: tween(120) via `graphicsLayer{scaleX/scaleY}` only (0.98; play button 0.94), never padding/size.
- Page enter keeps Scaffold fadeIn(180)+fadeOut(120).
- Expand/collapse: fadeIn(180)+expandVertically(180); DELETE `animateContentSize()` (SettingsDashboard.kt:107, TextToggle.kt:41, Thumbnail.kt:241).
- Sheets (BottomSheet.kt:159-185): spring(dampingRatio=0.88f, stiffness=260f); keep `*Soft()` = tween(300).
- Switch thumb (themed/Switch.kt): spring(0.85f, 900f) on animateDp only.
- Icon swap (PlayerActionButton.kt:117): tween(140) scale .9->1, exit tween(90).
- Artwork change (Thumbnail.kt:124-152): 500ms->tween(280), remove SizeTransform delay, scale .85->.96; heart burst spring(0.7f, 300f).
- Queue bars fade (Queue.kt:340-341): 800->180ms. SeekBar dp anims -> tween(120). FloatingActions slide 500->220ms.
- NO list stagger / per-item enter animation. animateItemPlacement only for Queue reorder.
- Animated floats are read inside graphicsLayer/drawBehind/drawWithCache lambdas; never animate*AsState feeding layout inside LazyColumn items.

## New prefs (append-only in AppearancePreferences.kt; defaults reproduce today's look)
`liquidGlass=true`, `glassBlurLevel` (enum Subtle/Standard, default Standard), `glassSheen=true`, `reduceMotion=false`, `compactRows=false`.

## Glass recipe (cheap)
Compose has no backdrop-filter; Modifier.blur blurs a layer's own content. So: ONE real blur only where the backdrop has hard content (expanded Player artwork Thumbnail.kt:239 `.blur(8dp)`, LyricsDialog.kt:115), gated `SDK>=31` explicitly, else dark scrim. Everywhere else glass = translucent panel over the existing gradient backdrop:
- Shell level (BottomBar, MiniPlayer, Queue collapsed bar): fill background1 alpha .88->.76 vertical gradient, 1dp gradient rim (current k4GlassSurface rim colours), cached diagonal sheen (skipped when glassSheen=false). Keep alpha >= .76 dark.
- Nested level (SettingsGroup, dashboard cards, EffectCard, MusicCards): alpha .62->.52, NO blur, NO shadow. Never nested under Player artwork.
- Row/chip: solid background2.
- API<31 / liquidGlass=false / reduced transparency: opaque background1 (today's rendering), rim alpha .08.
- ONE implementation: extend `Modifier.k4GlassSurface(accent, dark, radius, level, sheen)`; `GlassPanel` delegates to it; keep old params as deprecated no-ops (or fix its 6 call sites in T1 only).

## Settings groups (dashboard sections; tabs 0-7 unchanged)
1 Appearance & motion (colour source/accent/mode/darkness/roundness/language/font/padding/lockscreen + new Glass & motion rows + "Player interface" subgroup: prev button collapsed, show like, seek bar style/quality, swipe to remove, lyrics awake/system bars, PiP, auto-open player)
2 Playback (smart fallback, persistent queue, resume on open/device, stop when closed, pause at min volume) + Audio (audio quality, skip silence, loudness normalization, effects link, SponsorBlock, audio focus; Audio effects screen separate route)
3 Library & storage (image/song cache sizes, backup/restore, send library to PC, topListLength, quickPicksSource, autoSyncPlaylists, thumbnail size)
4 Privacy & history (pause history/search history/playtime, reset quick picks, reset blacklist, clear search history)
5 Advanced (collapsed): dynamic thumbnails, service lifetime/battery/invincible, Android Auto, troubleshooting, logs
6 Help & about (FAQ, guide, about)
Not settings rows (never index): repeatMode, shuffleEnabled, speed/pitch, lyrics toggles, showRemaining, topListPeriod, cachedQuickPicks, UIStatePreferences.
Settings search: static index in SettingsDashboard.kt `data class SettingsHit(@StringRes label:Int, keywords:String, tab:Int, groupKey:String?)`; tap -> onCategory(tab) + pending highlight (expand group, scroll, flash); max 8 hits; "No settings match." empty row.

## Tasks (file-disjoint)
T1 Foundation (FIRST): Tokens.kt, K4Theme.kt, components/GlassPanel.kt, AppearancePreferences.kt (append), res/values/k4_v3.xml (append ALL new strings: settings_search_hint/no_results, settings_glass_*, settings_blur_level/subtle/standard, settings_sheen, settings_reduce_motion, settings_compact_rows + descriptions, settings_advanced_*; no duplicate names), themed/Scaffold.kt (backdrop/fade spec only). Accept: assembleDebug green with zero caller changes; no @Suppress("unused") in GlassPanel; defaults render like today.
T2 Settings shell: SettingsScreen.kt, SettingsDashboard.kt (uniform SettingsEntry row, SettingsGroup(collapsible=false, groupKey, highlighted) with defaults, rememberSaveable(groupKey), search + hit index, FAQ without animateContentSize).
T3 AppearanceSettings.kt, PlayerSettings.kt (regroup + glass/motion rows; every preference write preserved 1:1).
T4 CacheSettings.kt, DatabaseSettings.kt, OtherSettings.kt, About.kt, LogsScreen.kt, UserGuide.kt (regroup, Advanced collapsible; backup/restore/transfer/troubleshooting logic byte-identical).
T5 Player.kt, Queue.kt, Thumbnail.kt, Controls.kt, components/BottomBar.kt, PlayerActionButton.kt, SeekBar.kt, themed/FloatingActionsContainer.kt (motion + glass shell).
T6 AudioScreen.kt, MusicCards.kt, items/SongItem.kt (EffectCard -> Nested glass; tokens).
Order: T1 -> T2 -> (T3,T4) in parallel with (T5,T6). Builds must not run concurrently with other agents' edits to avoid spurious errors: only the integrator runs the build between phases.

## Risks
Contrast of Nested alpha over bright artwork; static search index drift (grep-count check); collapsible group keys must be non-localized; rename of any pref key silently resets user settings.
