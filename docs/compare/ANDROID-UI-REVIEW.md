# Android UI redesign — runtime review (c0cc01b → HEAD 770016b)

Scope: `app/src/main/kotlin/com/k4music/android/ui`, `.../preferences`, `app/src/main/res` (30 files, ~1294+/533−).
Method: static trace of the full diff plus the current files around every changed line. Nothing was run on a device; items that depend on rendering or feel are marked SUSPECTED. Findings order by severity inside each class. All `file:line` refer to HEAD (770016b).

---

## CONFIRMED (traced through code)

### C1 · HIGH — Scroll-to-group overshoots by the viewport's top offset
`ui/screens/settings/SettingsScreen.kt:518-522`

```kotlin
val top = snapshotFlow { groupTop }.first { it != null } ?: return@LaunchedEffect
...
val target = (scroll.value + top - desiredTop).toInt().coerceIn(0, scroll.maxValue)
```

`top` is `positionInRoot().y` of the group. In a `verticalScroll` column, at the moment of measurement
`top = containerTop + K − scroll.value`, where `K` = the group's content offset and `containerTop` = the root-space Y of
the scrollable `Column` itself. Substituting into the code's formula:

`target = scroll.value + top − desiredTop = K + containerTop − desiredTop`

The correct target is `K − desiredTop` (so the group lands at `containerTop + desiredTop`). The formula is right only if
`containerTop == 0`, i.e. the viewport starts at the window's top edge — but it does not: the themed `Scaffold` top bar
sits above the screen, and `SettingsCategoryScreen` applies `LocalPlayerAwareWindowInsets` (status bar) inside the
column. So every search-hit scroll overshoots by exactly `containerTop` px (~status bar + top bar, roughly 90–110 dp):
the target group's top ends up hidden under the top bar instead of 16 dp below it. On short pages `coerceIn(0,
maxValue)` hides part of the error, on long pages (Appearance, Other) it is fully visible.

Exact fix — capture the container's root Y and subtract it:

```kotlin
// SettingsScreen.kt
private val LocalSettingsViewportTop = staticCompositionLocalOf { 0f }

@Composable
fun SettingsCategoryScreen(...) {
    var viewportTop by remember { mutableFloatStateOf(0f) }
    CompositionLocalProvider(
        LocalSettingsScrollState provides scrollState,
        LocalSettingsViewportTop provides viewportTop
    ) {
        Column(
            modifier = modifier
                ...
                .onGloballyPositioned { viewportTop = it.positionInRoot().y }
                .let { if (scrollState != null) it.verticalScroll(scrollState) else it }
                ...
```

and in `SettingsGroup` (line 522):

```kotlin
val viewportTop = LocalSettingsViewportTop.current
val target = (scroll.value + top - viewportTop - desiredTop).toInt().coerceIn(0, scroll.maxValue)
```

Secondary, same block: the effect sets `expanded = true` (line 517) and then scrolls while `expandVertically` is still
running; `scroll.maxValue` is read mid-expansion, so on bottom-of-page groups the clamp can fire too early. Cheap
hardening: wait for layout to settle before scrolling, e.g. `delay(if (reduceMotion) 0 else 220)` after `expanded =
true`, or re-run the scroll once `maxValue` changes.

### C2 · MEDIUM — "Blur level" setting is a no-op
`ui/screens/settings/AppearanceSettings.kt:215-218` (write), `preferences/AppearancePreferences.kt:47` (pref),
`ui/theme/Tokens.kt:28-31` (`GlassBlur.subtle/standard` = 12/20 dp).

`glassBlurLevel` is written by the settings entry and consumed nowhere: `grep -rn glassBlurLevel` hits only the pref and
the selector; `GlassBlur.` is referenced by nothing outside Tokens.kt. `k4GlassSurface` is explicitly blur-free. The
user picks Subtle/Standard and nothing changes, ever.

Fix (choose one):
1. Wire it: pass `GlassBlur` radius into whatever surface actually blurs (today only `Thumbnail`/`LyricsDialog` blur,
   which are artwork blur, not glass blur) — most honest option is (2).
2. Remove the entry + pref + tokens + hit + strings until real glass blur exists (ponytail rule: no dead settings).
   If kept, at minimum it must do something visible.

### C3 · MEDIUM — LyricsDialog blur not SDK-gated, no scrim, slide not reduced
`ui/screens/player/LyricsDialog.kt:75-79` (`tween(500)` slides), `:115` (`.blur(radius = 8.dp)`).

`Thumbnail.kt` was given the full treatment (`blurSupported = SDK >= S` at :113, gated blur at :246, scrim fallback at
:255-259); `LyricsDialog` was not. Below API 31 `Modifier.blur` silently no-ops, so the full-brightness artwork sits
sharp behind the lyrics (contrast loss vs. the blurred look on 31+). The 500 ms slides also ignore `reduceMotion`.

Exact fix in `LyricsDialog.kt`:

```kotlin
import android.os.Build
import androidx.compose.animation.core.snap
import androidx.compose.ui.graphics.Color
import com.k4music.android.ui.theme.LocalReduceMotion

// inside LyricsDialog, before AnimatedContent:
val reduced = LocalReduceMotion.current
val blurSupported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

// transitionSpec (lines 75-79):
val slideSpec = if (reduced) snap() else tween(500)
... slideIntoContainer(towards = direction, animationSpec = slideSpec) ...
... slideOutOfContainer(towards = direction, animationSpec = slideSpec) ...

// image modifier (line 115):
.then(if (blurSupported) Modifier.blur(radius = 8.dp) else Modifier)

// after the AsyncImage, mirroring Thumbnail.kt:255-259:
if (!blurSupported) Box(
    modifier = Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.55f))
)
```

### C4 · MEDIUM — Wavy seekbar's infinite wave ignores reduceMotion and isActive
`ui/components/SeekBar.kt:295-300`

```kotlin
val progress by rememberInfiniteTransition(label = "").animateFloat(
    initialValue = 0f, targetValue = 1f,
    animationSpec = infiniteRepeatable(tween(2000, easing = LinearEasing)), label = ""
)
```

The diff added `reduced` and snap-gated the two `transition.animateDp` values right above it, but left the wave
untouched. The transition runs forever (per-frame draw invalidation of the `Canvas` at :345 — draw-phase only, but
continuous), even when `isActive == false` (wave flattened) and when the user asked for reduced motion. This is one of
the two seekbar styles selectable from search (`seek_bar_style`), so it is on the player screen routinely.

Exact fix (both branches are `State<Float>`, so the swap is composition-stable):

```kotlin
val progress = if (reduced || !isActive) remember { mutableStateOf(0f) }
    else rememberInfiniteTransition(label = "").animateFloat(
        initialValue = 0f, targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(2000, easing = LinearEasing)), label = ""
    )
```
(and read `progress.value` / keep the existing `by` delegation on the new val).

### C5 · LOW-MEDIUM — MiniEqualizerBars "reduced" is a 60 s animation, not stillness
`ui/items/SongItem.kt:326,335,344` — `tween(if (reduced) 60_000 else 300/380/260)` inside
`infiniteRepeatable(RepeatMode.Reverse)`.

Not acceptable as the reduce-motion treatment: `rememberInfiniteTransition` still ticks every frame for as long as the
row is composed (the values are read inside `Canvas { ... }` at :352-367, so the cost is per-frame redraw, unchanged
from before), and the bars still visibly creep over a minute. Reduce-motion intent (stillness + battery) is not met.

Exact fix — static bars when reduced, keeping the drawing in one place:

```kotlin
if (reduced) {
    Canvas(modifier.size(width = 16.dp, height = 14.dp)) { drawEqBars(color, 0.55f, 0.85f, 0.40f) }
} else {
    val transition = rememberInfiniteTransition(label = "eqBars")
    ... existing three animateFloat + Canvas { drawEqBars(color, h1, h2, h3) }
}
// private fun DrawScope.drawEqBars(color: Color, vararg factors: Float) { ...existing body... }
```

### C6 · LOW-MEDIUM — BottomSheet never picks up a reduceMotion toggle
`ui/components/BottomSheet.kt:318` — `remember(key, safeDismissed, safeExpanded, safeCollapsed, coroutineScope,
density)` does not include `reduceMotion`, so the constructed `BottomSheetState` keeps the value it was built with
(`:141`, val). The in-code comment claims "applies on next sheet creation", but re-creation only happens when bounds/
key/scope/density change — a sheet created at app start (player sheet lives for the session) never sees the toggle.

Fix: add `reduceMotion` to the remember key list (one-word diff; the sheet re-inits at `previousAnchor`'s bound, which
is acceptable for a settings change), or demote the field to `var` and assign it during composition
(`state.reduceMotion = reduceMotion`) to avoid resetting an in-flight sheet.

### C7 · LOW — BottomSheet soft-collapse/expand bypass the reduced-motion spec
`ui/components/BottomSheet.kt:190-192`

```kotlin
fun collapseSoft() = collapse(tween(300))
fun expandSoft() = expand(tween(300))
fun dismissSoft() = dismiss(tween(300))
```

These hard-coded specs defeat `sheetSpec` (:131), so the predictive-back collapse (`:92`), cancel-expand (`:93`) etc.
still run a 300 ms tween with reduce motion on. Fix: `if (reduceMotion) snap() else tween(300)` in each (or route
through `K4Motion.spec(300, reduceMotion)`).

### C8 · LOW-MEDIUM — Pending search highlight can stick and replay
`ui/screens/settings/SettingsScreen.kt:514-530`

The consume (`request.onConsumed(request.id)`) is the last line after `delay(760)`. Leaving the tab during the flash
(e.g. tapping another tab, or back) disposes the `LaunchedEffect` before consumption; the request lives in
`rememberSaveable`, so revisiting that tab re-runs the effect — the screen scrolls and flashes again on a search the
user made minutes ago (and once more after process death). Note the effect keys (`highlightRequest?.id,
isPendingTarget, collapsible`) are correct for the happy path; the gap is cancellation-only.

Fix — consume under cancellation, safely (the id guard in `onConsumed` makes double-consume a no-op; a superseded
request has a different id and is ignored):

```kotlin
LaunchedEffect(highlightRequest?.id, isPendingTarget, collapsible) {
    val request = highlightRequest
    if (request != null && isPendingTarget) {
        try {
            if (collapsible) expanded = true
            ... scroll / flash / delay ...
        } finally {
            request.onConsumed(request.id)
        }
    }
}
```
(drop the trailing `request.onConsumed` inside `try` to keep a single call site).

### C9 · LOW — Search index advertises entries that don't exist on this device
`ui/screens/settings/SettingsDashboard.kt:92` (`show_song_cover`, tab 1, groupKey `appearance_lockscreen`) vs
`AppearanceSettings.kt:191` — the Lockscreen group (and its only entry) is composed only when
`!isAtLeastAndroid13`. Mirror image: the `language` hit (`SettingsDashboard.kt:78`) targets an entry that exists only
on 13+ (`AppearanceSettings.kt:159`). On the mismatched OS the search result navigates to the tab, nothing highlights,
nothing scrolls, the request is never consumed — a dead search result.

Fix: gate the two hits at index build time: `settingsHitIndex(context)` already takes a Context; pass
`android.os.Build.VERSION.SDK_INT >= 33` (or reuse the existing `isAtLeastAndroid13` util) and skip
`show_song_cover` on 13+, `language` below 13.

### C10 · MEDIUM (a11y) — Settings rows/groups expose no role or state
- `SettingsScreen.kt:381` — `clickable(enabled = isEnabled, onClick = onClick)`: no `role`. TalkBack announces plain
  text with no control type for every settings row.
- `SettingsScreen.kt:398-408` `SwitchSettingsEntry` → custom `Switch` (`components/themed/Switch.kt`) has **zero**
  semantics (grep: no `semantics`/`toggleable`/`role` in the file); the row is a clickable with a trailing Canvas, so
  the checked state is invisible to screen readers.
- `SettingsScreen.kt:551,573` — collapsible group header: `clickable { expanded = !expanded }` without `role`, and the
  chevron `Icon(contentDescription = null)`; collapsed/expanded state is not exposed.
- Touch targets are fine: rows are `heightIn(min = 60.dp / 50.dp compact)` (:375), slider row 48 dp (:302).

Exact fix (minimal):
- `SettingsEntry`: `it.clickable(enabled = isEnabled, role = Role.Button, onClick = onClick)` (import
  `androidx.compose.ui.semantics.Role`).
- `SwitchSettingsEntry`: pass `modifier.semantics { role = Role.Switch; stateDescription = ... }` or better, render the
  row with `Modifier.toggleable(value = isChecked, role = Role.Switch, onValueChange = onCheckedChange)` semantics and
  drop the row-level click. Localized on/off from `R.string` for `stateDescription`.
- Group header (collapsible): add `role = Role.Button` and a `stateDescription` (expanded/collapsed), or
  `contentDescription` on the chevron icon; also the header Row should have a 48 dp min height (currently
  `padding(vertical = 2.dp)` + text — it clears 48 dp only via the text lines, verify on single-line titles).

### C11 · INFO — Dead parameter
`SettingsScreen.kt:495` — `SettingsGroup(highlighted: Boolean = false)` has no caller (grep `highlighted =` across
settings: none); group flash works only via `flashActive`. Remove it or wire it; do not leave a fake API.

### C12 · LOW — Composition-scoped state read in `Thumbnail` like-button
`ui/screens/player/Thumbnail.kt:302-306` — `graphicsLayer(scaleX = scale, scaleY = scale, alpha = opacity, ...)` uses
the parameter overload, so the animated values are read in composition and the whole AnimatedContent child (the
artwork box incl. lyrics slot) recomposes every frame of the like spring. Lambda overload defers to draw phase:
`graphicsLayer { scaleX = scale; scaleY = scale; alpha = opacity; shadowElevation = 8.dp.px.toFloat() }`. Short bursts
only (double-tap middle third), hence LOW.

---

## SUSPECTED (plausible, needs a device/visual pass)

### S1 · Nested glass over bright artwork — text contrast
`FeaturedMusicCard` / `MusicShortcut` (`components/MusicCards.kt:128-135, 238-245`) render on `GlassLevel.Nested`
(fill alpha 0.62 → 0.52) directly above the home backdrop and next to 112 dp artwork; About/UserGuide/Dashboard panels
are Nested too. In light mode, white-ish text over ~0.57-alpha background1 over a bright backdrop gradient may drop
below 4.5:1. Check on device over the brightest backdrop segment; if it fails, either raise those two cards to Shell or
floor the Nested bottom alpha (0.52 → 0.62).

### S2 · BottomSheet spring feel
`BottomSheet.kt:131` — `spring(dampingRatio = 0.88f, stiffness = 260f)` replaces `spring()` (no-bounce, 1500).
Settle time roughly triples (~0.6–0.8 s) with a slight bounce; combined with `velocity > 250` px/s fling thresholds the
sheet may feel sluggish. Design call — verify on device.

### S3 · rimScale mapping changes edge brightness for all default callers
`components/GlassPanel.kt:39` — `rimScale = (borderAlpha / 0.16f)`: with the default `borderAlpha = 0.06f` every
GlassPanel edge is now at 37.5% of the built-in rim brightness, and any future caller passing `borderAlpha > 0.16f`
clamps to a full-strength rim (old code capped the drawn border at 0.08 alpha). Only `Queue.kt:247` (0.16 → 1.0) and
`SettingsScreen.kt:545` (0.12 → 0.75) pass explicit values, so intent seems preserved there. Visual check only.

### S4 · Collapsing Advanced mid-troubleshoot cancels the work silently
`OtherSettings.kt` (~:260) — `troubleshootScope = rememberCoroutineScope()` now lives inside the collapsible group
content; collapsing Advanced disposes the scope, cancelling a running `Dependencies.upgradeYoutubeDl()` (toast said
"please wait", then nothing; `runCatching` swallows the `CancellationException`, so the failure toast never fires).
Pre-existing exposure existed only when navigating away; the collapsible group makes it one tap. Consider hoisting the
scope + state to the screen level.

### S5 · Pre-existing per-frame recomposition in BottomSheet (not introduced here)
`BottomSheet.kt:66-68` — `offset(y = (state.expandedBound - state.value)...)` and `if (state.value >
state.collapsedBound)` read the animated value in composition: the entire sheet content recomposes every frame during
drag/settle. Fix when touched next: lambda `offset { }` + `derivedStateOf { state.value > state.collapsedBound }` for
the gate (the `graphicsLayer` alpha at :85 is already correctly deferred).

---

## Verified OK (hunt items that passed)

- **Hit → group resolution**: all ~60 `SettingsHit` entries resolve to a real group. Explicit keys match exactly:
  `appearance_*` (AppearanceSettings.kt:54,135,158,193,205,246), `cache_storage` (CacheSettings.kt:32,47),
  `database_backup/restore/transfer/privacy_history` (DatabaseSettings.kt:148,171,197,297),
  `other_library/privacy/advanced` (OtherSettings.kt:115,150,175). Localized-title hits match at runtime
  (`songs`, `settings_t3_playback`, `audio`, `creator`, `diagnostics`, `open_source_credits`) because the index is
  built with the same Context/locale that renders the pages; PlayerSettings.kt:37 was retitled to
  `settings_t3_playback` to match.
- **Collapsed Advanced reachable from search**: hit → `onCategory(5)` + `onSettingHit`; `SettingsGroup`'s effect sets
  `expanded = true` for the collapsible group (`SettingsScreen.kt:517`), group key is the non-localized literal
  `other_advanced` (OtherSettings.kt:175) so the saveable expanded state is locale-stable. Troubleshooting buttons
  (yt-dlp, logs) moved out of the old hidden toggle and are visible inside the group.
- **rememberSaveable group keys vs locale**: only one collapsible group exists (OtherSettings Advanced) and it uses a
  stable literal. The localized-title groups (`songs`, `Playback`, `Audio`, `creator`, …) get localized saveable keys,
  but they are not collapsible, so the key can't change observable behavior (C9's stale hits are a separate, listed
  issue).
- **Preference keys purely additive**: `preferences/` diff touches only `AppearancePreferences.kt`, only `+` lines
  (liquidGlass, glassBlurLevel, glassSheen, reduceMotion, compactRows); `autoPip`/`openPlayer`/`accentColorHex`
  unchanged. `res/` diff is only additive strings in `values/k4_v3.xml`. Prefs are `mutableStateOf`-backed
  (`compose/preferences/.../PreferencesHolders.kt:35`), so all direct reads (BottomBar, GlassPanel, MiniPlayer,
  SettingsEntry row height, K4Theme) recompose on toggle.
- **compactRows coverage**: `SettingsEntry` is the single row component and switches 60 ↔ 50 dp
  (`SettingsScreen.kt:375`); both ≥ 48 dp.
- **Glass drawWithCache cost**: `k4GlassSurface` (`theme/K4Theme.kt:143-205`) builds wash/edge brushes and the
  `createOutline` corner inside the cache block → rebuilt only on size change; `onDrawBehind` is allocation-free
  (two `drawRoundRect` with cached brushes). `Brush.verticalGradient` is allocated per modifier build (per caller
  recomposition), not per frame — acceptable. Alpha levels match spec: Shell 0.88→0.76, Nested 0.62→0.52
  (`K4Theme.kt:159-163`); `alphaOverride = 1f` when `liquidGlass = false` gives the opaque `background1` fallback in
  BottomBar, MiniPlayer, FeaturedMusicCard, MusicShortcut, GlassPanel.
- **Thumbnail blur gating** is correct: `blurSupported` at `:113`, blur applied only when supported and radius > 0
  (`:246`), scrim fallback scaled by the animated radius on < 31 (`:255-259`) — LyricsDialog is the miss (C3).
- **minSdk 24 API usage**: haptics are only `HapticFeedbackConstants.CONTEXT_CLICK` (API 23) in BottomBar.kt:84 and
  PlayerActionButton.kt:63,117 — safe. No direct RenderEffect use. Insets go through Compose
  `WindowInsets`/`LocalPlayerAwareWindowInsets` (backported). `Settings.Global.ANIMATOR_DURATION_SCALE` (API 1) fine.
- **LocalReduceMotion default**: `staticCompositionLocalOf { false }` (`K4Theme.kt:46`) = full motion when read outside
  `K4Theme` — the safe default, and Dialog/Popup compositions inherit composition locals, so no gap in practice.
  `systemReduceMotion` caches per process (`K4Theme.kt:50-58`, read once at `:268`): toggling the system animator
  scale mid-session is not picked up until restart — acceptable and commented, but worth a note in release docs.
- **Reduced-motion coverage elsewhere**: Scaffold tab crossfade, FloatingActions slide in/out (500 ms → 220 ms
  `K4Motion.slow`, snap when reduced), Switch thumb (snap/spring), SeekBar drag transitions, Controls/MiniPlayer/Queue
  fades, Thumbnail slides/blur-elevation — all gated via `K4Motion.spec(..., reduced)` or explicit `snap()`.
- **animateContentSize grep**: two removed by the redesign (TextToggle.kt, Thumbnail.kt); one remains at
  `components/themed/MediaItemMenu.kt:733` — pre-existing, untouched by this diff; gate with `K4Motion.spec` if strict
  reduce-motion compliance is wanted.
- **derivedStateOf**: BottomSheet's four (`dismissed/collapsed/expanded/progress/collapsing`) are equality-based and
  correct. `CacheSettings.kt:~66` `remember { derivedStateOf { cache.cacheSpace } }` is useless (reads non-snapshot
  state, never invalidates) — pre-existing, only re-indented by the diff; the size still refreshes on unrelated
  recompositions, same as before.

## Not done here

- `WORKLOG.md` was not updated: the session's strict scope allows writing exactly one file
  (`docs/compare/ANDROID-UI-REVIEW.md`); log this review there when the scope allows.
- Nothing was executed (no device/emulator); every CONFIRMED item is a code trace, every feel/contrast item is
  SUSPECTED pending a run.
