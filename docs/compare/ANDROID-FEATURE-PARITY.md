# Android feature parity: redesign vs original

Date: 2026-12-14
Original tree: `.tools/original/K4Audio-main/` (referred to below as `OLD/`)
Current tree: repository root (referred to below as `NEW/`)
Scope: Android app only. No network access, no files outside the workspace.

## Verdict

**LOST: 0 user-visible Android features.**

- 544 of 547 distinct original string-resource references survive; the other 3 are deliberate relabels/collapse changes (details below), not removed capabilities.
- All 64 original settings rows, 8 settings tabs, 8 dashboard categories, 10 FAQ entries, 16 guide items, 11 routes, 4 bottom-nav destinations, 7 manifest components and 12 permissions are still present.
- 35 of 103 UI files changed, 68 are byte-identical, and no file was deleted.

Verification is static (source, resources, manifest, build config). No emulator/device run was possible inside the requested scope.

## Method

1. `diff -rq` over `ui/`, `preferences/`, `res/`, `service/`, `app/src/main/`, `compose/`, `core/`.
2. `git diff --no-index` on every changed file; read every removed line, not just additions.
3. Compared sets of `R.string.*` references globally and per file.
4. Compared route-symbol use counts and bottom-nav destinations.
5. Extracted every preference declaration key/default and diffed the files.
6. Diffed manifest components, permissions, `exported` flags, foreground-service types and intent filters.
7. Re-checked every player/queue gesture and every media-browser/notification entry point.

## PRESERVED (evidence)

| Surface | Original | Current | Result |
|---|---|---|---|
| Composable UI files | 103 | 103 | 35 restyled, 68 byte-identical, 0 deleted |
| Settings tabs | 8 (indices 0-7) | 8 (same indices) | labels, icons, `canHide` unchanged (`NEW/app/src/main/kotlin/com/k4music/android/ui/screens/settings/SettingsScreen.kt:166-173`) |
| Settings rows | 64 | 69 | all 64 originals present; 5 new glass/motion rows |
| Dashboard categories | 8 | 8 | same tab targets (`NEW/.../SettingsDashboard.kt:190-204`) |
| FAQ entries | 10 | 10 | same question/answer pairs (`NEW/.../SettingsDashboard.kt:156-166`) |
| User guide | 16 items / 6 sections | 16 / 6 | same (`NEW/.../UserGuide.kt`) |
| Routes | 11 | 11 | identical definitions in `Routes.kt`; use counts identical for all 11 |
| Bottom navigation | 4 | 4 | Home, Discover, Search, Library, same order (`NEW/.../BottomBar.kt:41-46`) |
| Distinct `R.string` references | 547 | 588 | 544 preserved, 3 intentional drops, 44 added |
| Manifest components | 7 | 7 | 1 activity, 3 services, 3 receivers |
| Permissions | 12 | 12 | set-identical |
| `android:exported` flags | 8 | 8 | identical |
| Intent filters | 12 | 13 | all 12 originals untouched; 1 Spotify filter added |
| Preference files | 6 | 6 | 5 byte-identical; Appearance keeps 14/14 original keys/defaults, adds 5 |
| Resource files | - | 4 changed | `k4_v3.xml` (+59 lines: 43 strings, 1 plural, comments) + 3 drawables with `autoMirrored`; no strings/resources removed |
| Manifest diff | - | +43 / -0 | comments, `usesCleartextTraffic`, Spotify filter only |

Route use-count parity (occurrences excluding each route's declaration, old -> new): `albumRoute` 22->22, `artistRoute` 15->15, `builtInPlaylistRoute` 8->8, `localPlaylistRoute` 4->4, `logsRoute` 4->4, `playlistRoute` 11->11, `moodRoute` 7->7, `searchResultRoute` 10->10, `searchRoute` 9->9, `settingsRoute` 6->6, `audioRoute` 9->9.

High-risk features confirmed present:

- Player: tap artwork for lyrics, long-press for stats, double-tap left/right thirds to seek, double-tap middle to like (`NEW/.../player/Thumbnail.kt:198-235`).
- A-B loop and playback speed; equalizer route; radio; song menus with play-next, enqueue, start radio, add-to-playlist, download, hide, go-to-album/artist (`NEW/.../themed/MediaItemMenu.kt`; diff contains no removed menu entries).
- Queue: swipe-to-remove still gated by `PlayerPreferences.horizontalSwipeToRemoveItem` (`NEW/.../player/Queue.kt:406-407`); playback speed presets, sleep timer, lyrics and queue sheets intact.
- Sleep timer: chip on the player plus the long-press "until song end" path in the song menu (`NEW/.../player/Controls.kt:217-260`, `NEW/.../themed/MediaItemMenu.kt:711-716`).
- Notification: previous / play / pause / next / like / repeat, compact view 0,1,2, same PendingIntents (`NEW/.../service/PlayerService.kt:1310-1347`).
- Android Auto: `onGetRoot`, `onLoadChildren`, `onPlayFromMediaId`, `onPlayFromSearch`, `onSkipToQueueItem`, custom actions all still implemented (`NEW/.../service/PlayerMediaBrowserService.kt:82-308`); `allowed_media_browser_callers.xml` and `automotive_app_desc.xml` byte-identical.
- Settings: all original rows reached (including Android Auto, battery optimization, invincible service, dynamic thumbnails, backup/restore, transfer, playback history, quick picks, blacklist, equalizer).
- Manifest: `MainActivity` plus all services/receivers, all 12 permissions, all original intent filters (MAIN/LAUNCHER, MUSIC_PLAYER, LEANBACK, APPLICATION_PREFERENCES, SEARCH, VIEW, SEND, audio-effect control panel) unchanged.

## CHANGED (intentional)

### 1. Settings information architecture

Reason: the settings pages became searchable and grouped; labels that no longer described their contents were renamed. Every original control is still reachable.

- Group header "Cleanup" -> "Privacy & history" (`OLD/.../settings/DatabaseSettings.kt:259` -> `NEW/.../settings/DatabaseSettings.kt:296`); the same 4 rows (pause playback history, reset quick picks, pause playtime, reset blacklist) remain.
- Group header "Search history" -> "Privacy" (`OLD/.../settings/OtherSettings.kt:128` -> `NEW/.../settings/OtherSettings.kt:149`); pause/clear history rows unchanged.
- Group "Player" -> "Playback" on the Player tab (`OLD/.../settings/PlayerSettings.kt:37` -> `NEW/.../settings/PlayerSettings.kt:37`); all 16 rows unchanged.
- Other tab split into Library / Privacy / Advanced. Android Auto, dynamic thumbnails, battery optimization, invincible service and troubleshooting now sit inside a collapsible "Advanced" group that starts collapsed (`NEW/.../settings/OtherSettings.kt:173-176`). Reachable by expanding, and settings search auto-expands the target group (`NEW/.../settings/SettingsScreen.kt:546-551`).
- Troubleshooting's reveal button "Show troubleshoot section" (`OLD/.../settings/OtherSettings.kt:362`) is gone; the section and its 4 actions (upgrade yt-dlp, reload internals, kill app, show logs) live inside Advanced (`NEW/.../settings/OtherSettings.kt:268-353`). This is why `R.string.show_troubleshoot_section` is now unused.
- New dashboard search index covers the settings rows and deep-links to the owning tab/group (`NEW/.../settings/SettingsDashboard.kt:78-153`, `:181-250`).

### 2. Appearance additions (5 new rows, no old row removed)

- New prefs with defaults: `liquidGlass=true`, `glassBlurLevel=Standard`, `glassSheen=true`, `reduceMotion=false`, `compactRows=false` (`NEW/.../preferences/AppearancePreferences.kt:46-50`). The original 14 declarations and defaults are untouched (diff: 10 insertions, 0 deletions).
- New "Glass & motion" group (`NEW/.../settings/AppearanceSettings.kt:205-241`). Liquid glass off restores opaque panels; reduce motion shortens animations; compact rows shrink row height.
- Default appearance changes: translucent panels and a 20 dp artwork blur behind lyrics (previously a hard-coded 8 dp). Both are user-adjustable.

### 3. Motion/visual system

- New `K4Motion` tokens (`fast=120`, `base=180`, `NEW/.../theme/Tokens.kt:47-49`) and `LocalReduceMotion` replace ad-hoc 500 ms springs/tweens in menus, sheets, seek bar, switches, lyrics and floating buttons.
- `animateContentSize()` removed from `TextToggle` (`OLD/.../themed/TextToggle.kt:41`) and the sleep-timer badge; size changes are instant. No control or state is lost.
- Radius tokens changed from sm/md/lg = 8/12/16 dp to 12/18/24 dp plus xl = 28 dp (`NEW/.../theme/Tokens.kt:23-28`); spacing tokens added. Visual only.
- Glass surfaces were rewritten (`GlassPanel.kt`, `K4Theme.kt`); bottom bar is transparent over the gradient with a brand pill on the selected tab.
- Artwork blur is now API 31+ only with a dark-scrim fallback below 31 (`NEW/.../player/Thumbnail.kt:179-182`, `:250-262`; `NEW/.../player/LyricsDialog.kt:63-66`, `:125-141`). Old code called `Modifier.blur` unconditionally (no-op below 31).

### 4. Player/queue additions and behavior fixes

- Sleep-timer chip next to A-B loop, replacing nothing (`NEW/.../player/Controls.kt:103-107`, `:217-260`); A-B loop labels moved from hard-coded English to `R.string.ab_loop*`.
- "Clear queue" confirmation and menu entry (`NEW/.../player/Queue.kt:509-512`, `:549`).
- "Until song ends" no longer fires instantly when the player duration is still `C.TIME_UNSET` (`NEW/.../themed/MediaItemMenu.kt:596-606`, `NEW/.../player/Controls.kt:235-243`).
- Haptic feedback and press-scale feedback on player buttons and bottom navigation (`NEW/.../components/PlayerActionButton.kt:61-70`, `NEW/.../components/BottomBar.kt:82-86`).
- Spotify keys skip YouTube radio seeding because a Spotify id is not a YouTube video id (`NEW/.../screens/searchresult/SearchResultScreen.kt:149-153`, `NEW/.../screens/player/Player.kt:745-749`).

### 5. Reliability fixes that change edge behavior

- Explicit `FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK` on API 29+ (`NEW/.../service/ServiceNotifications.kt:92-93`); notification content/actions unchanged.
- Precache keeps a download pinned only after its DB insert succeeds, and posts the failure toast on the main thread (`NEW/.../service/PrecacheService.kt:319-325`).
- Database migration updates are parameterized, `contentLength` is read as `Long`, and the `loudnessBoost` column is added only when missing, so upgrading twice no longer crashes (`NEW/.../Database.kt:1015-1026`, `:1134-1136`, `:1232-1246`).
- `CallValidator` closes its XML parser and synchronizes its cache (`NEW/core/data/src/main/kotlin/com/k4music/core/data/utils/CallValidator.kt`).
- `InvincibleService` only calls `startForeground` when foreground services are allowed (`NEW/.../utils/InvincibleService.kt:78`).

### 6. New features (additive; nothing replaced)

- Spotify track/album/playlist links: manifest VIEW filter (`NEW/app/src/main/AndroidManifest.xml:175-205`) and URL handler (`NEW/.../MainApplication.kt:577-580`).
- Library transfer: send library and "enter code" pairing (`NEW/.../settings/DatabaseSettings.kt:195-290`; new `transfer_*` strings).
- Listening-time totals (`NEW/.../Database.kt:736-741`; `formatListeningTime`).
- Settings search (`NEW/.../settings/SettingsDashboard.kt:181-250`).
- `android:usesCleartextTraffic="false"` (`NEW/app/src/main/AndroidManifest.xml:68`). No `http://` endpoint exists in app code, so no current feature depends on cleartext.
- New strings are English-only in `values/k4_v3.xml`; existing locale files are unchanged, so untouched labels keep their translations, while renamed/new labels fall back to English until translated.

## LOST (bugs)

**None.** No removed screen, route, settings row, gesture, menu action, notification action, permission, component, exported flag or intent filter was found.

The three original settings/menu strings that are no longer referenced are deliberate, not broken features:

| String | Old use | Replacement |
|---|---|---|
| `R.string.cleanup` | Database group header (`OLD/.../settings/DatabaseSettings.kt:259`) | `R.string.settings_t4_privacy_history` = "Privacy & history" (`NEW/.../settings/DatabaseSettings.kt:296`) |
| `R.string.search_history` | Other group header (`OLD/.../settings/OtherSettings.kt:128`) | `R.string.settings_t4_privacy` = "Privacy" (`NEW/.../settings/OtherSettings.kt:149`) |
| `R.string.show_troubleshoot_section` | Reveal button for the troubleshooting block (`OLD/.../settings/OtherSettings.kt:362`) | Collapsible "Advanced" group header (`NEW/.../settings/OtherSettings.kt:173-176`); the 4 troubleshooting actions remain at `:268-353` |

Optional cleanup (no behavior change): delete those three entries from `NEW/app/src/main/res/values/strings.xml`. Keeping them is harmless; they are just dead resources.
