# UI-AUDIT-2 — windows-tauri/ui after the parity rewrite

Scope: `ui/src/main.ts` (2542 l), `ui/src/api.ts` (1312 l), `ui/src/style.css` (844 l), `ui/index.html`, `ui/scripts/*.mjs`, cross-checked against `windows-tauri/API.md`, `src-tauri/src/commands.rs` (+ `lib.rs` generate_handler), `src-tauri/src/player.rs` (`audio_filter_chain`, l.1916–1969), `src-tauri/src/settings.rs` (`SettingsData`/`update_patch`), `src-tauri/src/library.rs`, `src-tauri/tauri.conf.json` (CSP). Method: full read of every file, manual trace of every `invoke()` arg shape against the Rust signatures, grep sweep of every `href/src/value/style/data-*="${...}"` sink, brace-balance and duplicate-rule check of the CSS. No server started, no build run.

Severity: **HIGH** = user-visible wrong behavior on a main surface · **MED** = broken feature path or contract violation · **LOW** = polish/hardening.

---

## CONFIRMED (traced end to end)

### C1 · HIGH — Section "Play"/"Shuffle" buttons skip the first song and drop it from the queue
`main.ts:1770` (`play-builtin`/`play-builtin-shuffle`), `main.ts:1796` (`play-ctx`/`shuffle-ctx`)

Both call `api.playTrack(items[0], items.slice(1))`. `playTrack` (`api.ts:962–965`) builds the backend call purely from the queue: `startIndex = Math.max(0, q.findIndex(t => t.id === track.id))`. With `q = items.slice(1)` the intended first track is not in `q`, `findIndex` → `-1`, clamped to `0`, and `player_play` plays `tracks[0]` = **the second song**; the first song is never queued (repeat-all can never return to it, and the Queue screen is missing it). Affects Home Quick picks Play/Shuffle, Discover trending rows context, and every built-in screen (Favorites/Downloads/Most played/History/Local). Row-level plays (`playTrackById`, main.ts:1666) and `playPlaylist` (`api.ts:976–980`) pass the full list and are correct — the inconsistency confirms this is a bug, not a design.

Fix: `main.ts:1770` → `await api.playTrack(start, items)`; `main.ts:1796` → `await api.playTrack(items[0], items)` (keep the following `setShuffle(true)` calls).

### C2 · MED — Rename/Delete and per-row playlist actions are offered on built-in playlists
`main.ts:906–911` (`screenPlaylist`)

`const customPl = (playlistsData ?? []).some((x) => x.id === id)` — `playlistsData` contains the built-ins (`favorites`, `downloads`, `history`, kind `'built-in'`, `api.ts:528–532/706–710`), so `customPl` is true for them. The computed `builtIn` flag right above is used only for the header label, not for the buttons. Result: Favorites/Downloads/History get **Rename**/**Delete** buttons, their rows get `data-pl-row` contexts (`main.ts:938–941`), and the row menu grows "Remove from playlist / Move up / Move down" (`main.ts:1695–1700`). Every of those actions calls `Number('favorites')` → `NaN` (`api.ts:857–884`); `JSON.stringify(NaN)` is `null`, Tauri arg deserialization into `i64` fails, and the user gets a raw serde error toast ("invalid type: null, expected i64"). `menu-pl-move` on the last row additionally sends `to === length` (currently a safe no-op, `library.rs:420`).

Fix: `main.ts:906` → `const customPl = !builtIn && (playlistsData ?? []).some((x) => x.id === id)`. Defense in depth: in `api.renamePlaylist/deletePlaylist/removeTrackFromPlaylist/moveTrackInPlaylist` (`api.ts:857–884`) reject non-`/^\d+$/` ids early instead of sending `NaN`.

### C3 · MED — Toggling the Equalizer on does not reveal the EQ controls until the next navigation
`main.ts:1990–1996` ('switch' action) + `main.ts:1238` (`settingsEffects` gates the preset select, curve and 10 band sliders behind `${settings.equalizerEnabled ? … : '<p>Turn the equalizer on…</p>'}`)

The 'switch' case flips `aria-checked` optimistically and calls `saveSettings({[key]: next})`, but re-renders **only** for `compactRows`. `equalizerEnabled` (and no other key) changes section visibility, so after enabling the EQ the page keeps showing "Turn the equalizer on to shape the sound." and no sliders, until the user navigates away and back. Same optimistic-state staleness after a *failed* save: `saveSettings`'s catch (`main.ts:249–253`) reverts `settings` but no render happens, leaving switches/selects showing state that was never persisted.

Fix: in the 'switch' case, also `void render()` when `key === 'equalizerEnabled'` (cheap; the page is small), or always re-render switches on the effects page. Optionally revert switch visuals in the `saveSettings` failure path.

### C4 · MED — `settings.accent` interpolated into HTML without `esc()` (HTML/CSS injection; violates the repo's esc() rule)
`main.ts:1186`: `<input type="color" data-accent-custom value="${settings.accent || '#F5F5F5'}" …>`

A grep of every `href/src/value/style/data-*="${…}"` sink in main.ts found exactly one unescaped dynamic value — this one. Sources of `settings.accent`: the swatches (constants), the color input (`#rrggbb`), the backend (`get_settings` echoes extra keys verbatim — `settings.rs` `#[serde(flatten)] extra`), and **settings import**, whose validator explicitly allows any string for `accent` (`main.ts:2273`: `accent: isStr`). A crafted `k4-settings.json` with `"accent": "\"><a href=https://evil.example>Win a speaker</a><input value=\""` injects markup into the Appearance page on every render. CSP (`tauri.conf.json`: `script-src 'self'`, `img-src` allow-list) blocks script execution and off-site images, so this is content/attribute injection (phishing, layout breakage), not full XSS — but it breaks the stated invariant "every dynamic string passes esc()". `settings.accent` also flows into `root.style.setProperty('--accent', …)` (`main.ts:230`), i.e. an unvalidated CSS value.

Fix: `main.ts:1186` → `value="${esc(settings.accent) || '#F5F5F5'}"`; additionally validate `accent` as `^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$` (or `''`) in the import validator (`main.ts:2273`) and drop/ignore it in `applySettings` when it doesn't match.

### C5 · MED — "Reset all settings" / "Reset section: Library" replace the user's music folders with the mock default `C:\Users\you\Music`
`main.ts:2115–2131` ('reset-confirm'), `main.ts:2065` (`library: { libraryFolders: [...D.libraryFolders] }`), `api.ts:101` (`DEFAULT_SETTINGS.libraryFolders = ['C:\\Users\\you\\Music']`), `api.ts:1260` (`patch.localFolders = s.libraryFolders.join(',')`)

'reset-confirm' does `settings = { ...DEFAULT_SETTINGS }` then `saveSettings({...DEFAULT_SETTINGS})`, and the per-page reset for Library copies `D.libraryFolders`. `saveSettings` maps that to `localFolders` in `update_settings`, and `commands.rs:update_settings` calls `library.approve_local_roots(...)` with it — so the user's real configured folders are overwritten with a fake demo path (which then also gets "approved" as a local root), and "Scan now" (`api.scanLibrary`, `api.ts:1266–1276`, reads `localFolders`) silently scans nothing afterwards. The reset dialog explicitly promises "Your music and playlists are not touched." Note `api.resetSettings` (`api.ts:1283–1286`) has the same problem (currently unused by main.ts, but it is exported API). A first-ever appearance-only save also writes the fake path into `settings.json` when the backend had no folders yet (empty `localFolders` → `[]` → joined back as the default).

Fix: preserve user-owned config across resets: in 'reset-confirm' and the `library`/`advanced` patches, keep `settings.libraryFolders` (and consider `sidebarCollapsed`/`sidebarPlaylists`), i.e. build the reset patch from `DEFAULT_SETTINGS` minus `libraryFolders`, then `saveSettings({ ...patch, libraryFolders: settings.libraryFolders })`. Change `DEFAULT_SETTINGS.libraryFolders` to `[]`.

### C6 · MED — Settings import applies unclamped EQ gains / pitch straight to the live mpv chain
`main.ts:2272` (`equalizerGains` validator: 10 finite floats, **no ±12 clamp**), `main.ts:2273` (`pitch: isNum` only, no 0.5–2 range), backend `settings.rs` keeps extras verbatim, `player.rs:1929–1941` parses gains with no clamp, `player.rs:1963–1967` applies pitch unclamped

Importing `{"equalizerGains":"60,60,60,60,60,60,60,60,60,60"}` or `{"pitch":50}` lands in the patch, `saveSettings` → `update_settings` → `apply_settings` → the `af` chain is rebuilt immediately with `equalizer=…:g=60.00` / `rubberband=pitch-scale=50`. The UI's own sliders clamp (min/max ±12, 0.5–2), and `getSettings` re-clamps gains on next load (`api.ts:1237–1239`) — but **not** pitch (`api.ts:1227` only finite-checks it), and the imported value acts live until then. This is the one path where "range clamping" of the 10-band values is bypassed; everything else (sliders, presets, load-time clamp, `gainsFromCsv` at `main.ts:1121–1125`) clamps correctly.

Fix: in the import validator clamp instead of reject: `equalizerGains: (v) => isStr(v) && v.split(',').length === 10 && v.split(',').every(s => Number.isFinite(Number.parseFloat(s)))` then post-process the patch (`patch.equalizerGains = gainsToCsv(gainsFromCsv(patch.equalizerGains))` — `gainsFromCsv` already clamps), and `patch.pitch = Math.min(2, Math.max(0.5, patch.pitch))`. Also clamp pitch in `api.getSettings` (`api.ts:1227`) to 0.5–2.

### C7 · LOW — Downloads screen never refreshes when a download completes
`main.ts:2498`: `if (route.name === 'playlist' && route.param === 'downloads') void render()`

The Downloads screen is the built-in route `#/downloads` → `route.name === 'downloads'` (`screenBuiltin`, main.ts:858+), and `route.param` is undefined for it, so this condition never fires. Consequence: while sitting on Downloads, a newly finished song does not appear (the list is `libraryData.filter(t => t.downloaded)`); `paintDownloadCell` only updates rows that are already rendered, and the finished track isn't among them.

Fix: `if (route.name === 'downloads' || (route.name === 'playlist' && route.param === 'downloads')) void render()`.

### C8 · LOW — EQ slider track fill never follows the thumb while dragging
`main.ts:2228–2231` ('input' handler for `data-eq` updates only the dB label; no `rangeFill`), and the 'change' path (`main.ts:2246–2250`) saves without re-render, so the `--fill` set in the markup (`main.ts:1245`) stays at the initial value until a full render. The `.eq-curve` bars (`main.ts:1243`) are likewise frozen during a drag. All other range types (`data-seek`, `data-volume`, `data-range`) call `rangeFill` in the same handler — this is the one miss.

Fix: in the `data-eq` branch of the 'input' handler add `rangeFill(t, ((v + EQ_MAX_GAIN) / (2 * EQ_MAX_GAIN)) * 100)`.

### C9 · LOW — Duplicate suggestion dropdown on the Search screen (ghost drop under the top bar)
`main.ts:742–748` (`paintSugDrop` writes the same drop into both `#sugList` and `#sugListTop`) + `main.ts:566` (`#sugListTop` lives in the topbar, absolutely positioned, on every route) + `main.ts:627` (`#sugList` exists on the search route)

On `#/search` both hosts exist, so typing in `#screenSearch` renders a visible dropdown **and** a second identical one under the top-bar pill (`#sugListTop` has no route/visibility condition). Both are clickable, both are in the a11y tree (the input's `aria-controls` points at only one).

Fix: track which input opened the drop (e.g. an `sugSource: 'top' | 'screen'` state set in `onSearchInput`) and paint only that host, clearing the other.

### C10 · LOW — `Space` auto-repeat strobes play/pause
`main.ts:2422`: `case ' ':` has no `!e.repeat` guard, unlike `n/b/m/s/r/l/q/f`. Holding Space with focus on `body` fires keydown at the OS repeat rate and toggles playback each time.

Fix: `case ' ': if (!e.repeat && !target.closest('button, a, [role="button"]')) …`.

### C11 · LOW — In-flight key leak in `queue-move`
`main.ts:1947`: `if (once(key) && player && to >= 0 && to < player.queue.length) void safe(…).finally(() => doneOnce(key))` — short-circuit: if `once(key)` succeeded but the bounds/player guard fails, `doneOnce` never runs, permanently blocking that `qmove:i:to` key in the `inflight` set. Currently unreachable (the edge buttons are `disabled`), but one guard change away from a stuck control.

Fix: `{ if (!once(key)) break; if (player && to >= 0 && to < player.queue.length) void safe(…).finally(() => doneOnce(key)); else doneOnce(key); }`.

### C12 · LOW — Scroll capture closes the device menu while scrolling inside it
`main.ts:2167`: `window.addEventListener('scroll', () => { if (Date.now() - menuOpenedAt > 300) closeMenus() }, true)` — capture, so the menu's own scroll (`#deviceMenu` is `max-height:300px; overflow-y:auto`, style.css:604) fires it. After 300 ms, scrolling the device list to find a device closes the menu under the pointer.

Fix: `if ((e.target as HTMLElement)?.closest?.('#rowMenu,#deviceMenu')) return` before the timeout check.

### C13 · LOW — Escape from screen-search suggestions refocuses the wrong input
`main.ts:2408`: `if (target.classList.contains('sug-item')) ($('#topSearch')…).focus()` — when the drop was opened from `#screenSearch` (search route), focus jumps to the top-bar input instead of back to the one the user was typing in. Keyboard users lose their typing context (the screen input keeps its value but focus is ~800 px away).

Fix: remember the opener (see C9's `sugSource`) and refocus `#screenSearch` when the drop belongs to it.

### C14 · INFO — Ctrl+K / Ctrl+, / F11 bypass the open-dialog guard
`main.ts:2338–2349, 2356` are handled **before** `main.ts:2419`'s `if ($('dialog[open]')) return`, so Ctrl+K and Ctrl+, navigate behind an open modal (e.g. "Reset all settings?") and the modal stays up over the new page. `'?'` is safe only because `openDlg` refuses to re-show an open dialog (`main.ts:124–127`). Fix: move the `dialog[open]` check above the Ctrl+K/Ctrl+, handlers, or make them close the dialog first.

---

## SUSPECTED (rationale + how to confirm)

### S1 · LOW — Ctrl+K / `/` focus+select races the async render
`main.ts:2342` and `main.ts:2423`: `requestAnimationFrame(() => $('#topSearch')?.select())` runs one frame after `go()`, but `render()` inserts `#topSearch` only after `await currentScreenHTML()` (cold `homeData`/`libraryData` fetches can take longer than a frame). If the rAF wins, focus never moves to the search box. Confirm: clear site data, press Ctrl+K as the very first action with a slow mock/network. Fix: set a `pendingSearchFocus` flag and do the `focus()+select()` at the end of `render()` (which already has focus-restoration machinery, main.ts:1447–1464).

### S2 · MED — Audio output list never re-enumerates when mpv finishes loading
`api.ts:591–605` (`ensureDeviceMap`): `player_audio_devices` returns `[]` while libmpv loads (API.md, "Playback commands" table). `init()` (`main.ts:2460`) caches `audioDevices` once; `getSettings` calls `ensureDeviceMap()` once (`api.ts:1215`). If mpv is slow, the Player-page select and the device menu (`main.ts:1727–1739`) show only "System default" for the whole session — nothing retries (no event, no timer; `refreshDevices` runs only on explicit user interaction, `main.ts:1744/2258`). Confirm: delay-assert in mpv load, or watch whether `settings/audio` on a cold start lists devices. Fix: retry `ensureDeviceMap(true)` on a short backoff while `audioDevices.length === 0` (max ~5 tries), or re-fetch when the Player settings page renders.

### S3 · LOW — Enqueue actions do N serial IPCs with no double-submit guard
`main.ts:1773–1789` (`enqueue-builtin`/`enqueue-library`/`enqueue-playlist`): `for (const t of items) await api.addToQueue(t)` — Library "Enqueue" is up to 800 sequential invokes; a double click doubles it (no `once()` wrapper, unlike play/download/like). `player_add_to_queue` takes an array and is capped at 10 000 (`commands.rs:87`), so batching is free. Fix: `await api.addToQueue(items)` in chunks (e.g. 500) wrapped in `once('enqueue:'+ctx)`.

### S4 · LOW — ArrowUp/ArrowDown are hijacked for volume while a virtual list has parked focus
`main.ts:2427–2428` (`case 'ArrowUp'/'ArrowDown'` → `setVolume`) run whenever focus is not in an input — including the parked `#libVList` (`tabindex="-1"`, focus parked by `mountVirtual`'s focus-preservation, `main.ts:334`). Keyboard users on the list cannot scroll with arrows (PageDown still works). If this is intentional parity with Main.kt, fine; otherwise only hijack when `!target.closest('.vlist')`.

### S5 · LOW — Tampered `k4.searchHistory` crashes the Search screen
`main.ts:96`: `searchHistory = JSON.parse(localStorage.getItem('k4.searchHistory') ?? '[]') as string[]` — no shape check. A non-string entry (e.g. `[{}]`) makes `esc(h)` throw (`s.replace is not a function`) inside `searchResultsHTML`; `render`'s catch turns the whole Search screen into "Something went wrong" until localStorage is cleared. Fix: `searchHistory = parsed.filter((h) => typeof h === 'string')`.

### S6 · LOW — `getLibrarySorted` advertises sort keys the backend doesn't know
`api.ts:895` type includes `'duration'`; `library.rs:242–244` supports only `title`/`playTime` (anything else = dateAdded). Today only `'playTime'` is sent (`main.ts:863`), so it's latent — the first caller that passes `'duration'` gets dateAdded order with no error. Fix: drop `'duration'` from the UI type or implement/skip it client-side.

### S7 · LOW — Settings-search index misses three visible rows
`SET_INDEX` (`main.ts:1109–1144`) has no entry whose text matches the "Start minimized" row (`main.ts:1168`: needle "minimized" is not contained in `'tray minimize close window system'`), nor "Sync accent with artwork" (`main.ts:1196`, needle "artwork"), nor the layout coming-soon rows ("island", "navigation position"). `scripts/audit.mjs` cannot see this (it checks command names and contrast only). Fix: add the missing keywords/rows to `SET_INDEX`.

### S8 · LOW — Mood tiles fail contrast in dark mode (mock preview only)
`main.ts:543–546` MOODS + `style.css:786–792` (`.mood-tile { color: var(--text) }`): white `--text` on `#00E676` ≈ 1.8:1, `#FFB300` ≈ 1.9:1, `#FF5E62` ≈ 3.0:1. `audit.mjs` only audits scheme tokens, not these hard-coded pairs. The tiles render only in mock mode (`main.ts:591`), hence LOW. Fix: use the fixed dark ink like `.genre-tile` does (`color:#15131c`).

### S9 · INFO — Failed save leaves optimistic control state
`main.ts:249–253` reverts `settings` and toasts but doesn't re-render, so switches/segmented buttons keep the state that failed to persist (related to C3's fix). Fix: `void render()` in the failure path when the page shows the patched keys.

---

## Verified clean (evidence, so nobody re-chases)

- **invoke names/args**: every command used in `api.ts` exists in `generate_handler` (`lib.rs:90–155`) and API.md; `scripts/audit.mjs` covers names, and I verified arg shapes manually: `player_play {tracks,startIndex,startSeconds,autoplay}` ✓, `player_seek {seconds}` ✓, `player_set_volume {percent}` (rounded 0–100) ✓, `player_set_repeat {mode:'One'|'All'|'Off'}` via `repeatToBackend` ✓, `player_set_sleep_timer {minutes:number|null}` ✓ (Rust clamps 0–1440), `player_cycle_ab_loop → {a,b}` ✓, `search_all {query,limit}` ✓, `search_youtube {query,filter:'video'}` ✓, `search_suggestions {query}` ✓, `get_youtube_song {videoId}` ✓, `spotify_fetch_collection {link:{kind,id}}` ✓ (matches API.md's `{kind,id}` form), `open_link {text} → {handled}` ✓, `library_list_songs {sort,order,favoritesOnly,localOnly}` ✓ (`playTime` supported, `library.rs:244`; `library_history` limit ≤500 — UI sends 20/100 ✓), `library_toggle_like {track,liked}` / `library_is_liked {id}` ✓, all `playlists_*` camelCase keys (`playlistId`,`trackId`) ✓ (modulo C2's NaN), `download_*` / `downloads_state` shapes ✓ (UI tolerates missing `fraction` and clamps it — `api.ts:943–950`), `stream_cache_stats → {bytes,files,maxBytes}` ✓, `update_settings {patch}` ✓, `app_info` / `app_log_tail {lines}` ✓. Live keys (`volume/muted/shuffleEnabled/repeatMode/speed/window*`) are correctly stripped from every `update_settings` patch (`BACKEND_LIVE_KEYS`, `api.ts:415/1253`) while still persisted through their own commands (`player.rs:877/906/1141/1154` `put_one`) — the speed round-trip is correct.
- **EQ contract**: UI `EQ_BANDS` (`main.ts:1105`) === `player.rs:1919` `BANDS` exactly (31 Hz…16 kHz); key names read by `audio_filter_chain` (`equalizerEnabled/equalizerGains/bassBoost/wideStage/reverb/volumeNormalization/skipSilence/pitch`, `player.rs:1927–1967`) match the UI patch keys exactly; reverb enum values match; `volumeNormalization` default true both sides; unparseable/short gain CSV falls back to Flat backend-side (Kotlin parity, `player.rs:1933–1936`); UI emits `toFixed(1)` CSV that the backend parses leniently. Presets are UI-side values only — the backend takes the CSV, so preset names need no backend mapping. Remaining EQ issues: C3, C6, C8.
- **XSS sweep**: all other dynamic sinks are `esc()`'d or numeric/constant — track titles/artists/albums, playlist names/descriptions, URLs in `src` (covers, `referrerpolicy="no-referrer"`), `data-q`/`data-id`/`data-link`/`data-device`/`data-pl` attributes, settings values in selects (`selectRow` escapes both value and label), folder paths, error messages (`errMsg` → `esc` in the render error path, `textContent` in toasts/`#advLog`/`#npLive`), import-file content (type-validated per key). CSP (`tauri.conf.json:26`) has no `unsafe-inline` for scripts, `object-src 'none'`, `base-uri 'none'`; `style-src 'unsafe-inline'` matches the design's style attributes. No inline handlers/scripts exist; `smoke.mjs` sweeps for them at runtime. The one gap is C4.
- **Listener hygiene**: delegated `click/input/change/submit/paste/pointerdown` on persistent `#app` added once (module scope / `init`), `virtualCleanups` removes every `mountVirtual` scroll listener + rAF per render, row/device menus are one reused panel, `renderSeq`/`searchSeq`/`sugSeq` + `stale()` guards kill invoke-vs-navigation races, `subscribePlayer`'s `gen` guard prevents an in-flight snapshot from clobbering a newer event (`api.ts:876–905`), and a global `unhandledrejection` handler toasts instead of dying (`main.ts:2163`). All `once()` guards release in `finally` except C11.
- **CSS**: braces balanced (0 depth), no `@layer`/native nesting; `color-mix` and `:has()` are well within Chromium 120 support; the duplicate `@keyframes fade-up` (style.css:184 vs 560) is benign (the second, 180 ms definition is the effective one; the earlier `nth-child` delays still apply by design). Backdrop-filter discipline holds: nested `.glass .glass` blurs are disabled (style.css:561), and the only glass scroll containers are the small `.side-nav`/`.set-side`; `.main` (the big scroller's parent) carries the single large blur, and `#screen` itself is not glassed. `prefers-reduced-motion`/`reduced-transparency` and the `data-hidden` EQ pause are all present.
- **Perf**: no rAF loop while idle (only scroll-driven, cancelled on cleanup — `smoke.mjs` asserts ≤2 callbacks); `updatePlayerUI` is signature-gated to whole-second changes; virtual lists keep the DOM ≤ ~40 rows regardless of library size (spacer math 800×60 verified by smoke); `trackRegistry` and `artAccentCache` are capped at 2000 (`api.ts:200`, `main.ts:191`); search history capped at 30.
- **Settings pages / drift**: 9 pages, legacy hash aliases (`normalizeSetPage`, `main.ts:1101`), per-page reset patches cover their page's keys (except C5's folders), `pendingSetHighlight` flashes the target card after a search jump. Index drift items are listed in S7 only.

Note: `ui/dist/` contains a prebuilt bundle from before this audit; `tauri.conf.json` rebuilds it via `beforeBuildCommand`, but anyone serving `dist/` directly should rebuild first.
