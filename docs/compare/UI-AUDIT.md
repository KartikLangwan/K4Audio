# UI Audit — windows-tauri/ui (post-redesign: liquid glass, settings rebuild, row menus, import/export)

**Scope read (read-only):** `ui/src/main.ts` (1704 lines), `ui/src/api.ts` (1132 lines), `ui/src/style.css` (578 lines), `ui/index.html`, `ui/scripts/audit.mjs`, `ui/scripts/shots.mjs`, `ui/scripts/smoke.mjs`.
**Backend cross-check:** `windows-tauri/API.md` (full), `src-tauri/src/commands.rs` (`generate_handler` list), `src-tauri/src/settings.rs`, `src-tauri/src/player.rs`, `src-tauri/src/downloads.rs`, `src-tauri/src/spotify.rs`, `src-tauri/src/mediakeys.rs`, `src-tauri/tauri.conf.json` (CSP), `src-tauri/capabilities/default.json`, `ui/vite.config.ts`.

**Findings: 13 CONFIRMED (traced) + 4 SUSPECTED = 17 total.**

---

## CONFIRMED (traced)

### C1 · Settings import has no per-key type validation — one bad key bricks the Settings screen until reload — **Severity: Medium**
- `ui/src/main.ts:1542-1558` (import handler)
- `ui/src/main.ts:199-203` (`saveSettings` merges into global before backend round-trip)
- `ui/src/api.ts:990-1010` (`api.saveSettings` wire mapping, `s.libraryFolders.join(',')`)

**Trace.** Prototype pollution is *not* possible — `allowed` is a fixed allowlist built from `Object.keys(DEFAULT_SETTINGS)`, so `__proto__`/`constructor` keys are skipped. The backend is also solid: `settings.rs` `apply_key` type-checks and clamps every known key and preserves unknown keys in `extra` verbatim. The hole is client-side: imported values are copied verbatim into `patch`, and `saveSettings()` merges them into the **global `settings` object before** the backend round-trip:

1. Import file with `"libraryFolders": "C:\\x"` (string, not array) → global `settings.libraryFolders` is now a string.
2. `api.saveSettings` calls `s.libraryFolders.join(',')` → `TypeError` → caught → toast — but the global stays poisoned.
3. Next visit to `#/settings/library` → `settings.libraryFolders.map(...)` throws → `render()`'s catch swaps the screen for "Something went wrong". Every route change to Settings re-throws.
4. Follow-on damage: the "Add folder" flow (`main.ts:1584`) does `[...settings.libraryFolders, path]` — spreading a string yields an array of single characters, which then **persists garbage `localFolders` to the backend** (approved-roots list).
5. Non-crashing type confusion also diverges UI vs backend: `"smartFallback": "yes"` shows "Fallback off" locally while the backend keeps its previous value; `"eqBands": "12"` persists silently into backend `extra` (healed only on reload via `getSettings` validation of `eqBands`/`blurLevel`/`motionIntensity`).

**Exact fix** (in the import handler, before merging):

```ts
const isBool = (v: unknown) => typeof v === 'boolean'
const isNum = (v: unknown) => typeof v === 'number' && Number.isFinite(v)
const isStr = (v: unknown) => typeof v === 'string'
const OK: Record<string, (v: unknown) => boolean> = {
  libraryFolders: (v) => Array.isArray(v) && v.every(isStr),
  eqBands: (v) => Array.isArray(v) && v.length === 5 && v.every(isNum),
  themeMode: (v) => v === 'dark' || v === 'light' || v === 'system',
  motionIntensity: (v) => v === 'full' || v === 'subtle',
  // booleans (glass, sheen, reduceMotion, compactRows, smartFallback,
  // persistentQueue, minimizeToTray, resumePlayback, eqEnabled, spatial,
  // loudnessNormalize, gapless, normalizeVolume, autoScan): isBool
  // numbers (glassStrength, blurLevel, speed, crossfade, bassBoost, cacheMb): isNum
  // strings (scheme, accent, audioQuality, outputDevice, ytCookies,
  // eqPreset, downloadQuality): isStr
}
const patch: Partial<Settings> = {}
for (const [k, v] of Object.entries(raw)) if (allowed.has(k) && (OK[k]?.(v) ?? false)) (patch as Record<string, unknown>)[k] = v
if (isNum(patch.speed)) { await api.setSpeed(Math.min(3, Math.max(0.25, patch.speed))) ; delete patch.speed }
```

Alternatively merge into a temp object, `await api.saveSettings(temp)`, and only then commit to the global. Apply the same commit-order fix in `saveSettings()` itself (see C8) for defense in depth.

---

### C2 · "Reset all settings" does not reset live player keys, contradicting its own dialog — **Severity: Medium**
- `ui/src/main.ts:1434-1440` (`reset-confirm`)
- dialog copy at `main.ts:397-406` ("Appearance, **player**, effects and library settings return to their defaults.")
- `ui/src/api.ts` `BACKEND_LIVE_KEYS` deletes `volume/muted/shuffleEnabled/repeatMode/speed` from every `saveSettings` patch (by design, to avoid stale-write reverts)

**Trace.** After Reset all, repeat mode, shuffle, speed, volume, mute, and the **sleep timer** all survive, because those keys never travel through `update_settings` — they are live player commands. The per-section reset does it correctly: `reset-section 'playback'` (`main.ts:1394-1400`) calls `setRepeat('off')`, `setShuffle(false)`, `setSleepTimer(null)` — but `reset-confirm` calls none of them. User-visible: reset everything, music still stops in 30 minutes from the forgotten sleep timer.

**Exact fix** — in `case 'reset-confirm'`, alongside `saveSettings({ ...DEFAULT_SETTINGS })`:

```ts
case 'reset-confirm': {
  ($('#dlgReset') as HTMLDialogElement)?.close()
  settings = { ...DEFAULT_SETTINGS }
  applySettings()
  void (async () => {
    await safe(() => api.setRepeat('off'))
    await safe(() => api.setShuffle(false))
    sleepMinutes = null
    await safe(() => api.setSleepTimer(null))
    await safe(() => api.setSpeed(1))
    await saveSettings({ ...DEFAULT_SETTINGS })
    toast('Settings reset'); void render()
  })()
  break
}
```

(i.e. reuse the same sequence as `reset-section('playback')` plus speed; volume/mute are arguably user-personal — reset them too if the dialog copy is meant literally.)

---

### C3 · Ctrl+K or `/` while already on Search wipes the current results and both inputs — **Severity: Low-Medium**
- `ui/src/main.ts:1601-1603` (Ctrl+K → `go('#/search')`)
- `ui/src/main.ts:1624` (`/` shortcut)
- reset in `render()` at `main.ts:1010-1013`
- prefill at `main.ts:490`

**Trace.** On `#/search?q=monsoon`, pressing Ctrl+K sets `location.hash = '#/search'` → `render()` reads `q = route.query.get('q') ?? ''` → `''` ≠ `searchState.q` → `searchState.results/error/link` nulled → `screenSearch` input empty. The "focus search" shortcut destroys the search in progress. The `screenSearch` fallback `?? searchState.q` at `main.ts:490` never helps because `render()` already nulled the state.

**Exact fix** — in both shortcut branches:

```ts
if (mod && e.key.toLowerCase() === 'k') {
  e.preventDefault()
  go(searchState.q ? `#/search?q=${encodeURIComponent(searchState.q)}` : '#/search')
  requestAnimationFrame(() => ($('#topSearch') as HTMLInputElement | null)?.select())
  return
}
```

and/or in `render()`, treat a missing `q` param as "keep current search state" instead of resetting to `''`:

```ts
if (route.name === 'search') {
  const q = route.query.has('q') ? (route.query.get('q') ?? '') : searchState.q
  topSearchValue = q
  if (searchState.q !== q) { searchState.q = q; searchState.results = null; searchState.error = null; searchState.link = null }
}
```

---

### C4 · Settings-search listbox: ArrowDown branch is dead code, no keyboard navigation — **Severity: Low (a11y)**
- `ui/src/main.ts:1607-1611` (keydown handling)
- `ui/src/main.ts:969-977` (`#setSearchResults` markup, `role="listbox"` / `role="option"`)

**Trace.** The `if` accepts `'Enter' || 'ArrowDown'`, but the body only acts `if (first && e.key === 'Enter')`. ArrowDown falls through to `if (typing) return`. The results container is `role="listbox"` with `role="option"` children but has no `aria-selected`, no `aria-activedescendant`, no arrow handling — a listbox pattern keyboard users cannot operate.

**Exact fix** — implement the pattern (results are real buttons, so simple focus management works):

```ts
if (target.id === 'setSearch' && (e.key === 'Enter' || e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
  const hits = $$('#setSearchResults .set-hit') as HTMLElement[]
  if (!hits.length) return
  const i = hits.indexOf(document.activeElement as HTMLElement)
  if (e.key === 'Enter' && i >= 0) { e.preventDefault(); hits[i].click(); return }
  e.preventDefault()
  const next = e.key === 'ArrowDown' ? hits[Math.min(hits.length - 1, i + 1)] ?? hits[0] : hits[Math.max(0, i - 1)]
  next.focus()
  return
}
```

…or drop `role="listbox"/"option"` and present plain buttons, which is honest and simpler.

---

### C5 · Debounced search timer can navigate the user away from the screen they just chose — **Severity: Low**
- `ui/src/main.ts:1490-1512` (`onSearchInput`, 320 ms timer)

**Trace.** The timer reads `route.name` at fire time: type in the screen search, then click a nav item within 320 ms → timer fires → `route.name !== 'search'` → `go('#/search?q=…')` yanks the user back to Search. Correct for "typing in top search on Home" (the intended feature), wrong for "abandoned the search screen".

**Exact fix** — snapshot the spawning context and only auto-navigate when the timer was started outside the search screen:

```ts
function onSearchInput(value: string, fromSearchScreen = route.name === 'search') {
  topSearchValue = value
  const screenInput = $('#screenSearch') as HTMLInputElement | null
  if (screenInput && screenInput.value !== value) screenInput.value = value
  window.clearTimeout(searchDebounce)
  searchDebounce = window.setTimeout(async () => {
    if (route.name !== 'search') {
      if (!fromSearchScreen) go(`#/search?q=${encodeURIComponent(value)}`)
      return
    }
    // ...rest unchanged
  }, 320)
}
```

---

### C6 · Stale "now playing" row highlight in library/search/playlist lists — **Severity: Low**
- `ui/src/main.ts:244-262` (`rowHTML` bakes `now`/eq-bars at build time)
- `updatePlayerUI` track-change branch (~`main.ts:1130-1150`) updates only title/artist/covers/likes
- `subscribePlayer` re-renders only on `queue`/`now-playing` routes (`main.ts:1665-1672`)

**Trace.** While sitting on Library, the previously-playing row keeps its accent title and animated eq bars until the user scrolls (virtual re-render) or changes route. Cosmetic staleness.

**Exact fix** — in the track-change branch of `updatePlayerUI`:

```ts
$$('.trow.now').forEach((r) => r.classList.remove('now'))
$$(`[data-action="play-track"][data-id="${CSS.escape(t.id)}"]`)
  .forEach((b) => b.closest('.trow')?.classList.add('now'))
```

---

### C7 · Async re-renders destroy open `<dialog>`s mid-interaction — **Severity: Low-Medium**
- `ui/src/main.ts:351-406` — `shellHTML()` re-creates `#dlgShortcuts`/`#dlgReset` inside `#app` on every render
- `ui/src/main.ts:1665-1672` — `subscribePlayer` triggers full `render()` on any queue-signature change while on `queue`/`now-playing` routes

**Trace.** On Now Playing, press `?` → current track auto-advances → `player://state` → queue-signature change → whole app rebuilt → the open modal silently disappears and focus falls back to `<main>`.

**Exact fix** — move both `<dialog>`s out of the rendered shell into `index.html` (they are static content), or defer re-render while a modal is up:

```ts
api.subscribePlayer((s) => {
  ...
  if (before && before !== prevQueueSig && (route.name === 'queue' || route.name === 'now-playing')
      && !$('dialog[open]')) void render()
})
```

---

### C8 · Optimistic UI updates never roll back when a save fails — **Severity: Low-Medium**
- `ui/src/main.ts:1330-1337` (switch sets `aria-checked` before saving)
- `ui/src/main.ts:199-203` (`settings` merged before `await api.saveSettings`; on rejection no revert)
- same pattern for all `switch`/`select`/`accent`/`scheme` handlers

**Trace.** After a failed `update_settings` (IPC hiccup, backend error), the toggle shows the new state, the global agrees, and the *next* successful save persists the value the backend previously refused.

**Exact fix**:

```ts
async function saveSettings(patch: Partial<Settings>) {
  const prev = settings
  settings = { ...settings, ...patch }
  applySettings()
  try { await api.saveSettings(settings) }
  catch (e) { settings = prev; applySettings(); toast(`Settings not saved: ${errMsg(e)}`) }
}
```

and in the `switch` handler set `aria-checked` from the committed result rather than optimistically.

---

### C9 · `parseHash()` throws on a malformed hash (stray `%`), wedging routing — **Severity: Low**
- `ui/src/main.ts:58-63` (`decodeURIComponent(parts.slice(1).join('/'))`)
- called at `main.ts:992`, `main.ts:1009`, `main.ts:1498`

**Trace.** Hash `#/playlist/50%` → `decodeURIComponent` throws `URIError` → `render()` (which calls `parseHash()` before any DOM work) rejects → only an `unhandledrejection` toast appears and the old screen stays until a valid hash arrives.

**Exact fix**:

```ts
const safeDecode = (s: string) => { try { return decodeURIComponent(s) } catch { return s } }
// in parseHash:
param: parts[1] ? safeDecode(parts.slice(1).join('/')) : undefined,
```

---

### C10 · CSS: the small-screen blur override is dead (later `:root` + inline style both beat it) — **Severity: Low**
- `ui/src/style.css:489` — `@media (max-width: 900px) { :root { --glass-blur: 10px; } }`
- `ui/src/style.css:504` — redesign `:root { --glass-blur: 20px; ... }` (later in source, equal specificity → wins at all widths)
- `ui/src/main.ts:151` — `applySettings()` sets `--glass-blur` inline on `<html>`, which always wins
- also `ui/src/style.css:6` — initial `--glass-blur: 18px` is misleading

**Trace.** The mobile blur reduction can never fire: (a) the later unconditional `:root` block overrides the media rule at ≤900px, and (b) the JS inline style beats any stylesheet rule once `applySettings()` has run.

**Exact fix** — delete `style.css:489` (and ideally the stale `18px` initial at line 6), or fold the small-screen level into `applySettings()` if a cheaper blur on small windows is actually wanted:

```ts
root.style.setProperty('--glass-blur',
  settings.blurLevel === 1 || window.innerWidth <= 900 ? '12px' : '20px')
```

---

### C11 · EQ/effects "Coming soon" claims contradict the shipped backend; UI uses key names the backend ignores — **Severity: Medium (drift, user-visible)**
- `ui/src/main.ts:756` — SET_INDEX: "Coming soon — no backend command yet"
- `ui/src/main.ts:866` — comingSoonRow: "API v1 has no effects command"
- `ui/src/main.ts:855` — comingSoonRow: "Volume normalization … No backend command in API v1 yet"
- `windows-tauri/API.md` (Settings interface + `update_settings` row): `equalizerEnabled`, `equalizerGains` (10-band CSV), `bassBoost`, `wideStage`, `reverb`, `volumeNormalization`, `skipSilence`, `pitch` — "applied to mpv's `af` chain on every `update_settings`"
- `src-tauri/src/player.rs:1916-1957` — `audio_filter_chain` implements exactly that
- `ui/src/api.ts:45-49` — UI model uses `eqEnabled`, `eqBands: number[5]`, `spatial`, `loudnessNormalize` (backend-inert names)

**Trace.** The backend supports the full effects chain through `update_settings` today. Notably `volumeNormalization` **defaults to true** — dynaudnorm is active for users right now while the UI tells them the feature does not exist. Meanwhile the UI's own keys land in backend `extra` and do nothing; the dead handlers at `main.ts:1535-1541` and `1562-1564` would write them. The UI model is 5-band vs the backend's 10-band `equalizerGains`.

**Exact fix** — either wire the Audio page to the documented keys via `saveSettings` (they pass through `update_settings` and are applied by `player.apply_settings()`; 10 gains, comma-separated string), or keep the feature out but correct the copy in `SET_INDEX`/`comingSoonRow` ("not yet surfaced in this UI") and delete the dead `eqBands`/`eqPreset`/`data-range`/`data-eq` handlers plus `EQ_PRESETS`/`rangeRow` so they cannot fire against future markup.

---

### C12 · `open-link` (tray / second-instance) routes to Search instead of calling `open_link` — links do not auto-play — **Severity: Low**
- `ui/src/main.ts:1695` — `api.onOpenLink((text) => { toast('Opened shared link'); go(...) })`
- `windows-tauri/API.md` events table — `open-link {text, kind}`: "UI should call `open_link`"

**Trace.** The UI navigates to `#/search?q=…`, where `resolveLink` shows a Spotify banner with a Play button or fetches YouTube metadata only — nothing plays (except YouTube *playlists*, which auto-play as a side effect of `resolveLink` → `open_link`).

**Exact fix**:

```ts
api.onOpenLink((text) => {
  void api.openLink(text).then((handled) => {
    if (!handled) { toast('Opened shared link'); go(`#/search?q=${encodeURIComponent(text)}`) }
  })
})
```

---

### C13 · Dead settings machinery (drift, not a bug today) — **Severity: Info**
- `ui/src/main.ts:1527-1541` — `data-range` crossfade/bassBoost suffixes, `data-eq` handlers
- `ui/src/main.ts:1562-1564` — `eqPreset` change handler
- `rangeRow()` helper and `EQ_PRESETS` — no control in any settings page emits these attributes (EQ is a `comingSoonRow`)

**Exact fix** — remove, or wire up when EQ ships so they cannot fire against future markup.

---

## SUSPECTED (plausible, not fully traceable to user impact)

### S1 · Device-label map staleness — **Severity: Low**
`ui/src/api.ts` — `ensureDeviceMap()` early-returns once populated; if the user plugs in a new output device mid-session, `saveSettings` maps the current label through a stale map and falls back to `'auto'`, silently switching device. Consider refreshing the map when `outputDevice` changes or on a lifecycle event.

### S2 · Row menu keyboard semantics incomplete — **Severity: Low (a11y)**
`ui/src/main.ts:1211-1243` — `role="menu"`/`menuitem` without arrow-key navigation, no `aria-expanded` sync on the anchor (it has `aria-haspopup` only), and Tab can walk out of the menu. Works, but an incomplete menu pattern.

### S3 · `saneSeconds(p.fraction)` treats a legitimate 0 fraction as missing — **Severity: Info (cosmetic)**
`ui/src/api.ts` (`onDownloadProgress`) — a 0 fraction falls through to the bytes-ratio fallback; when `bytes/totalBytes` are null at 0%, the row shows `…` instead of `0%`.

### S4 · Unbounded growth of `trackRegistry` / `artAccentCache` — **Severity: Info**
`ui/src/api.ts` (`trackRegistry`), `ui/src/main.ts:158-188` (`artAccentCache`) — grow with every track/artwork seen. Fine for a desktop session; worth a cap if searches run into the tens of thousands.

---

## Verified clean (checked explicitly, no findings)

- **XSS**: every dynamic interpolation into `innerHTML` goes through `esc()` (rows, covers, dl cells, link banner, playlist cards, all settings rows, set-search hits); imperative updates use `textContent`/`setAttribute` only; attribute selectors use `CSS.escape`. `style="--h:${hue}"` is a `typeof`-checked number. No sink found.
- **CSP**: `script-src 'self'`; no inline handlers/scripts anywhere (`index.html` clean; `smoke.mjs` asserts it). `style-src 'unsafe-inline'` is present for the JS-applied styles — consistent with the stated policy that `setAttribute('style')` is allowed while inline scripts/handlers are not.
- **invoke() cross-check**: all UI command names exist in the `generate_handler` list and API.md; every arg key matches the camelCased Rust param (`player_play{tracks,startIndex,startSeconds,autoplay}`, `player_seek{seconds}`, `player_set_volume{percent}`, `player_set_sleep_timer{minutes|null}`, `search_all{query,limit}`, `get_youtube_song{videoId}`, `spotify_fetch_collection{link:{kind,id}}` matches `SpotifyLink`, `update_settings{patch}`, `library_list_songs` sort `'playTime'` is a valid backend sort, `downloads_state`/`stream_cache_stats`/`app_info` shapes match). All six listened events are emitted by the backend with matching payloads; `core:default` capability covers `listen`.
- **Media keys**: no double-toggle — `RegisterHotKey` only holds keys while playing and SMTC is inactive, mutually exclusive with the webview `MediaPlayPause` fallback.
- **Listener leaks**: per-render listeners all flow through `virtualCleanups` and are cleared each `render()`; globals registered once. No stale-closure bug in `subscribePlayer` (generation guard is correct).
- **Perf**: rAF-gated virtual scrolling (single read/write cycle per frame), `will-change` removed on `animationend`, no idle rAF loop (smoke-asserted), position ticks DOM-gated by a whole-second signature, `backdrop-filter` limited to top-level surfaces (nested `.glass` de-blurred by design), scrollers themselves are not blurred, eq animation pauses when hidden.
- **CSS compat**: `color-mix` (Chromium 111+), `:has` (105+), `prefers-reduced-transparency` (118+), `dialog::backdrop`, `mask-composite` — all safe on WebView2/Chromium 120+. No `@layer` usage. Nothing breaks subsequent rules; C10 is a dead rule, not a corruption.
- **Legacy routes**: `#/settings/player` → playback and `#/settings/effects` → audio work via `normalizeSetPage` in both `screenSettings` (`main.ts:956`) and `set-jump` (`main.ts:1367`); unknown pages fall back to Appearance.

**Highest-value fixes in order:** C1 (import validation), C2 (reset-all completeness), C11 (EQ/normalization drift), C7 (dialog destruction), C8 (save rollback).
