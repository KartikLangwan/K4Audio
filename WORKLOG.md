# Worklog

Every task done in this repo gets an entry here: date, what was done, files changed,
verification actually run (honest result), deferred items with reasons.
Rules about how work happens live in `AGENTS.md` (no GitHub push until the user says so,
all work inside this folder, log everything here).

## 2026-12-13 — Full audit (static) + setup

- Audited the whole repo in depth (413 Kotlin files, ~58k LOC, manifests, Gradle/CI/scripts,
  native C/Python). Full findings were reported in chat; headline items: parity script red,
  CI/release gaps, QR-transfer host validation, versionCode mechanism, QuickJS hash,
  plus ~12 lows. No high-severity bug confirmed.
- Executed: `python scripts/verify-library-parity.py` → **FAIL**:
  `DAO drift: missing=['updateQueuePosition'], extra=['localSongIds']`.
- Not executed: Android build (no Android SDK / `local.properties` on this machine);
  Windows test run was interrupted by the user — no result claimed.
- Found `docs/audit/*.md` describe the 2026-12-09 snapshot; most items there are already
  fixed in current code. Noted in `AGENTS.md`: verify against code before acting.

## 2026-12-13 — AGENTS.md rules + this worklog

- `AGENTS.md`: kept the version-sync rule; added no-push-until-user-says, work-only-in-this-folder,
  log-everything-in-WORKLOG.md, stale-docs warning, ponytail rule.
- Created `WORKLOG.md` (this file).
- No GitHub push (folder is not even a git checkout here).

## 2026-12-13 — Audit fixes (confirmed items only)

Done:

1. Parity script: allowlist platform-only `updateQueuePosition` (Android) / `localSongIds` (Windows),
   same pattern as existing `updateDownloadedLength` pop. Added version-string equality check
   (root `build.gradle.kts` vs `windows/build.gradle.kts` vs `K4Audio.iss` fallback) — currently all `2.14.27` ✓.
   Files: `scripts/verify-library-parity.py`.
2. CI: fixed libmpv pin drift — fetch `mpv-dev-x86_64-20261101-git-48fca90e8c.7z`, hash `f40293…`
   (matching `windows/build.gradle.kts`), so native tests actually run instead of silently skipping.
   Files: `.github/workflows/ci.yml`.
3. Transfer: `Invite.parse` keeps only LAN IPv4 literals (10/8, 172.16/12, 192.168/16, 127/8,
   169.254/16, 100.64/10; strict 4-octet digits, no DNS/hostnames — a malformed `x.10.1.2.3` bypass
   was caught and fixed during review). Android: scanned/typed code now shows a confirm dialog
   naming the PC (`hosts:port`) before anything is sent; unparseable codes toast "not a PC code" immediately.
   Files: `providers/sync/.../LibraryTransfer.kt`, `app/.../settings/DatabaseSettings.kt`.
4. Transfer receiver: optional `bindHost`; Windows passes its primary LAN host instead of wildcard
   (tests/dev default stays wildcard). Files: `LibraryTransfer.kt`, `windows/.../data/PhoneTransfer.kt`.
5. `InvincibleService`: SCREEN_OFF path now applies the same battery gate as `run()`.
   Files: `app/.../utils/InvincibleService.kt`.
6. `StreamCache.streamLength()`: for 206 replies, total only from `Content-Range` (never piece length);
   200 replies unchanged. Files: `windows/.../player/StreamCache.kt`.
7. Tests: public-IP and hostname QR codes rejected, loopback accepted (`PhoneTransferTest.qrTextRoundTrips`).
8. QuickJS (Android build): pinned `EXPECTED_HASH SHA256=996c6b50…` in `app/src/main/cpp/CMakeLists.txt`;
   cached archives are re-hashed and re-downloaded on mismatch; tar extraction failure is now fatal.
   Hash taken from a live bellard.org download on 2026-12-13 (596,244 bytes, kept at
   `windows/build/quickjs-check/quickjs.tar.xz`).

Verification actually run:

- `python scripts/verify-library-parity.py` → version + DAO sections **pass** now; script then stops at
  missing `app/build/generated/ksp/debug/.../DatabaseInitializer_Impl.kt` (no Android SDK on this
  machine, so the schema half cannot run here). Windows generated schema exists after the test build.
- `gradlew -p windows test --tests "*PhoneTransferTest*" --tests "*CopyStreamTest*" --tests "*StreamCacheTest*"`
  → **BUILD SUCCESSFUL** (6m 6s, first-run downloads included).
- `gradlew -p windows test` (full) → **BUILD SUCCESSFUL**: 58 tests, 0 failures, 0 errors, 5 skipped
  (NativePlayback ×4 need libmpv present locally; VisualQa ×1 needs a desktop). Test-result XMLs checked.
- Android compile of the two Android edits (confirm dialog, InvincibleService gate) **not run** — no SDK here.
  Code was re-read after editing; `context.toast`/`resources` usage mirrors the existing `send()` path.
- No GitHub push (per AGENTS.md). This folder is not a git checkout here, so nothing to push anyway.

Deferred (with reasons, not silently dropped):

- Windows code-signing/publisher pin: needs a signing certificate — cannot fix here. Updater already fail-closed on unreadable signer.
- versionCode derivation from version name: shipped CI codes use an env-set scale; changing the formula blind could produce a downgrade. Needs the user's release history. Version-string equality check is added instead.
- Exact yt-dlp pin: by design it tracks YouTube breakage (weekly `-U`); pinning exact would break playback. Left as documented risk.
- CMake QuickJS `EXPECTED_HASH`: done (item 8 above).
- Parity script in CI + release assemble in CI: needs both platform builds in one job (or artifacts)
  and release signing secrets for `assembleRelease` (`verifySigning` rejects unsigned release builds).
  Left for the user to decide with their CI secrets; libmpv drift (the silent-skip bug) is fixed.
- Android SDK build/test on this machine: needs SDK + `local.properties`; not installed here.

## 2026-12-13 — Spotify engine requested (+ UI/settings overhaul)

User asks: Spotify engine like YT Music/JioSaavn (Spotify gaane bhi chalein), whole-app liquid-glass
premium UI, organized/remade Settings UI, whole-app optimization.

Endpoint probe (2026-12-13, scripts/output in `windows/build/spotify-check/`, not committed):
- `open.spotify.com/search/<q>` = JS app shell only (even Googlebot/bingbot UA) — no server data.
- Anonymous web-player token endpoint: 403 blocked. In-app Spotify text search without an account/API key is not available from public endpoints.
- Embed pages DO work server-rendered: `open.spotify.com/embed/track|album|playlist/<id>` carries
  `__NEXT_DATA__` with per-track `spotify:track:<id>`, title, artist, duration ms, explicit flag, cover art.
  (Committed test sample `app/src/test/resources/spotify_embed_sample.html` confirms the trackList shape.)

Design (mirrors JioSaavn exactly, reuses `pickBestMatch`/`findSaavnStream`):
- Shared `SpotifyApi` (app `k4/`, copied to Windows build): parse track/album/playlist links + `spotify:` URIs,
  fetch+parse embed pages → `K4Song`s with `spotify_<id>` / `spotify:<id>` keys.
- Resolver at play time matches title+artist+duration → JioSaavn CDN first (clean ranged playback), then YouTube best match.
- Entry points: pasted/opened Spotify links (Android VIEW intents + search, Windows top-bar search `Links.open`).

Status at entry creation: engine implementation in progress (below, filled as it lands);
liquid-glass/Settings overhaul is a separate phase after the engine (needs its own pass per platform).

### Engine — done this session

- Shared `SpotifyApi.kt` (app `k4/`, copied into the Windows build via `syncSharedSources`):
  link parsing (https track/album/playlist incl. intl/embed/play hosts + `spotify:` URIs),
  embed-page parsing (collection `trackList` and single-track entities) → `K4Song`s keyed
  `spotify_<id>` / `spotify:<id>`. Files: `app/.../k4/SpotifyApi.kt`, `windows/build.gradle.kts` (include list),
  `K4Models.onlineSourceOf` now knows `spotify_` → "Spotify".
- Android bridge `SpotifyBridge.kt`: link → songs, `toSpotifySongItem()`, `resolveSpotifyStream()`
  (JioSaavn match first via existing `findSaavnStream`, then YouTube Music best match direct link).
  `PlayerService` resolver gains an `isSpotifyKey` branch (queue metadata, DB fallback) using the
  existing `uriCache`, so repeat plays don't re-search. Search screen: pasting a Spotify link shows
  its songs in the Songs tab (radio seeding skipped for `spotify:` keys). Manifest gains VIEW filters
  for `open/play.spotify.com` track/album/playlist; `handleUrl` plays such links directly.
- Windows bridge `desktop/k4/Spotify.kt` + `Track.isSpotify` + `StreamResolver` branch
  (Saavn → YouTube whole-song/yt-dlp through existing paths) + `Links.open` handles Spotify links
  from top-bar search, drag/paste and second-launch (queue-version guarded like YouTube links).
- Tests: `SpotifyApiTest` (4 tests — link parsing, playlist embed, single-track embed, error pages).

### UI/Settings/glass — first pass done

Reality check first: both Settings UIs were already organized (Android `SettingsDashboard` grouped
Sound/Look/Library/More with hero card; Windows sidebar pages Appearance/System/Playback/Effects/
Layout/Library/Transfer/Advanced/About) and liquid glass already exists (`GlassPanel`/`glassSheen`/
`glassRim`/`panelColor`). The concrete gap: Windows settings `Section()` cards were flat
`surfaceContainer` while the rest of the app uses glass. Fixed in the one helper:
`Section()` now uses `panelColor()` + `glassRim()` + `glassSheen()` when glass is on (flat otherwise),
and the selected sidebar item gets the sheen. Android: dashboard section cards switched from flat
`Surface(background1)` to the app's own `GlassPanel` (hairline edge) — same pattern as the brand card.
No settings were moved/deleted; organization was already there, so no churn for its own sake.

### Optimization

No blind churn: the app already carries the v2.14.x perf work (Windows SerialGC/heap caps, bounded
caches, piece-wise streaming, lazy helper processes). The Spotify engine reuses existing caches
(Android `uriCache`, Windows resolver TTL cache) and matchers (`pickBestMatch`, `findSaavnStream`) —
one catalogue search per uncached first play, nothing per-frame or per-song extra.

### Verification actually run

- Probe scripts + raw pages in `windows/build/spotify-check/` (gitignored build output):
  search page = JS shell (also for crawler UAs), anonymous token = 403, embed track/playlist = parseable.
- `gradlew -p windows test` (full) → **BUILD SUCCESSFUL**: 62 tests, 0 failures, 0 errors, 5 skipped
  (NativePlayback ×4 need libmpv; VisualQa ×1 needs a desktop). SpotifyApiTest 4/4 pass.
  Two compile errors found+fixed along the way (missing `jsonObject` import; cast+safe-call syntax).
- Android side **not compiled** (no SDK here): `SpotifyBridge.kt`, `PlayerService` branch,
  `SearchResultScreen` link handling, `handleUrl`, manifest filters, dashboard `GlassPanel` swap.
  Code mirrors the JioSaavn patterns line-for-line and was re-read after editing; `ManifestComponentsTest`
  may need a look if it enumerates intent filters.
- Visual check of the glass changes not done (headless box; VisualQa skipped) — needs a desktop run:
  `gradlew -p windows run`, open Settings; on Android, open Settings dashboard + paste a Spotify link in Search.
- No GitHub push (per AGENTS.md).

## 2026-12-13 — Spotify-direct stream (user follow-up: "Spotify se hi gaana le")

User wants the engine to take audio from Spotify itself, like the YouTube engine takes YouTube audio.
Verified first: Spotify embed pages only expose a ~30 s preview per track (`p.scdn.co` MP3_96;
sample track is 225,868 ms full vs a 251,402-byte preview file). Full-track Spotify playback publicly
requires a Premium account + Spotify's licensed player stream — there is no public full stream to take.
So the engine now also tries Spotify's own audio: embed `audioPreview.url` (host-checked to
`*.scdn.co`) as a distinct source. Order for `spotify:` keys: JioSaavn full match → YouTube Music
full match → Spotify preview (last resort, streaming only — never for downloads/precache, so a
30 s preview can never be saved as a "complete" download). If the user wants preview-first anyway,
flip the order in the two resolvers (one line each) and accept 30 s cuts.

Implemented: `SpotifyApi.previewUrl()` + `parsePreviewUrl()` (https + `*.scdn.co` host check),
Android `resolveSpotifyStream` gains the preview step (`allowPreview = chunkLength != null`),
Windows gains `StreamSource.Spotify` with the preview gated on `!patient` (precache/downloads use
patient resolves, so previews are never cached or downloaded as songs). Tests: preview URL accepted
from `p.scdn.co`, rejected from other hosts, missing preview → null (SpotifyApiTest now 5 tests).
Verification: `gradlew -p windows test` BUILD SUCCESSFUL — 63 tests, 0 failures, 5 skipped
(NativePlayback/VisualQa as before). Android edits not compiled here (no SDK).

## 2026-12-13 — Fallback order + parallel race + UI screenshots (user follow-up)

User order: YouTube Music (full) → JioSaavn (full) → Spotify preview, all fallbacks fast.
Spotify still cannot serve full tracks publicly (see previous entry) — "poora gaana" comes from
YouTube/JioSaavn; Spotify is now the last resort, exactly as ordered.

- Android `resolveSpotifyStream` rewritten: YouTube-match and JioSaavn searches run in parallel
  (`async` ×2), YouTube gets a 1.5 s grace via `select`/onTimeout, then whichever is ready plays;
  total race budget 6.5 s. Spotify preview fetch also runs in parallel from the start (awaited only
  if both full sources fail; never for downloads). Losers are cancelled explicitly so coroutine
  scope exit doesn't wait on them. First play is network-bound (~1–6 s typical); repeat plays hit
  the resolver url cache (instant). True "milliseconds" first-play is impossible over a network.
- Windows `StreamResolver` spotify branch rewritten the same way (grace 1.5 s, budget 6.5 s,
  preview prefetch on the resolver background scope gated `!patient`, preview stream marked
  `temporary` so it is never cached as a complete song).
- Screenshots: `gradlew run --screenshots` is blocked here (`verifyNativeTools` needs the
  `windows/downloads/` bundle; SourceForge returns 403 from this network for the pinned libmpv).
  Instead a temporary probe test rendered the real UI headlessly via `DevTools.screenshots`
  (home/search/library/settings, 1440×900) — probe test deleted after use; PNGs kept in
  `ui-screenshots/` (settings shows the new glass Section card + organized sidebar; home shows
  shimmer placeholders because the test-data library/network settle was empty).
- Verification: `gradlew -p windows test` BUILD SUCCESSFUL (63 tests, 0 fail, 5 skipped, before the
  probe test; probe run itself also BUILD SUCCESSFUL). Android race code not compiled here (no SDK);
  `select`/`onTimeout` usage mirrors standard coroutines patterns — compile on the user's machine.

## 2026-12-14 — Both-platform improvement pass (3 subagents + main verification)

User asked to make Android + PC better everywhere, using subagents (DeepSeek V4.1 Flash ×2,
Hy4 Flash ×1, parallel, disjoint areas). Main agent re-verified every subagent change, then
made a small final pass itself. No version bump, no GitHub push (per AGENTS.md).

Subagent changes (each re-read by main agent):

1. Windows (`StreamResolver.kt` Spotify race): `wholeSongLink()` throws `NoAnswerException` on a
   dead YouTube connection and was unguarded inside the Spotify `youtube` async — the exception
   aborted the whole resolve without trying JioSaavn or the Spotify preview. Now guarded
   (CancellationException rethrown, other failures → null), same pattern as the Saavn helpers.
   Main also confirmed the racing `findSaavnStream` never throws except cancellation, so the
   fallback chain is complete.
2. Shared (`providers/sync/.../LibraryTransfer.kt`): `isLanIpv4` → `lanIpv4` returning the
   canonical dotted quad. ASCII digits only (was `Char::isDigit`, which accepts e.g. Arabic-Indic
   digits that Java then resolves as a hostname), octets rebuilt from parsed ints, so the address
   validated is literally the address dialled (`192.168.001.005` canonicalises to `192.168.1.5`).
3. CI/scripts: `verify-library-parity.py --source-only` (version + DAO halves, no SDK needed;
   default still requires both generated schemas) wired into the android CI job. libmpv step in
   `ci.yml` split: download stays best-effort, but a hash mismatch or a pin that no longer
   matches `windows/build.gradle.kts` now fails the job instead of silently skipping the 4
   native playback tests.
4. Android (`MainApplication.kt` Spotify deep-link branch): `handleUrl` runs on Dispatchers.IO,
   but the player lives on the main looper (ExoPlayer built without `setApplicationLooper`), so
   `forcePlayFromBeginning` threw and a shared Spotify playlist never started. Wrapped in
   `withContext(Dispatchers.Main)`, the same pattern every other player call in `handleUrl` uses.

Main-agent final pass:

5. `app/src/test/python/test_downloader_update.py` was stale and red (2/4 failing), which made
   `scripts/verify-release.ps1` unpassable: updated the expected pip args to the current
   `--only-binary=:all: --no-deps yt-dlp>=2026.08.19` and gave the mock a real `sanitize_info`.
   Implementation (`download.py`) was the newer side; test was wrong, not the code.
6. Android (`PlayerService.kt` queue end): a Spotify key fell through to
   `YouTubeRadio(videoId = "spotify:<id>")`, a fetch that can never resolve, then rewind anyway
   (verified in `maybeProcessRadio`). Spotify keys now rewind directly like local/Saavn keys.
7. Windows: Timed-out Spotify preview fetch is now cancelled after the 3 s await instead of
   lingering on the background scope up to its 15 s timeout; removed a duplicate
   `getValue` import in `Glass.kt`; added regression asserts to `PhoneTransferTest` for the
   canonicalised leading-zero host, Unicode-digit and 4-digit-octet rejection.

Verification actually run:

- `gradlew -p windows test --no-daemon` → **BUILD SUCCESSFUL** (1m 14s): 63 tests, 0 failures,
  0 errors, 5 skipped (NativePlayback ×4 need libmpv locally, VisualQa ×1 needs a desktop).
  This run covers the StreamResolver edits, the Glass import, the new PhoneTransferTest asserts
  and the shared LibraryTransfer change. Test-result XMLs checked.
- `python app/src/test/python/test_downloader_update.py` → **OK** (4 tests).
- `python scripts/verify-library-parity.py --source-only` → **PASS** (94 DAO contracts, versions
  match). Full parity (generated schemas) **not run**: needs Android KSP output, and there is no
  Android SDK / `local.properties` on this machine (checked standard locations).
- Android edits (items 4 and 6) **not compiled** — no SDK here. Verified statically only:
  imports/signatures re-read (`withContext`/`Dispatchers` already imported; `isSpotifyKey`
  already imported in PlayerService). Compile on a machine with the SDK before release.
- CI workflow changes not executed on GitHub (no push, per AGENTS.md); YAML parsed locally and
  the libmpv verify block exercised in PowerShell by the subagent.

Deferred (unchanged, with reasons):

- detekt is configured but never run in CI or scripts; needs one SDK-machine run to baseline
  before it can gate, or the first CI run goes red on pre-existing findings.
- Full library parity in CI needs both platforms' KSP output in one job (artifact handoff) and
  release signing secrets for `assembleRelease`.
- Android `spotify:` URI scheme has no VIEW intent-filter (only https hosts), so that branch is
  unreachable from other apps — product decision, not a bug fix.
- Spotify resolver never inserts a `Format` DB row on Android (cached tracks report not-cached);
  perf-only, and writing DB rows inside a DataSource is not a lazy change.
- Windows code-signing certificate and versionCode derivation remain as recorded earlier.

## 2026-12-14 — UI audit round + Spotify repo research + matching upgrade

User asked: run multiple subagents to find shortcomings and organize/improve UI and everything,
and find a repo with a Spotify engine that plays full songs and adopt its features.

Subagents: 3 launched (Windows UI on Hy4, Android UI on DeepSeek, matching on DeepSeek).
All three died on the free-usage limit ("Free usage limit reached") before reporting;
an Hy4 retry for Android UI died the same way. Checked file mtimes afterwards: the UI agents
made no edits; the matching agent's edit (below) had landed before it stopped. Main agent then
finished the work itself. No version bump, no push.

Spotify full-playback research (verified, not assumed):

- librespot / spotifyd / spotify-player and librespot-java (Android) are the only engines that
  play Spotify's own audio, and all require a Spotify **Premium** account (librespot-java even
  throws `PremiumAccountRequired`; free support is wontfix upstream; librespot-java is
  deprecated/unmaintained). Newer Spotify accounts additionally fail librespot with audio-key
  errors. Not adoptable for a no-account app.
- Spotube (no Premium) and SpotDL both do what K4Audio already does: Spotify metadata matched
  to YouTube/JioSaavn audio. The adoptable piece from SpotDL is its duration-weighted scoring.
- Live probe of an embed page (2026-12-14, saved under gitignored
  `windows/build/spotify-check/embed_live.html`): no `isrc`/`external` fields at all,
  `isExplicit` present. ISRC-first matching (SpotDL's main trick) is therefore not available
  from the public embed source; the explicit flag would need plumbing through K4Song/queue
  metadata (no such field exists) for a tie-break gain — judged not worth it.

Change made (matching agent's edit, verified + tested by main agent):
`pickBestMatch` tie-breaking in `app/.../playlistimport/PlaylistImport.kt`: among equal scores,
the candidate whose duration is closest wins; an unknown duration sorts last instead of trusting
search order. Every existing rejection (core-title equality, recording-edition set equality,
artist phrase, >10 s drift) is unchanged. This serves Spotify, Saavn and playlist-import
matching on both platforms, since both bridges call the shared matcher.
New `windows/src/test/.../PickBestMatchTest.kt` (3 tests: exact-duration beats 5 s-off at equal
score, known beats unknown duration, wrong-edition and 15 s-drift still reject).

UI audit (main agent, after subagents died): scanned Windows `desktop/ui/**` and Android `ui/**`
for concrete shortcomings — flat `surfaceContainer` vs glass patterns, hardcoded colors,
accessibility labels. Findings: the flagged spots are intentional (Discover genre tiles use
pastel category colors with dark text by design; `contentDescription = null` sits on decorative
icons inside labelled buttons; NowPlaying/MusicIsland hardcode a dark backdrop by design).
No safe, concrete UI fix was identified, so no churn was applied. The app's glass/empty-state
consistency work already landed in 2.14.26/2.14.27 and the two Settings glass fixes earlier today.

Verification actually run:

- `gradlew -p windows test --no-daemon` → **BUILD SUCCESSFUL**: 66 tests, 0 failures, 0 errors,
  5 skipped (NativePlayback ×4 need libmpv, VisualQa ×1 needs a desktop). Includes the 3 new
  PickBestMatchTest cases and compiles the shared PlaylistImport.kt the matcher edit lives in.
- `python scripts/verify-library-parity.py --source-only` → PASS (94 DAO contracts).
- Android UI: no edits made, nothing to compile; the matcher change is shared Kotlin already
  compiled by the Windows build, but the Android app build itself was **not run** (no SDK here).

Deferred:

- Premium-based Spotify playback (librespot) — only possible as an opt-in "sign in with your
  Premium account" feature; needs a product decision, a maintained engine, and breaks the
  no-account promise. Not started.
- Explicit-flag tie-break in matching — needs an `explicit` field plumbed through K4Song/Track
  and queue metadata on both platforms for a minor gain.
- Android UI deep pass and Windows visual QA — subagents hit the free-usage limit; needs a
  retry when quota returns, or a desktop run for screenshots.

## 2026-12-14 — Tauri v2 Windows frontend (`windows-tauri/ui/`)

New frontend only (another agent owns `windows-tauri/src-tauri/` + `API.md`; nothing else
touched except this log). Vanilla TS + Vite, one runtime dep (`@tauri-apps/api`), no framework.

- Built: liquid-glass shell (sidebar + top search pill + mini player bar, mirroring the Kotlin
  Windows UI), hash-routed screens Home / Search / Library / Playlists / Playlist / Queue /
  Now Playing (full + mini, lyrics + up-next) / Settings with sidebar pages Appearance, Player,
  Audio effects, Library, Advanced, About. Schemes ported from `ColorSchemes.kt` (13 schemes,
  dark/light + accent picker incl. custom colour), glass strength/sheen/compact-rows/reduce-motion.
- All backend access in `src/api.ts` only, aligned to `API.md` v1 as it appeared mid-task
  (`player_*`, `search_all`, `spotify_*`, `open_link`, `library_*`, `playlists_*`,
  `get_settings`/`update_settings`, `player://state|position`, `library://changed`, `open-link`),
  with a full mock backend (800-song library, fake player) so it runs standalone in a browser.
  Note: a parallel agent also edited `api.ts` during the session; the final file was re-read,
  adopted, and re-verified (build + smoke) rather than overwritten.
- Performance/a11y: virtualized song lists (Library/Search, ~20 DOM rows for 800), lazy/gradient
  covers, transform/opacity-only animations, `prefers-reduced-motion` honoured, focus rings,
  aria labels/pressed/selected, skip link, keyboard shortcuts (Ctrl+K, Space, N/B, arrows,
  +/−, M, S, R, L, Q, F, Esc, Ctrl+, media keys, `?` dialog).
- Search accepts pasted Spotify/YouTube links (banner + Play/Shuffle; YouTube playlists go
  through backend `open_link`).

Files: `windows-tauri/ui/{package.json,vite.config.ts,tsconfig.json,index.html,README.md}`,
`src/{api.ts,main.ts,style.css}`, `scripts/smoke.mjs`, `shots/*.png` (18), `dist/` build output.

Verification actually run:

- `npm run build` (`tsc --noEmit && vite build`) → **PASS** (final run after last edit).
- Headless-Edge screenshots of every screen + light theme in `windows-tauri/ui/shots/` → viewed
  (home, search, search-results, search-link, library, playlists, playlist, queue, now-playing,
  settings ×6, light-home). Two visual bugs found+fixed from shots: empty Songs box on link
  results; Now Playing cover overflow. Light shot initially blank = fade-up animation mid-capture,
  re-shot after 2.5 s settled (DOM verified, 14 rows).
- `node scripts/smoke.mjs` (Playwright-core + installed Edge; dev-only, `--no-save`) →
  **16/16 PASS**: play/pause (incl. Space), next-track, search, Spotify-link banner, library
  virtualization (20 rows / 48000px spacer, scroll to row 690+), scheme switch + localStorage
  persistence, Now Playing sync, queue, `/` focus, zero console/page errors.
- **Not run**: real Tauri app (`cargo`/WebView2 with `src-tauri`) — backend owned by the other
  agent and not built here; invoke/event wiring verified against `API.md` statically + mock
  runtime only. First real-backend run should check `player://state` extras (volume/shuffle
  come from settings), `spotify_fetch_collection {link}` arg shape, and `update_settings`
  unknown-key preservation for the appearance/EQ keys.

Deferred:

- Row-level download button (`api.downloadTrack` exists, no UI affordance yet) — not in the
  requested screen list; add when downloads UI is specified.
- Real-backend run + Windows packaging (`frontendDist`/`devUrl` wiring in `tauri.conf.json`) —
  backend agent's side; frontend expects `dist/` + dev port 1420 (see `ui/README.md`).
- No GitHub push (per AGENTS.md).

## 2026-12-14 — Android UI pass (ui/ + res/ only, stopped-agent audit)

Scope: only `app/src/main/kotlin/com/k4music/android/ui/` and `app/src/main/res/`.
A stopped agent had already touched 10 ui/res files (01:35–01:38); each was re-read in full
and every new API use grepped against its real signature before keeping it. Kept as-is
(verified sound): haptics in `BottomBar`/`PlayerActionButton` (CONTEXT_CLICK is API 23,
minSdk 24), playback-speed presets/reset in `Player` (`PlayerPreferences.speed/pitch` +
existing `SliderDialog`), sleep-timer chip in `Controls` (mirrors the song-menu binder calls
in `MediaItemMenu`: `startSleepTimer`/`cancelSleepTimer`/`sleepTimerMillisLeft`,
`duration - contentPosition`), A-B loop chip (50 ms poll only while a loop is set), queue
clear via existing `utils.safeClearQueue()` + `ConfirmationDialog`, queue suggestion retry
state, Spotify-link hint card in `OnlineSearch` (GlassPanel), Spotify empty-fetch →
`Result.failure` → existing `ItemsPage` retry state in `SearchResultScreen` (confirmed
`networkResult` flattens the provider Result), empty states via existing `MusicEmptyState`,
play-count header via existing `Database.eventsCount()`, offline-size header. New strings in
`res/values/k4_v3.xml` checked for duplicates (none).

Fixes made on top of the stopped agent's work:

- `LocalSongSearch.kt`: removed duplicated `getValue`/`setValue` imports.
- `PlaylistSongList.kt`: `isPlaying` used `song.key`, which force-unwraps
  `info!!.endpoint!!.videoId!!` — a keyless playlist row would crash composition. Now
  guarded with `runCatching` exactly like the Lazy key lambda above it.
- `BuiltInPlaylistSongs.kt`: empty state showed before the first DB emission (false-empty
  flash on first open). Now gated on a `loaded` flag set by the first collect, keyed by
  playlist (same pattern as `HomeSongs`).
- `Controls.kt` + `k4_v3.xml`: A-B loop chip labels were hardcoded English; moved to
  `ab_loop` / `ab_loop_set_a` / `ab_loop_range` string resources.
- `OnlineSearch.kt`: a pasted Spotify link no longer triggers a (pointless) suggestions
  network call; the Search hint card covers it.
- `Player.kt` (MiniPlayer): `waitingForConnection` now collected with
  `collectAsStateWithLifecycle()` instead of `collectAsState()`, same as `Thumbnail.kt`.

Verification actually run: every edit re-read after applying; all APIs grepped
(`sleepTimerMillisLeft: StateFlow<Long?>?`, `safeClearQueue`, `MusicEmptyState` signature,
`ConfirmationDialog` self-dismiss, `ValueSelectorDialog` dismiss-then-select,
`eventsCount(): Flow<Int>`, `k4GlassSurface`, `brandBrush`, `waitingForConnection`);
`k4_v3.xml` parsed as well-formed XML; new string names counted once each in `values/`.
**Not run: any compile** — no Android SDK/`local.properties` on this machine, so the whole
Android UI pass (stopped agent's + these fixes) is unverified by the compiler. Compile on an
SDK machine before release. No version bump, no push.

Deferred (backend/data-layer, out of this pass's scope — notes only):

- Listening-stats screen (minutes listened, top artists): data exists (`eventsCount`,
  `events(limit)`, per-song `totalPlayTimeMs`) but an aggregate needs a DAO sum query in
  `Database.kt` (data layer). Only the existing play-count header was surfaced in UI.
- Lyrics already fully exist (inline view + `LyricsDialog`); nothing added.
- Queue reorder-by-drag and clear already existed/work via `moveMediaItem`/`safeClearQueue`;
  no new backend needed or added.
- Visual QA of the glass/haptic changes needs a device/emulator run.

## 2026-12-14 — Android UI polish pass (ui/ + res only, no SDK compile)

Scope: only `app/src/main/kotlin/com/k4music/android/ui/` + `app/src/main/res/values/k4_v3.xml`.
No service/k4/data/windows files touched; every API below was grep-verified in existing code first.

Done:
- Haptics: `PlayerActionButton`/`PressFeedbackIconButton` (all player + mini-player buttons) and
  `BottomBar` tab select now fire `View.performHapticFeedback(CONTEXT_CLICK)` (minSdk 24, proven
  `LocalView` usage). Previously zero haptics in the app.
- Sleep timer UI: new chip next to the A-B loop chip in `Controls.kt` — countdown while running,
  tap to cancel, tap when idle opens the existing `ValueSelectorDialog` with 5/10/15/30/45/60 min
  or "until song ends" presets via the existing `Binder.startSleepTimer/cancelSleepTimer`
  (the menu entry in `MediaItemMenu` and its +/-10 min dialog are unchanged).
- Playback speed: preset chips (0.50/0.75/1.00/1.25/1.50/2.00) in the existing speed/pitch
  `SliderDialog` in `Player.kt`, writing the same `PlayerPreferences.speed` the slider writes.
- Mini player: artwork now crossfades (`AnimatedContent`, fadeIn/fadeOut) when the track changes.
- Queue: "Clear queue" button (only when >1 song) in the queue footer, `ConfirmationDialog` first,
  then the existing `Player.safeClearQueue()` util (keeps the playing song). Drag-reorder and
  swipe-remove already existed and are unchanged.
- Search/Spotify feedback: pasting a track/album/playlist link in OnlineSearch now shows a
  tappable `GlassPanel` hint (remembered `SpotifyApi.parseLink`); `SearchResultScreen` titles such
  results "Spotify link" instead of the raw URL, and an empty Spotify fetch now returns
  `Result.failure` so `ItemsPage` shows its loading/error+Retry state instead of a silent
  "no results". Empty states added: blank online search with no history, and library (local)
  search with no matches (gated on the first DB emission to avoid a flash).
- Listening stats: History built-in playlist header now appends the total play count from the
  existing `Database.eventsCount()` flow (e.g. "History · 42 plays", new `play_count_plural`).
- Perf: `PlaylistSongList` lazy rows now have a stable key (`<song.key>#<index>`, crash-safe via
  `runCatching` since `SongItem.key` force-unwraps its endpoint; index suffix keeps duplicate
  songs distinct). `SpotifyApi.parseLink` results are `remember`ed per query/text instead of
  re-running on every recomposition. No Coil `ImageRequest` change: every list row already loads
  URL-downsampled thumbnails via the existing `thumbnail(px)` helper, and no `ImageRequest` usage
  exists in the codebase to mirror.
- Lyrics and playlist-import UI already exist (full synced-lyrics editor; `PlaylistImportDialog`
  entry in HomePlaylists) — left untouched, no duplicate entry points added.

Verification actually run:
- `python` XML parse of `k4_v3.xml` → OK; duplicate-string grep → new names defined once;
  all referenced string/plural names confirmed present in `res/values`.
- Brace/paren/bracket balance check on all 10 edited Kotlin files → all zero; every edited
  region re-read after editing; every new API/import cross-checked against an existing call site.
- Android compile **not run** — no Android SDK / `local.properties` on this machine (unchanged
  from previous entries). Compile on an SDK machine before release; watch `ValueSelectorDialog`
  generic inference (Long) and the `AnimatedContent<Uri?>` in the mini player first.

Backend needs (not done here, per ownership):
- Listening-time totals: `Database.eventsCount()` counts plays; a true "minutes listened" total
  needs a SUM(playTime) DAO query (data layer) — not added from ui/.
- Playlist import from Search: import already reachable from Library → Playlists; a search-screen
  entry would duplicate it — left as-is.
- No version bump, no push (per AGENTS.md).

## 2026-12-14 — Android lighter build (config only, no SDK compile)

Scope: only `app/build.gradle.kts`, `app/proguard-rules.pro`, `gradle.properties`,
`settings.gradle.kts`, `gradle/libs.versions.toml`, `app/src/main/AndroidManifest.xml`
(+ this log). No Kotlin, `windows/` or `windows-tauri/` files touched. No Android SDK on
this machine, so everything below is grep-proven statically; no compile claimed.

Already optimal, deliberately unchanged (verified in current files):

- Release + nightly (`initWith(release)`): `isMinifyEnabled=true` + `isShrinkResources=true`
  with `proguard-android-optimize.txt` + `proguard-rules.pro` (app/build.gradle.kts:99-122).
- Shipping ABI: arm64-v8a only when the task name contains Release/Nightly (debug keeps
  x86_64 for emulator), and `splits.abi` is `reset()` + universal-only, matching
  `scripts/verify-release.ps1` (which picks the `filters.Count == 0` universal element).
- `packaging.resources.excludes META-INF/**/*`, `android.nonTransitiveRClass=true`,
  `allowBackup=false` in the manifest, `jniLibs.useLegacyPackaging=true` (required: the
  QuickJS binary path comes from `nativeLibraryDir` + `setExecutable(true)` in
  MainApplication, so the .so must be extracted, not loaded from the APK).

Applied changes (reason + risk):

1. `AndroidManifest.xml`: added `android:usesCleartextTraffic="false"`.
   Reason: explicit deny prevents a library manifest merge from re-enabling cleartext;
   effective default for targetSdk 37 is already false, so behaviour does not change.
   Proof: zero `http://` in app/core/compose/providers Kotlin and in app Python
   (only XML namespace URIs); LAN library transfer uses raw `Socket`/`ServerSocket`
   (providers/sync LibraryTransfer.kt), which cleartext policy does not govern.
   Risk: very low. Size effect: none (hygiene).
2. `AndroidManifest.xml`: removed `MODIFY_AUDIO_SETTINGS`.
   Reason: no app code needs it — AudioManager uses are read-only
   (`getStreamMinVolume`, volume flow, `registerAudioDeviceCallback` in PlayerService),
   audio focus goes through Media3 `setAudioAttributes(handleAudioFocus=...)`, and there is
   no `setMode`/`setStreamVolume`/`VolumeProvider` anywhere in app sources.
   Risk: low (normal, auto-granted permission; worst case an OEM equalizer-panel quirk,
   not playback). Size effect: none (permission hygiene).
3. `app/proguard-rules.pro`: added keeps for `DatabaseInitializer` and the generated
   `DatabaseInitializer_Impl` (names + constructors, no `allowobfuscation`).
   Reason: Room reflectively instantiates `<Database>_Impl` from
   `Room.databaseBuilder(DatabaseInitializer::class.java, ...)` (Database.kt:84-97);
   only `Database`/`DatabaseDependency` were kept before. Cost ~0 (classes are already
   referenced); closes a potential R8 rename mismatch.
   Risk: very low; redundant if room-runtime consumer rules already cover it.
4. `app/proguard-rules.pro`: added keep (name + `(Context, WorkerParameters)` constructor)
   for `ui.screens.settings.VersionCheckWorker`.
   Reason: WorkManager instantiates workers reflectively by the persisted class name, and
   About.kt:41-43 deliberately retains this class for workers persisted by older installs.
   Cost ~0. Risk: very low.

Dependencies audited, none removed (each removal candidate proved used or zero-size):

- `palette`: used by core:ui `ColorPalette.kt` (Palette.from/Gather) and required at
  runtime by `MonetCompat.enablePaletteCompat()` (MainApplication:711).
- `media` (androidx.media legacy): `MediaSessionCompat.Token` + `NotificationCompat.MediaStyle`
  at PlayerService.kt:1320-1323 (the `import androidx.media.` grep misses the
  `android.support.v4.media.` names).
- `zxing-android`: fully-qualified `com.journeyapps.barcodescanner.ScanContract/ScanOptions`
  at DatabaseSettings.kt:224-234.
- `guava` direct pin: no app imports, but the comment's security pin over Media3's
  transitive copy is intentional; removing it would downgrade, not shrink.
- `workmanager` + `workmanager-ktx`: runtime artifact is deduplicated by Gradle;
  dropping the plain line saves 0 bytes in the APK and the ktx `api` exposure could not
  be verified without dependency metadata. Left as-is.
- All other app deps grep-proven used (credentials: utils/Credentials.kt; coil-ktor:
  service-loaded fetcher for the ImageLoader in MainApplication:716-731; exoplayer-workmanager:
  PrecacheService WorkManagerScheduler; desugaring: `java.util.stream.IntStream` in
  PlayerMediaBrowserService at minSdk 24; okhttp3 in k4 APIs; datetime/immutable/coroutines
  imports across app). Catalog entries (`zxing_core`, `compose_animation`, `compose_ui_fonts`,
  `core_ktx`) are used by windows/core/compose modules — left untouched.
- `gradle.properties`, `settings.gradle.kts`, `gradle/libs.versions.toml`: no changes;
  nothing in them grows the APK (jitpack is required for MonetCompat).

Report-only (risky or out of owned scope — needs an SDK machine / device test):

- Narrow the `kotlinx.collections.immutable.** { *; }`, `com.kieronquinn.monetcompat.** { *; }`
  and `com.chaquo.python.** { *; }` keeps: candidates (no reflection found in app sources;
  serialization rules are proven needed by `@Serializable YouTubeDLResponse` and stay),
  but Chaquopy bootstrap and MonetCompat use reflection by design — test on device first.
- Verify `META-INF/services/*` (Coil3 network-fetcher factories) actually survive the
  `META-INF/**/*` packaging exclude in a release APK; if not, narrow the exclude before
  shipping. Could not verify without a build.
- Duplicate/unused fonts: `poppins_w400/w500/w600/w700.ttf` are byte-identical copies of
  `poppins_regular/medium/semibold/bold.ttf` and `poppins_w300.ttf` is unreferenced
  (only the 4 named fonts are used, K4Theme.kt:41-44). `shrinkResources` should already
  strip them from release; deleting the files is a `res/` change outside this scope.
- Locale/density splits or `resConfigs` filtering, `**/*.kotlin_module` packaging excludes,
  and Chaquopy stdlib pruning (largest remaining bloat is Python/yt-dlp under
  `assets/chaquopy/`): each needs a verified build/device run before applying.
- `dataExtractionRules`/`fullBackupContent` XML would need new `res/xml` files (outside
  owned scope); `allowBackup=false` already disables backup on all API levels.

Verification actually run: every kept/removed item above was grep-verified against the
sources cited; edited manifest re-read and parsed as well-formed XML; edited proguard
region re-read. **Not run: any Gradle build/lint/R8** — no Android SDK/`local.properties`
here. First SDK-machine checks: `assembleRelease`, confirm Room opens the library,
VersionCheckWorker/old-install upgrade path, artwork loads (Coil fetcher), and APK
analyzer sizes for the fonts item.

## 2026-12-14 — Tauri UI frontend (windows-tauri/ui/ only)

Scope: only `windows-tauri/ui/` (+ this entry). Continued the stopped agent's scaffold
(vanilla TS + Vite, src/main.ts + src/api.ts + src/style.css) and rewired api.ts from its
invented commands to the real contract in windows-tauri/API.md: player_*/search_all/
spotify_fetch_collection/open_link/library_*/playlists_*/downloads_*/stream_cache_*/
get_settings/update_settings/app_info + player://state|position, library://changed,
open-link events, all behind the existing mock fallback (browser runs standalone).
Home/Search albums-artists/built-in playlists are composed client-side from those commands.
Fixes: download button per row (download_start), real createPlaylist (no local fake),
album: playlists play + open from search results, Search direct-load trending preload,
no invented lyrics in Tauri mode (backend lyrics deferred), mock queue-remove matches
backend (current track no-op), CSS transitions now transform/opacity only.
Note: another agent was concurrently editing ui/src/main.ts during this session; final
state was re-verified against the on-disk file before the last build.

Verification actually run:
- `npm install` (local only, no globals) + `npm run build` in windows-tauri/ui → PASS
  (tsc --noEmit + vite build; JS ~82 kB / 26 kB gzip). Final build on the exact on-disk files.
- Screenshots (Chrome headless vs the preview server on :1420, mock backend):
  windows-tauri/ui/shots/{home,search,library,playlists,queue,now-playing,settings,
  settings-player,playlist}*.png — visually inspected home/search/library/queue/
  now-playing/settings/search-link/search-results; all render, no blank screens.
- Not run: the real Tauri app (Rust backend compile/run is the other agent's scope);
  keyboard-only/screen-reader pass not executed in a browser.
Deferred: lyrics fetching + YouTube playlist metadata (no backend command in API.md v1;
open_link playback path used), light-theme screenshot (dark verified; light shares CSS vars).
No version bump, no push.
Addendum (same session): `node scripts/smoke.mjs` (CDP interaction test) → 16/16 PASS
(play/pause/space/next, search, Spotify link banner, library virtualization + scroll to
row 690+, scheme switch persists, Now Playing, Queue, '/' focuses search, 0 console errors).

## 2026-12-14 — Tauri Rust backend (`windows-tauri/src-tauri/` + `API.md`)

Scope: only `windows-tauri/src-tauri/` and `windows-tauri/API.md` (plus this entry). The old
Compose app in `windows/` is untouched. `API.md` was written first (the UI agent kept a
4-line contract header on it and built `ui/src/api.ts` against it; one row was clarified
this session: `spotify_fetch_collection` `link` may be a URL string or a `{kind, id}` object,
which is what the UI actually sends).

Done — full backend, 65 commands + 8 events, mirroring the Kotlin behaviour:

- Stream resolver (`resolver.rs`): downloaded/stream-cache/resolver-cache (128 entries, 3 h
  TTL, instant hits) → `saavn:` direct → Spotify parallel race (YouTube Music match vs
  JioSaavn, 1.5 s YT grace, 6.5 s budget, losers aborted, dead-connection YT arm degrades to
  no-match) with the Spotify embed preview prefetched and used only when both full sources
  fail, `!patient` only, `temporary` (never cached/downloaded/precached) → YouTube whole-song
  (VISIONOS + fresh visitor id) → yt-dlp/QuickJS (30 s, alt-client retry on bot-block,
  7 s slow-YouTube JioSaavn stand-in) → JioSaavn fallback (24 h pins, ≤1000, persisted).
  `pickBestMatch` ported exactly (edition sets, artist/duration corroboration, ties by
  closest duration). Single-flight per track+patient.
- Spotify (`spotify.rs`): track/album/playlist link + `spotify:` URI parsing, embed-page
  parsing to `spotify:<id>` tracks, preview URL restricted to https `*.scdn.co`.
- JioSaavn (`saavn.rs`): catalogue search (legacy-key preservation), `song.getDetails`,
  DES-ECB decrypt, Range-probed 320/160/96 ladder, preview/trusted-host guards.
- YouTube (`innertube.rs`): WEB_REMIX search/suggestions, whole-song player, single-song
  metadata, watch-link parsing. yt-dlp runner in the resolver (bounded stdout/stderr reads).
- Playback (`mpv.rs`, `player.rs`): direct libmpv FFI (`libloading`, DLL loaded lazily on a
  background thread, events on a dedicated thread), same mpv options/caps as Kotlin
  (16 MiB cache both ways, `curl-max-request-size=1MiB`), queue/shuffle/repeat/A-B loop/
  sleep timer, Kotlin recovery budgets (retry ≤2 → fallback once → error, never skip;
  early-end resume; offline wait-and-resume), debounced `queue.json`/`queue.pos` persistence
  with startup restore.
- Persistence (`library.rs`, `settings.rs`): JSON stores sharing the Kotlin folders/format
  (`%APPDATA%\K4 Audio\library.json`, `settings.json` with unknown keys preserved,
  downloads index, 24 h fallback pins). Downloads (`downloads.rs`): patient resolves only,
  4-way semaphore, piece-wise Range copy (10 MiB pieces, shared with the 1 GiB/128 MiB
  stream cache in `stream_cache.rs`), `.part`→publish, progress events.
- System (`lib.rs`, `smtc.rs`, `mediakeys.rs`): tray + menu, minimize-to-tray, SMTC via raw
  COM vtable calls (slots copied from `Smtc.kt`) with a `RegisterHotKey` fallback thread
  held only while playing (+10 min grace), single-instance link forwarding (`open-link`).
- Release profile: `opt-level="z"`, lto, codegen-units=1, strip, panic=abort.
- Collision note: during the session another agent's alternative core files landed in the
  same tree (`models.rs`, `cache.rs`, `spotify.rs`, `resolver.rs`, `library.rs`, `mpv.rs`
  with incompatible APIs). They were replaced with this backend's coherent set for those
  six files; all other backend files already matched. `API.md` content is this backend's
  contract (kept) plus the UI agent's header.

Verification actually run:

- **cargo check/test NOT run — cargo is not installed on this machine** (checked
  `~/.cargo/bin`, `~/.rustup`, `C:\Program Files\Rust`; per instructions nothing was
  installed). Binary size and RAM are therefore **not measured** (expected, not measured:
  a stripped opt-z Tauri exe is typically ~3–6 MB plus the external `libmpv-2.dll`; idle RAM
  is dominated by the shared WebView2 process).
- Static checks run instead: command registry defined==registered (65/65, none missing
  either way) and every command named in `API.md` is defined; brace/paren/bracket balance
  zero in all 21 Rust files; zero `unwrap()`/`expect()` outside `#[cfg(test)]` modules;
  every UI call in `ui/src/api.ts` cross-checked against a command (one shape fix made:
  `spotify_fetch_collection` accepts the UI's `{kind, id}` object; `library_record_play`
  changed to the documented `{trackId, playedMs}`); `ui/dist/` exists so `frontendDist`
  resolves.
- Unit tests written (run pending a cargo machine): resolver-ordering inputs in
  `models.rs` (`pickBestMatch` tie-breaks/rejections ported from `PickBestMatchTest`),
  `spotify.rs` (the 5 Kotlin `SpotifyApiTest` cases), `cache.rs` (LRU bounds),
  `saavn.rs` (identity/trusted/preview/ladder/DES round-trip), `innertube.rs` (search
  fixture, itag pick, visitor extraction, link rules), `stream_cache.rs` (206 length
  rules, trim order), `settings.rs` (defaults/clamps/unknown-key preservation),
  `library.rs` (playlist order/dedup/like/play counters), `player.rs` (recovery budgets).
- First cargo run should expect possible small fix-ups in uncompiled territory: Tauri v2
  tray/menu/hwnd APIs, `tauri::async_runtime::JoinHandle` surface, the `des` crate's
  `cipher::Block` alias, and the hand-written SMTC COM calls (all isolated; SMTC failure
  falls back to media-key hotkeys).

Deferred (also listed in `API.md`): radio/queue-extension, SponsorBlock, Discord, lyrics,
phone transfer, library import from the Kotlin Room `data.db`, local-file tag metadata,
bundling `libmpv-2.dll`/yt-dlp/qjs + installer packaging, similar-upload YT fallback.
No version bump, no push (per AGENTS.md).

## 2026-12-14 - Android non-UI static audit and fixes

Scope: `app/src/main/kotlin/com/k4music/android/service/`, `k4/`,
`playlistimport/`, `core/data/`, plus this log. No UI, test, Windows, or build files edited.

Reviewed the three flagged files first. This nested folder has no Git metadata, so there was
no local diff to inspect. The current `test_downloader_update.py` expectations match
`app/src/main/python/download.py` (pip args, sanitizer, socket timeout and retries), so it
was left untouched under the no-test-edits rule. In `PlayerService`, the Spotify/local/Saavn
queue-end rewind check was nested under `radio == null`; moved it before that check so a
stale radio cannot run for a Spotify item. The playlist matcher duration tie-break was sound;
the Spotify embed parsers were hardened for malformed/null field types.

Fixes:

- Spotify full-source lookup now races YouTube Music and JioSaavn after YouTube's grace,
  handles a null/error from either provider without suppressing the other, and cancels both
  before awaiting the prefetched preview. Innertube cancellation is rethrown.
- Spotify preview audio now bypasses `CacheDataSource` based on the final, host-validated
  preview URL. The download/precache resolver still passes `allowPreview = false`.
- Playlist catalog searches and YouTube Music page fetches have bounded timeouts; timed-out
  catalog searches can retry while caller cancellation remains cancellation.
- Stream and background logs no longer include media IDs, titles, search queries, source keys,
  exception messages, or exception stacks that can contain signed URLs.
- The resolver's limited-stream state and yt-dlp result map have hard size caps. The media
  browser binds to PlayerService once per service instance. `CallValidator` now closes its XML
  parser and keeps a synchronized 128-entry caller cache.

Verification actually run: static code-path review only. Re-read the resolver/cache wrapper,
Spotify and playlist parsing paths, timeout/cancellation handling, caller validation and
service lifecycle after edits; grep-checked logging for query/identifier leakage. No Android
SDK is installed; no compile or tests were run.

Deferred: `PlayerService.onCreate()` still calls `createCache()` synchronously on the service
main thread; the same shared initializer is also reached from `PrecacheService.getDownloadManager()`.
That path performs cache-directory work and a one-time DownloadIndex migration. Moving it safely
needs asynchronous player/download-manager initialization and a readiness gate, so it was
recorded instead of risking a half-initialized service. Verify cold-start latency with
StrictMode/device profiling on an SDK machine.

## 2026-12-14 - Windows Tauri backend follow-up

- `spotify_fetch_collection` now accepts either a link string or the parsed `{kind,id}` object in `API.md`.
- Fixed the Spotify full-source race: YouTube remains eligible after its 1.5 s grace through the 6.5 s budget, while JioSaavn can win after grace; added async ordering coverage.
- Static verification: 65 Tauri command functions are registered and documented; release profile sets `opt-level = "z"`, LTO, stripping, and `panic = "abort"`. Resolver-order, Spotify parser, and hard cache-bound tests are present.
- Cargo check/test not run because `cargo` is unavailable. Binary size and runtime RAM are not measured. Configured bounds: 128 resolver-cache entries; 16 MiB mpv demux forward + 16 MiB back; 1 GiB stream-cache disk cap / 128 MiB per song.
- Follow-up: stream and range requests now have a bounded 10 min body timeout; documented in the API contract to avoid truncating normal slow chunks.

## 2026-12-14 - Android audit follow-up

- Final resolver review found that the yt-dlp registry evicted entries without cancelling their deferred work. Stale and capacity-evicted jobs are now cancelled, Python extraction is limited to two concurrent calls, and the registry stays capped at 64 entries.
- Failed precache progress records are capped at 128 so old failures do not accumulate for the process lifetime.
- Static review only; no Android compile or tests were run.

## 2026-12-14 - Windows Tauri Rust compile fix

- Fixed the Rust compile errors across command results, libloading unsafe calls, player lock lifetimes/Send futures, and type/borrow issues; corrected search merging and the failing resolver/parser/cache tests.
- Verification: `cargo check --lib --tests --message-format short` succeeded (0 errors; 17 library warnings, 14 test-build warnings). `cargo test --lib` succeeded (43 passed, 0 failed). Initial check reported 181 library errors (184 including test compilation).
- Clippy was attempted with `cargo clippy --lib -- -D warnings` but could not run: the local stable GNU toolchain lacks the `cargo-clippy` component. No binary size or runtime RAM measurement was made.

## 2026-12-14 - Total listening time DAO query (Android data layer only)

- Scope note: the tasked path `app/src/main/kotlin/com/k4music/android/data/` does not exist in
  this checkout; the Room DAO actually lives in `app/src/main/kotlin/com/k4music/android/Database.kt`
  (`DatabaseAccessor`). That file is the only source file edited, plus this log. No `ui/` file touched.
- Entity check first (no invented columns): `models/Event.kt` — table `Event`, columns
  `songId TEXT`, `timestamp Long`, `playTime Long` (ms; written from `playbackStats.totalPlayTimeMs`
  in `PlayerService`, gated at >= 5000 ms). `SUM(playTime)` was already used by `trending()`.
- Added next to `eventsCount()` (Database.kt:736-741), no schema change (entities, columns,
  `version = 30` and migrations untouched):
  - `fun totalPlayTimeMs(): Flow<Long?>` — `@Query("SELECT SUM(playTime) FROM Event")`
  - `fun totalPlayTimeMsSince(sinceMs: Long): Flow<Long?>` —
    `@Query("SELECT SUM(playTime) FROM Event WHERE timestamp >= :sinceMs")` for a last-30-days total.
  - `Long?` because `SUM` over an empty `Event` table is SQL `NULL`; treat null as 0 ms.
- How the UI should call it (NOT done here — `ui/` was out of scope), mirroring
  `BuiltInPlaylistSongs.kt:142`'s `eventsCount()` collection:
  ```kotlin
  val totalPlayTimeMs by remember { Database.totalPlayTimeMs() }
      .collectAsState(initial = 0L, context = Dispatchers.IO)
  val minutesListened = (totalPlayTimeMs ?: 0L) / 60_000L
  // last 30 days:
  val since30d = remember { System.currentTimeMillis() - 30L * 24 * 60 * 60 * 1000 }
  val last30PlayTimeMs by remember(since30d) { Database.totalPlayTimeMsSince(since30d) }
      .collectAsState(initial = 0L, context = Dispatchers.IO)
  ```
- Verification actually run:
  - In-memory SQLite (python `sqlite3`) replaying the exact two SQL strings against an
    `Event`-shaped table: **PASS** — empty table → NULL, rows (60k+120k+30k) → 210000 ms,
    `timestamp >= 2000` → 150000 ms, future `since` → NULL. This validates SQL only, not Room/Kotlin.
  - `python scripts/verify-library-parity.py --source-only` → **FAIL (expected, see Deferred)**:
    `DAO drift: missing=['totalPlayTimeMs', 'totalPlayTimeMsSince']`. The version check before it
    passed and the script's parser recognized both new methods (no parse error).
  - Android compile / Room KSP **not run** — no Android SDK on this machine (not a pass).
- Deferred:
  - Windows parity: the two new Android-only DAO methods have no counterpart in
    `windows/.../data/K4Dao.kt`, so the parity script now reports drift. Fixing it means mirroring
    both queries on Windows (its `Event`/`playTime` shape was not verified here) or adding a
    `pop(...)` allowlist line in `scripts/verify-library-parity.py` — both outside this task's
    strict scope, deliberately not done.
  - Per-day bucketing: not added; `totalPlayTimeMsSince` covers a last-30-days total. Add a per-day
    query + result type only if a chart actually needs day buckets.
  - UI wiring ("minutes listened" next to the play count): not done, `ui/` out of scope; snippet above.

## 2026-12-14 — Tauri backend: clippy `-D warnings` clean (src-tauri only)

- Scope: code edits only in `windows-tauri/src-tauri/` (`commands.rs` untouched: no command
  names, arg shapes or JSON payloads changed; checked against `windows-tauri/API.md` first).
  This WORKLOG append is the only file outside that folder touched.
- Baseline (run before edits, Git-Bash + `.tools/env.sh`; the `bash.exe` stub on PATH is broken):
  `cargo clippy --lib --tests` = 43 lib warnings (17 dead-code groups + 26 style, plus a
  test-only `peek`/`repeat().take()` pair); `cargo test --lib` = 43 passed.
- Dead code deleted (all verified unused in prod; none is an API.md command): cache
  `peek`/`remove_keys`/`len` (tests rewired to `get`/`remove`), `Downloads::dismiss_failure`,
  `LibraryStore::downloads_dir` getter, `StreamSource::from_name`, mpv
  `set_audio_filters`/`position`/`get_double`, paths `database`/`logs_dir`/`image_cache_dir`,
  `PlayerState::empty`/`has_next` (the used `Inner::has_next` stays), `RepeatMode::next`,
  `YtCookies::name`, `SettingsStore::save_now`, `Smtc::is_active`, spotify
  `is_spotify_key`/`media_key` (test now uses `Track::is_spotify`), `AppServices.download_http`
  field (the client itself is still built and cloned into downloads/stream-cache),
  `SavedMeta.bytes` (callers re-stat the file), `StreamCache::dir`, `util::host_of`,
  `log::error`. SMTC keepalive fields renamed `_handler_keepalive`/`_table_keepalive` instead
  of carrying `#[allow(dead_code)]`; no `#[allow]` remains anywhere in `src/`.
- Style fixes (clippy suggestions, behaviour-preserving): char-array splits, `sort_by_key`
  in `list_songs`, derivable `Default` for `AudioQuality`/`RepeatMode`/`YtCookies`,
  `&Path` params, `unwrap_or_default` in resolver/saavn timeout paths, `manual_unwrap_or`,
  `is_multiple_of`, dropped redundant casts, `repeat_n` in a test, `StartOutcome` type alias
  for mpv's complex field type, collapsed identical `prefetch_next` branches into a real
  `async fn`, collapsible match guard in mpv's event loop, tray range `contains`.
- `unwrap()/expect()/panic!` audit: grep over `src/` finds 17 hits, every one inside
  `#[cfg(test)]` modules (verified per-file against the test-module start lines) — zero on
  prod network/IO paths, so nothing to fix there; no new `unwrap` introduced by this change.
- Tests: 43 → 45. Existing tests adjusted where they exercised deleted helpers; added
  `library::list_songs_sorts_by_title_playtime_and_default`, `player::shuffle_preserves_every_track_exactly_once`,
  and derived-default asserts in `settings::defaults_match_kotlin`. No test added for
  `prefetch_next`'s branch collapse (needs a full Player/mpv harness; change is guard-only).
- Verification actually run (all in `windows-tauri/src-tauri`, project-local toolchain):
  - `cargo clippy --lib --tests -- -D warnings` → exit 0, 0 warnings (re-run after `touch src/lib.rs`
    so it was not a cached no-op; `set -o pipefail` so the exit code is cargo's, not `tee`'s).
  - `cargo clippy --lib -- -D warnings` → exit 0, 0 warnings.
  - `cargo check --lib --tests` → exit 0.
  - `cargo test --lib` → 45 passed, 0 failed. One pre-existing linker warning remains in the
    test build (`ld.exe: .rsrc merge failure: multiple non-default manifests`, mingw) — also in
    the baseline, not a code/clippy warning, left alone as build-resource scope.
- Deferred / not done: full `cargo build`/bin packaging and running the app were not run (not
  claimed as pass); the mingw `.rsrc` linker warning above; `prefetch_next` has no new unit
  test for the reason above.

## 2026-12-14 — Tauri UI verification pass: API contract, light theme/contrast, a11y, low-end perf (ui/ only)

Scope: code edits only in `windows-tauri/ui/` (+ this append-only log entry, per AGENTS.md/task).
`windows-tauri/API.md` and `src-tauri/src/commands.rs` read-only. No deps added, no globals, no push.

(1) Backend contract (`ui/scripts/audit.mjs`, new): every invoke name/arg key and listened
event in `src/api.ts` checked mechanically against `commands.rs` (Tauri v2 camelCase args:
`startIndex`, `startSeconds`, `videoId`, `favoritesOnly`, …) and API.md. Result: 31 distinct
commands used, all exist + documented; arg keys all match camelCased Rust params; 6 events
(`player://state|position`, `download://done|failed`, `library://changed`, `open-link`) all in
API.md and emitted with matching payload fields in Rust. Real UI-side bugs fixed in `api.ts`:
`repeatMode` from `get_settings` was never loaded into player extras (repeat button always
started 'off' in Tauri mode) — now captured; backend-live keys (`volume`, `muted`,
`shuffleEnabled`, `repeatMode`, `speed`, …) leaked into the UI settings object via the
`get_settings` spread and were written back by `saveSettings`, reverting live player commands
(e.g. mute) on any later settings save — now stripped in both `getSettings` and `saveSettings`.
Backend-side notes (nothing touched in src-tauri): no name/arg/event mismatch found;
`spotify_fetch_collection` wire shape `{name, thumbnailUrl, tracks}` matches despite Rust
internal field names (`songs`/`thumbnail`, custom Serialize) — verified; `app_log_tail`
returns `Vec<String>` directly (API.md silent on errors, UI doesn't use it); 34 backend
commands and the `download://progress` / `media://button` events are simply not used by the
UI yet (feature gaps, not mismatches — media buttons are also applied by the backend itself).

(2) Contrast/light theme: audit computed WCAG ratios for all 13 schemes × (text/sub/accent/
danger vs bg/panel/panel2, accent-ink on accent). 9 schemes failed AA (worst: purple accent on
panel2 2.20, nord-dark sub/accent/danger on panel2 3.47–4.06, pink-white accent 3.51–3.86,
gruvbox danger 3.37–4.29). Fixed scheme tokens in `style.css` (lightened sub/danger/accent on
dark schemes, darkened accent/sub/danger on light schemes, purple panel2 darkened
#6f3c89→#54306e) — all 13 now PASS ≥4.5 audit. Also fixed custom-accent ink threshold
(luminance 0.35→0.2: mid-bright accents like preset `#fb7185` previously got white ink at
~2.7:1; now best-ink, and all 8 preset accents measure ≥6.49:1) and primary-button hover
(now mixes toward accent-ink instead of white). Light screenshots taken with
`ui/scripts/shots.mjs` into `ui/shots/light-{home,library,now-playing,settings}.png`
(`light-home.png` overwritten) and visually inspected: light theme renders correctly,
lyrics/queue/settings readable, no overflow found.

(3) Accessibility (`main.ts`/`index.html`): removed duplicate `role="main"` div (native
`<main>` is the one main landmark) and duplicate `role="search"` on the in-screen form;
library tabs downgraded from incomplete tablist pattern to group+`aria-pressed`; track/queue
rows restructured from `div role=button` wrapping real buttons to a real `<button class=row-play>`
sibling of the row actions (native Enter/Space, no nested interactives); `#npLive`
aria-live region announces "Now playing: title by artist" on track change; skip link now
focuses `<main>` without setting `location.hash` (previously Enter re-routed to Home);
focus restored across re-renders by data-action signature (fallback `<main>`), and virtual-list
re-renders preserve the focused row; accent-filled controls get a `--text` focus outline.

(4) Low-end perf: `@media (prefers-reduced-transparency: reduce)` → solid panels, no
backdrop-filter, ambient blobs hidden, dialog backdrop unblurred; glass blur capped at
≤900px widths. `updatePlayerUI` no longer rewrites DOM on every ~5/s position tick — a
signature guard (track/whole-second/duration/playing/shuffle/repeat/muted/volume) skips
unchanged ticks (previously toggle-play/repeat icons were re-innerHTML'd 5×/s).
Images: the only `<img>` creation (coverHTML) already had `loading=lazy` + `decoding=async`
— verified by grep, unchanged. Virtual lists already rAF-throttle scroll.

Verification actually run (in `windows-tauri/ui`, final on-disk files):
- `npm run build` → PASS (`tsc --noEmit && vite build`; JS 83.02 kB / 26.99 kB gzip, CSS 24.47/5.93).
- `node scripts/audit.mjs` → ALL PASS (65 commands rs == API.md; 13/13 schemes AA).
- `node scripts/shots.mjs` → 4 light PNGs written (321–441 KB), visually inspected.
- `node scripts/smoke.mjs` → 26/26 PASS (16 prior + 10 new: first-Tab skip link, skip focuses
  `<main>` with route unchanged, Tab enters content, exactly one main landmark, playerbar
  region, nav landmarks, sidebar-Home via Tab+Enter, Tab reaches Monsoon Raga row-play,
  aria-live announces track and next track, CDP-emulated `prefers-reduced-transparency`
  gives `backdrop-filter: none` + blobs `display:none`, 0 console/page errors).
- Not run: real Tauri app/cargo (mock browser backend only); NVDA/JAWS screen-reader pass
  (a11y-tree roles + keyboard were verified in Chromium via Playwright, not a real SR);
  low-end device FPS/RAM measurement (no claim made).

Deferred: custom accent at luminance ≈0.2 cannot reach 4.5:1 with either ink (user-chosen
colour; best-ink selection applied); glass is translucent over ambient blobs so contrast was
audited against solid bg/panel/panel2 endpoints, not composited pixels; virtual-list rows
outside the window are not tabbable and carry no aria-setsize/posinset; no web-standard
low-power signal exists, so low-end fallback relies on the OS transparency setting plus the
existing glass-off toggle; unused backend commands listed under (1) await UI features.
Files: `ui/src/{api.ts,main.ts,style.css}`, `ui/index.html`, `ui/scripts/{audit,shots,smoke.mjs}`,
`ui/shots/light-*.png`, rebuilt `ui/dist/`. No version bump, no push.

## 2026-12-14 — Tauri backend audit fixes (resolver/player/library/clone_shallow/caps)

Scope kept: only `windows-tauri/src-tauri/src/**`, `windows-tauri/API.md`, and this WORKLOG
append. No uploads/push. Findings 8 and 11 skipped as instructed. Each listed finding was
verified against current code + the Kotlin references before editing.

Fixed:
1. Flight cancellation (resolver.rs): `resolve` now spawns `resolve_now` once per
   (id,patient), broadcasts its result over a `watch` channel, and each caller holds a
   drop-guard with a waiter count; the last waiter to leave removes the flight and aborts
   the task (Kotlin `StreamResolver.kt:87-112` parity; yt-dlp child has `kill_on_drop`).
2. QueueSaver race (player.rs): `latest` + `scheduled` merged into one
   `Mutex<QueueSaverState>`; `offer`/`take` decide scheduling under the same lock.
3. Unsafe `clone_shallow` removed in resolver.rs and downloads.rs: methods that need an
   owned `Arc` (`precache`/`resolve`/`resolve_now`/`resolve_spotify`/
   `youtube_or_quick_fallback`; `download`/`run_download`/`fetch`/`delete`/`delete_all`)
   now take `self: &Arc<Self>` and clone it normally. No `unsafe`/`Arc::from_raw` left in
   those two files (player.rs `clone_player` untouched — not a listed finding).
4. `direct_refused`/`bad_files` are now `BoundedCache<String,()>`(512) like Kotlin;
   the >1000 wholesale `clear()` is gone (LRU eviction instead).
5. History gate (library.rs): `record_start` only upserts; `record_play` returns below
   `MIN_LISTEN_MS = 10_000`, so skips write no history and bump no play-time. Existing
   play-time tests were rescaled to ≥10 s values.
6. `atomic_write` fallback (paths.rs): on rename error, copy over the target then remove
   the tmp (previously it re-ran the same failing rename).
7. Spotify race: behaviour unchanged; one sentence added to API.md's resolver section
   documenting that this backend keeps YouTube as a candidate for the whole 6.5 s budget
   after the 1.5 s grace, unlike Kotlin awaiting JioSaavn alone after grace.
9. Track caps (commands.rs): `player_play`/`player_add_to_queue` over 10 000 tracks now
   return `Err("Too many tracks (max 10000)")` instead of silently doing nothing;
   `library_scan_local` still returns its truncated list but now logs the truncation
   (10 000 tracks / 128 folders) via `log::warn`.
10. `playlists_create` builds playlist + tracks under one lock via a shared
    `add_tracks_locked` helper and saves once (was: save, re-lock, add+save again).

Tests added (6): `resolver::tests::last_waiter_abandons_flight_aborts_the_task`,
`resolver::tests::refusal_caches_evict_lru_at_512_instead_of_wholesale_clear`,
`player::tests::queue_saver_offer_take_never_strands_a_pending_save`,
`library::tests::short_listen_writes_no_history_or_play_time_but_start_upserts`,
`paths::tests::atomic_write_replaces_existing_and_leaves_no_tmp`,
`commands::tests::track_cap_is_an_error_over_the_limit_not_a_silent_noop`.
Honest fail-before note: the flight/QueueSaver/cap tests reference new internal types, so
on the old code they fail to compile rather than failing an assertion; the history test
encodes the new 10 s gate (old code wrote history/play-time for a 9 999 ms play); the
paths test also passes on the old code (rename succeeds on this fs — the copy fallback
path itself is not deterministically triggerable here). No new test for #10: single-save
is structural (one `save_locked` in the create path); existing
`playlist_order_and_dedup` covers the behaviour.

Verification actually run (Git bash, `source ../../.tools/env.sh`, in
`windows-tauri/src-tauri`):
- Baseline before edits: `cargo test --lib` → 45 passed.
- `cargo test --lib` → `test result: ok. 51 passed; 0 failed` (45 + 6 new).
- `cargo clippy --lib --tests -- -D warnings` → clean (`Finished`, no warnings; no `#[allow]` added).
- `cargo check --lib --tests` → clean.
Not run: real Tauri app / live playback / live network resolves (unit tests use local
fakes/temp dirs only); no `cargo build` of the bin requested.

Deferred: findings 8 and 11 (skipped per task instruction); player.rs `clone_player`
unsafe Arc recovery (same pattern, not in the listed findings — left for a follow-up).
Files: `src-tauri/src/{resolver,player,library,paths,commands,downloads}.rs`,
`windows-tauri/API.md`, this entry. No version bump, no push.

## 2026-12-14 — Listening time next to History play count (ui/ + res/ only, no SDK compile)

Scope: only `app/src/main/kotlin/com/k4music/android/ui/` and `app/src/main/res/values/k4_v3.xml`
(+ this append-only log). Uses the DAO added in the entry above (`Database.kt:737-738`
`totalPlayTimeMs(): Flow<Long?>`, `SUM(playTime)`; null = no events = 0). No other DAO used.

Done:

- `ui/.../builtinplaylist/BuiltInPlaylistSongs.kt:144-145`: collected with the exact pattern of
  the existing play-count line at :142 (`remember { Database.eventsCount() }.collectAsState(...,
  Dispatchers.IO)`): `val totalPlayTimeMs by remember { Database.totalPlayTimeMs() }
  .collectAsState(initial = 0L, context = Dispatchers.IO)`, then `totalPlayTimeMs ?: 0L`
  (WORKLOG DAO-entry snippet). History header (:172-174) appends
  ` · Listening time 12 h 34 min` after the existing `play_count_plural` segment; the listening
  segment is shown only at >= 60_000 ms so a sub-minute total never reads "0 min".
- `BuiltInPlaylistSongs.kt:316-322`: pure `internal fun formatListeningTime(ms: Long): String`
  (no Android/Compose deps): clamps negatives/`null`-already-mapped 0 to `0 min`, drops the hour
  part under 1 h (`34 min`), else `12 h 34 min`. `utils.formatAsDuration` (Utils.kt:143,
  `DateUtils.formatElapsedTime` → colon `12:34:00`) was deliberately not reused: wrong shape for
  an `h`/`min` label, and parsing its output back would be longer than the 3-line arithmetic.
- `res/values/k4_v3.xml:101`: `listening_time_format` = `Listening time %1$s` (label via resource;
  the `h`/`min` units stay literal inside the pure formatter because its `Long -> String`
  signature has no `Resources`).
- `HomeQuickPicks.kt:118` was checked: it collects `Database.history(16)`, not a play count, so
  there is no count header there for a listening segment to sit next to — left untouched.
  `totalPlayTimeMsSince(...)` likewise unused: the segment sits next to the all-time count, so it
  shows the all-time total.

Verification actually run:

- Every API grep-verified before use: `Database.totalPlayTimeMs(): Flow<Long?>` (Database.kt:738),
  existing `collectAsState(initial, Dispatchers.IO)` call at BuiltInPlaylistSongs.kt:142, and the
  already-present imports (`collectAsState`, `getValue`, `stringResource`, `Dispatchers`) — no new
  imports or files. Both edits re-read after applying.
- `python` (temp script outside the repo): `k4_v3.xml` parses as well-formed XML;
  `listening_time_format` defined in exactly 1 file across all `res/values*/**/*.xml`;
  brace/paren/bracket balance of the edited Kotlin file = 0;
  formatter arithmetic replayed in Python → PASS (45_240_000→`12 h 34 min`, 2_040_000→`34 min`,
  60_000→`1 min`, 59_999/0/negative→`0 min`). The Python replay validates the arithmetic only.
- **Not run: any Android compile** — no Android SDK/`local.properties` on this machine
  (not-compiled != pass). Compile on an SDK machine before release; first thing to watch is
  `collectAsState(initial = 0L)` inferring `Long?` for the nullable DAO flow.

Deferred:

- Localized `h`/`min` units: needs a signature/resource-taking formatter; add only if a locale
  actually needs translated units.
- Last-30-days segment via `totalPlayTimeMsSince(sinceMs)`: DAO exists; add only if a second
  total is wanted next to the all-time one.
- Windows parity drift for the two new DAO methods: already recorded in the DAO entry above;
  outside this scope. No version bump, no push, no uploads.

## 2026-12-14 — Read-only-review fixes: service/, k4/SpotifyBridge only (no SDK compile)

Scope: only `app/src/main/kotlin/com/k4music/android/service/`, `.../k4/` and this append-only
log. No tests touched, no uploads/version bump. Each review item was verified in current code
before editing; none was "not real". The main-thread `createCache` item was deliberately left
alone (deferred, needs device profiling). `windows/build.gradle.kts` syncs only SpotifyApi /
PlaylistImport / SpotifySource / YouTubeMusicSource; none of those files was edited, and
SpotifyBridge is not synced, so no desktop-shim surface changed.

Done (post-edit lines):

- `service/PlayerService.kt:2018`: Spotify preview URLs no longer pushed into `uriCache`
  (3 h `STREAM_URL_TTL_MS`): `if (!SpotifyApi.isSpotifyPreviewUrl(url)) uriCache.push(...)`
  — same check already used for cache writes at :1829. Repeat plays re-resolve instead of
  replaying the cached 30 s preview.
- `service/PlayerService.kt:1722`: a yt-dlp `Deferred` that completed exceptionally took the
  2 h success TTL (`else` branch); now `run.job.isCancelled ||
  run.job.getCompletionExceptionOrNull() != null` takes the 30 s `YT_DLP_FAILED_TTL_MS`.
- `service/PrecacheService.kt:44,324`: download-failure toast wrapped in
  `withContext(Dispatchers.Main)` (the worker scope is a cached thread pool, no Looper).
- `service/PrecacheService.kt:318` (pin leak, same file): `DownloadPins.add` moved from before
  the DB insert to after it succeeds, just before the download launch. Reorder chosen over
  undo-on-failure: undo would unpin a legitimately completed download if a re-schedule's
  insert fails (`SongArtistMap` insert is ABORT); the reorder keeps a pre-existing pin and
  still pins before the first downloaded byte.
- `k4/SpotifyBridge.kt:11,169`: `youtubeMatchUrl` now uses `Innertube.wholeSongPlayer`
  (Player.kt:114, whole-song client only) instead of `Innertube.player`, whose fallback
  clients can return links that stop early; this caller has no yt-dlp continuation.
- `k4/SpotifyBridge.kt:115`: `if (youtubeDone && saavnDone) break` before `select{}` — both
  deferreds completing (null) inside one loop pass no longer enters a clause-less `select{}`.
- `k4/SpotifyBridge.kt:130`: documented, no behavior change — `preview.await()` is bounded by
  SpotifyApi's 15 s OkHttp `callTimeout` from race start (SpotifyApi.kt:45); a tighter bound
  at the 6.5 s race-budget expiry would discard the last-resort preview it exists to save.
- `service/PlayerMediaBrowserService.kt:95-98`: `runCatching` around `children()` rethrows
  `CancellationException` instead of swallowing it into an empty result.
- `service/PlayerMediaBrowserService.kt:69-71`: `onServiceDisconnected` resets
  `playerBindingRequested`, so the next `onGetRoot` can rebind PlayerService.
- `service/PlayerMediaBrowserService.kt:48`: `lastSongs` is now `@Volatile` (written from IO
  loads, read from media-session playback).

Verification actually run:

- Every API grep-/bytecode-verified before use: `SpotifyApi.isSpotifyPreviewUrl` (SpotifyApi.kt
  :169, already called at PlayerService.kt:1829; `SpotifyApi` import already present),
  `Innertube.wholeSongPlayer` / `isWholeSong` (Player.kt:89,114; same return type as `player`),
  `Context.toast` (utils/Context.kt:67), `DownloadPins.add/remove` (set-backed, persisted),
  `Dispatchers.Main` already used in PrecacheService. `Job.getCompletionExceptionOrNull()` was
  confirmed as a `Job` interface member in the project's kotlinx-coroutines 1.11.0 jar
  (`javap kotlinx.coroutines.Job`), so no new import was needed for it; the two new imports
  (`withContext`, `CancellationException`) were added and grep-checked as used, with no
  duplicate imports in any edited file.
- All four edited files re-read after editing; brace/paren balance = 0 in each; no stale
  `Innertube.player` reference remains in SpotifyBridge.
- **Not run: any Android compile** — no Android SDK on this machine (not-compiled != pass).
  Compile on an SDK machine before release; first things to watch are the `break` inside the
  `withTimeoutOrNull` block in SpotifyBridge and the `wholeSongPlayer` import.

Deferred:

- Main-thread `createCache`: untouched, needs device profiling.
- No version bump, no push, no uploads.

## 2026-12-14 — Tauri security-review fixes (items 1–5, 8–10; 6–7 skipped)

Scope: only `windows-tauri/src-tauri/` (`src/**`, `tauri.conf.json`; `capabilities/default.json`
read but deliberately unchanged — see item 9) and `windows-tauri/API.md`, plus this append.
`windows-tauri/ui/` read-only (grep only). No uploads/push. Every item verified in current
code before editing; bash env replicated in PowerShell (the `bash.exe` stub is broken).

Fixed:

1. CSP (`tauri.conf.json`): `csp: null` → strict policy (`default-src 'self'`; `script-src
   'self'`; `style-src 'self' 'unsafe-inline'`; `img-src 'self' data:` + `i.ytimg.com`,
   `*.googleusercontent.com`, `*.scdn.co`, `*.saavncdn.com`; `media-src 'self' blob:`;
   `connect-src 'self' ipc: http://ipc.localhost`; `object-src/base-uri/frame-ancestors 'none'`).
   Image hosts verified: UI has no literal hosts (thumbnails are runtime `<img src>` from
   backend `Track.thumbnailUrl`: ytimg/googleusercontent from Innertube, `i.scdn.co` covers
   from Spotify, Saavn CDN images). **Not verified without running the app** — known risk:
   the UI's inline `onerror="this.remove()"` (main.ts) will be blocked by `script-src 'self'`
   (cosmetic only; broken covers just show a broken-image glyph), and Vite dev/HMR under the
   same CSP was not tested.
2. `local:` path confinement: `LibraryStore` now keeps canonicalized approved roots
   (`approve_local_roots`/`local_path_approved` in `library.rs`), seeded at startup from the
   saved `localFolders` setting (`lib.rs`), on `update_settings` (`commands.rs`), and by
   `library_scan_local`. Rejected in `resolver::resolve_now` (the single funnel for the
   `resolve_stream` command and player playback) after the existing file-exists check, and
   explicitly in the `download_start` command (approved local tracks keep the old no-op).
   Unused `local_scan_folder` command deleted from `commands.rs`, the `generate_handler!`
   list in `lib.rs`, and `API.md` (UI grep: only `library_scan_local` is used). Command
   parity: 64 handler == 64 API.md (scripted diff, both directions empty).
3. `frontendDist` `"../ui"` → `"../ui/dist"`, `beforeBuildCommand` → `npm --prefix ../ui run
   build` (ui `package.json` build script verified: `tsc --noEmit && vite build`;
   `ui/dist` exists, and `cargo check --lib` passes, so Tauri's context generation accepts
   the new config).
4. YouTube id validation (`innertube.rs`): `youtube_video_id` now requires
   `^[A-Za-z0-9_-]{11}$` on all three extraction paths (watch `v=` after percent-decoding,
   `youtu.be`, `/shorts/`). Tests extended incl. `watch?v=x%26list=1` → None.
5. Download names (`library.rs`, `downloads.rs`): new `is_plain_file_name` (single Normal
   component, no separators/`..`/absolute/`:`) enforced in `download_path`, `done_ids`,
   `set_download` (now errors), `clear_downloads` (poisoned names dropped from the index but
   never returned for removal), and again at the `delete_all` removal loop. Tests cover
   `../evil.mp3`-style names and a poisoned stored index entry.
8. Log sanitization (`log.rs`): `write()` now strips the `?query` part of every http(s) URL
   in the message (`strip_url_queries`, tested), so reqwest errors embedding signed stream
   URLs no longer leak tokens into `k4audio.log`/ring/`app_log_tail`. Errors returned to the
   UI unchanged (this item was logged strings only).
9. Capabilities: **kept `core:default`, deliberately.** UI grep shows only
   `@tauri-apps/api/core` `invoke` + `@tauri-apps/api/event` `listen` (dynamic imports, no
   window ops), but a narrower permission set cannot be proven sufficient without running
   the app (custom-command invoke + event listen under Tauri v2 ACL), so per instructions it
   stays. No commands dropped here: `app_log_tail` and `download_file_path` are both listed
   in `API.md`, so both stay registered.
10. Folder scan (`library.rs`): `scan_folder` now uses `symlink_metadata` per entry and
    skips symlink/reparse-point entries (Windows: `is_symlink()` or
    `FILE_ATTRIBUTE_REPARSE_POINT`) instead of following `path.is_dir()`. Test creates a
    file + dir symlink (skips vacuously if the OS refuses symlink creation).

Skipped per instructions: items 6 and 7 — recorded here as follow-ups, not evaluated.

Verification actually run (PowerShell with `.tools/env.sh` values replicated — PATH,
RUSTUP_HOME, CARGO_HOME pointed at `.tools/`):

- Baseline before edits: `cargo test --lib` → 51 passed.
- `cargo test --lib` → `test result: ok. 55 passed; 0 failed` (51 + 4 new:
  `plain_download_names_only`, `local_approval_requires_canonical_path_under_an_approved_root`,
  `folder_scan_skips_symlinks`, `url_queries_are_stripped_from_log_messages`; the innertube
  link test was extended in place).
- `cargo clippy --lib --tests -- -D warnings` → clean, exit 0. No `#[allow]` added (grep: none in `src/`).
- `cargo check --lib` → clean, exit 0 (also re-validates the edited `tauri.conf.json`).
- Command parity scripted check: handler 64 == API.md 64, no diff either direction;
  `local_scan_folder` grep: 0 hits in `src-tauri/src` and `API.md`.

Not run: the real Tauri app (WebView2) — CSP and capability behaviour (item 9) are therefore
**unverified at runtime**; first app run should confirm thumbnails load from all four image
hosts, invoke/listen work, and the inline `onerror` note in item 1. No version bump, no push.

## 2026-12-14 — Shared Rust core started (`rust-core/`, crate `k4-core`)

- Scope honoured: created only `rust-core/` (plus this appended worklog entry).
  `windows-tauri/`, `app/`, `windows/` were read and copied from, never edited;
  `src-tauri` logic was copied, not moved. No global installs, no uploads.
- New crate `k4-core` (own workspace at `rust-core/Cargo.toml`, project-local
  toolchain via `.tools/env.sh`): pure modules ported from Tauri
  `spotify.rs`/`util.rs`/`cache.rs`/`models.rs`/`resolver.rs`/`innertube.rs`/
  `saavn.rs`, cross-checked against Kotlin `SpotifyApi.kt`, `SpotifySource.kt`,
  `SaavnKeys.kt`, `K4Models.kt`, `PlaylistImport.kt` pickBestMatch,
  `YouTubeMusicSource.playlistIdOf`, windows `BoundedCache.kt`. Modules:
  `url`, `cache`, `clock`, `track` (normalize/rank/merge), `matching`
  (`pick_best_match`), `spotify` (links, both embed parsers, preview trust),
  `youtube` (video-id extraction + new 11-char validation, playlist id,
  player format pick, visitor scrape), `saavn` (keys/identity/trust/ladder,
  DES decrypt, search + getDetails response parsing), `resolver` (pure
  Spotify-race state machine: YouTube 1.5 s head start → JioSaavn → preview
  last, 6.5 s budget, preview never cached/downloaded; cache TTL, block
  window, yt-dlp failure classification). Public API: owned structs,
  `Result<_, CoreError>`/`Option`, no lifetimes, no `unwrap()` in non-test code.
- FFI chosen over UniFFI: optional `ffi` feature with plain `extern "C"` +
  JSON strings, zero added dependencies (default build unchanged otherwise).
  UniFFI is absent from the project-local cargo cache and the surface is
  ~10 scalar/JSON functions; rationale, Kotlin call-site sketch and exact
  `cargo ndk` steps for `aarch64-linux-android` are in `rust-core/DESIGN.md`.
  Android build: **NOT VERIFIED** (no SDK/NDK on this machine; only
  `x86_64-pc-windows-gnu` target installed).
- Divergences fixed/documented in DESIGN.md: Kotlin's 443-port preview rule
  restored (Tauri dropped it); YouTube 11-char validation added (neither
  original had it); clock overflow now checked→0 instead of wrapping;
  `parse_url` rejects empty scheme/host and keeps IPv6 colons.
- Files changed: `rust-core/Cargo.toml`, `rust-core/Cargo.lock`,
  `rust-core/.gitignore`, `rust-core/DESIGN.md`, `rust-core/src/{lib,url,cache,clock,track,matching,spotify,youtube,saavn,resolver,ffi}.rs`
  (new), and this append-only WORKLOG entry.
- Verification actually run (Git Bash, `source .tools/env.sh`, in `rust-core/`):
  `cargo test` → `89 passed; 0 failed`;
  `cargo test --features ffi` → `94 passed; 0 failed`;
  `cargo clippy --all-targets -- -D warnings` → clean (also with `--features ffi`);
  `cargo check` → clean (also with `--features ffi`). Grep of `rust-core/src/`:
  no `.unwrap()`, no `#[allow]`, no `panic!`. Test failures seen en route
  (clock overflow test value, FFI JSON key order, unsafe-free lint) were fixed
  in the port/tests, not suppressed.
- Deliberately left (needs network/OS, stays with callers): all HTTP fetches
  and Saavn variant probing, yt-dlp subprocess, mpv/SMTC/media-keys, settings/
  library persistence, Innertube renderer parsing (needs the `Track` fields
  this core trimmed — `album_id`/`artist_ids(n)`), clock reads. Next: src-tauri
  swaps call sites to `k4-core` module by module; Android runs the NOT VERIFIED
  `cargo ndk` build on an NDK machine and wires the Kotlin sketch behind the
  existing unit tests. No version bump, no push.

## 2026-12-14 — windows-tauri/spotify-poc: librespot feasibility POC (own Cargo project)

Scope: created only `windows-tauri/spotify-poc/` (own Cargo project, not
inside `src-tauri`); no edits to `src-tauri/` or `ui/`; this append-only
WORKLOG entry is the only other file touched. No global installs, no
uploads, no version bump.

Audio-key finding (researched, not assumed): Spotify has phased out
eSDK v1 key delivery for newer accounts — current librespot README
warns accounts created after an apparent cutoff get `audio key error 0 1`
on *all* versions with no workaround; issue #1649's pinned update quotes
Spotify: only accounts that played on an eSDK v1 device within the last
year can continue, new accounts cannot be enabled; issue #1735 shows an
older Premium account working while a 2026-06-28 Premium account fails on
the same machine/binary; PR #1869 (open) only fail-fasts refused tracks
and explicitly does not fix #1649. Full citations in
`spotify-poc/AUDIO-KEY-STATUS.md`. Premium alone is therefore not
sufficient; eligibility is per-account and unknown for the user until
they run RUN.md.

Built: `spotify-poc/Cargo.toml` (librespot-core/-oauth/-playback/
-metadata 0.8.0 latest released, `default-features=false` +
`rustls-tls-webpki-roots` — no rodio/cpal, no native-tls, builds on
windows-gnu), `src/lib.rs` (`login_oauth()` PKCE with token cached in
`%APPDATA%\K4 Audio\spotify-poc\tokens.json`, tokens never logged and
`Debug`-redacted; `play_track`/`pause`/`resume`/`seek`/`stop`/`position()`;
`PocEvent` stream Started/Playing/Paused/Position/Seeked/Ended/
Unavailable/Stopped mapped from `PlayerEvent`; PCM `Sink` → std channel;
`resolve_metadata()` via librespot-metadata; `search()` via Web API),
`src/main.rs` interactive/one-shot demo (PCM counted + discarded, nothing
saved), `RUN.md`, `FEATURES.md` (spotify-player/ncspot survey mapped onto
`windows-tauri/API.md` commands + integration plan),
`AUDIO-KEY-STATUS.md`, `Cargo.lock`. Authenticated streaming only — no
DRM bypass, no ripping/saving; Spotify previews/downloads untouched.

Verification actually run (project-local toolchain via `.tools/env.sh`
equivalents, in PowerShell because this shell is PowerShell):
`cargo check --locked` PASS; `cargo clippy --locked --all-targets -- -D warnings`
PASS; `cargo test --locked` PASS 5/5 (id/URI/URL parsing incl. host check,
token cache roundtrip + redacted Debug, event mapping + position state,
search JSON parsing); `cargo build --locked` PASS (bin links on
windows-gnu). One real bug was caught by the tests (any-host `/track/` URLs
accepted) and fixed before the passing run.

Not run / NOT VERIFIED: binary never executed against Spotify (needs the
user's interactive browser OAuth + account); login, playback, search and
metadata at runtime are all unverified; `cargo fmt` not run (rustfmt
component not installed in the project toolchain; not installed to
respect the no-global-install scope). Upstream drift note: `Cargo.lock`
pins `vergen 9.0.6` because vergen 9.1.x + vergen-gitcl 1.0.8 breaks
librespot-core 0.8.0's build script; keep `--locked`.

Deferred (deliberate): Spotify Connect/Spirc, playlists/liked-songs sync,
lyrics command, two-token Web API split, queue ownership, and the
rodio-vs-PCM-to-libmpv sink decision — all gated on the user's RUN.md
one-track result (see FEATURES.md integration plan). If the account is
audio-key-refused, none of it should be built and API.md's current
Spotify handling stays.

## 2026-12-14 — final bug sweep: service/, k4/, playlistimport/, Database.kt, tests

Scope honoured: edits only in `app/src/main/kotlin/com/k4music/android/service/`,
`k4/`, `playlistimport/`, `Database.kt`, and `app/src/test/` (plus this
append). No UI/res/build/windows/rust-core edits, no uploads, no version
bump (Room stays v30; no schema change). Files read end to end for the
sweep: PlayerService, PrecacheService, PlayerMediaBrowserService,
ServiceNotifications, SpotifyBridge, JioSaavnApi, SpotifyApi,
playlistimport/*, Database.kt migrations (checked against the exported
v1–v30 schemas), plus DownloadPins/BitmapProvider/AudioEffects/
SaavnKeys/JioSaavnBridge/K4Models/K4Recommend/PhoneTransfer skimmed for
the listed bug classes.

Bugs fixed (smallest correct change each):
- `Database.kt` migrations: From22To23 `Song_new` was missing the
  `loudnessBoost` column the v23 schema carries (1215) — upgrades through
  it fail schema validation; From23To24 added that column
  unconditionally (1232–1244) — now PRAGMA-checked, added only when
  missing (it coexists with the auto 23→24, so both precedence outcomes
  are now correct); From14To15 read INTEGER `contentLength` via
  `getFloatOrNull` (precision loss >16 MiB) — now `getLong`/`putNull`
  (1135–1136); From8To9 interpolated cursor strings into UPDATE SQL —
  now bound-parameter `db.update` like the neighbouring query (1015,
  1063).
- `ServiceNotifications.kt`: `randomNotificationId` could return
  `Int.MIN_VALUE` (`absoluteValue` overflow) — regenerated (109);
  foreground start used the 2-arg overload with no type — now passes
  `FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK` on API 29+ via the existing
  `isAtLeastAndroid10` guard (91), matching the manifest declaration.
- `PlayerService.kt`: `isNotificationStarted` was set before the
  foreground attempt, so one Android-12 background refusal disabled all
  retries — set only on success (1252–1256); `onSkipToQueueItem`
  narrowed Long→Int unchecked inside `runCatching` — range-checked
  first (1636–1639); cancellation swallowed by `runCatching` around
  suspending work in `maybeCacheNextSong` (604), `maybeNormalizeVolume`
  (1007–1010, now also logs) and SponsorBlock's `mapCatching` (1088–1091)
  — CancellationException rethrown; `Binder.startRadio` left
  `isLoadingRadio` stuck true on any failure/cancellation — try/finally
  (1539–1555); `maybeSavePlayerQueue` caught exceptions inside the
  transaction, committing `clearQueue()` without the insert — now logs
  and rethrows so the transaction rolls back (876–893; note the rethrow
  surfaces on Room's transaction executor thread, preserving the queue
  at the cost of that thread's uncaught-handler behaviour — deliberately
  chosen over silent queue loss).
- Shared/window-compiled files: `parseClockToMs` overflowed/wrapped on
  absurd external clock text — checked `Math.addExact/multiplyExact`,
  negative parts rejected, overflow → 0 (K4Models.kt:136); Saavn search
  `durSec * 1000L` could wrap/negative — clamped (JioSaavnApi.kt:140);
  negative Spotify durations from external JSON clamped in SpotifyApi
  (145) and SpotifySource (198); `SpotifySource.searchCatalogues` used
  `check(mediaId == key)`, discarding all YouTube candidates on one
  mismatch — now skips just that item (227); `YouTubeMusicSource`
  materialised one FailedTrack per "hidden" video from the header count
  — capped at 10,000 synthetic rows (67, 138).
- Deferred on purpose: `createCache()` still runs synchronously on the
  service main thread (PlayerService.kt:353, PrecacheService.kt:148).
  No safe readiness gate exists short of async cache initialisation
  behind every cache consumer (`DownloadManager` needs the cache
  synchronously in `getDownloadManager()`), so per instructions it is
  documented here rather than changed blind.

Tests (`app/src/test/` only): renamed `SaavnStreamCacheTest` →
`KnownStreamsCacheTest` (file+class) to match the `knownStreams` field
it exercises; added `clockParsingRejectsNegativeAndOverflowingValues`
(K4OnlineSearchTest), `embedClampsNegativeDurationsFromExternalJson`
(SpotifyApiTest), `spotifyEmbedClampsNegativeDurations` and
`youtubeBogusHugeTotalCannotSynthesizeUnboundedFailedRows`
(PlaylistImportTest); also fixed a pre-existing unbalanced-JSON literal
in `spotifyEmbedUsesTitleFallbackAndSkipsRowsWithoutTitles` (missing one
closing brace — that test could never have passed).

Verification actually run: Windows desktop build (shares SpotifyApi /
PlaylistImport / SpotifySource / YouTubeMusicSource / K4Models /
JioSaavnApi via shims) —
`$env:GRADLE_USER_HOME="$PWD/.tools/gradle-home"; .\gradlew.bat -p windows test --no-daemon --console=plain`
→ BUILD SUCCESSFUL, 79 tests, 0 failures, 0 errors, 5 skipped (matches
the stated baseline; this compiles the shared sources for real).
Python simulations cross-checked `parseClockToMs` expectations and the
test JSON literals' validity. NOT run: the Android build and
`app/src/test` unit tests — no Android SDK on this machine, and
not-compiled ≠ pass. Android-only edits (Database.kt migrations,
PlayerService, ServiceNotifications) were grep-verified against
existing in-repo API patterns (`db.update` named-arg form already used
in the same migration, `cursor.isNull` in utils/Cursor.kt,
`isAtLeastAndroid10` = API 29 guard) and re-read after editing, but
remain compile/runtime-unverified until an SDK build; Room migration
behaviour in particular needs an instrumented-device run. No push.

## 2026-12-14 — final bug sweep: rust-core (k4-core) + windows-tauri/spotify-poc

Scope honoured: edits only in `rust-core/`, `windows-tauri/spotify-poc/`,
plus this append. No uploads, no version bump, no DRM/ripping/audio-saving
added anywhere. Toolchain: project-local `.tools` env equivalents set in
PowerShell (`PATH`/`RUSTUP_HOME`/`CARGO_HOME` per `.tools/env.sh`); this
shell is PowerShell, not Git Bash. Baseline before edits: rust-core
89 tests pass. Each bug below was reproduced first (temporary repro test,
removed after folding into module tests) except where noted as static.

rust-core bugs fixed:
- `url.rs` `parse_url` trust bypasses: unclosed-bracket hosts
  (`https://[p.scdn.co/x`), invalid/overflowing ports
  (`https://p.scdn.co:notaport/x`, `:99999`) and empty-label hosts
  (`https://.scdn.co/x`) parsed as trusted hosts with default port —
  now the whole URL rejects (`None`), plus strict scheme (must start
  ALPHA), junk-after-`]`/bare-colon/`%`/control-byte rejection.
  `parse_port` helper; one existing test expectation changed accordingly
  (bad port was "tolerated").
- `matching.rs` panic: `split_artist_pieces` sliced the original artist
  string with indices from its lowercased copy — `to_lowercase` changes
  byte lengths (`İ` U+0130), panicking at the old line 209 for artist
  `"İ,"`. Now slices the lowercased string (pieces are normalized anyway).
- `matching.rs` quadratic DoS: `core_title` rescanned from start per
  edition-paren cut with a fresh char Vec (101 KB hostile title, 3000
  tails: 19.3 s debug). Single outermost-first pass now; one documented
  divergence (opener made edition-only by an inner cut is not re-checked).
- `saavn.rs`: search `duration` overflow panicked at `dur_sec * 1000`
  (old line 301) on hostile JSON near i64::MAX — now `checked_mul`.
  `decrypt_saavn` caps base64 input at 16 KiB before decoding (bad
  lengths/padding already returned `Err`). `is_trusted_stream` now also
  rejects userinfo and non-default/invalid ports (mirrors
  `stream_identity`/`is_scdn_url`).
- `youtube.rs`: `watch#frag?v=…` extracted the id from the fragment —
  query now ends at `#` (fragment after a real query still fine).
- `resolver.rs`: preview deadline addition overflow-panicked for
  caller-built extreme policies — now `saturating_add`.
- `ffi.rs`: no panic containment existed — every `k4_*` entry point
  (incl. `k4_free_string`) now runs through a `catch_unwind` guard
  returning null/0/-1, with ownership/threading/borrowed-input contract
  documented. Caveat documented in-module: release profile is
  `panic = "abort"`, where `catch_unwind` cannot catch; validation is
  the defence there. (Static finding; the parsers' panic-freedom is
  what the new tests prove.)

Tests added (no new deps): url bracket/port/host tables + percent-decode
mutations; matching unicode-artist + hostile `core_title` (repeat tails,
unclosed openers, truncation sweep); saavn DES lengths 0..17/padding
flips/16 KiB cap + hostile durations + deep JSON; spotify hostile
truncation sweeps (link + embed), 200 KB filler, deep JSON; youtube
hostile-link table + truncation sweeps + visitor/JSON mutations;
clock overflow/extremes; resolver extreme-policy; ffi null/non-UTF-8/
huge inputs, extreme scalars, deep candidates JSON, `İ` artist,
`k4_free_string` ownership pairing.

spotify-poc bugs fixed:
- PCM sink was an unbounded `mpsc` channel (slow consumer = unbounded
  memory): now `SyncSender` + `try_send` drop-on-full/disconnected
  (`PocConfig::pcm_sender` type changed Sender→SyncSender; demo binary
  uses `sync_channel(64)`). No conversion work when there is no sink.
- Six `.expect("… mutex poisoned")` sites replaced with poison-recovering
  lock (a panicked holder no longer wedges the client forever).
- OAuth: interactive login await bounded to 300 s and token refresh to
  30 s (upstream listener/reqwest-blocking have no timeouts). Re-read
  librespot-oauth 0.8.0 source: binds the `127.0.0.1` from our hard-coded
  redirect URI, first-connection-only, PKCE verifier is exchanged — but
  upstream discards its `state` CSRF token unverified; cannot be fixed
  without reimplementing the exchange, documented in lib.rs/RUN.md.
  Timeout caveat documented: blocking thread may keep the port bound
  until a callback arrives or the process exits.
- Token file loaded twice during login (usable-check, then refresh
  token) — now a single load. Unix `0600` now set before writing the
  secret; Windows ACL limitation (inherit per-user APPDATA ACL, std has
  no ACL API — never use a shared `K4_SPOTIFY_POC_DIR`) documented in
  lib.rs, `PocConfig`, and RUN.md. Tokens still never logged; `Debug`
  redaction test still passes.
- `parse_track_uri`: >1024-byte input rejected with an 80-char-truncated
  error echo (was echoed whole), userinfo URLs (`evil@open.spotify.com`)
  rejected, host matched case-insensitively.
- Event channel already bounded (broadcast 256, Lagged surfaced) — left
  as is; shutdown remains `stop()` + drop, unchanged.
- Docs: RUN.md gained token-permissions/OAuth-loopback/PCM-backpressure
  sections; AUDIO-KEY-STATUS.md re-checked online 2026-12-14 via GitHub
  API — #1649 still open (updated 2026-11-19, pinned Spotify response
  unchanged), #1735 still closed-as-duplicate (2026-08-04); header date
  noted, substance unchanged.

Verification actually run (all exit 0): rust-core `cargo test` 97 passed;
`cargo test --features ffi` 104 passed; `cargo clippy --all-targets
-D warnings` clean both feature sets (no `#[allow]` added; prod code has
no `unwrap`/`expect` — grep-verified, remaining hits are tests);
spotify-poc `cargo check --locked`, `cargo clippy --locked --all-targets
-D warnings`, `cargo test --locked` 7 passed. NOT verified: poc runtime
against Spotify (needs the user's browser OAuth + account, unchanged);
OAuth timeout/state behaviour at runtime (upstream code read, not
exercised); `cargo fmt` not run (rustfmt component absent from the
project toolchain, same as prior entries); Android/NDK build of the FFI
cdylib (no SDK here). No push.

## 2026-12-14 — Tauri UI final bug sweep under strict CSP (windows-tauri/ui/ only)

Scope: edits only in `windows-tauri/ui/` (+ this append). No other tree touched, no
uploads, no new deps, no version bump. `src/main.ts` + `src/api.ts` read end to end.

CSP (script-src 'self'):
- Removed the only inline handler (`onerror` on cover `<img>`, main.ts coverHTML now
  :173) and replaced it with one delegated capture-phase `error` listener (main.ts:1211;
  `error` does not bubble, so capture is required) that removes broken cover images.
  Grep for `on[a-z]+=`, `eval(`, inline `<script` in ui/src: clean. Built dist: no
  `onerror=`/`onclick=`. Smoke now asserts zero inline handler attributes / inline
  scripts in the live DOM and that a broken cover img is removed.

Bugs fixed (main.ts unless noted):
- Rust string rejections: `api.ts invoke()` now normalizes every rejection to an
  `Error` once (api.ts:118-ish), and a new `errMsg()` helper replaces all
  `(e as Error).message` casts — toasts no longer show "undefined" for string rejects.
- Stale liked/downloaded: BackendTrack carries neither flag, so player-state events
  silently un-liked tracks. `normalizeTrack` now preserves the registry's previous
  values unless the payload actually carries the flag (api.ts:235,246).
- Races: render sequence guard so a slow render cannot overwrite a newer one
  (main.ts:856,883); search sequence guard for out-of-order results (main.ts:470);
  player snapshot in `subscribePlayer` no longer clobbers a newer event (api.ts
  generation counter) and unsubscribe-before-listen no longer leaks Tauri listeners
  (subscribePlayer/onOpenLink/onLibraryChanged/onDownloadEvent); `ensureExtras`
  shares one flight and retries after failure (api.ts:316).
- Listeners/scroll/focus: search virtual-list mounts now clear prior cleanups
  (`clearVirtual`); render preserves screen + virtual-list scroll (library://changed
  re-renders no longer dump the user at the top) and a focused virtual row that
  scrolls out of the window parks focus on the list (`tabindex="-1"`) instead of
  dropping it to `<body>`.
- Failed fetches no longer pin empty caches for the session (home/library/playlists
  `??=` now cache `null` on failure and retry next visit); removed the dead
  self-render loop in render(). Search failure now shows an error state + Retry
  (main.ts:433,1112) instead of "Searching…" forever, with a toast.
- Empty states: empty Library Songs tab now shows a real empty state (main.ts:529)
  instead of a blank virtual list; empty Playlists grid likewise.
- NaN/negative durations: `saneDur`/`fmt`/`fmtLong`/`rangeFill` sanitized; API-side
  `parseDurationText` rejects negative parts, position/duration sanitized in
  `normalizeBackendPlayer` (api.ts:302).
- Keyboard: shortcuts now ignored while a modal dialog is open; toggle keys
  (M/S/R/L/Q/F) ignore key-repeat; `?`/dialog buttons go through `openDlg` which
  no-ops when already open (`showModal()` throws otherwise, main.ts:98).
- Paste double-fire: the paste handler no longer also resolves the link — the
  following `input` event drives the search (previously `open_link` could fire twice).
- Double-submit: in-flight guards for like (click + `L` key share one key), download,
  play-track, queue move/remove (main.ts `once`/`doneOnce`); queue buttons unified to
  `queue-move` with direction.
- Unhandled rejections: `playTrackById` wraps queue fetch + play; global
  `unhandledrejection` toast (main.ts:1215); `init()` catch toasts. Removed the
  duplicate reset-settings write in reset-confirm.
- Stale screens: Queue/Now-Playing auto-refresh when the queue signature (track,
  index, order) changes; `library://changed` also refreshes the Playlist route.
  `selectRow` keeps non-preset values (EQ "Custom", unknown device) visible instead
  of silently showing the first option. Duplicate folder add is rejected with a toast.

Deferred items wired:
- Downloads UI: row download button now shows live progress % (in place, no DOM
  churn), a downloaded check on `download://done`, and a retry button + toast on
  `download://failed`/start rejection (main.ts:177 dlCellHTML, :190 paintDownloadCell,
  init subscriptions :1386-1397). API adds `getDownloadsState()` (seeded at startup:
  transfers + failures) and `onDownloadProgress()` for `download://progress`
  (api.ts:787,798); the mock backend simulates progress→done so the flow is testable
  in a browser (api.ts:943). Audit confirms all three download events are in API.md.
- Stream-cache stats: Settings → Library shows real `stream_cache_stats`
  (bytes/files/max) loaded at init and refreshed after Clear cache (main.ts:788,1160,1366)
  instead of the stale settings mirror. Mock clear-cache now actually zeroes its stats.
- Contrast: custom-accent ink is now picked by real best contrast ratio instead of a
  fixed luminance threshold (main.ts:156) — mid-luminance accents where neither ink
  reaches 4.5 get the better of the two (audit shows all 8 presets already ≥4.5
  best-ink; arbitrary custom colours in the impossible band remain a user choice).
  Glass panels raised from 82%/68% to 88%/76% panel opacity (style.css) so text
  contrast stays near the audited token when ambient blobs composite underneath;
  exact composited contrast still depends on the blob behind a given panel.

Verification actually run (real output):
- `npm run build` → PASS (tsc --noEmit + vite build; JS 89.42 kB / 29.23 kB gzip).
- `node scripts/audit.mjs` → ALL PASS (commands rs=64 api.md=64 ui-used=31; 7 events
  incl. download://progress; 13 schemes AA ok; preset accents 6.49–15.17 best-ink).
- `node scripts/smoke.mjs` (preview :1420, Edge) → 30/30 PASS incl. new checks:
  no inline handlers/scripts, broken cover img removed by delegated listener,
  download progress cell → Downloaded check; 0 console/page errors.
- Screenshots refreshed via `node scripts/shots.mjs` (dark home/library/settings-library
  added; settings-library shot shows "412 MB on disk · 0 files (max 1.05 GB)" mock stats).
  One shots.mjs bug found+fixed (light reload landed on Settings route).
- NOT verified: the real Tauri app (Rust/WebView2) — `download://*` payload behaviour,
  `prompt()` for new playlist under WebView2, CSP enforcement itself, and media-key /
  tray paths all need a real Tauri run. Mock-backend behaviour ≠ backend behaviour.

## 2026-12-14 — Android UI final bug sweep (ui/ + res/ only, no SDK compile)

Scope: edits only in `app/src/main/kotlin/com/k4music/android/ui/` and
`app/src/main/res/` (+ this append). No uploads, no version bump. Reviewed as a
compiler every Kotlin file changed in recent project work (mtimes + entries
above): `settings/DatabaseSettings.kt` (22:33), `settings/SettingsDashboard.kt`
(22:49), the 01:35–01:41 pass (`PlayerActionButton`, `BottomBar`, `Queue`,
`SearchResultScreen`, `LocalSongSearch`, `PlaylistSongList`, `OnlineSearch`,
`Controls`, `Player`) and the newest `BuiltInPlaylistSongs.kt` +
`k4_v3.xml` listening-time edit, plus their direct callees (`Dialog.kt`,
`ItemsPage.kt`, `GlassPanel.kt`, `TimerJob.kt`, `NetworkResult.kt`,
`PlayerState.kt`, `BottomSheet.kt`, `SettingsScreen.kt` groups).

Confirmed compile-breakers found: none in the files under review (all 198
R.string/R.plurals/R.drawable references in the 12 files resolve to
`res/values/` + drawables; no duplicate imports; brace/paren/bracket balance
0 in all 12; no duplicate resource names in any `values*` config; every
`values*/*.xml` parses). One typo (`Innertory…`) was introduced and caught
by re-reading during this sweep and fixed before finishing — evidence the
re-read pass matters. Runtime/i18n bugs fixed (smallest change each):

- `Controls.kt` sleep-timer "until song ends" overflowed when
  `duration == C.TIME_UNSET` (`Long.MIN_VALUE - contentPosition` wraps
  positive → timer fires instantly, pausing playback): guarded
  `durationMs > 0` (:238-240). Identical overflow in
  `themed/MediaItemMenu.kt` `stopAfterSong` fixed the same way (:599-602).
- `Controls.kt` sleep chip stale state: it collected
  `binder.sleepTimerMillisLeft`, a computed getter (not snapshot state) —
  a timer started from the song menu while the player was open never
  relaunched the effect, so the chip kept showing idle. Now polls the
  flow's `value` every 1 s while composed (:222-227; locale of the timer
  job's own 1 s cadence); unused `collectLatest` import removed.
- `Controls.kt` A-B loop: removed the file's only three `a!!`/`b!!`
  force-unwraps — label and tap handler now capture `val startMs/endMs`
  locals with plain if/else smart casts (:188-192, :201-204). Verified
  non-leaking as-is: `BottomSheet` disposes expanded content at the
  collapsed bound (`BottomSheet.kt:94`), which cancels the 50 ms poll;
  loop state is `remember(songId)` so it also resets per song.
- `Queue.kt:200` + `Player.kt` (`PlayerMenu.onStartRadio`): Spotify keys
  were fed to YouTube recommendations/radio (`Innertube.nextPage` /
  `setupRadio` with `spotify:<id>`), guaranteeing a permanent
  "music unavailable — retry" loop in the queue. Both now skip via the
  existing `isSpotifyKey` (same guard `SearchResultScreen` already had);
  queue suggestions return empty success for `spotify:` like `local:`/
  `saavn:`.
- `SearchResultScreen.kt` (tabs 1–4): for a pasted Spotify link the
  Albums/Artists/Videos/Playlists tabs ran YouTube searches on the raw
  URL text. Each provider now returns an empty page for Spotify links
  (explicit `ItemsPage<…Item>(null, null)`), so those tabs show the
  existing "no results" empty state; Songs tab unchanged (empty fetch
  still → `Result.failure`, which `networkResult` passes through to
  `ItemsPage`'s retry state — verified in `NetworkResult.kt`).
- `Player.kt` speed presets: six chips in one `Row` need ~340 dp but the
  dialog offers ~272 dp on a 360 dp phone (dialog padding 20 + row
  padding 24), clipping the outer presets — now two centred rows of
  three via `chunked(3)` (:394-409). Writes the same
  `PlayerPreferences.speed`; slider state is `remember(speed)`-keyed so
  presets still move the slider (`Dialog.kt` `SliderDialogBody`).
- `BuiltInPlaylistSongs.kt`: the two count flows now use
  `collectAsStateWithLifecycle(initialValue = …, context = Dispatchers.IO)`
  (:142-146, same pattern as `Thumbnail.kt`'s waiting flow) instead of
  collecting while backgrounded; `offlineBytes` is now
  `remember(builtInPlaylist)` (:88) so it can't show a previous
  playlist's size; `formatListeningTime` is `@Composable` and formats
  via new `listening_time_minutes` / `listening_time_hours_minutes`
  resources instead of literal `h`/`min` text in code (:319-326) —
  arithmetic unchanged (negative→0 min, <1 h drops the hour part).
- `DatabaseSettings.kt`: the phone-transfer texts added at 22:33 were
  hardcoded English (9 strings: entry title/description, code dialog
  title + hint + Send/Cancel, confirm title/message). Moved to
  `k4_v3.xml` (`transfer_enter_code_*`, `transfer_code_*`,
  `transfer_send_button`, `transfer_confirm_*`); Cancel reuses the
  existing `R.string.cancel`; confirm message is one format string
  (`%1$s:%2$s` hosts/port). Dialog flow itself verified sound:
  typed-code confirm closes the typing dialog and opens the confirm
  dialog in the same frame; invalid codes toast immediately;
  `PhoneTransfer.send` already converts failures to `Result.Failed`
  (rethrows only cancellation).
- `OnlineSearch.kt`: the new blank-search empty state could flash
  before the first Room emission landed (history starts as the
  persisted empty list). Gated on `historyLoaded`, mirroring
  `LocalSongSearch`'s `searched` / BuiltIn's `loaded` (:90, :94-103,
  :222; keyed by query text; set immediately when history is paused).
- `PlaylistSongList.kt:84`: load effect was `LaunchedEffect(Unit)` —
  now keyed `(browseId, params, maxDepth, shouldDedup)` so a reused
  composition with new route params refetches (normal per-route
  navigation is unaffected: effect still runs once and early-returns
  on a complete persisted page).
- RTL: `chevron_forward.xml`, `chevron_back.xml`, `arrow_forward.xml`
  gained `android:autoMirrored="true"` — every usage is
  forward/back-directional (dashboard rows, scaffold back buttons,
  search fill-field arrows), so they now mirror in RTL layouts.
  `padding(start/end)` usages in the reviewed files were already
  RTL-aware; vertical chevrons and media skip icons correctly untouched.

Verified-sound (checked, deliberately not changed): Lazy keys —
BuiltIn uses DB song ids (history query `GROUP BY songId`, favorites/
trending grouped; PK-unique), Queue windows use per-window uids and
suggestions are `distinctBy(mediaId)`, `LocalSongSearch` uses PK ids,
`OnlineSearch` history PK + `distinct()` suggestions, dashboard keys
are distinct string/resource ids. `ItemsPage` keys
(`media/${it.key}`) cannot duplicate or throw for current producers:
`ItemsPage.plus` filters blank keys via `runCatching` and
`distinctBy(key)` on every append, and the shelf parsers
(`FromMusicShelfRendererContent`, responsive-list-item) drop items
whose endpoint/videoId is null; Spotify/Saavn bridge items always set
a `Watch` endpoint. `PlaylistSongList`'s eager header `asMediaItem`
map is safe for the same reason (playlist pages come only from the
filtered responsive parser; the unfiltered panel parser feeds
`NextPage`, whose keyless rows fail inside `networkResult` in Queue
and surface as the retry state, not a crash). Dialog dismissal order
is safe everywhere: `ConfirmationDialog` runs confirm-then-dismiss,
`ValueSelectorDialog`/`TextFieldDialog` dismiss-then-callback but the
callback executes synchronously in the same click before the frame
applies, and callbacks there use captured binder/values, not the
dismissed state. Back handling: `Player` disables its sheet back
handler while a menu is displayed (`menuState.isDisplayed`) and
`BottomSheetMenu` has its own; no leak. A11y: new icon buttons have
`contentDescription` via `PlayerActionButton` label / explicit
descriptions (loading state announces `loading_music`); null
descriptions sit only on decorative icons inside labelled rows;
clickable chips carry their text as the label and get the 48 dp
minimum touch target from `clickable`. The one user-visible literal
remaining in the reviewed set is data, not copy (`@handle`, `v<version>`).

Verification actually run: every edited region re-read after editing;
python checks over the 13 edited Kotlin files — R.string/R.plurals
references all resolve in `res/values/` (599 strings), no duplicate
resource names in any single `values*` config, no duplicate imports,
brace/paren/bracket balance 0, zero `!!` left in the reviewed files,
hardcoded-text grep clean except data literals; all `res/values*/*.xml`
and the three drawables parse as well-formed XML; sleep-timer overflow
replayed arithmetically (old: wraps to +9.22e18 → instant fire; new
guard → no timer). **Not run: any Android compile or device run** —
no Android SDK/`local.properties` on this machine (not-compiled !=
pass). First SDK build should watch, in order: the
`collectAsStateWithLifecycle(initialValue = …, context = …)` overload
in `BuiltInPlaylistSongs`, the new provider-guard `return@ItemsPage`
labels in `SearchResultScreen`, and `formatListeningTime` becoming
`@Composable` (its only call site is already in a composable scope).

Deferred (recorded, not silently dropped):
- Plural grammar in `k4_v3.xml` `added_songs_to_playlist`,
  `import_duplicates`, `import_failed_header`,
  `import_not_provided` ("1 tracks…"): converting them to `<plurals>`
  needs caller edits in `utils/Playlists.kt` and
  `playlistimport/PlaylistImportDialog.kt`, which are outside this
  task's `ui/`+`res/` scope — the new `play_count_plural` in the
  reviewed files is already correct (`one`/`other`).
- `DatabaseSettings` still collects its two count flows with plain
  `collectAsState` (pre-existing lines, Room flows; 5 other call
  sites in `ui/` do the same) — switch together with the rest in a
  dedicated lifecycle pass rather than one file at a time.
- No version bump, no push, no uploads.

## 2026-12-14 — Tauri Rust backend final bug sweep + k4-core migration

Scope honoured: edits only in `windows-tauri/src-tauri/` (incl. `Cargo.toml`)
and `windows-tauri/API.md`, plus this append. `rust-core/` and
`windows-tauri/ui/` read only. No command names/args/JSON payloads changed.
Toolchain: PowerShell with `.tools/env.sh` values replicated (this shell is
PowerShell; `source` exists only in bash). Baseline: 55 tests pass.

Migration to `k4-core` (`k4-core = { path = "../../rust-core" }` added;
`unicode-normalization` direct dep dropped): `util` URL/HTML chores →
`k4_core::url`; `cache.rs` → re-export of `k4_core::cache::BoundedCache`;
`models` clock/normalize/rank/merge/`pick_best_match` → core `clock`/`track`/
`matching` (rank/merge map through index-encoded core tracks so the Tauri
`Track` shape/extra fields survive; a `stable_lower` pre-pass guards the
then-current core artist-splitter offset bug for length-changing lowercases
like `İ`); `saavn` pure fns (identity/trust/preview/base/ladder/DES/keys) →
`k4_core::saavn`, `getDetails` parsing → `parse_song_details_stream`,
variant probing order → `variant_candidates`; `spotify` link/embed/preview
parsing → `k4_core::spotify` (Tauri serde types kept as the wire boundary);
resolver tunables/cache-freshness/block-window/yt-dlp classification →
`k4_core::resolver`. Duplicate bodies deleted; existing tests kept passing
(adapted to call core where a wrapper became dead code). Retained locally,
deliberately: Innertube `Value`-based format picking and renderer parsing
(core's JSON-string API would force serialising responses), the async
Spotify race loop (core models the same decision over snapshots; the
JoinHandle polling race is the Tauri-side machinery), Saavn search JSON
walking (local parse now uses checked duration math).

Bugs fixed (each with a regression test unless noted):
- `player.rs`: unsafe `clone_player` (`Arc::from_raw`) removed — all Player
  methods now take `self: &Arc<Self>`; `play_if_unchanged` TOCTOU (version
  check + queue replace in one critical section); `continue_after_queue`
  mutated index before its generation check; blocking mpv AB-clear under
  the inner lock moved out; `toggle`/buffering-event handle-lock nesting
  removed; NaN/inf position/duration/seek/sleep-timer poisoning guarded
  (saturating deadline); `clear_queue` now flushes listening and resets
  AB/retry/seek state + mpv props; `close` aborts seek/media handles;
  closed guards on toggle/seek/next/previous/set_paused; media-key release
  re-checks `playing` at fire time; shuffle seed nonzero + per-call counter.
- `mpv.rs`: `ensure_started` race — concurrent first callers lost the
  start-handle take and failed spuriously with "mpv not started" (now
  serialised on `start_lock`, regression-tested with a fake slow start
  thread); FFI calls vs `terminate_destroy` serialised with an ops RwLock
  (closed checked inside the lock); event loop exits on the close() wakeup
  instead of re-blocking in `wait_event` (join-before-terminate could hang)
  and never busy-spins on null events; `loadfile` result codes propagated
  (NUL URL / rejected load used to return Ok and hang buffering); event
  thread spawn failure now terminates the initialised ctx; spawn-failure
  recorded as the mpv failure; `_lib` drops last.
- `smtc.rs`: `parse_guid` data4 offset 20 read past the 32-char hex and
  panicked on every real GUID (SMTC attach could never succeed) — offset
  16, plus ASCII-hex validation before slicing; timeline ticks guard
  non-finite input. `mediakeys.rs`: kernel32 handle kept in the struct
  (dropping last) instead of `mem::forget`.
- `downloads.rs`: spawn-then-register race (fast-finishing task stranded a
  phantom job+transfer and blocked retries; two tasks could slip past the
  contains-check) — register under the jobs lock before the spawn;
  `cancel` now notifies (`notify_one` permit) and drops the transfer
  (aborted tasks never run cleanup, so `delete_all`/`close` waited 15 s
  per job sequentially — now one overall deadline); failed records capped
  at 512; publish rename retries after removing a stale target.
- `stream_cache.rs`: per-song cap enforced while writing (chunked replies
  without Content-Length wrote unboundedly before any length check).
- `library.rs`/`settings.rs`: corrupt files (bad JSON, invalid UTF-8,
  non-object settings) are now *moved* to `<name>.json.bad` via
  `paths::preserve_corrupt` instead of copied (a failed copy left the next
  save free to destroy the only copy); library load de-duplicates songs/
  memberships and drops orphans; `history(0)` returned one row; playlist
  id `max+1` overflowed at i64::MAX; settings `null` reset only
  `repeatMode` despite the documented contract (now every known key);
  `audioDevice` accepts only non-empty ≤512-char control-free values.
- `paths.rs`: `atomic_write` used one fixed `.tmp` name — concurrent
  writers (queue saver loop vs position saves vs flush) clobbered each
  other's temp file; now unique per-call tmp names, and the copy fallback
  drops its tmp on error too.
- `resolver.rs`: `forced`/`stand_ins` unbounded HashSets → BoundedCache(512);
  yt-dlp stdout/stderr pipes are drained past the retention cap (`take()`
  closed the pipe and left yt-dlp blocked until its 30 s timeout);
  non-11-char ids rejected before yt-dlp argv.
- `innertube.rs`: whole-song guard rejects invalid ids before any network;
  search renderer drops tracks whose videoId is not exactly 11 chars;
  `lengthSeconds * 1000` checked; catalogue/player/visitor/embed HTTP
  bodies capped at 16 MiB (`util::body_bytes_capped`, also used by
  `saavn.rs`/`spotify.rs`) instead of unbounded `text()`/`json()`.
- `commands.rs`: `open_link` YouTube branch reported `handled:true` even
  when the queue changed mid-fetch (now the real `played` result, like
  Spotify); `startSeconds` sanitised; local-scan approval limited to the
  scanned 128 folders; playlist create/add enforce the 10 000-track cap.
- `log.rs`: `eprintln!` (panics on unwritable stderr in a GUI subsystem)
  replaced with an ignored `writeln!` to stderr.

Verification actually run (in `windows-tauri/src-tauri`):
- `cargo test --lib` → `test result: ok. 80 passed; 0 failed` (55 baseline
  + 25 new regression tests).
- `cargo clippy --lib --tests -- -D warnings` → clean (`Finished`, no
  warnings; no `#[allow]` anywhere in `src/` — grep-verified).
- `cargo check --lib --tests` → clean (`Finished`).
Not run: the real Tauri app — libmpv playback/SMTC/media-keys/tray and the
mpv close hand-shake could not be exercised without libmpv-2.dll and a
desktop; the event-loop exit and ops-lock arguments are by construction
and unit-tested only where fakes allow (start-thread race). No version
bump, no push, no uploads.

## 2026-12-14 — Tauri UI liquid-glass redesign + Settings rebuild (windows-tauri/ui only)

Scope honoured: edits only inside `windows-tauri/ui/` (`src/api.ts`,
`src/main.ts`, `src/style.css`, `scripts/smoke.mjs`, `scripts/shots.mjs`,
`shots/*.png`, plus this appended log line). No new dependencies, no backend
contract changes, no uploads/push.

What changed:
- Design tokens (8px spacing, radius, 2 blur levels only: 12px/20px,
  elevation, 120/180/220ms durations, spring easing). Nested `.glass`
  panels no longer apply a second `backdrop-filter` (one blur per surface);
  ambient blobs lost the expensive `filter: blur(90px)`; all animation is
  transform/opacity, `will-change` only during page entry (removed on
  `animationend`), list stagger capped at first 12 rows of static lists,
  EQ bars pause when the window is hidden. Found + fixed a real bug during
  verification: `color-mix(... var(--art-accent) ...)` in the ambient
  gradient made Edge/LightningCSS drop every following CSS rule — replaced
  with the proven `hsl(var(--tint) ...)` form (sampled colour still tints
  the Now Playing cover ring).
- Declutter: sticky glass topbar, per-row overflow menu (Play next /
  Add to queue via `player_insert_next`/`player_add_to_queue`, Favorite,
  Download), artwork accent sampled on a cached 16x16 canvas per track.
- Settings rebuilt: sidebar search across all pages (`eq` -> Audio,
  highlights the section), pages Appearance / Playback / Audio / Library /
  Sources / Shortcuts / Privacy / Advanced (collapsed `<details>`) / About,
  uniform label+hint+control rows, per-section reset, JSON import/export.
  Wired only to real API.md commands (added `player_set_sleep_timer`,
  `player_set_speed`, `player_insert_next`, `player_add_to_queue`,
  `download_delete_all`, `app_info`, `app_log_tail` wrappers; backend
  `smartFallback`/`ytCookies`/`persistentQueue`/`minimizeToTray`/`speed`
  now load and save for real). Settings with no backend command (EQ/effects,
  crossfade, gapless, normalization, scan-on-launch, clear-history,
  Spotify Premium login) are shown as honest "Coming soon" rows, not faked.
  Old `#/settings/player` and `#/settings/effects` hashes still resolve.

Verification actually run (ui/ dir):
- `npm run build` — passes (tsc + vite). Bundle gzip 44,020 B total
  (37,004 B baseline measured before edits) = +7,016 B, within the +15 kB budget.
- `node scripts/audit.mjs` — ALL PASS (37 UI commands all in commands.rs +
  API.md, arg keys ok, 13 colour schemes AA).
- `node scripts/smoke.mjs` — all 37 checks PASS incl. new settings-search,
  row-menu, reduced-motion and idle-rAF (=0 callbacks in 700 ms) checks.
  Gate server was my own `vite --port 1421` background process, stopped by
  its exact PID afterwards; a pre-existing unrelated server on :1420 was
  never touched.
- `node scripts/shots.mjs` — 30 screenshots regenerated and visually
  inspected (dark + light home/library/now-playing/queue, every settings
  page, settings search with "eq", row overflow menu).
Not run: the real Tauri WebView2 app (no Rust/WebView2 run here) — blur
cost, canvas CORS against real thumbnail hosts, tray/SMTC and actual
playback commands are unverified in the packaged app; browser mock +
build/audit/smoke/shots are the evidence. No version bump, no push.

## 2026-12-14 — SpotifyApiTest 4 failures: test helper JSON brace (production correct)

- Verdicts (all 4): **test wrong, production code correct** — one shared root cause.
  Android `SpotifyApiTest.embed()` helper had only 4 closing braces after
  `$entityJson` (`...{"entity":$entityJson}}}}`); the wrapper needs 5
  (root/props/pageProps/state/data), so every synthetic embed was malformed JSON,
  `Json.parseToJsonElement` threw, and `parseEmbed`/`parsePreviewUrl` returned null.
  - `playlistEmbedKeepsTrackMetadataAndLargestCoverAndSkipsInvalidRows` (:57): null
    collection from malformed test JSON, not a parsing bug — production largest-cover,
    episode/blank-title/missing-URI skipping matches `windows/.../SpotifyApiTest`
    (passing) and Rust `playlist_embed_kotlin_rows`.
  - `trackEmbedUsesAlbumAndArtistArray` (:78): same malformed helper; production
    album-name + `artists[]` fallback matches Windows `trackEmbedParsesSingleSong`
    and Rust `track_embed_parses_single_song`, and the committed fixture
    `app/src/test/resources/spotify_embed_sample.html` (valid, balanced JSON).
  - `previewUrlAcceptsOnlyHttpsSpotifyCdnHosts` (:90): allowed `p.scdn.co` URL
    returned null because the JSON never parsed, not because the host check is too
    strict; `isSpotifyPreviewUrl` (https, host ends `.scdn.co`, no userinfo,
    port -1/443) matches Rust `is_scdn_url` and rejects the 4 listed bad URLs on
    their merits once JSON is valid.
  - `embedClampsNegativeDurationsFromExternalJson` (:114): same malformed helper;
    production `duration.takeIf { it >= 0 } ?: 0L` matches Rust `max(0)`.
- Files changed: `app/src/test/kotlin/com/k4music/android/k4/SpotifyApiTest.kt`
  only — added the one missing `}` in `embed()` (now `}}}}}`). No assertion
  weakened/removed. `SpotifyApi.kt` and `playlistimport/SpotifySource.kt` untouched.
- Verification actually run (PowerShell equivalent of the prescribed bash command;
  `bash` here is broken WSL `REGDB_E_CLASSNOTREG`, `local.properties` untouched,
  `ANDROID_HOME=.tools/android-sdk`, `GRADLE_USER_HOME=.tools/gradle-home`):
  - Targeted `:app:testDebugUnitTest --tests '...SpotifyApiTest'`: BUILD SUCCESSFUL 1m15s.
  - `./gradlew.bat -p windows test`: BUILD SUCCESSFUL 35s but `:test UP-TO-DATE`
    (not a fresh run — no production change was made, so nothing to recompile);
    existing windows results total 79 tests / 0 failures. Not claimed as fresh.
  - Final full `:app:testDebugUnitTest --no-daemon --console=plain`: BUILD SUCCESSFUL
    56s; summed XML in `app/build/test-results/testDebugUnitTest/`: 143 tests,
    0 failures, 0 errors, 2 skipped (27 suites).
- Deferred: nothing. No production fix needed; no push/upload.

## 2026-12-14 — Android UI redesign T1 (Foundation only)

- Implemented task T1 from `docs/android-ui-redesign-plan.md` only; no other
  tasks' files touched, no commit/push/upload, `local.properties` untouched.
- Files changed (owned set only):
  - `ui/theme/Tokens.kt`: `K4Spacing{xs4,sm8,md16,lg24,xl32,screen=md,settingsRow60,settingsRowCompact50}`,
    `K4Radius{sm12,md18,lg24,xl28}`, `GlassBlur{subtle12,standard20}`,
    `GlassLevel{Shell,Nested}`, `K4Motion{fast120,base180,slow220}` +
    `spec(duration,reduced)` / `spec(reduced)` collapsing to `snap()` when reduced.
  - `ui/theme/K4Theme.kt`: one glass implementation behind both
    `k4GlassSurface(accent,dark,radius,...)` (existing callers unchanged) and a
    shape overload; level fills Shell .88->.76 / Nested .62->.52 vertical
    gradient, sheen wash skipped when `sheen=false`, rim scaled by `rimScale`;
    `LocalReduceMotion` + `systemReduceMotion()` reading
    `Settings.Global.ANIMATOR_DURATION_SCALE` once and caching for the process,
    combined with the `reduceMotion` pref inside `K4Theme`.
  - `ui/components/GlassPanel.kt`: now delegates to `k4GlassSurface`; existing
    parameters kept source-compatible, `@Suppress("unused")` removed —
    `backgroundAlpha` (<1f) is honoured as a level alpha override, `borderAlpha`
    scales the rim, `elevation` (>0dp) applies `Modifier.shadow`; new optional
    `level` param (default Shell). `liquidGlass=false` renders opaque
    `palette.background1` (today's look), `glassSheen=false` drops the wash.
  - `preferences/AppearancePreferences.kt` (append-only, no key renamed):
    `liquidGlass=true`, `glassBlurLevel=Standard` (new top-level
    `GlassBlurLevel{Subtle,Standard}` in the same file), `glassSheen=true`,
    `reduceMotion=false`, `compactRows=false`.
  - `res/values/k4_v3.xml` (appended before `</resources>`, grepped all
    `values*/` dirs first — no duplicate/existing names):
    `settings_search_hint`, `settings_search_no_results`, `settings_glass_title`,
    `settings_glass_description`, `settings_liquid_glass`,
    `settings_liquid_glass_description`, `settings_blur_level`,
    `settings_blur_subtle`, `settings_blur_standard`, `settings_sheen`,
    `settings_sheen_description`, `settings_reduce_motion`,
    `settings_reduce_motion_description`, `settings_compact_rows`,
    `settings_compact_rows_description`, `settings_advanced_title`,
    `settings_advanced_description`.
  - `ui/components/themed/Scaffold.kt` (backdrop/fade only): page fade now
    `fadeIn(K4Motion.spec(base, reduced))` + `fadeOut(K4Motion.spec(fast, reduced))`
    — identical 180/120ms when motion is not reduced; backdrop call untouched.
  - `WORKLOG.md`: this entry (append-only).
- No blur modifier added anywhere in T1 (verified); blur gating stays for T5.
- Callers needing a change: none. All existing `GlassPanel` and
  `k4GlassSurface` call sites compile unchanged (zero caller edits).
- Verification actually run (PowerShell equivalent of the prescribed bash
  command — bash is broken on this machine; `ANDROID_HOME=.tools/android-sdk`,
  `GRADLE_USER_HOME=.tools/gradle-home`, `local.properties` untouched):
  - `:app:assembleDebug --no-daemon --console=plain`: **BUILD SUCCESSFUL in 3m 27s**
    (after two compile fixes during the run: Compose 1.12 `Outline.Rounded`
    exposes `roundRect.topLeftCornerRadius`, and `CornerSize` impls are private).
  - `:app:testDebugUnitTest --no-daemon --console=plain`: **BUILD SUCCESSFUL in 1m 24s**;
    summed XML (`app/build/test-results/testDebugUnitTest/`): **143 tests,
    0 failures, 0 errors, 2 skipped (27 suites)** — unchanged from baseline.
  - `git diff --stat` confirms only the six owned files above plus this
    WORKLOG entry changed by this task (pre-existing unrelated dirty files
    `windows-tauri/API.md`, `windows-tauri/src-tauri/src/downloads.rs` and
    untracked plan doc were already present before T1 started).
- Deferred: wiring `liquidGlass`/`glassSheen`/`level` into direct
  `k4GlassSurface` callers (MusicCards/Player), `glassBlurLevel` consumption,
  SDK>=31 blur gating — owned by T5/T6 per the plan. No push/upload.

## 2026-12-14 — Windows Tauri player and download review

- Reviewed the in-progress `windows-tauri/API.md` and `windows-tauri/src-tauri/src/downloads.rs` diff and kept it. The `.part` slot is cleared and removed on cancel; a focused regression test covers removal and the no-pending-file no-op.
- Verified C1–C4 and S1 in the current source: per-thread WinRT initialization and one-time factory warnings; Kotlin-compatible audio chain applied to mpv `af`; blocking mpv calls use `spawn_blocking`; queue saves do not hold the state mutex during disk writes; and SMTC/media-key calls run after releasing their handle mutexes. Existing table-driven audio-chain and WinRT tests cover the respective behavior. No additional code edits were needed for these findings.
- Files reviewed/kept: `windows-tauri/API.md`, `windows-tauri/src-tauri/src/downloads.rs`. This entry is appended to `WORKLOG.md`.
- Verification actually run from `windows-tauri/src-tauri` using project-local Rust: `cargo test --lib` — **83 passed, 0 failed**; `cargo clippy --lib --tests -- -D warnings` — **passed**; `cargo check --lib --tests` — **passed**. The test linker printed a non-fatal multiple-manifest warning; Rust also warned it could not canonicalize `C:\Users\kumak`.
- Not run: `cargo build --release` (deferred to the integrator). No app executable was run and no downloaded DLL was loaded. A live Windows media session remains unverified: audible mpv effect output, SMTC artwork/timeline updates, and media-key behavior could not be checked without launching the app and loading its media runtime.

## 2026-12-14 — Android UI redesign T6 (AudioScreen, MusicCards, SongItem)

Scope honoured: edits only in the three owned files below (+ this append). Read
`docs/android-ui-redesign-plan.md` and T1's `Tokens.kt`/`K4Theme.kt` first; every new
API grep-verified against its real signature (`GlassPanel` params, both
`k4GlassSurface` overloads, `K4Motion.spec`, `LocalReduceMotion`,
`AppearancePreferences.liquidGlass/glassSheen` — the exact read pattern
`GlassPanel.kt:33,47` already uses). No new strings: `audio_t6_` prefix unused,
grepped `res/` — nothing to append to `k4_v3.xml`. No Gradle run (concurrent
agents; integrator builds).

Done:
- `ui/screens/audio/AudioScreen.kt`: `EffectCard` flat
  `clip(20.dp).background(background1).padding(16.dp)` → `GlassPanel(shape =
  RoundedCornerShape(K4Radius.md), level = GlassLevel.Nested)` wrapping the same
  `Column(padding(K4Spacing.md))`; Material `Switch` block byte-identical. All
  `PlayerPreferences` writes (`equalizerLevels/Preset/Enabled/UserPresets` incl.
  preset save/delete, `bassBoost/Level`, `virtualizerMode/Strength`,
  `stereoWidening`, `reverb`) untouched — grep re-listed all 29 hits after edits.
  LazyColumn padding tokenised (16→`K4Spacing.screen`, 4→`xs`, 24→`lg`,
  spacedBy 14→`md`). Removed now-unused `background` import.
- `ui/components/MusicCards.kt`: `K4Radius` tokens (`ArtworkShape` 12→`sm`,
  Featured card 20→`md`, tile clip 14→`sm`, artwork 16→`md`, shortcut glass
  16→`md`, icon box 10→`sm`, browse card 16→`md`) and `K4Spacing` for exact
  16/24/32 paddings. Both `k4GlassSurface` callers (FeaturedMusicCard,
  MusicShortcut) now pass `level = Nested, radius = K4Radius.md,
  sheen = liquidGlass && glassSheen, alphaOverride = if (liquidGlass) null else 1f`
  (mirrors `GlassPanel`'s opaque-when-off behaviour).
- `ui/items/SongItem.kt`: `MiniEqualizerBars` tweens 420/580/360 →
  `K4Motion.spec(300/380/260, LocalReduceMotion.current)`; unused
  `tween`/`LinearEasing` imports removed. Row clip 18dp → `K4Radius.md`,
  horizontal 8dp padding → `K4Spacing.sm` (exact-value swaps).

Verification actually run: every edited region re-read; python brace/paren/
bracket balance = 0 and no duplicate imports in all 3 files; greps confirm
zero `tween(`/`LinearEasing` left in SongItem, all audio pref writes intact,
`K4Radius/K4Spacing/GlassLevel` names exist in `Tokens.kt`.
**Not run: any Gradle build** (concurrent agents per task; not-compiled != pass).
Compile-risk watch-list for the integrator: (1) `FiniteAnimationSpec<Float>`
from `K4Motion.spec` fed to `infiniteRepeatable(animation=...)` — should fit
(`FiniteAnimationSpec : DurationBasedAnimationSpec`), first thing to check if
SongItem errors; (2) `snap()` spec under `infiniteRepeatable` when reduced —
bars may sit at one extreme; (3) `GlassPanel` content lambda nesting inside
`EffectCard` (structure re-read, balance 0).

Deferred: visual contrast check of Nested alpha over bright backdrops (needs
device); no version bump, no push.

## 2026-12-14 — Android UI redesign T5 (player motion + shell glass)

- Implemented ONLY plan task T5 in the 11 owned files (no playback logic,
  preference writes or callbacks changed; no new strings needed):
  - `PlayerActionButton.kt`: press scale via `graphicsLayer` only
    (`animateFloatAsState` + `K4Motion.spec(K4Motion.fast, reduced)`; 0.98,
    filled play 0.94) in both `PressFeedbackIconButton` and
    `PlayerActionButton`; icon swap `K4Motion.spec(140)` scale 0.9->1,
    exit `K4Motion.spec(90)`.
  - `Thumbnail.kt`: artwork change `K4Motion.spec(280, reduced)` fade/scale
    (0.96), IntOffset slide `snap()/tween(280)`, `SizeTransform` without delay;
    heart burst `spring(0.7f, 300f)` (transition + double-tap `animateTo`);
    shadow/blur dp anims 500->280; deleted `animateContentSize()`;
    the only real blur (expanded artwork) gated
    `Build.VERSION.SDK_INT >= Build.VERSION_CODES.S`, else a dark scrim
    (`Color.Black` alpha scaled by blur fraction) under lyrics/stats/errors.
  - `Queue.kt`: music-bars fade 800->`K4Motion.spec(K4Motion.base, reduced)`
    (180ms); collapsed bar `GlassPanel(level = GlassLevel.Shell)` kept
    (alpha 0.76, elevation 8dp; `liquidGlass=false` handled inside
    `GlassPanel` -> opaque `background1`).
  - `Player.kt` (MiniPlayer): Shell glass via `k4GlassSurface(shape=28dp,
    level=Shell, sheen=liquidGlass && glassSheen,
    alphaOverride= if (!liquidGlass) 1f, baseColor=background1)`;
    artwork/text `AnimatedContent` fades use `K4Motion.spec(reduced)`.
  - `BottomBar.kt`: solid background replaced by Shell `k4GlassSurface`
    (`RectangleShape`, `baseColor=background1`, same liquidGlass/sheen
    handling); NO blur added.
  - `SeekBar.kt`: Classic/Wavy dp anims `snap()/tween(K4Motion.fast)`;
    `Duration` fade/expand/shrink explicit specs. Wavy infinite wave
    (tween 2000 linear) intentionally unchanged — continuous, not micro.
  - `Controls.kt`: `MediaInfo` title/artist fades use
    `K4Motion.spec(reduced)`.
  - `themed/FloatingActionsContainer.kt`: slides 500->`K4Motion.slow`
    (220ms, `snap()` when reduced).
  - `BottomSheet.kt` (spec lines only): default sheet spec
    `spring(0.88f, 260f)` (`snap()` when reduced; new defaulted
    `reduceMotion` constructor param fed from `LocalReduceMotion` in
    `rememberBottomSheetState`); `*Soft()` kept at `tween(300)`.
  - `themed/Switch.kt` (spec lines only): thumb `animateDp`
    `spring(0.85f, 900f)` (`snap()` when reduced); colours untouched.
  - `themed/TextToggle.kt` (spec lines only): deleted
    `animateContentSize()` + import.
- Verification actually run (NO gradle, per instructions — other agents edit
  concurrently; the integrator builds afterwards): read plan + T1
  `Tokens.kt`/`K4Theme.kt` first; grepped every API used; re-read every
  edited region; verified `expandVertically` param order and generic
  `snap/spring/tween` specs against the Compose 1.12.1 jars in
  `.tools/gradle-home` with `javap`. Owned-file scan:
  `tween(500`/`tween(800`/`animateContentSize` = 0 hits in all 11 files.
  Honest status: NOT COMPILED — not a pass. Compile risks for the
  integrator are listed in the T5 final report (mainly: generic-spec
  inference in `if (reduced) snap() else tween(...)` spots, and
  `expandVertically` positional spec in SeekBar).
- Deliberately NOT touched (outside T5 ownership): `LyricsDialog.kt`
  (its artwork blur at :115 and `tween(500)` remain — needs an owner to
  gate them the same way), `SettingsDashboard.kt` /
  `MediaItemMenu.kt` `animateContentSize()` (T2/other owners).
  No `res/values/k4_v3.xml` change (no new strings). No push.

### T2 settings shell
- `SettingsScreen.kt`: unified settings rows with token-based regular/compact minimum heights, spacing, and radius; added saveable collapsible groups, reduced-motion expand/collapse, and pending search-hit scroll/highlight handling.
- `SettingsDashboard.kt`: added settings search with a static 23-hit index for all 23 Appearance & motion settings in plan section 1; results cap at eight. Dashboard/group cards use Nested glass. FAQ expansion no longer uses `animateContentSize`.
- Static verification: re-read both edited files and T1 token/theme/string APIs; grepped the relevant title resources and existing Compose API usages; `git diff --check` passed for the two owned files. No strings were added.
- Build status: NOT COMPILED (per the no-Gradle instruction while concurrent edits are in progress). This is not a build pass; the integrator must compile.

### T3 appearance + player settings (settings regroup + Glass & motion)
- `AppearanceSettings.kt` (owned file): regrouped into Colours / Shapes / Text /
  Lock screen / Player interface / Songs and added the new `Glass & motion`
  group (`settings_glass_title`, `settings_glass_description` as group
  description) with the five T1 rows: Liquid glass switch, Blur level selector
  (Subtle/Standard via a new `GlassBlurLevel.nameLocalized` extension matching
  the file's other enum extensions; `isEnabled = liquidGlass`), Sheen switch
  (`isEnabled = liquidGlass`), Reduce motion, Compact rows — all reusing the 17
  T1 strings, zero new row strings. All groups pass explicit
  `groupKey = SettingsGroupKeys.*`; scripted check: all 23 dashboard
  `SettingsHit`s (tab 1) resolve to a group key that exists in the file
  (`theme_accents` resolves at group level — it is not a row title). The Lock
  screen group keeps its pre-existing `!isAtLeastAndroid13` gate verbatim.
- `PlayerSettings.kt` (owned file): first group renamed
  `R.string.player` -> `R.string.settings_t3_playback` ("Playback", per plan
  1b; no tab-2 search hits exist so no groupKey needed); Audio group untouched:
  `RestartPlayerSettingsEntry`, `changed` logic, `if (persistentQueue)` /
  `if (isAtLeastAndroid6)` gates and the minimumSilence quirk (reads
  `toFloat() / 1000L`, writes `toLong() * 1000L`) byte-identical.
- Strings: appended exactly one key, `settings_t3_playback`, to
  `values/k4_v3.xml` (append-only, before `</resources>`; duplicate-checked
  across all `values*/` immediately before the append; file re-validated as
  XML).
- Preference-write audit (scripted multiset of assignment LHS+RHS,
  before vs after): 34 original writes preserved 1:1 (21 in AppearanceSettings
  incl. 7 qualified `PlayerPreferences.*`, 13 in PlayerSettings), `changed`
  stays 2x `= true` + 1x `= false`, plus 5 new writes for the new rows
  (`liquidGlass`, `glassBlurLevel`, `glassSheen`, `reduceMotion`,
  `compactRows`).
- Verification actually run (NO gradle, per instructions — concurrent edits by
  other agents; integrator builds): full re-read of both edited files and the
  appended XML region; brace/paren balance after stripping comments/strings:
  60/60 + 154/154 and 36/36 + 82/82; all 104 `R.string.*` refs in the two
  files resolve in `values*`; all 23 `SettingsHit` group keys + labels
  verified to exist; `SettingsGroupKeys` (internal, same package) and
  `GlassBlurLevel` (public enum, `preferences` package) visibility confirmed
  by grep. Honest status: NOT COMPILED — not a pass. Compile risks for the
  integrator: the `GlassBlurLevel.nameLocalized` `when` is exhaustive without
  `else` (will fail to compile if the enum gains values); named-arg
  `isEnabled` on `SwitchSettingsEntry` / `EnumValueSelectorSettingsEntry`
  relies on the T2 signatures as read. Deliberately NOT touched:
  `SettingsScreen.kt` / `SettingsDashboard.kt` (T2 owners), all preference
  files, AnimatedVisibility placements, and every other file. No push.

## 2026-12-14 — Android UI redesign T4 (Cache, Database, Other, About, Logs, UserGuide)

Scope: only the six T4-owned files under `ui/screens/settings/` plus append-only
strings in `values/k4_v3.xml`. No gradle run (concurrent agents editing; the
integrator builds), no edits to `SettingsScreen.kt` / `SettingsDashboard.kt` /
any preference file, no push.

- `CacheSettings.kt`: the two per-cache groups collapsed into ONE
  `SettingsGroup` titled "Storage" (new `settings_t4_storage`), groupKey
  `cache_storage`; Image cache / Song cache become `SettingsEntryGroupText`
  sub-headers inside it. The image-cache Clear button moved from the old group
  header's `trailingContent` into a Row beside the Image cache sub-header (same
  `SecondaryTextButton`, same `diskCache.clear()` + reset to 0L, same
  `padding(end = 12.dp)`). Progress-bar horizontal start padding normalised
  32->16 dp to align with the flattened layout (cosmetic only). All cache
  reading/sizing/clearing logic otherwise unchanged.
- `DatabaseSettings.kt` (ZERO logic edits): four wrapper lines only —
  `groupKey` added to the Backup / Restore / Transfer ("Phone to PC") groups
  (`database_backup` / `database_restore` / `database_transfer`) and the
  fourth group retitled `R.string.cleanup` -> `R.string.settings_t4_privacy_history`
  ("Privacy & history", key `database_privacy_history`). Backup block
  (temp file + `snapshotDatabase` + `validateBackup` + copy), Restore block
  (staged copy + `fd.sync()` + recovery snapshot + `Os.rename` atomic swap +
  wal/shm deletes + `exitProcess(0)`), and the send-library-to-PC block
  (`ScanContract()` launcher, typed-code dialog, confirm dialog, `PhoneTransfer.send`)
  are byte-identical except the wrapper param lists above. Verified by the
  mandated grep (counts below) and by block-by-block re-read.
- `OtherSettings.kt`: split into Library (`R.string.library`, `other_library`;
  auto-sync playlists, top-list length, quick-picks source + cache, with
  sub-headers) / Privacy (`settings_t4_privacy`, `other_privacy`; pause +
  clear search history) / Advanced (`settings_advanced_title` + its
  description, `other_advanced`, `collapsible = true` so collapsed by default
  via the T2 `rememberSaveable`). Advanced contains Dynamic thumbnails,
  Service lifetime (battery-optimizations intent chain, invincible service,
  dontkillmyapp link, report-issue note), Android Auto, Troubleshooting as
  `SettingsEntryGroupText` sub-sections. The Android Auto
  `SnapshotMutationPolicy` `remember` block is byte-identical. Troubleshooting
  keeps all four actions byte-identical (`upgradeYoutubeDl`, reload internals,
  kill app with `exitProcess(0)`, logs entry via `logsRoute.global()`).
  The old `AnimatedContent` show/hide toggle (`showTroubleshoot`,
  `show_troubleshoot_section` reveal button, `smoothScrollToBottom` scroll)
  was superseded by the collapsible group and removed; the `show_troubleshoot_section`
  string itself is left in place. Removed now-unused imports
  (`AnimatedContent`, `smoothScrollToBottom`); `coroutineScope` val removed
  (only used by the removed reveal button).
- `About.kt`: hero card now `GlassPanel(shape = RoundedCornerShape(K4Radius.md), level = GlassLevel.Nested)`;
  dropped the ignored `elevation = 4.dp` / `backgroundAlpha = 0.52f` /
  `borderAlpha = 0.16f` overrides (Nested level's own fill/rim per the plan;
  shadow only on shell surfaces). Creator / Diagnostics / Credits groups were
  already T2 `SettingsGroup`s (Nested) — untouched.
- `UserGuide.kt`: `GuideSection` cards converted from manual
  `background1.copy(alpha=.70)` + hairline border to
  `GlassPanel(level = GlassLevel.Nested, shape = K4Radius.md)` (inner content
  unchanged, hardcoded English text kept verbatim per instruction). Hero
  banner keeps its opaque gradient + border (white text depends on it; glass
  would break contrast on light palettes) but its two hardcoded
  `RoundedCornerShape(24.dp)` now use `K4Radius.lg` (= 24 dp, same rendering).
- `LogsScreen.kt`: dp values swapped to identical K4Spacing tokens only
  (4->xs, 8->sm, 16->md — zero visual/logic change); unused `dp` import
  removed. Log row colours, `thumbnailShape` roundness pref, share and
  scroll logic untouched.
- Strings: appended exactly three keys to `values/k4_v3.xml` before
  `</resources>` (append-only; file re-read immediately before the append —
  T3's `settings_t3_playback` had landed since my first read;
  duplicate-checked across all `values*/` dirs, zero matches):
  `settings_t4_storage` (Storage), `settings_t4_privacy` (Privacy),
  `settings_t4_privacy_history` (Privacy &amp; history). Group titles reuse
  existing strings where they exist (`library`, `backup`, `restore`,
  `transfer_title`, `settings_advanced_title`, plus the pre-existing
  sub-section titles). No translations added (matches k4_v3.xml convention).
- Search-index alignment: `SettingsDashboard.kt` `settingsHitIndex` contains
  no hits for tabs 3-7, so no T2 groupKey existed to align to; stable
  non-localized keys above were chosen following the `SettingsGroupKeys`
  naming style (could not extend that internal object without editing
  SettingsScreen.kt, which is out of scope).
- Verification actually run (NO gradle — not a pass, see below): mandated
  grep `grep -c "exitProcess\|validateBackup\|ScanContract\|upgradeYoutubeDl\|snapshotDatabase"`
  per owned file BEFORE and AFTER, identical: CacheSettings 0->0,
  DatabaseSettings 10->10 (exitProcess 3, snapshotDatabase 3, validateBackup 3,
  ScanContract 1), OtherSettings 3->3 (exitProcess 2, upgradeYoutubeDl 1),
  About 0->0, LogsScreen 0->0, UserGuide 0->0. Plus: full re-read of every
  changed file; brace and paren balance equal in all six; no stale refs to
  removed symbols; k4_v3.xml re-parsed as XML (OK); all new `R.string.*` and
  `R.drawable.*` refs resolve; all `SettingsGroup` named args checked against
  the T2 signature (title/modifier/description/important/trailingContent/
  collapsible/groupKey/highlighted/content). Honest status: NOT COMPILED.
  Compile risks for the integrator: (1) OtherSettings is the only structural
  rewrite — sub-headers + state delegates inside one composable lambda, low
  risk but unproven; (2) `R.string.library` reused from the bottom-nav string
  (same English text wanted); (3) `settings_t4_privacy_history` value contains
  `&amp;` — fine in XML, renders "Privacy & history"; (4) About's
  pre-existing unused `androidx.compose.material3.Surface` import left as-is
  (pre-dates T4; detekt may flag); (5) nested `AnimatedVisibility`/
  `SliderDialog` state now lives inside a collapsed-by-default group — first
  expansion measures content fresh, no `animateContentSize` involved. Nothing
  deliberately deferred beyond the gradle build itself.

## 2026-12-14 — Android UI redesign T2b (settings search: every page searchable)

Problem: `SettingsDashboard.kt` `settingsHitIndex` had 23 hits, all tab 1
(Appearance); tabs 2-5 and 7 were unsearchable. Scope honoured: only
`SettingsDashboard.kt`, the `SettingsGroupKeys` object in `SettingsScreen.kt`,
and appends to `values/k4_v3.xml` were touched. No other file edited.

- `SettingsScreen.kt` — `SettingsGroupKeys` object only: added 8 constants that
  mirror, value-for-value, the literal group keys declared in the page files
  (`cache_storage` from CacheSettings' private const, `database_backup`,
  `database_restore`, `database_transfer`, `database_privacy_history`,
  `other_library`, `other_privacy`, `other_advanced`). The pages keep their own
  literals (not edited); the constants are named mirrors, so a future rename in
  a page must be mirrored here (drift risk already listed in the plan).
- `SettingsDashboard.kt` — `settingsHitIndex` changed from a top-level
  `private val` to `private fun settingsHitIndex(context: Context)` called via
  `remember(context)`. Reason: PlayerSettings, About and the Appearance "Songs"
  group do not pass an explicit `groupKey`, so their resolved key is the
  LOCALIZED `SettingsGroup` title (`resolveSettingsGroupKey` returns the title
  unchanged for them); a static list cannot match those, so those hits resolve
  their key through `context.getString(...)` at the same locale as the page.
  Added 45 hits: 3 Songs rows (tab 1), 14 Player rows (tab 2), 2 Cache hits
  (tab 3; one `max_size` hit covers both image- and song-cache rows, matching
  by identical title), 8 Database rows (tab 4), 13 Other hits (tab 5; 11 rows
  plus group-level actions `upgrade_yt_dlp` and `show_logs`, which have no
  SettingsEntry row but expand/scroll/flash the `other_advanced` group), 5
  About rows (tab 7). Keywords include the requested synonyms (eq equalizer,
  cache, backup restore, normalization, sponsorblock, android auto, history,
  logs, update, language). `take(8)`, the no-results row, the `SettingsHit`
  data class and all 23 existing entries are byte-identical.
- `values/k4_v3.xml` — appended exactly one string before `</resources>`
  (file re-read immediately before appending; `settings_t2b_` grepped across
  all `values*/` dirs first, zero matches): `settings_t2b_vitune` ("ViTune")
  for the About credits row whose title is a hardcoded literal. The About
  "GitHub" row needed no new string: `R.string.github` ("GitHub") already
  existed and matches by value. No translations added (k4_v3.xml convention).
- Highlight-path audit (read, no logic edits): tap -> `onCategory(tab)` +
  `onSettingHit` in one snapshot -> new tab composes under
  `LocalSettingsHighlightRequest` -> `SettingsGroup` matches
  `isSettingsGroupHighlightTarget` by exact resolved key, expands collapsible
  groups (only `other_advanced` is collapsible), scrolls the page's
  `LocalSettingsScrollState`, flashes 760 ms, then `onConsumed` clears the
  request (id-guarded, so stale taps cannot clear a newer one). Rows match by
  `getString(request.label) == title`; conditional rows (resume-on-open,
  silence length, base gain, quick picks/blacklist/search-history resets,
  invincible service, darkness, confirm-swipe, font/use_system_font) simply
  get group-level feedback when hidden, and the request is still consumed, so
  nothing gets stuck. `show_song_cover` remains a no-op hit on Android 13+
  (its group does not exist there) — pre-existing, harmless.
- Verification actually run (NO gradle — this is NOT a pass): grep-counted
  entry-family call sites per page vs hits per tab: Appearance 26 rows/26 hits,
  Player 14/14, Cache 3 rows/2 hits (one hit covers both `max_size` rows),
  Database 8/8, Other 11/13 (2 group-level actions), About 5/5, LogsScreen 0/0
  (route, not a tab; its only entry point is the `show_logs` hit on tab 5),
  UserGuide 0/0 (no setting rows). Rows covered by some hit: 67/67 = 100%
  (`use_system_font` via the existing font special case; before: 23/67 = 34%).
  All hit labels resolve in their page file; all 8 constants equal the page
  literals; every `R.string.*` referenced by the two edited files exists in
  `values/`; braces/parens balanced in both; `take(8)` and the data class
  untouched. Honest status: NOT COMPILED.
- Known caveat found while auditing, NOT fixed (lives in `SettingsGroup` in
  SettingsScreen.kt, outside my owned areas): the scroll target uses
  `positionInRoot().y` (window coords) as if the scroll viewport started at
  window y=0, but the viewport starts below the header (~status bar + 60 dp,
  themed/Scaffold.kt), so mid-list groups land roughly one header too high —
  affects the 23 pre-existing tab-1 hits identically. One-line fix for the
  SettingsScreen owner: subtract the scroll container's own root y (or measure
  the group relative to the scroll column). Nothing deliberately deferred
  beyond the gradle build itself.

## 2026-12-14 — Regression audit fixes B1/B2/B3/B4/B5/B6 + C7(a) (service/k4/playlistimport/sync/manifest)

Fixed the actionable `(b)/(c)` findings from `docs/compare/REGRESSION.md`, each verified
in the current tree before touching anything. Scope respected: service/**, k4/**,
playlistimport/**, providers/sync (read), app manifest, core Bytes.kt (shared), one line in
windows/.../data/PhoneTransfer.kt (the file REGRESSION.md B2 names; not in the stated
ownership list — flagged here), app/src/test. ui/, res/values, windows-tauri/, rust-core/
untouched; no app gradle build run (other agents own ui files concurrently).

- **B1 queue-save crash** (`PlayerService.kt` `maybeSavePlayerQueue`, ~cur 873-905): the
  rethrow inside `transaction {}` escaped `runInTransaction` onto Room's transactionExecutor
  thread — uncaught there, i.e. a process crash on any insert failure. Now the save runs via
  `with(DatabaseDependency.instance) { transactionExecutor.execute { runCatching {
  runInTransaction { clearQueue(); insert(...) } }.onFailure { Log.w(...) } } }` — same
  executor, rollback still happens (the exception still passes through `runInTransaction`),
  but it is caught before it can leave the thread, and the previously saved queue stays
  intact. Log stays class-name-only (the original had no log at all on this path).
- **B2 bind/invite mismatch** (`windows/.../data/PhoneTransfer.kt:68`): the receiver bound
  `hosts.firstOrNull()` but `r.invite(hosts)` advertised up to two addresses, so a phone that
  fell back to the second address hit nothing. Now `r.invite(hosts.take(1))` — advertise
  exactly what was bound; LAN-only either way (`localAddresses()` keeps site-local IPv4
  literals). `providers/sync/LibraryTransfer.kt` needed no change (read both first). Residual
  risk, deliberately accepted: if `localAddresses()[0]` is a VPN/TAP address, the phone can
  no longer fall back to a second advertised address (the pre-B2 wildcard bind handled that,
  but it also listened beyond LAN, which the task forbids). `PhoneTransferTest` passes
  (explicit `invite(listOf("127.0.0.1"))` unaffected).
- **B3 MODIFY_AUDIO_SETTINGS restored** (`AndroidManifest.xml`): grep proof recorded as a
  manifest comment — `AudioEffects.kt` (Equalizer/BassBoost/Virtualizer/PresetReverb on the
  player session), `PlayerService.kt` LoudnessEnhancer, and the
  ACTION_DISPLAY_AUDIO_EFFECT_CONTROL_PANEL / OPEN_AUDIO_EFFECT_CONTROL_SESSION flow in
  `utils/PlayerState.kt` + core/ui `Bundle.kt`; no `setStreamVolume`/`setMode` calls exist.
  Effects on our own session do not require the permission per docs, but OEM effect stacks
  and the control-panel flow historically expect it; normal-level permission, no device was
  available to verify the no-permission behaviour.
- **B4 MediaBrowserService connection leak** (`PlayerMediaBrowserService.kt`):
  `onServiceDisconnected` no longer clears `playerBindingRequested` (the binding still exists
  there, so clearing it let a later `onGetRoot` double-bind while `onDestroy` unbinds only
  once); added `onBindingDied` (unbind + reset, so the next `onGetRoot` can rebind cleanly).
- **B5 stack traces restored, leak-free** (new `Throwable.redactedStackTrace()` in
  core/data/utils `Bytes.kt` — the only core utils file the windows shared-source copy
  includes; pure JVM): every URL in an exception message/stack is cut off after its path, so
  query-string tokens and user queries riding in search URLs never reach the log, while
  frames stay readable. Restored at the 10 sites where the original passed the throwable or
  printed it: PlayerService 262/610/767/945/1266/1780/2225, ServiceNotifications 34,
  PrecacheService 55+324, PlayerMediaBrowserService 106; plus diagnosability-only restores
  (original logged a message that would now leak) at JioSaavnApi 148 and SpotifySource 127
  (the original's `'$query'` stays gone — user queries are never logged). Sites that were
  already terse in the original or new (volume normalization, SponsorBlock, "No JioSaavn
  fallback" — the original logged mediaId+title, deliberately not restored) left as-is.
- **B6 queue-end precedence** (`PlayerService.kt` `continueAfterQueueEnd`): the
  local/Saavn/Spotify rewind check moved back inside `if (radio == null)` — with a radio
  loaded the queue continues the radio (original behaviour for local/Saavn; the Spotify key
  still rewinds when no radio is loaded, which cannot seed one).
- **C7(a) yt-dlp backstop for Spotify keys**: `resolveSpotifyStream` now returns
  `SpotifyResolution(url, youtubeVideoId?)` (SpotifyBridge.kt; single caller), and the
  player's Spotify branch, when a YouTube Music match won, records `mediaId -> video id` in a
  capped map and adds the key to `limitedStreams` — engaging the exact machinery the audit
  said never engaged: the direct link plays at once, the background `ytDlpRun` (now taking a
  `downloadId`, default `id`) fetches the full link for the matched video, and
  `switchToFullLink` takes over for later reads; `extract`'s VideoIdMismatch check now
  compares against `downloadId` (for YouTube ids: unchanged). Previews remain last-resort,
  never cached and never downloaded (unchanged guards). Cost note: one bounded background
  yt-dlp run per Spotify song whose YT-Music match won (same cost class the YouTube path
  already pays for limited links); when yt-dlp fails, behaviour falls back to the direct
  link, i.e. exactly the pre-fix behaviour.
- **C7(b) downloads of `spotify:` keys — verified NOT REAL, no code change**: the only
  download-enqueue path is `PrecacheService.scheduleCache` (grep: `download<PrecacheService`
  appears nowhere else), and it inserts the media item first — `Database.insert(mediaItem)`
  (Database.kt:865) writes the `Song` row (title/artistsText/durationText/thumbnail) with
  IGNORE; on insert failure it returns before pinning/downloading. So the download factory's
  `Database.song(mediaId)` lookup finds the metadata; a blank-title row degrades to
  `resolveSpotifyStream` returning null -> `IOException("No playable stream")` -> graceful
  STATE_FAILED. No new strings.

Files changed: `app/src/main/kotlin/com/k4music/android/service/{PlayerService,PrecacheService,
ServiceNotifications,PlayerMediaBrowserService}.kt`, `.../k4/{SpotifyBridge,JioSaavnApi}.kt`,
`.../playlistimport/SpotifySource.kt`, `core/data/src/main/kotlin/com/k4music/core/data/utils/
Bytes.kt`, `app/src/main/AndroidManifest.xml`, `windows/src/main/kotlin/com/k4music/desktop/
data/PhoneTransfer.kt`, plus new test `app/src/test/kotlin/com/k4music/core/data/utils/
RedactedStackTraceTest.kt` (4 cases: token/query stripping, user-query stripping, frames
readable, prose '?' untouched).

Verification actually run: `GRADLE_USER_HOME=$PWD/.tools/gradle-home ./gradlew.bat -p windows
test --no-daemon --console=plain` -> BUILD SUCCESSFUL in 5m 18s, exit 0; JUnit XML summary:
**79 tests, 0 failures, 0 errors, 5 skipped (28 classes)** — baseline unchanged; this compiles
every shared source I touched on the desktop toolchain (JioSaavnApi, SpotifySource, Bytes,
PhoneTransfer) plus the full desktop app. NOT run (and therefore NOT a pass for these): the
Android app unit tests (`RedactedStackTraceTest` is added but unexecuted — app gradle build
is off-limits this session; the regex logic was hand-traced, not executed), anything on a
real device (B3 OEM effect behaviour, B2 phone-side transfer, C7 live playback), and Room's
runtime rollback behaviour for B1 (reasoned from Room's documented `runInTransaction`
contract). Deliberately deferred: B2's VPN-primary selection heuristic (choosing a "more LAN"
bind address cannot be known from the PC side); nothing else.

## 2026-12-14 — Android UI review fix pass C1-C12 (ui/ + k4_v3.xml)

Applied the fix list from `docs/compare/ANDROID-UI-REVIEW.md` (runtime review of the UI
redesign), each finding re-verified against current code before editing. Scope held to
`app/src/main/kotlin/com/k4music/android/ui/**` and append-only strings in
`app/src/main/res/values/k4_v3.xml` (prefix `ui_fix_`, duplicate-grepped across all
`values*/` before the append).

- **C1 fixed** (`SettingsScreen.kt`): scroll-to-group now subtracts the viewport's own
  root Y via a new `LocalSettingsViewportTop` captured with `onGloballyPositioned` on the
  `SettingsCategoryScreen` Column (Scaffold geometry re-checked: content viewport starts
  below the top bar, so the old formula overshot by exactly that height). Also added a
  220 ms settle delay (skipped under reduce motion) after `expanded = true` so
  `scroll.maxValue` is final when clamping bottom-of-page groups.
- **C2 fixed by wiring** (`Tokens.kt`, `Thumbnail.kt`, `LyricsDialog.kt`,
  `AppearanceSettings.kt`): new `GlassBlurLevel.artworkBlurRadius` extension maps
  Subtle -> `GlassBlur.subtle` (12 dp), Standard -> `GlassBlur.standard` (20 dp) and now
  drives the real artwork blur: the player Thumbnail blur-behind-lyrics/stats (was
  hard-coded 8 dp; API<31 scrim rescaled to the level radius so full blur still lands at
  0.55 alpha) and the LyricsDialog artwork blur. Row gains a visible description string
  (`ui_fix_settings_blur_level_description`) and keeps `isEnabled = liquidGlass`. Note:
  default Standard changes the lyric-backdrop blur from 8 dp to 20 dp — intended, since
  the setting finally does something; the pref write/callback is untouched.
- **C3 fixed** (`LyricsDialog.kt`): blur gated on `Build.VERSION.SDK_INT >= S`, dark
  0.55 scrim fallback below API 31 (mirrors Thumbnail.kt), and the 500 ms slides are
  `snap()` under reduce motion (`FiniteAnimationSpec<IntOffset>` slideSpec).
- **C4 fixed** (`SeekBar.kt`): the wavy seekbar's `rememberInfiniteTransition` only runs
  when active and reduce motion is off; otherwise a static `mutableStateOf(0f)` phase
  (both branches `State<Float>`, `by` delegation kept — an intermediate edit dropped the
  `by` and was caught and corrected on re-read).
- **C5 fixed** (`SongItem.kt`): MiniEqualizerBars draws static mid-range bars under
  reduce motion with no transition at all (early return before
  `rememberInfiniteTransition`); the animated path shares a new
  `DrawScope.drawEqBars` helper (also removes the per-frame `listOf` allocation).
- **C6 fixed** (`BottomSheet.kt`): `reduceMotion` added to the `remember` key list so a
  mid-session toggle rebuilds the state (re-anchored at the previous anchor); stale
  comment updated to match.
- **C7 fixed** (`BottomSheet.kt`): `collapseSoft/expandSoft/dismissSoft` use
  `snap<Dp>()` under reduce motion instead of hard-coded `tween(300)`.
- **C8 fixed** (`SettingsScreen.kt`): the pending-highlight request is consumed in a
  `finally` block, so leaving the tab mid-flash no longer leaves it pending to replay on
  revisit; the early `return@LaunchedEffect` path also consumes now.
- **C9 fixed** (`SettingsDashboard.kt`): `language` hit only on Android 13+ and
  `show_song_cover` only below it (gated with `isAtLeastAndroid13` at index build,
  `filterNotNull()` on the list), matching the row visibility in AppearanceSettings.kt.
- **C10 fixed** (`SettingsScreen.kt`): `SettingsEntry` clickable rows get
  `role = Role.Button` (new default param); switch rows render through
  `Modifier.toggleable(value, enabled, role = Role.Switch, onValueChange)` at the same
  chain position, so TalkBack announces the toggle state (click behaviour and ripple
  layering unchanged, writes still go through the same `onCheckedChange` path);
  collapsible group headers get `role = Role.Button`, `stateDescription`
  (Expanded/Collapsed via new `ui_fix_state_*` strings) and `heightIn(min = 48.dp)`.
- **C11 fixed** (`SettingsScreen.kt`): dead `SettingsGroup(highlighted = ...)` parameter
  removed (grep: no caller passed it); the flash now keys on `flashActive` only.
- **C12 fixed** (`Thumbnail.kt`): like-button `graphicsLayer` moved to the lambda
  overload, deferring scale/alpha to the draw phase. Deviation from the review's
  snippet: `8.dp.px` is `@Composable` (Pixels.kt) and cannot be called inside the
  lambda, so the lambda uses the `Density.toPx()` receiver instead.
- **animateContentSize replaced** (`MediaItemMenu.kt:~722`): the sleep-timer badge's
  leftover `animateContentSize()` is gone; its `AnimatedVisibility` now uses explicit
  `fadeIn(K4Motion.spec(reduced)) + expandIn(snap|tween(K4Motion.base))` /
  `fadeOut + shrinkOut`, matching the reduce-motion pattern used elsewhere.

Files changed: `ui/screens/settings/{SettingsScreen,SettingsDashboard,AppearanceSettings}.kt`,
`ui/screens/player/{Thumbnail,LyricsDialog}.kt`, `ui/components/{SeekBar,BottomSheet}.kt`,
`ui/components/themed/MediaItemMenu.kt`, `ui/items/SongItem.kt`, `ui/theme/Tokens.kt`,
`app/src/main/res/values/k4_v3.xml` (+3 `ui_fix_` strings; grep confirmed no duplicates in
any `values*/`). All preference writes/callbacks unchanged; `preferences/**` untouched.

Verification actually run: static compiler-style pass only — every finding was
re-confirmed in current code first, every edit re-read, and each new API was
cross-checked against existing usage in this repo (`clickable(role=…)`/`Role` in
MusicCards.kt and PlayButton.kt, `graphicsLayer {}` lambda in BottomSheet.kt and
PlayerActionButton.kt, `mutableFloatStateOf` in Player.kt, `Dp/Dp` division already used
by the pre-existing scrim code, k4_v3.xml parsed as valid XML, grep-proven absence of
`animateContentSize`, exhaustiveness of the two `GlassBlurLevel` whens, no positional
`SettingsEntry` callers affected by the new params). NOT run (and therefore NOT a pass):
Gradle compilation of the Android app (off-limits this session — the integrator builds),
unit tests, and any on-device check of scroll landing, blur feel, TalkBack output or the
BottomSheet re-anchor on reduce-motion toggle. Risky spots called out in the session
report: the viewport math assumes the review's Scaffold trace (content viewport
below the top bar); ripple on switch rows now comes from `toggleable` (same position in
the chain, visually equivalent); BottomSheet re-inits at the previous anchor when the
reduce-motion pref flips (review-sanctioned).

## 2026-12-14 — Tauri UI parity pass A-E (windows-tauri/ui only)

Goal: make `windows-tauri/ui/` look and behave like the original Compose Desktop
app. Scope held: edits only under `windows-tauri/ui/` (src/main.ts, src/api.ts,
src/style.css, index.html, scripts/{audit,smoke,shots}.mjs) plus this file and
`docs/compare/PARITY.md`. Compose sources under `windows/src/...` were read as
reference only; `src-tauri/`, `app/`, `windows/` not modified. The Vite dev
server ran as one background process on port 1421 (strictPort) and was stopped
after the gates; nothing else was killed.

### Phase A — PARITY.md
`docs/compare/PARITY.md` written: per-screen element tables (element | original
exact value from Compose source dp/sp/hex/label | current Tauri | delta | planned
change) for top bar, sidebar, home, discover, search, library, playlist detail,
favorites/downloads/history/top/local, queue, now playing, player pill, settings;
plus a FEATURE matrix (every setting/menu/shortcut/context action in the Compose
sources vs Tauri status: present / missing in UI / missing in backend, citing
API.md). Coverage numbers are in PARITY.md section 15.

### Phase B — shell
Top bar (back/forward/home round buttons, centered pill search with Ctrl K hint,
settings gear right), two-panel sidebar (logo + 'K4 Audio / Your music. Every
screen.', primary nav Home/Discover/Search/Library with filled active pill;
'Your library' panel with Favorites/Downloads/History rows + playlists with song
counts), bottom player pill (round cover + progress ring, title/artist, heart,
dots menu; shuffle/prev/big round play/next/repeat; elapsed/remaining + seek;
Aa/queue/device/volume/fullscreen right), main heading greeting + four quick
cards + Quick picks list. Poppins: no font file exists under
windows/src/main/resources or app/src/main/res (checked), so system-ui stack is
the honest fallback and the uiFont setting offers 'system' only. Liquid-glass
look kept, one backdrop-filter per top-level surface.

### Phase C — pages
Discover, Search with the five result tabs (Songs/Videos/Albums/Artists/
Playlists), search history (localStorage, last 30, removable), suggestions
dropdowns (top bar + screen, arrow-key navigable), playlist detail (Enqueue/
Rename/Delete + per-row menus), favorites/downloads/history/top/local routes,
queue side panel (player toggle + Q key + Open button), home quick-picks grid
with Play/Shuffle. Row/context menus rebuilt to the Compose originals (Play
next, Add to queue, Add to playlist..., download states, Copy link, playlist
remove/move). Every backend-missing action renders the original's empty/disabled
state; no fake data in Tauri mode (mock mode is opt-in dev only).

### Phase D — settings
Nine pages with the original titles/subtitles/ordering: Appearance (Themes &
Scenery), Windows & System (Windows & Startup), Player (Audio & Engine), Audio
effects (Equalizer & DSP), Layout (Sidebar & View), Library & storage (Folders &
Data), Phone transfer (Phone -> PC), Advanced (yt-dlp & Logs), About (Kartik
Langwan). 13 colour schemes, theme chips, 8 accent dots, real 10-band EQ with
the 9 Compose presets wired to equalizerEnabled/equalizerGains/bassBoost/
wideStage/reverb/volumeNormalization/skipSilence/pitch, device picker, cache
tools, yt-dlp tools, creator About card. Settings search + per-section
reset/import/export kept; rows the backend lacks are disabled and labelled.

### Phase E — UI-AUDIT fixes + shortcuts
All 13 CONFIRMED (C1-C13) and 4 SUSPECTED (S1-S4) items from
docs/compare/UI-AUDIT.md fixed; the per-item detail table is in
PARITY.md section 16 (Phase E). Highlights: import type validation (C1), reset
also resets repeat/shuffle/timer/speed (C2), Ctrl+K and / keep the query (C3),
settings-search arrow navigation (C4), .now row highlight on track change (C6),
no re-render under open dialogs (C7), settings rollback (C8), safe hash decode
(C9), dead blur rules removed (C10), shared links try open_link first (C12),
device map refresh before output device saves (S1), menu arrow navigation (S2),
0% download progress treated as valid (S3), trackRegistry/artAccentCache capped
at 2000 (S4). Shortcuts now match Main.kt 315-346: arrows seek +/-5 s,
Up/Down volume +/-5%, Ctrl+arrows next/prev, B cycles the A-B loop
(api.cycleAbLoop -> player_cycle_ab_loop; command confirmed in commands.rs and
API.md). Ctrl+P palette deliberately NOT added — the original has no palette.

### Gates actually run (real output, final round)
- `npm run build` OK: index.html 0.65 kB (gzip 0.37), css 42.34 kB (gzip 9.19),
  event 1.41 kB (0.68), core 2.70 kB (1.11), index js 147.46 kB (gzip 46.29).
  Total gzip 57.64 kB vs 64 kB budget (44.0 + 20): PASS (+13.64 from baseline,
  within +20).
- `node scripts/audit.mjs` ALL PASS (invoke names vs commands.rs + API.md, 13
  scheme contrast pairs, CSP checks).
- `K4_PORT=1421 node scripts/smoke.mjs` 37/37 PASS (incl. settings search 'eq'
  jump to Audio effects, 2nd Tab = sidebar Home nav, queue rows kept on
  #/queue, reduced-motion 0.001s, reduced-transparency backdrop none, no
  inline handlers, no console errors, idle rAF = 0).
- `K4_PORT=1421 node scripts/shots.mjs` regenerated 29 shots into ui/shots/
  (home, discover, row-menu, search, search-results, search-link, library,
  playlists, playlist-favorites, playlist, queue, now-playing,
  settings-appearance/-system/-player/-effects/-layout/-library/-transfer/
  -advanced/-about, settings-search, settings (alias), light-home, light-library,
  light-now-playing, light-queue, light-settings, light-settings-library).
  shots.mjs' stale light-settings-privacy entry (page renamed to library in
  Phase D) fixed to light-settings-library.png.

### Honest gaps (why the UI still differs)
- No Poppins file ships in the repo (see Phase B): font stack falls back to
  Segoe UI/system-ui unless the user drops poppins into ui/public/fonts.
- Music island, background scenery engine, kinetic lyrics view, phone-transfer
  QR, yt-dlp self-update button, startup auto-registration, Discord presence,
  backup/restore of the .db, and the 'Import color.ini' file picker are backend
  gaps (API.md has no command) — the UI shows the original's disabled state.
- Start radio / Go to album / More-from-artist row-menu entries exist in the
  Compose menu spec but resolve through home/album data the v1 backend does not
  expose; they stay hidden rather than fake.
- N remains next-track (original uses Ctrl+arrows only); B now matches the
  original's A-B loop.
- Verification method: Playwright-driven smoke + shots against the dev server
  in mock mode; real backend (Tauri shell) behaviour is type-checked and
  contract-checked via audit.mjs, not run end-to-end here.

## 2026-12-14 — UI-AUDIT-2 fix pass (windows-tauri/ui only)

Source: docs/compare/UI-AUDIT-2.md (14 CONFIRMED + 9 SUSPECTED). Every finding was
re-verified against the current code before fixing. Files changed: ui/src/main.ts,
ui/src/api.ts, ui/scripts/smoke.mjs. No other files touched; no network; strict CSP
kept (no inline handlers, delegated listeners only).

CONFIRMED — fixed:
- C1 play/shuffle skipped the first song: `play-builtin`, `play-ctx`/`shuffle-ctx`
  now pass the FULL list (`api.playTrack(items[0], items)`); playTrack already
  derives startIndex from the track's queue position (main.ts doAction).
- C2 built-in playlists offered Rename/Delete + per-row playlist actions:
  `customPl` now requires `!builtIn` (main.ts screenPlaylist); defense in depth in
  api.ts — rename/delete/remove/move reject non-numeric ids before invoke.
- C3 EQ switch did not reveal sliders: the 'switch' action now re-renders when
  `key === 'equalizerEnabled'` (main.ts).
- C4 `settings.accent` interpolated unescaped: esc() on the color input, import
  validator accepts only '' or #rgb/#rrggbb, and applySettings gates the CSS
  `--accent` property on the same hex check (main.ts).
- C5 Reset-all / Library-section reset wrote the mock default folder: DEFAULT_
  SETTINGS.libraryFolders is now []; both reset paths keep the user's folders
  (never re-approves a fake path; reset dialog's "your music is not touched" holds).
- C6 import applied unclamped EQ/pitch to the live mpv chain: import now clamps
  equalizerGains to ±12 (via gainsFromCsv), pitch to 0.5–2, speed to 0.5–2 before
  saveSettings; getSettings clamps pitch (mock + tauri branches) in api.ts.
- C7 Downloads screen never refreshed: the download-done handler now also renders
  on `route.name === 'downloads'` (the old condition only matched the playlist route).
- C8 EQ fill frozen while dragging: the data-eq input branch now calls rangeFill.
- C9 duplicate suggestion dropdown on #/search: `sugSource` ('top'|'screen') tracks
  the opener; paintSugDrop paints only that host and clears the other.
- C10 Space auto-repeat strobing: `!e.repeat` guard on the Space case.
- C11 queue-move inflight-key leak: once() releases via doneOnce even when the
  bounds/player guard short-circuits.
- C12 scroll capture closed the device menu mid-scroll: capture listener ignores
  scroll events whose target is inside #rowMenu/#deviceMenu.
- C13 Escape refocused the wrong search input: refocus follows sugSource.
- C14 Ctrl+K / Ctrl+, (and F11) behind a modal: `$('dialog[open]') && key !== Escape`
  guard moved to the top of the keydown handler; Escape still closes dialogs.

SUSPECTED — fixed (the cheap, verifiable ones):
- S2 audio devices never re-enumerated: getAudioDevices retries ensureDeviceMap in
  the background (5 tries, non-blocking) while the list is empty; opening the device
  menu calls api.refreshDevices() and repaints only if the list changed.
- S3 enqueue did N serial IPCs with no double-submit guard: new api.addTracksToQueue
  batches player_add_to_queue in 500-item chunks (mock appends once); the three
  Enqueue actions are wrapped in once() guards.
- S5 tampered k4.searchHistory crashed Search: parse now filters to strings, capped
  at 30; junk entries dropped, valid ones kept.
- S7 settings-search index missed "Start minimized", "Sync accent with artwork",
  "Music island", "Navigation position": four SET_INDEX entries added.
- S9 failed save left optimistic control state: saveSettings' catch now re-renders
  (guarded so an open modal is never re-rendered underneath).

SUSPECTED — deliberately skipped, with reasons:
- S1 (Ctrl+K focus race): not reproducible in mock mode (render completes within
  microtasks, before the rAF fires); the fix touches the focus-restoration machinery
  and cannot be honestly verified without a slow real backend — left as-is.
- S4 (ArrowUp/Down volume vs. virtual-list focus): the audit itself notes this is
  plausibly intentional Main.kt parity; changing it would alter keyboard behaviour
  beyond the audit's evidence — left as-is.
- S6 (getLibrarySorted 'duration' type): latent only — no caller sends 'duration'
  to the backend (duration sorting is client-side; the only getLibrarySorted call
  uses 'playTime') — no behaviour change to make.
- S8 (mood-tile contrast, mock preview only): real but cosmetic and mock-only;
  fixing it changes the designed look of the tiles (a parity/design decision), so
  deferred to the design owner rather than slipped into a bug-fix pass.

Smoke assertions added (scripts/smoke.mjs, mock mode): 34 new checks — C1 (Play on
home quick picks + favorites starts at item 0, first song kept in queue), C2 (no
Rename/Delete/pl-row on favorites, still present on a custom playlist), C3 (EQ
sliders appear in place), C8 (--fill follows the thumb, dB label), C6 (import
clamps gains/pitch, rejects wrong-shaped arrays), C4 (import drops non-hex accent;
tampered stored accent injects no markup), C5 (section reset and Reset-all keep
D:\Real\Music; Reset-all proven real by scheme reverting), C7 (Downloads refreshes
when a download completes), C9 (screen suggestions only, no top-bar duplicate),
C13 (Escape refocuses #screenSearch; in-page 10 ms polling because headless
rendering does not issue rAF frames while idle), C10 (synthetic OS-style repeats:
exactly 1 toggle), C12 (menu-internal scroll keeps the menu; outside scroll closes),
C14 (Ctrl+K / Ctrl+, ignored behind the reset dialog; Escape closes it), S7 (4
needles), S5 (tampered history: no crash, junk dropped, strings kept), S3 (Enqueue
adds exactly 800). Not smoke-asserted: C11 (edge is unreachable through the UI —
the move buttons are disabled at the bounds; fixed in code), S2/S9 (tauri-only /
failure-path — not triggerable against the mock backend).

Verification actually run (real output):
- `npm run build` (tsc --noEmit + vite build): OK. Bundle gzip: css 9.19 kB +
  js 46.94 + 1.11 + 0.68 kB + html 0.37 kB = 58.3 kB ≤ 64 kB.
- `node scripts/audit.mjs`: ALL PASS (13 scheme contrast pairs, invoke names/args
  vs commands.rs + API.md, events).
- Dev server: a stale `vite --port 1421` from an earlier session was found
  listening (same project, PID 32748) and was killed; ONE fresh background
  `npx vite --port 1421 --strictPort` was started, used for both script runs,
  then stopped; port verified free afterwards.
- `K4_PORT=1421 node scripts/smoke.mjs`: 70/70 PASS, exit 0 (twice: the first full
  run caught one bad test-harness assumption — rAF polling stalls in headless —
  fixed in the test, not the app; second + third runs clean).
- `K4_PORT=1421 node scripts/shots.mjs`: 29 shots regenerated, no pageerrors.

Honest gaps: the Tauri (real-backend) paths fixed here — C2's serde guard, C6's
backend-visible clamps, S2's re-enumeration, S3's chunked IPC — are type- and
contract-checked (audit.mjs, API.md) but were NOT exercised end-to-end against the
Rust shell in this session; the smoke suite runs in browser mock mode by design.

2026-12-14 — UI-AUDIT-2 follow-up: C13 ghost-suggestion root cause + fix

User-reported: `C13: Escape from a suggestion refocuses #screenSearch (got #)`
failed consistently in the full smoke run (69/70 others passed) while a standalone
repro passed. Temporary diagnostics the user had added to scripts/smoke.mjs
(INFO C13 pre-state / window.__c13 / INFO C13 diag) captured the failing state:
8 suggestion items still painted, Escape no-op, focus left on the .sug-item
button (activeElement id '').

Root cause (REAL product bug, not test state): `runSearch` (src/main.ts ~713)
set `sugOpen = false` WITHOUT repainting and WITHOUT invalidating the in-flight
suggestion fetch. The on-search typing flow schedules the suggestion paint at
+220 ms (fetchSuggestions debounce) and the search submit at +320 ms
(searchDebounce). When the paint wins, runSearch then flips sugOpen to false but
leaves the painted drop on screen as a ghost — and both closers (the Escape
branch ~2488 and the pointerdown-outside handler ~2237) are gated on `sugOpen`,
so the ghost could never be dismissed; Escape fell through to the `typing`
blur. The smoke run hit this deterministically because its C9 step types 'mon'
and the C13 step starts after the 320 ms submit; the standalone repro "passed"
only by acting inside the 100 ms window. Second latent path fixed at the same
time: an in-flight api.suggestions response could re-open/paint the drop after
runSearch had closed it (its stale guard did not know about runSearch).

Fix (src/main.ts, runSearch, after `sugOpen = false`):
  window.clearTimeout(sugDebounce); sugSeq++; paintSugDrop()
— cancels the pending suggestion fetch, invalidates any in-flight one (the
fetch's `seq !== sugSeq` guard now sees it stale), and repaints the (now empty)
drop, which also re-syncs aria-expanded. Safe at all three runSearch call
sites (typing debounce, render-on-navigation, search-retry): paintSugDrop is
null-safe and each site has the hosts mounted.

Test rewrite (scripts/smoke.mjs, C9+C13 block): the fix shrinks the drop's
on-screen life to the 100 ms between the 220 ms paint and the 320 ms submit,
so `page.waitForSelector('#sugList .sug-item')` (rAF-based polling, which
stalls on an idle headless page) could no longer observe it — caught on the
first re-run as a smoke crash, fixed in the test, not the app. Both checks now
poll on a 10 ms `setInterval` inside one `page.evaluate` (timers run even when
no frames are produced): wipe both suggestion hosts, type, resolve on the
FIRST fresh paint (any painted item implies sugOpen=true by construction;
Chromium runs due timers in due order so a poll tick always lands between the
220 ms paint and the 320 ms submit). Assertions: C9 counts both hosts at the
fresh-paint moment; NEW C13 assertion that the 320 ms search submit clears the
painted drop (fails by timeout without the product fix); C13 Escape dispatch →
focus id must be 'screenSearch' AND the input really focused AND 0 items left.
All user diagnostics removed (grep for __c13/INFO C13/escDiag: no matches).
No sleeps anywhere in the block.

Gates (real output):
- `npm run build`: OK, built in 487 ms. Bundle gzip: css 9.19 kB + js 46.95 +
  1.11 + 0.68 kB + html 0.37 kB = 58.3 kB ≤ 64 kB (unchanged, fix is 5 lines).
- `node scripts/audit.mjs`: ALL PASS.
- Dev server: ONE background `npx vite --port 1421 --strictPort` (port was
  free; a foreign listener holds 1420, PID 25936 — untouched), used for all
  script runs, then stopped via tools.process.stop; netstat confirms 1421 free
  afterwards and only the pre-existing 1420 listener remains.
- `K4_PORT=1421 node scripts/smoke.mjs`: 72 PASS / 0 FAIL, exit 0, three
  consecutive runs (first re-run crashed at the C9 waitForSelector described
  above; after the test rewrite, three clean runs).
- `K4_PORT=1421 node scripts/shots.mjs`: 29 shots regenerated, no page errors.

## 2026-12-14 — Integrator summary: Rust/Tauri port, Android redesign, audits (main session)

Done (all local; nothing pushed/published; local git commits only, latest 73e651b):
- Windows Tauri v2 / Rust port in `windows-tauri/` (backend `src-tauri`, UI `ui`), shared crate `rust-core/` (k4-core), Spotify Premium PoC `windows-tauri/spotify-poc/` (librespot; runtime NOT verified, audio-key issue librespot #1649 still open per AUDIO-KEY-STATUS.md).
- Android UI redesign T1-T6 + settings search (67/67 rows) + regression/runtime-review fixes; Windows Kotlin app audited and fixed (StreamCache etc.).
- Toolchains installed ONLY inside the repo: `.tools/` (rustup+mingw windows-gnu, Android SDK 37 + NDK 29 + CMake 4.1.2, Gradle home, original zip extract, libmpv download that was never executed). `local.properties` points sdk.dir at `.tools/android-sdk`.

Verification actually run by the integrator (real results):
- `cargo test --lib` (src-tauri): 83 passed; `cargo clippy --lib --tests -- -D warnings`: clean.
- `rust-core`: `cargo test` 97 passed (104 with `--features ffi`), clippy clean; `spotify-poc`: 7 tests, clippy clean.
- `./gradlew -p windows test`: 79 tests, 0 failures, 5 skipped.
- `:app:assembleDebug :app:testDebugUnitTest :app:lintDebug`: BUILD SUCCESSFUL, 147 unit tests, 0 failures (2 skipped), lint 0 errors (416 warnings, mostly MissingTranslation/UnusedResources, pre-existing).
- Tauri UI: `npm run build` OK (gzip ~58 kB), `scripts/audit.mjs` ALL PASS, `scripts/smoke.mjs` 72/72 PASS (two consecutive runs), shots regenerated.
- Release builds: `release-artifacts/K4Audio-tauri.exe` (windows-gnu, 5.4 MB, sha256 in SHA256SUMS.txt) and `K4Audio-android-debug.apk` (debug-signed, 58.8 MB). The exe was launched once for 8 s (earlier build): starts, SMTC session ready, queue restored; libmpv-2.dll absent so no audio.

NOT verified / deferred (honest):
- No device/emulator run of the APK; Room migration upgrade paths, Android 14 FGS behaviour, on-device UI feel untested. No emulator installed in `.tools/android-sdk`.
- Tauri exe: no MSVC toolchain here, so the shipping build is windows-gnu; real WebView2 CSP/blur cost, SMTC cover/timeline, media keys, audio filters, libmpv playback all unverified at runtime. libmpv-2.dll is NOT bundled (pinned SourceForge build returned 403; a community GitHub build was downloaded to `.tools/mpv/` but execution was blocked by the auto-mode classifier and not run). Linker warning: `.rsrc merge failure: multiple non-default manifests` (mingw).
- Spotify full-track playback (librespot) never run: needs the user's own Premium OAuth login; may fail with `audio key error 0 1`.
- Backend gaps shown as disabled rows in the new UI (no API.md command): music island, background scenery, kinetic lyrics, phone-transfer QR, yt-dlp self-update, startup registration, Discord presence, .db backup/restore, color.ini import. Poppins TTF not present in repo (system fallback).
- Provider limits hit during the session: OpenCode free (DeepSeek/Muse) and Codex (until 2027-01-13) exhausted; remaining work ran on Mistral Vibe (GLM 5.3 Flash) with integrator verification.
- Process notes: Mistral agents were switched to auto-approve mid-session; scope was enforced by prompts only. One reviewer attempted a scratch write in the repo's parent folder (never created). The 8 s exe run wrote to the user's real `%APPDATA%\K4 Audio` (normal app data dir).

## 2026-12-14 — Tauri backend GAP commands: startup, color.ini import, library backup/restore, yt-dlp version check

Done (scope: only `windows-tauri/src-tauri/src/**` + `windows-tauri/API.md` edited; exe/DLLs not run, no network beyond the pre-existing cargo registry cache, no `cargo build --release`):
- New module `src/system.rs`: (1) startup registration — HKCU Run key `K4Audio` via lazy advapi32 FFI (`RegCreateKeyExW`/`RegOpenKeyExW`/`RegSetValueExW`/`RegQueryValueExW`/`RegDeleteValueW`/`RegCloseKey`, same lazy-load shape as `smtc.rs`); value is `"<exe>" --startup` exactly like Kotlin `StartupManager.startupCommand` (it is `--startup`, NOT `--minimized` — `Main.kt` combines `--startup` with the start-minimized setting). (2) `color.ini` parser ported from Kotlin `ColorSchemes.parse`/`build` (sections, `;`/`#` comments, `#RRGGBB[AA]`, key normalisation, main/text requirement, lerp defaults) + BOM/CRLF, 64 KiB cap, colours returned as all 15 Spicetify keys plus the UI tile aliases `bg`/`line`/`card`/`accent` (`#rrggbb`) and a `light` flag. (3) backup-bundle build/parse/validate + backup-path validation (absolute local only; relative/drive-relative/UNC/verbatim/`..`/root-only refused) + settings secret stripping (`token`/`secret`/`password`/`api_key`/`apikey`/`authorization`/`private_key` key fragments, recursive).
- `src/library.rs`: `export_library_value`/`import_library_value` (count-capped in the bundle parser: 100k songs/10k playlists/500k memberships/100k history; import de-dupes songs/playlists/memberships, drops empty-id songs, traversal download names and non-https pins, trims history to 1000, keeps the previous library as `library.json.bak`, atomic write with in-memory rollback on failure; `sanitize_loaded` gained the same dedupe for playlist ids/downloads/pins/history so plain loads are hardened too).
- `src/resolver.rs`: `yt_dlp_version()` (bundled tool `--version`, same spawn/drain pattern as `yt_dlp_once`, kill_on_drop, 10 s) + pure version parsing/numeric dotted compare.
- `src/commands.rs` + `src/lib.rs`: six new `#[tauri::command]`s registered in `generate_handler!` — `startup_get`, `startup_set`, `scheme_import` (persists merged-by-name into settings.extra `importedColorSchemes`, max 8, cap-overflow rejects without persisting), `library_export`, `library_import`, `ytdlp_version` (fixed GitHub latest-release URL, 10 s, no auth, response body never logged; failures degrade to `null`, never downloads). All errors reject as `String`; no `unwrap`/`expect` outside `#[cfg(test)]`; no `#[allow]` added.
- `windows-tauri/API.md`: `ImportedScheme`/`YtdlpVersion` types, the six command rows with arg/return shapes and limits, System-integration startup bullet, Deferred updated (yt-dlp self-update still deferred; only the check exists).
- Deliberately NOT done (out of scope): Discord presence, music island, scenery, kinetic lyrics, phone transfer; yt-dlp binary updating; a native file dialog (UI passes a text path).

Verification actually run (project-local Rust via `.tools/env.sh` equivalents in PowerShell, in `windows-tauri/src-tauri`):
- Baseline before edits: `cargo test --lib` → 83 passed.
- After edits: `cargo test --lib` → **98 passed; 0 failed** (15 new tests: startup quoting/exe validation, color.ini BOM/CRLF/comments/defaults/ARGB/text-only/junk/oversize, scheme merge cap + sanitisation, backup path rules, bundle round-trip/secret-strip/format-version/count rejection, library import dedupe+`.bak`, yt-dlp version parse/outdated compare, export overwrite-guard path equality).
- `cargo clippy --lib --tests -- -D warnings` → clean (exit 0). `cargo check --lib --tests` → exit 0. (Exit codes verified explicitly; the PowerShell `2>&1 | Select-Object` pipeline alone reported a spurious 1 on the baseline run.)
- NOT run, honestly: the app exe, the registry FFI against a real HKCU, a real `yt-dlp --version` spawn, and the GitHub API call (unit tests cover only the pure logic around them; registry/spawn/network paths are untested at runtime — the integrator's release build + manual smoke must cover them). `cargo build --release` not run, per instructions.

## 2026-12-14 — Tauri UI wiring for the 6 system commands (startup, color.ini, backup/restore, yt-dlp check)

Done (scope: only `windows-tauri/ui/` edited — `src/api.ts`, `src/main.ts`, `src/style.css`, `scripts/audit.mjs`, `scripts/smoke.mjs`; no `index.html` change needed):
- `api.ts`: `ImportedScheme`/`YtdlpVersion` types + strict `sanitizeImportedSchemes` guard (known keys only, `/^#[0-9a-f]{6}$/i` values lowercased, core tokens derived from bg/main·line/text·accent/button when absent, dedupe by name, cap 8, applied in `getSettings` mock+Tauri and on `saveSettings`); six methods `getStartup`/`setStartup` (`startup_get`/`startup_set`), `importSchemes` (`scheme_import`, returns sanitized), `exportLibrary`/`importLibrary` (`library_export`/`library_import`), `ytdlpVersion` (`ytdlp_version`, null-degrading). Mock mode implements all six deterministically: startup persisted in localStorage (`k4.mock.startup`, `k4.mock.startupFail=1` forces rejection for the rollback test), a minimal color.ini parser mirroring the Rust defaults, backup-path validation mirroring `validate_backup_path` (absolute local drive path, no `..`/UNC) with export→import round-trip via `k4.mock.backupPath`, yt-dlp `2026.08.19`/`2026.08.19` up-to-date.
- `main.ts`: Windows & System “Start with Windows” switch (loads `startup_get` on opening the page, optimistic toggle with rollback + toast on failure, matching Kotlin `StartupManager` behaviour); Appearance “Import color.ini” via `<input type=file accept=.ini>` read with `FileReader` → `scheme_import`, imported schemes rendered as extra tiles next to the 13 built-ins (same picker/grid), applied through inline CSS variables (`--bg/--panel/--panel2/--text/--sub/--accent/--accent-ink/--danger`, hex-validated, `light` drives `data-theme`), persisted via settings `importedColorSchemes`, with a delete-imported (×) action that reverts an active deleted scheme to K4 default; every dynamic string through `esc()`; Library “Back up library”/“Restore library” with one absolute-path text field and a `#dlgRestore` confirm dialog warning the current library is kept as `library.json.bak`, success/error toasts; Advanced “yt-dlp” row with a Check button showing installed/latest/outdated (no update/download button — the backend command is read-only by design). Settings-JSON import now also validates `importedColorSchemes`.
- `audit.mjs`: added an explicit assertion that all six commands are used by the UI and exist in `commands.rs` + `API.md`. `smoke.mjs`: added assertions for startup toggle+persist+rollback on mock failure, color.ini tile addition, hostile scheme-name escaping, imported-scheme CSS-variable application + persistence across reload + delete, relative-path backup rejection, backup→restore-dialog→restore flow, and yt-dlp check text with no update button.

Verification actually run (real output):
- `npm run build` OK: gzip total 61.93 kB ≤ 64 kB budget (js 50.49 + css 9.28 + event 0.68 + core 1.11 + html 0.37; one TS error on the tile union was fixed by annotating `SchemeTile[]`).
- `node scripts/audit.mjs` → ALL PASS (commands rs=70, api.md-table=70, ui-used=53; all 6 system commands wired; arg keys ok; 13 schemes AA ok).
- Vite started in background as `node node_modules/vite/bin/vite.js --port 1421` (port free beforehand; HTTP 200). First smoke attempt crashed at a reload with `ERR_CONNECTION_REFUSED` because my shell timeout (30 s) SIGTERM’d that Vite — not a code failure: every new assertion up to delete-imported had already passed. Re-ran with a long timeout: `K4_PORT=1421 node scripts/smoke.mjs` → all PASS, **twice** (including all 15 new assertions, ending “no console/page errors (0)”).
- `K4_PORT=1421 node scripts/shots.mjs` → 29 screenshots regenerated with sizes printed, no page errors.
- Vite stopped by PID only (verified via `netstat` + Win32_Process command line `node_modules/vite/bin/vite.js --port 1421`, node PID 18956); no listener remains on 1421 (TIME_WAIT only).

NOT verified / deferred (honest):
- Real Tauri/WebView2 runtime not exercised: the six Rust commands (registry FFI, bundle file I/O, GitHub/yt-dlp spawn) were verified only through the mock and the static audit, not against a running `src-tauri` build.
- yt-dlp self-update stays “not available”: only the read-only `ytdlp_version` check exists, so the UI shows check results and no update/download button.
- Imported-scheme token derivation for `--panel` uses `sidebar`; schemes whose sidebar equals main will have panel == bg (cosmetic, matches the available Spicetify keys).

## 2026-12-14 — Logging hygiene: privacy scan F4-F7 (Windows Kotlin + Android)

Scope: only `docs/compare/PRIVACY-SCAN.md` findings F4-F7; F1/F8 and every ui/ file untouched. No network.

Changed (fixed):
- F4+F6 one central guard: `windows/src/main/kotlin/com/k4music/desktop/AppLog.kt:18-19` now runs every message through `String.redactedUrlQueries()` and every throwable through `Throwable.redactedStackTrace()` (shared `core/data/src/main/kotlin/com/k4music/core/data/utils/Bytes.kt:13`; the windows build already syncs that file, `windows/build.gradle.kts:42-44`), so URLs lose `?query` (tokens, user searches) and legacy `saavn:<url>?token=` ids are cut before they reach `%APPDATA%\K4 Audio\logs\k4audio.log` or stderr.
- `Bytes.kt`: added `String.redactedUrlQueries()` (the existing regex, now reusable); `redactedStackTrace()` delegates to it. Android callers see the same output.
- F5 basenames only in desktop logs: `data/LocalMusic.kt:65` (`path.name`), `data/Maintenance.kt:71` (`target.name`), `:148-149` (`rollback?.name`; the user-facing message at :152 is also logged, so it was aligned), `player/DownloadIndex.kt:18` (`source.name`). `Maintenance.kt:125` already used `rollback?.name` and was left as is.
- F7 (non-ui Android) raw throwable logs now redacted: `utils/Credentials.kt:44-46` (credential errors), `MainApplication.kt:170,488,763-767` (background coroutine handler, external intent handling, yt-dlp upgrade), `utils/CrashGuard.kt:33,38,73` (crash handler, logcat line and the local `crashes.log` entry), `utils/Nothing.kt:28,75,87,96,112` (one `logFailure` helper), `utils/ExoPlayer.kt:264-266` (opt-in retry logging), `utils/Utils.kt:182-186` (Innertube playlist continuation).

Deliberately not changed:
- `providers/lrclib/LrcLib.kt:160` stays `printStackTrace`: plain-JVM provider without the core:data dependency, `logging=false` by default, and it only logs lyric parse errors (no URL).
- ui/ files stay untouched per scope: `ui/screens/player/Lyrics.kt:266,720`, `ui/screens/localplaylist/LocalPlaylistSongs.kt:390`, `ui/screens/settings/OtherSettings.kt:288`, `core/ui/.../Typography.kt:79`.

Verification actually run:
- New `windows/src/test/kotlin/com/k4music/desktop/AppLogRedactionTest.kt`: logs a `saavn:https://…?token=…` message plus an IOException carrying a URL and asserts the token/query appear nowhere in `AppLog.file`, while message and frames stay readable. Filtered run: 1 test, 0 failures.
- `GRADLE_USER_HOME=$PWD/.tools/gradle-home; ./gradlew.bat -p windows test --no-daemon --console=plain` → BUILD SUCCESSFUL in 38s; test-results XML: 29 classes, 80 tests, 0 failures, 0 errors, 5 skipped (baseline 79 + the new test).
- Android: NOT built here (integrator builds); app/ edits were reviewed by hand only. Android unit tests/lint/assemble not run by this task.

## 2026-12-14 — Integrator addendum: backend gaps wired, parity + privacy audits, artifacts rebuilt
- New Rust commands (src-tauri/src/system.rs): startup_get/startup_set, scheme_import, library_export/library_import, ytdlp_version (read-only). `cargo test --lib` 98 passed, clippy clean. UI wired (Windows & System startup switch, color.ini import tiles, library backup/restore dialog, yt-dlp check row); audit ALL PASS (70 Rust commands == 70 API.md rows, 53 used by UI), smoke 87 PASS twice, bundle gzip 61.9 kB.
- Android feature-parity audit vs original (docs/compare/ANDROID-FEATURE-PARITY.md): LOST = 0 (64/64 settings rows, 8/8 tabs, 11/11 routes, 7/7 manifest components, 12/12 permissions; 3 string relabels intentional).
- Privacy scan (docs/compare/PRIVACY-SCAN.md): no telemetry; F4-F7 log-redaction fixed (windows AppLog + Android printStackTrace sites; windows tests 80 pass).
- Android after the redaction edits: `:app:assembleDebug :app:testDebugUnitTest :app:lintDebug` BUILD SUCCESSFUL, 147 tests 0 failures, lint 0 errors / 416 warnings.
- Artifacts rebuilt in release-artifacts/: K4Audio-tauri.exe (5.47 MB, sha256 533675eb...), K4Audio-android-debug.apk (sha256 2c961537...). Still NOT verified at runtime: any exe audio (no libmpv-2.dll), APK on a device, Spotify librespot login. Docs: docs/BUILD-AND-RUN.md.

## 2026-12-14 — Rust app: full audit against the original, missing features, speed, calmer UI

Tested by driving the real release exe (hidden window, muted, sandbox copy of the user's data, WebView2 DevTools protocol), not only unit tests.

Bugs fixed (all were in the Rust port):
- Every direct YouTube link request got HTTP 400 (`x-origin` header), so every song took the yt-dlp route. Song start 3.5-4.4 s -> about 0.6 s.
- YouTube search rows were parsed wrong (artist = "Artist • Album • 4:29", album = "997M plays", no length); this also broke matching for Spotify songs.
- JioSaavn lengths (sent as strings) were dropped. `watch?v=` links were not recognised in the search box. Playback errors were never shown.
- Console window on start and on every yt-dlp call. Old artifact exe missed `WebView2Loader.dll` and the native tools. `cargo build --release` made an exe that looked for a dev server (now a default feature).
- One unavailable video marked the whole network as blocked for 10 minutes. A-B loop could miss B. Play after a failed load while paused did nothing. Waiting for the network blocked all player events. `localFolders` used `,` instead of the original `;`.
- The old library (`data.db`) was never read: now imported once (songs, likes, playlists, history, lyrics, follows, downloads), read-only.

Ported from Kotlin: radio/endless queue, related Home feed, Discover, album/artist/playlist/mood pages, follow/save, lyrics (synced, edit, refetch), SponsorBlock, Discord presence, phone transfer, music island, tags and covers of local files, start minimized, window size, yt-dlp weekly update, update check, clear history, folder/backup dialogs, background styles, accent from artwork.
New: `finder.rs` (other YouTube uploads + SoundCloud when no catalogue has a song), playlist importer (many links, names, CSV/M3U/TXT), link warm-up for next/hovered songs, shell is patched instead of redrawn, queue only sent when changed.
UI: full player and mini player follow the original (`NowPlaying.kt`, `NowPlayingBar.kt`) on the user's request; Home and Settings simplified in plain words.

Verification: rust-core 98 + src-tauri 118 tests pass, clippy clean; UI smoke 89 PASS / 0 FAIL, audit ALL PASS; live runs: playback, radio, effects, downloads, backup, transfer (simulated phone), import, skips. Android: assembleDebug + lintDebug green, 147 tests, 0 failures (no Android source changed in this task).
NOT verified: sound by ear, Discord with the Discord app running, the island on a visible screen, a real phone scanning the QR code, the APK on a device.
Not ported: bottom navigation / hidden nav buttons, four drawn background scenes, taskbar thumbnail buttons, in-app installer update. Direct Spotify audio: no (see AUDIO-KEY-STATUS.md).
- Follow-up same day: Settings split into 17 small pages in four groups (Look, Sound, My music, App) with large rows, on the user's request. Smoke 89 PASS, audit ALL PASS, the Settings menu scrolls on its own and keeps its place; packaged exe rebuilt and opened live, song start times measured again: 0.3-1.3 s.
- Same day, on the user's complaint that the redesign spoiled the app: window put back to the original look, compared with docs/compare/original. Music dock rewritten as a real port of MusicIsland.kt (glass card, springs, cover colour, seek, lyrics; clicks pass through around it) plus the requested volume button; volume now syncs between dock and app. Home shows the four tiles, recent songs, all picks and all shelves again. Original icons (ui/scripts/icons.mjs), top bar, sidebar, rows, backdrop and glass. One search box. Bug fixed: the window opened before its commands were ready, so saved settings and sidebar playlists could stay empty. Files: ui/src/{main,island,cover,icons,api}.ts, style.css, island.css, island.html, src-tauri/src/{island,lib,player,commands}.rs.
  Verified: smoke 90 PASS / 0 FAIL, audit ALL PASS, src-tauri 119 tests pass, packaged exe run hidden: dock volume, mute, play, seek, next, open/fold. NOT verified: the dock on a visible screen with a real mouse, sound by ear.

## 2026-12-15 — Multi-subagent bug sweep + finalization (Rust/Tauri app)

User: continue the last work first (worklog everything), use multiple subagents, fix bugs,
finalize the app. Four read-only subagents ran in parallel (Rust backend audit, Tauri UI
audit, packaging audit, Kotlin↔Rust parity audit). Every finding was re-verified against
current code by the main agent before editing; false positives were dropped (below).

### UI fixes (`windows-tauri/ui/src/{main,api}.ts`)
- `api.resolveLink()` no longer starts playback as a read-path side effect: both
  `open_link` fallbacks removed (a failed Spotify fetch during playlist import hijacked
  playback instead of landing in "missing"). The search result's Play button now calls
  `api.openLink()` explicitly when no track list was fetched.
- Back-button trap fixed: `runSearch(q, openPage)` — only an explicit submit auto-opens
  a playlist/channel page; the mount-triggered re-run on Back stays on Search.
- Settings section resets patch the keys actually on each page: `system` reset now covers
  `startMinimizedOnStartup` + `discordPresence` (was resetting Playback's
  `resumePlayback`); `player` reset covers only its own page (was also resetting
  Sources/Speed keys); `layout` reset includes `sidebarCollapsed` and syncs the
  localStorage mirror; full reset also resets that mirror (it previously undid itself
  on next init).
- "Match Windows" theme: scheme is derived from the resolved OS mode inside
  `applySettings()` and a `prefers-color-scheme` change listener reapplies live
  (previously stale k4-light/k4-dark after an OS flip).
- Resize handles keyboard-accessible (`tabindex=0` + Arrow keys, same clamps/persistence
  as the drags): sidebar and both side panels.
- Dead code deleted (verified zero emitters/callers): `play-ctx`/`shuffle-ctx` and
  `open-shortcuts` handlers, `api.subscribeOpenLink`, unused P-icons `trash/volX/monitor/shrink`.
- One-line migration: pre-contract `eqEnabled` adopts into `equalizerEnabled` when the
  real key is absent.
- Checked and NOT changed (audit suspicions disproven): speed persistence (Rust
  `player_set_speed` → `set_speed` → `settings.put_one("speed")` persists it, so the UI
  strip is correct); `discordPresence`/`sponsorBlockEnabled`/`startMinimizedOnStartup`/
  `playerDockEnabled`/`islandHideFullscreen`/`hardwareAcceleration` all have Rust readers;
  mock sleep-timer semantics already consistent (both sides null).
- The trailing `.spacer`/`a.btn`/creator CSS from the previous session verified
  load-bearing (used by `main.ts` spacer spans, About links, creator card) — kept.

### Rust backend fixes (`windows-tauri/src-tauri/src/`)
- Downloads delete/cancel race: `done` is now notified by a Drop guard inside the task
  (fires on completion or abort-drop), not by `cancel()` up front — `delete()` can no
  longer remove file/index while the aborted task still publishes.
- Local scan: global 10 000-file budget shared across folders (`scan_folder_budget`)
  instead of per-folder caps + late truncation; folders that were not fully read
  (unreadable dir, over-deep subtree, budget spent) no longer feed `prune_local`
  (Kotlin `completeRoots` parity), so a failed read can't delete library rows.
- Player stale-failure guards: `on_failure` re-checks generation before mutating state
  on the paused-clear, recovering, waiting-for-network and `Recovery::None` paths
  (a skip during the ~9 s offline probe no longer marks the new song paused+error);
  `continue_after_queue` rewind branch now also checks `queue_version`.
- Shuffle-off restores the playing occurrence when a song is queued twice;
  `restore()` clears stale `unshuffled`/`radio`.
- EQ gains from settings are finite-filtered and clamped to ±12 (a tampered
  `inf`/`NaN`/huge gain previously broke the whole mpv `af` chain silently).
- Updater install is retryable: existing installer file removed before rename
  (Windows rename onto existing failed every retry after a publisher-check failure).
- YouTube `watch?v=<id>#t=…` fragment handling matches Kotlin `rawQuery`;
  nonce tokens now use the full 62-char alphabet (`v % 62`, was effectively 32 chars).
- Spotify preview is checked before the finder (`other_upload`), Kotlin order — a ready
  preview no longer waits behind search + yt-dlp + SoundCloud.
- Approved local roots capped at 128 (scan parity; `update_settings` re-approves on
  every save, so this also bounds the per-save stat work).
- `library://changed` emitted for empty-playlist creation and for prune deletions
  (API.md: every mutation emits).
- Checked arithmetic on file/remote-supplied values: play-time accumulation, pin age,
  playlist positions, Kugou duration diff (saturating/checked).
- Backup secret-strip also catches hyphenated `api-key`/`private-key`.
- Discord: an `ERROR` reply no longer marks presence sent (retried next loop);
  transfer accept errors back off 50 ms instead of busy-spinning;
  TLS client builders fail with a clear startup message instead of a context-free
  panic in the `Client::new()` fallback; app-build failure also writes the log file
  (stderr is invisible under the GUI subsystem).

### Packaging / config / docs
- `tauri.conf.json`: asset-protocol scope `[]` → `["**"]`. Verified in the tauri-2.13.1
  source: with an empty scope nothing is allowed, so pre-existing local covers and a
  Kotlin-era `backgroundImage` were silently denied (runtime `allow_file` only covered
  picked/extracted files). Only this app's own CSP-locked UI can request assets.
  CSP `img-src` gained `https://*.sndcdn.com` (SoundCloud covers were blocked).
  `WebView2Loader.dll` added to `bundle.resources` (+ copied into `windows-tauri/native/`).
- `API.md`: corrected false statements — local scan does read tags/covers (lofty);
  resolver order now includes the finder step; tray menu includes Mute; the
  "Not ported" list was wrong in four bullets (bottom nav, drawn backgrounds, taskbar
  thumbnail buttons, in-app installer update **are** ported) and now lists only the
  real gaps (below).
- `docs/BUILD-AND-RUN.md` §2.2/§3 rewritten to the actual portable-folder layout
  (`release-artifacts/K4Audio-Windows/`), with real native-tool hashes; the old text
  described a `K4Audio-tauri.exe` that does not exist and claimed libmpv was unbundled.
- Release exe rebuilt (`cargo build --release` after `touch build.rs` so the current
  UI embeds; the shipped exe predated the island-restore/CSS session) and copied to
  `release-artifacts/K4Audio-Windows/K4 Audio.exe` (8,249,856 bytes, sha256
  `ea1e1fc0…998c` in `SHA256SUMS.txt`, now also covering the three DLLs).

### Verification actually run
- `cargo test --lib` (src-tauri) → **125 passed, 0 failed, 1 ignored** (incl. extended
  video-id fragment cases). `cargo clippy --lib --tests -- -D warnings` → clean.
- `rust-core`: unchanged this session; last recorded run 98 passed + clippy clean stands.
- UI: `npm run build` PASS; `node scripts/audit.mjs` ALL PASS (97 commands == API.md);
  `node scripts/smoke.mjs` → **97 PASS / 0 FAIL**, exit 0 (vite on :1421 started and
  stopped by PID; port verified free after).
- Release build: `cargo build --release` EXIT=0 (8m 28s; only the known mingw
  `.rsrc` linker warning). New exe launched: alive after 8 s, log shows mpv ready,
  SMTC ready, queue restored (one restored stream answered 403, normal recovery path).
- NOT verified honestly: sound by ear, dock on a visible screen with a real mouse,
  Discord with the Discord app running, a real phone scanning the QR code, the APK on
  a device. Mock-mode smoke does not exercise the real-backend paths changed here
  (resolveLink/play-link, reset patches against Rust settings) end-to-end.

### Deferred (with reasons — the upcoming list)
- NSIS installer: still not built (`tauri build`); the portable folder is the shipped
  Windows artifact. README's download table still describes the last published
  v2.14.27 Kotlin release — rewriting it waits for an actual release decision.
- Pinned libmpv (`f40293dc…`) still unobtainable here (403); the community build in
  `native/` (hash above) is what ships and is what live runs used. No fetch script
  for `windows-tauri/native/` yet — a clean clone must copy the tools manually.
- `emit_state` queue-version interleaving can briefly emit a stale queue
  (self-heals on the next emit); serializing emits was judged not worth the lock risk.
- Settings write lock is held across fsync while player paths read settings under the
  player lock (contention only, no cycle found); needs a save-mutex refactor.
- Local scan re-reads every file's tags each scan (Kotlin caches size+mtime
  signatures); mitigated by the shared budget but still O(library) per scan.
- Mock-mode divergences (queue-clear keeps current track, next/previous wrap) left
  as-is: mock is a dev preview and smoke expectations encode current behaviour.
- rust-core FFI `catch_unwind` guard cannot work under release `panic = "abort"`;
  needs a profile decision before the Android FFI ships.
- Real remaining Kotlin gaps (parity audit): `--wait-for-pid` restart, Kotlin dev CLI
  modes, DWM dark caption/AppUserModelID, staged `.db` restore semantics (Rust merges
  immediately), renamed settings keys not adopted cross-app (`microAnimations`,
  `themeMode` casing, `accentColorHex`/`colorScheme`/`glassmorphism` stale copies),
  hardware-acceleration status/restart/crash-guard UI, update cancel-on-dismiss.
- No version bump, no GitHub push (per AGENTS.md).

## 2026-12-15 · Windows Tauri audit against the original Kotlin ZIP

- Verified the original ZIP by SHA-256 and matched 86 extracted Windows Kotlin source/test files byte for byte. The checked-out Kotlin sources differ from the archive in 19 files. Recorded the comparison, fixes and remaining gaps in `docs/compare/TAURI-PORT-AUDIT-2026-12-15.md`.
- `windows-tauri/src-tauri/src/{browse,commands,discord,lib,library,paths,player,settings,state}.rs` and `windows-tauri/API.md`: paged filtered search, ordered queue snapshots without repeated copies, cold-start link handoff, atomic replacement and settings error reporting, local metadata reuse and indexed scan batches, Kotlin appearance compatibility.
- `windows-tauri/ui/src/{api.ts,main.ts,style.css}`, `ui/scripts/smoke.mjs` and `ui/public/home-headphones.webp`: lazy search tabs, query/navigation race fixes, pagination, keyboard focus, dark theme text contrast, motion setting and generated Home artwork. The local WebP is 12,950 bytes.
- Verification: Rust desktop 128 passed, 0 failed, 1 ignored. Shared core with all features 105 passed. Clippy passed with warnings denied. TypeScript/Vite built, 98 bridge commands and 13 palettes passed audit, and the production UI passed 100 browser checks with zero page/console errors. Room gate passed 96 shared DAO contracts, 24 schema statements and matched schema identity.
- Native Windows checks with an isolated profile: live search on all five tabs and live continuations for four, repeat local scan with no file rewrite, favorites, playlist creation, library backup, real mpv playback/seek/pause, and paused queue/position and settings restored after a real restart. The final portable folder passed without a native tools override.
- Original archived Kotlin Windows tests: 59 total, 52 passed, 5 skipped, 2 failed. The original synthetic UI probe crashed on Home playback because its test player lacked a coroutine scope. The original signer test found no readable signer. The probe did render its static screens before failing.
- Rebuilt `release-artifacts/K4Audio-Windows/K4 Audio.exe` and updated `release-artifacts/SHA256SUMS.txt`. The executable is 8,285,184 bytes and the folder is 162,648,878 bytes. Compared five artifact hashes and all 143 native files. The release linker emitted the existing resource-manifest merge warning. No version bump or publication.
- Remaining gaps include staged SQLite restore, signed installer and updater handoff, Kotlin graphics-start recovery, shell identity/dev flags and external device integration. Signed installation, real Android QR transfer, live provider audio and Discord were outside the completed runtime checks.

## 2026-12-15 · Windows UI, dock and installer

- Kept the existing K4 artwork and Windows icon. Built-in ImageGen supplied an indigo salt-flat photograph for Blue Hour and an amber analog listening desk for Listening Studio. The two WebP assets total 58,458 bytes. Settings now previews photo presets and retains custom picture selection. The studio image also appears in About alongside the existing creator avatar and verified links to Kartik Langwan’s portfolio and GitHub profile.
- `windows-tauri/ui/src/{main.ts,api.ts,style.css}` and `src-tauri/tauri.conf.json`: queue and playlist handles use pointer capture, highlight valid destinations and remain keyboard-operable. Native file-drop handling is disabled for the main WebView so it does not take over a row move. The browser check reproduced the old HTML drag target failing to remain available.
- `src-tauri/src/{settings,player,commands}.rs`, `API.md` and UI: Repeat now opens explicit mode choices, with the committed Rust setting included in player state. The old button/shortcut advanced the mode each time they were triggered. Kotlin’s persisted Repeat One behavior is preserved when explicitly selected.
- `ui/island.html` and `ui/src/island.{ts,css}`: dock seek, volume and mute are available together, with pointer capture for sliders and a coalesced volume wheel control. Song sharing now supports provider links, native share when exposed, selectable clipboard fallback and title/artist text for local files without sharing their path.
- Production TypeScript/Vite build and bridge/palette audits passed. All 105 browser checks passed, including pointer drag, visible queue titles, explicit repeat, share preview and wallpaper selection. Rust desktop suite passed 128 with one live test ignored, and the shared core passed all 105. Clippy passed with warnings denied. Both public profile URLs returned HTTP 200. Inspected previews of Settings and About.
- Built the 53,930,994-byte unsigned x64 NSIS Setup with Tauri CLI 2.13.1 and updated the portable executable and checksum manifest. Archive integrity passed, the extracted binary matched the optimized build by SHA-256, and the extracted payload contained the uninstaller and native runtime files. The extracted app passed real WebView2 queue drag with visible titles, explicit Repeat One and Off, mpv advancing at end of track with Repeat Off, private local-file sharing, dock volume/mute alongside seek, and clean shutdown in an isolated profile.
- Setup and portable artifacts are local for version 2.14.27. The interactive setup/uninstall flow and distribution signing remain unverified. No release publication. Android and the earlier Kotlin parity gaps were outside this Windows update.

## 2026-12-15 · Home developer profile and listening activity

- Used the supplied Home screenshot as the visual reference. Added the developer identity, Portfolio, GitHub profile and a route to the detailed About page inside the original headphone banner. Home and About share the developer details, link targets and new `ui/public/kartik-profile.webp` avatar. Built-in ImageGen produced an anime-style boy wearing an SK T-shirt, framed by a teal rim on a midnight-indigo circular field. The 192-pixel WebP is 8,664 bytes. The app logo and artwork are preserved.
- Fixed listening activity in `library.rs`, `ui/src/api.ts` and `ui/src/main.ts`. Recorded listens notify the UI, Home refreshes the recently played shelf, recommendations refresh when the last eligible song changes, and clearing history removes old cards and recommendations. Added a History action to the shelf.
- Updated the old Discord developer URL and made Activity confirmation check the parsed command reply and nonce. A rejection or unrelated frame cannot be mistaken for acceptance.
- Queue position updates reuse the previous queue for structural checks. Deferred queue changes refresh once the active dialog closes, so the queue can stay current without replacing dialog content.
- The production UI built and passed 113 browser checks, including the profile avatar, keyboard activation of the new external links, About navigation, live history and recommendation fixtures, drag, repeat and sharing. Inspected captures at 1440×900 and 900×600. The frontend audit matched 98 commands and passed all 13 palette checks. Rust desktop passed 129 tests with one ignored, and shared Rust passed 105. Clippy was clean with warnings denied. The Room parity gate matched 96 contracts and 24 schema statements.
- The isolated Windows app verified native queue drag, explicit repeat settings, automatic end-of-track advance, local file sharing, dock seek/volume/mute and clean shutdown. Real mpv playback produced a history entry and Home refreshed on both recording and clearing it. A local Discord IPC fixture verified retry after a rejected update and the current developer link.
- Rebuilt the unsigned Windows x64 Setup (53,949,879 bytes) and portable executable (8,358,400 bytes) for 2.14.27. Verified all 151 NSIS entries, confirmed the extracted executable matches the optimized build by SHA-256, checked the uninstaller and required runtime files, and refreshed the six artifact checksums. The interactive install/uninstall flow and a live Discord client remain unverified.

## 2026-12-15 · Restart-safe SQLite library restore

- Compared Settings and Maintenance against the archived Kotlin source. Rust previously showed a replacement confirmation for SQLite restores and merged the data instead.
- `legacy.rs`, `library.rs`, `commands.rs`, `state.rs`, `lib.rs` and the Settings UI now support explicit SQLite merge or validated restore. Restore stages a consistent Room v30 read snapshot, preserves playlist IDs and order, and publishes the replacement with matching lyrics only on restart. Cancel leaves the active library intact. The previous library stays in library.json.bak, with its original lyrics file. Device settings, download links and stream pins are retained.
- Native WebView2 checks used a fixture generated from the archived Room schema. They passed staging and cancellation, restart, likes, history, two same-name playlists, persisted lyrics, and a byte-for-byte recovery copy. Explicit merge preserved the existing library. Rust regression coverage passed for committed WAL contents, an unsupported backup version, a failed recovery copy and interruption after publication.
- Optimized playlist membership conversion and normalization. The history limit now matches the existing 100,000-entry JSON bundle limit. Room-only fields without equivalents in the Windows library remain a migration gap.

## 2026-12-15 · WebView2 graphics recovery

- Added a single-instance startup marker and deferred creation of the configured main WebView until the owning process selects its graphics mode. An unfinished GPU startup triggers software graphics, persists the safer preference and shows an in-app notice. The main UI clears the marker after rendering. The one-launch `--software` flag keeps the saved graphics preference.
- Verified native WebView2 process arguments for normal, forced software and recovered startup. Seeded a marker in a fresh test profile and observed the recovery notice, marker removal and the persisted preference. Re-ran native library restore after changing window creation order.
- The desktop test suite passed 130 tests with one live streaming test ignored. Clippy passed with warnings denied. TypeScript and Vite built, 113 browser checks passed with zero page or console errors, and all 102 Tauri commands and 13 palettes passed audit.
- Re-ran native queue drag, explicit repeat, real mpv track advance and listening history, local sharing, dock controls, and the Discord rejection/retry fixture. An intentionally damaged staged restore also left the current library intact and surfaced an error with Cancel restore. Shared Rust passed 105 tests and the Room comparison matched 96 query contracts and 24 schema statements.
- Rebuilt the unsigned x64 Setup (53,963,269 bytes) and portable Windows executable (8,423,424 bytes) for 2.14.27. All 151 installer entries verified, the extracted executable matched the optimized build, and the packaged and portable native resources matched the source payload. Refreshed six artifact hashes. The installed app was left running. Interactive install/uninstall, signing and the updater handoff remain open. No publish or version bump.

## 2026-12-15 · Windows in-app update handoff

- Replaced legacy Kotlin installer selection and flags with the version-matched NSIS x64 path. The registered installation can update from the app when GitHub provides the expected asset, size and digest. Portable copies and Kotlin-only releases use the release page. The command checks the version the user approved.
- Added cancellable download staging, blocked overlapping update attempts and tightened Authenticode status handling. Added an NSIS hook that waits for normal app shutdown before files are replaced. Setup also rejects downgrades.
- The native NSIS fixture compiled and ran with both a live owner and an already-exited owner. Rust coverage exercises release selection, the website fallback, full download digest comparison, corrupted content and cancellation of a stalled body.
- The compiled hook also ran alongside the real player. It waited for the isolated Windows process to exit normally. Relaunching the test profile preserved the paused queue position, favorite and settings. The handoff fixture does not replace installed files.
- Desktop Rust passed 132 tests with one live test ignored. Clippy passed with warnings denied. Production Vite built, 116 browser checks passed with zero page or console errors, and all 103 commands and 13 palettes passed the audit. Verified the installed NSIS registration reads as expected. A read-only GitHub metadata check returned v2.14.27 with the legacy Kotlin Setup asset, so a published NSIS update could not be exercised.
- Rebuilt local Windows 2.14.27 Setup (53,970,630 bytes) and the portable executable (8,431,616 bytes). Verified all 151 NSIS archive entries, the extracted executable hash and 143 native files across Setup, portable and source payloads. Updated six artifact hashes. This build is unsigned and unpublished. Signed in-app install and interactive uninstall remain open.

## 2026-12-15 · Native Windows shell parity

- Added the Kotlin AppUserModelID before the main window opens. The NSIS hook aligns Start menu and desktop shortcuts when they target the installed binary. The Tauri bundle identifier and its data paths stay the same.
- Theme changes now update the real Windows caption, border and text. The main WebView alone can supply validated colors. Forced-colors mode restores the Windows defaults.
- An isolated Setup using the generated installer template installed, updated and uninstalled successfully. Explorer reported the expected property and executable target for both shortcuts on a fresh install and after migrating the former shortcut identity. The uninstaller removed the fixture executable, registration and shortcuts. Existing taskbar pins and interactive setup choices were outside the fixture.
- In a native WebView2 window, DWM accepted the color values for all 13 built-in palettes and a custom color.ini. The dark flag read back correctly for both theme modes, and emulated forced colors cleared all three color overrides. Rust passed 134 tests with one ignored, Clippy passed with warnings denied, and all 116 browser checks passed. The bridge audit covered 104 commands.
- Reproduced a separate JSON backup failure in a disposable Windows profile. When settings.json could not be replaced, the app restored the older playlists and reported success while keeping the newer settings. Logged the partial-restore issue in the parity audit.
- Tested the interactive finish page’s shortcut callback independently by invoking it from an isolated silent fixture. The new desktop shortcut also used the Kotlin shell identity, and the fixture was uninstalled afterward.
- Forced-colors testing also verified that turning forced colors off restores the imported palette. Shared Rust passed 105 tests. The Room gate matched 96 DAO contracts and 24 schema statements.
- Rebuilt unsigned Windows Setup (53,969,261 bytes) and the portable executable (8,439,296 bytes). Verified all 151 archive entries, the extracted executable hash and all 143 native resource hashes. Refreshed six artifact hashes. No version change or publication.

## 2026-12-15 — Deep multi-model audit + REVIEWAGENT.md (report only, no code fixes)

- Ran a read-only deep audit with 7 sub-agents (round 1: Muse-Kotlin, DeepSeek-Tauri, Muse-Parity, DeepSeek-Cross-cutting; round 2 final sweep: Muse missed-features, DeepSeek missed-defects, Muse adjudicator; exact model IDs and session IDs in REVIEWAGENT.md section 1), then a main-agent reviewer pass (dedup, severity adjudication, spot-check re-greps/reads listed in REVIEWAGENT.md Appendix B). Consolidated results in the new REVIEWAGENT.md: register P0x2 / P1x8 / P2x18 / P3x27 / P4x6 (61 items), 11 refuted/corrected draft claims, 62-feature parity counts, README claim-ledger summary, test-artefact/version tables, needs-runtime list, and a fix order. No code was fixed; the audit itself made no code changes.
- Files changed: REVIEWAGENT.md (created), WORKLOG.md (this entry only).
- Verification actually run: no builds, tests, installs, or runtime runs (read-only audit mandate for every agent) — test numbers in REVIEWAGENT.md section 9 are counts of on-disk artefacts read by the agents, not re-executions, and are marked as such (not-run is not pass). Reviewer verification was grep/read-only (Appendix B), including full reads of Links.kt, MainApplication link handling, and rust-core youtube_video_id. Reference zip SHA-256 re-verified against the claimed hash.
- Deferred (with reasons): every fix (fix order in REVIEWAGENT.md section 13); all runtime verification (section 11: device/emulator runs, live providers, signed installer/updater E2E, real-phone QR, and the priority Android Room restore identity-hash device test). No version bump, no GitHub push (per AGENTS.md).

## 2026-12-15 · Close to tray and JSON restore recovery

- Read and rechecked the relevant REVIEWAGENT.md findings. Confirmed the one-way Kotlin library import and missing saved lyrics in JSON export. The Backup UI now explains both. The underlying format conversion and portable lyrics remain open, along with the review’s native tooling, CI and signing findings.
- The installed profile had close-to-tray disabled. The new build defaults fresh profiles to Close to system tray, preserves explicit choices, and only hides the window if the tray is available. Renamed the setting and clarified how to quit. Desktop automation denied permission to use the installed K4 Audio app, so its profile was left as found.
- Native WebView2 integration used an isolated profile and test-only window permissions. Close hid the real main window while mpv playback advanced. A second launch showed the same window, and opting out made Close quit normally.
- Replaced the split JSON restore steps with transaction recovery, retained the previous library, and applied the restored settings to the running player and dock. Windows fault injection covered a blocked settings destination and a failure writing the library recovery copy. Both preserved the active data. A success test restored the settings and library and recreated the dock live.
- Production UI build and all 116 browser checks passed, with no page or console errors. The command audit matched all 104 commands and verified 13 palettes. Desktop Rust passed 137 tests with one live test ignored, including simulated interruptions before and after the commit and the tray preference override. Clippy passed with warnings denied.
- Re-ran the native SQLite stage, cancel, restart and merge workflows against the original Room-schema fixture. Also seeded JSON recovery records on disk and verified the real app restores the prior settings before commit and keeps the updated settings after commit.
- Rechecked REVIEWAGENT.md R-P0-1 and R-P0-2 in the actual Windows app. A Rust edit after Room import left the original SQLite database byte-for-byte unchanged. A fresh JSON export included a fixture song but excluded its saved lyrics. Shared Rust passed 105 tests, and Room parity matched 96 DAO contracts and 24 schema statements.
- Rebuilt unsigned Windows Setup (53,981,985 bytes) and the portable executable (8,460,288 bytes). Verified all 151 Setup entries, the extracted executable and 143 native resources. Refreshed six artifact hashes. No version bump or publication.

## 2026-12-15 · Portable saved lyrics

- Addressed the Rust JSON export omission from REVIEWAGENT.md R-P0-2. Plain and synchronized lyrics now travel in a version 1 backup. Existing version 1 backups without a lyrics field preserve local lyrics. An explicit lyrics map replaces the saved snapshot.
- Extended the existing backup transaction so the new lyrics file is selected by the library commit. The recovery copy keeps its old lyrics file. Pending lookups cannot overwrite lyrics restored from a backup, and the UI reloads the active lyrics after restore.
- Verified in isolated native Windows profiles that export carries both lyric forms and restore applies them immediately and after restart. Also verified older and explicit-empty backups, rollback on a blocked library recovery copy, and rejection of an export targeting the previous lyrics file.
- Re-ran the Windows JSON settings and library write-failure checks and the original-schema Room v30 stage, cancel, restart and merge flow. All 137 desktop tests passed with one live test ignored. All 116 browser checks passed, and the command and palette audit matched 104 commands and 13 palettes. Kotlin compatibility for a Rust-originated backup remains open.
- Verified the replacement through the real Windows Backup dialog, including the new lyrics notice and the success message. Clippy passed with warnings denied.
- Seeded interrupted recovery records for Windows startup. Before commit, the app recovered the previous settings and selected the matching old lyrics. After commit, it kept both new versions. Shared Rust passed 105 tests, and the Room gate verified 96 DAO contracts and 24 schema statements.
- Rebuilt unsigned Windows Setup (53,971,884 bytes) and the portable executable (8,466,432 bytes). Verified all 151 installer archive entries, the extracted executable hash and all 143 native resources. Refreshed six artifact hashes. No version bump or publication.

## 2026-12-15 · Export a Kotlin-compatible library backup

- Added **Export for Kotlin** to Windows Backup & restore. The Rust exporter writes the tracked Room v30 schema and a snapshot of tracks, likes, ordered playlists, listening history, saved artists and albums, and both lyric formats. It builds the new file atomically and protects active Kotlin data and recovery paths. Updated `windows-tauri/API.md`, the build guide and the port audit.
- Verified export through the actual Windows Settings screen, then applied that exact file with `Maintenance.applyRestore` in the archived Windows Kotlin app. Its full Room validation passed, and its DAOs returned the order, likes, play time, history, artist and album links and lyrics from the Rust profile. SQLite integrity, foreign keys and Room identity passed. A separate native run rechecked portable JSON lyrics and recovery behavior.
- The desktop suite passed 138 tests with one live test ignored. Clippy passed with warnings denied. The production UI and browser smoke suite passed, along with the audit of 104 bridge commands and 13 palettes. The Room parity gate matched 96 DAO contracts and 24 schema statements.
- Added Rust and Tauri jobs to `.github/workflows/ci.yml`. The shared core passed all 105 local tests. The exact test-only Tauri resource override passed the Windows Rust suite and Clippy. Verified the workflow syntax and local job commands. The workflow has yet to run on GitHub.
- Rebuilt and verified the unsigned Windows installer (53,995,566 bytes), the portable executable (8,526,336 bytes), all 151 installer entries and 143 bundled native files. Updated six artifact hashes. The optimized executable generated the same SQLite backup bytes as the archive validation fixture. Its actual Windows close request hid the window while mpv kept playing, a second launch reopened it, and the tray opt-out made Close exit normally.
- Rust and Kotlin still have separate live libraries. SQLite carries their shared library fields. Settings, device files and unsupported Room-only fields require their respective original format or storage. Full Android restore on a device and signed release distribution remain unverified.

## 2026-12-15 · Shared appearance settings

- Fixed stale appearance aliases when moving between the Kotlin and Rust Windows apps in `windows-tauri/src-tauri/src/settings.rs`. Updated the port audit, build guide and README to reflect current verification and Windows download retry behavior.
- The desktop suite passed 140 tests with one live test ignored, and Clippy passed. Native WebView2 testing checked the rendered theme using settings written by the archived Kotlin app. A Kotlin test then read settings saved by Rust successfully.
- The optimized Windows executable built and passed the native shared-settings check using the archived Kotlin fixture.

## 2026-12-16 · Verify native Windows build inputs

- Added `scripts/verify-tauri-native.ps1` and documented it in the build guide. It checks the three standalone native files and all 140 bundled yt-dlp files. The check passed on the staging folder and rejected a changed file in a disposable copy. The pins identify the tested local payload. Independent provenance and acquisition from a clean checkout remain open.
- Rebuilt the local unsigned Windows setup (53,994,187 bytes) and portable executable (8,526,848 bytes). Verified all 151 installer entries, the extracted executable, and the pinned files in both package formats. Refreshed six artifact hashes. Native close-to-tray, playback while hidden, reopening, and the opt-out passed on the optimized executable.

## 2026-12-16 · Windows startup, responsive player, dock and imported artwork

- Audited the active Tauri Windows app. Reproduced hidden transport controls at 900 × 600, a virtual library list that stopped drawing new rows when its window grew, and full-player transport and title clipping at 700 × 450 with 125% UI scale. Inspected refreshed Settings, library and full-player captures after correcting them.
- `windows-tauri/ui/src/{main,api,style,cover,island}.*` and `ui/scripts/smoke.mjs` keep mouse transport and menus usable in compact and fullscreen layouts, retain a quieter keyboard focus cue in Settings, and keep Settings search visible. Music dock has separate settings for position, fullscreen and idle visibility, hover, artwork and motion.
- `src-tauri/src/{settings,system,commands,lib,player,island,discord}.rs`, the Tauri configuration and NSIS hooks enable Discord presence, close to tray, start with Windows and minimized login startup by default. Saved choices carry forward. The dock checks fullscreen bounds on its own monitor and excludes maximized windows. Isolated `K4_DATA_DIR` profiles use their own instance and skip automatic login registration.
- `rust-core/src/spotify.rs`, `src-tauri/src/{spotify,legacy,library}.rs` and the UI preserve track artwork on import, fill missing artwork from Room albums, learn newly supplied cover URLs for existing songs, and recover compatible older provider URLs. Visible Spotify tracks can fetch their own artwork on demand. Missing YouTube images fall back to the video’s standard thumbnail. A title tile remains available when there is no usable artwork.
- Lowered background work by skipping the mock catalogue and timer in native windows, avoiding a network preload for paused queues at tray startup, updating the full-player clock only when visible, and drawing virtual rows only when the visible range changes. Settings patches now save in order and apply audio and dock work only when needed. `resolver.rs` caps yt-dlp lookup output.
- Verification passed for the production UI build, 128 browser checks with zero console/page errors, 104 bridge commands and 13 palettes, 141 Windows Rust tests with one live test ignored, 106 shared Rust tests, Clippy with warnings denied, 96 Room DAO contracts, 24 schema statements, and all 143 pinned native resource inputs.
- The isolated debug build passed a simulated Windows login, tray reopening and close while audio kept playing. Native WebView2 decoded an image from an imported MP3’s tag, and mouse play, pause and seek worked with libmpv. The real dock stayed visible over a maximized window, hid in fullscreen and returned on exit. The installed Discord client was present, so the test kept Discord sharing off while playing the fixture.

## 2026-12-16 · Dock queue preview and next-song announcement

- Added a small **Up next** card at the top of the desktop dock, with artwork, title and artist for the first track and up to two more queued titles. The optional announcement in **Settings → Music dock** briefly shows the next song’s artwork, title and artist near the end of the current track. It defaults off and follows the dock’s existing artwork, screen position and visibility settings.
- `src-tauri/src/player.rs` shares the next-index rule with automatic playback, manual skipping and the dock. The dock preview has a three-track limit and does not need a separate queue request. Queue edits update the announcement, and repeat-one and A–B looping suppress the automatic card. Updated `API.md`, `ui/island.html`, `ui/src/{api,main,island}.ts`, `ui/src/{island,style}.css` and the browser smoke suite.
- Native WebView2 and libmpv showed the next queued MP3 and its actual embedded cover in both the manual card and the automatic announcement. The visual check caught underlying controls showing through the manual card and motion temporarily shifting full-player controls in a compact window. Retesting after those fixes passed the browser suite and the isolated dock screenshots.
- All 134 production browser checks passed with zero page or console errors. Desktop Rust passed 142 tests with one live test ignored. Clippy passed with warnings denied. The bridge matched 104 commands and the palette audit covered all 13 themes.
- Built the final unsigned Windows 2.14.27 setup (54,005,907 bytes). Verified all 151 archive entries, all 143 pinned native resources and the executable, allowing only Tauri's NSIS marker change. The extracted build passed real playback and seek, embedded covers, the Up Next preview and announcement, simulated login, tray reopening and close, and the dock's fullscreen versus maximize behavior. Actual sign-in, live Discord sync and interactive installation were outside this run. No version bump or publication.

## 2026-12-16 · Windows and Android final audit

- Android’s A–B loop previously belonged to the player composable. Moved its state and active playback job into `PlayerService.kt` and `PlaybackSegment.kt`. Controls now reflect that state when reopened. Segment checking stops when playback pauses, the track changes or the service shuts down.
- Fixed incoming YouTube Shorts, Live and embed links across Android and both Windows code paths. Android registers the paths in the manifest and uses the shared Kotlin parser. Rust and the Windows WebView preserve the same video ID validation. Android cancels an older shared-link fetch when a newer one arrives, clears old radio on Spotify playback, reports unavailable videos, and uses the existing redacted exception formatter for backup and startup logs.
- Fixed Windows downloads cancelled before the first poll so delete and shutdown receive the completion signal immediately. Restricted startup cleanup to app-generated partial names and stopped removing an existing file when publishing a new download fails. Windows also handles a failed shared-link open and keeps the link available in Search.
- Focused regression checks are in `PlaybackAndLinksTest.kt`, `downloads.rs`, `rust-core/src/youtube.rs` and the WebView smoke suite. The production WebView ran 135 checks with zero console or page errors. The Windows Rust suite passed 144 tests with one live test ignored.
- The legacy Windows signer test exposed Windows PowerShell loading an incompatible module when invoked from Java under PowerShell 7. Both Windows update checkers now use the Windows PowerShell module directory. The legacy checker also rejects signature errors and malformed executables. A Java-process fixture reproduced the module error and passed with the fix against a signed system binary and a malformed file.
- Shared Rust passed 106 tests, Clippy passed with warnings denied, and the Room parity gate verified 96 DAO contracts and 24 schema statements. Legacy Windows tests passed with 75 passing and five skipped. Android unit tests passed with 147 passing and two skipped, including the link and segment regressions. The Android 2.14.27 development APK passed archive and v2 signature verification and includes arm64 and x86_64. No phone or emulator was connected for Android runtime checks.
- The final Android `assembleDebug`, `testDebugUnitTest` and `lintDebug` command succeeded. Lint reported zero errors, 411 warnings and two hints. The packaged manifest includes all three newly supported YouTube video paths. The APK is signed with the development key and uses the separate debug app ID.
- Delivered both builds in `build/audit/final-delivery/`. The unsigned Windows installer passed all 151 archive entries and the 143 native resource checks. The extracted executable passed real playback, seek, local artwork, Up Next, fullscreen versus maximize, simulated login, tray close and a local Discord IPC fixture. The initial dock probe assumed a collapsed dock; the rerun controlled hover state and passed. Interactive Windows installation, real Windows sign-in, live Discord sync and Android device testing remain unverified. No version bump or publication.

## 2026-12-16 · Second audit: per-file covers and release delivery

- Android local songs showed one shared image for every track of an album because the UI loaded MediaStore's album art for all of them. New `utils/LocalArtwork.kt` registers a Coil fetcher (`k4-local-cover://track/<MediaStore id>?album=<albumId>`) wired in `MainApplication.newImageLoader`: each file's own embedded picture is read on demand, and the MediaStore album image stays as the fallback for untagged files. Verified in the release APK on the emulator: two same-album fixture songs now show their distinct embedded covers, with playback, queue tap-through and the settled home screen rechecked.
- The Windows library scan now prefers a file's own `CoverFront` tag picture (first tag picture, then any picture) and stores covers content-addressed by SHA-256 under `covers/`, so same-album files with different embedded art no longer share one image. The Windows Kotlin desktop DAO gained `fillMissingSongArtwork`, called from the Room upsert path so an existing song learns a newly supplied artwork URL without overwriting one already stored, matching the Rust/Tauri import behavior.
- Extended the browser smoke suite's update-dialog coverage: exact version shown to the user, cancel leaves the dialog usable and resets progress, Escape cancels the download, and the update link survives leaving and reopening About.
- Verification: production WebView smoke suite 136 checks passed with zero console or page errors; Windows Rust suite 144 tests passed with one live test ignored; Clippy finished clean; `verify-library-parity.py` passed with 97 shared DAO contracts (one new) and 24 schema statements at Room v30; Android `assembleRelease`/`lintRelease` succeeded online with zero lint errors.
- Release APK verified with aapt/apksigner/7z: `com.k4music.app` versionName 2.14.27, not debuggable, arm64-v8a, v2 signature scheme, CN=K4 Audio Local Release, all 529 archive entries OK. Windows installer passed the 151-entry archive test; the extracted executable matches the built one beyond Tauri's NSIS bundle-type marker, the uninstaller is present, and all 143 pinned native resources verified inside the payload.
- Delivered `build/audit/release-delivery/`: `K4Audio-2.14.27-Android-Release.apk` (27,777,315 bytes), `K4 Audio_2.14.27_x64-setup.exe` (54,000,020 bytes) and the portable `K4 Audio.exe` (8,548,352 bytes). Refreshed `release-artifacts/` with the rebuilt installer and portable exe and updated all six hashes in `SHA256SUMS.txt`.
- Interactive Windows installation, real Windows sign-in, live Discord sync, Android device testing and signed release distribution remain unverified. No version bump or publication.

## 2026-12-18 · Windows (Tauri): lighter and quieter

Measured with an isolated profile, ~180 liked online songs, two local MP3s, a browse of eight screens, local then online playback, then close to tray (Task Manager "private working set", whole process tree incl. WebView2):

| Stage | Before (2.14.27 build) | After |
| --- | --- | --- |
| Idle, window open | 164–167 MB | 131–147 MB |
| Online song playing, window open | 199–222 MB | 171–179 MB |
| Playing, closed to tray | 189–220 MB | 72–92 MB |
| Picture pixels decoded for one Favorites screen | 6.07 M | 0.49 M |

- `src-tauri/src/lib.rs`: WebView2 starts with one renderer for the window and the dock, the network service inside the browser process, and no translate/SmartScreen/component-update extras (wry's own disabled features kept). Close-to-tray and minimize set WebView2's memory target to Low; show/focus set it back to Normal (`ICoreWebView2_19`, via `webview2-com`/`windows-core` already built by Tauri). Tried and dropped: `--in-process-gpu` (no saving, and a GPU crash would take the UI down), `--disable-gpu-rasterization` and a GPU memory cap (memory only moved), software drawing by default (−20 MB but CPU-drawn glass blur).
- `ui/src/cover.ts` `sizedArtwork` + `main.ts`/`island.ts`: rows and the dock ask Google/JioSaavn/YouTube for ~120 px pictures, cards 400 px, headers and the full-player cover keep 544 px; the 60 px-blurred full-player and artwork backdrops use small copies. Checks added to `ui/scripts/audit.mjs`.
- `src-tauri/src/player.rs`: `player://position` goes to the pages four times a second instead of on every mpv `time-pos` (~50/s); skip segments, A–B and listen accounting still see every tick. `restore()` now invalidates an in-flight radio fill (audit N2), so an old radio cannot append into a restored queue.
- `src-tauri/src/mpv.rs`: demuxer cache 8 MiB ahead / 4 MiB behind (was 16/16); songs are already kept on disk by the stream cache.
- `src-tauri/src/commands.rs`: the main window says at startup when `libmpv-2.dll` is missing instead of failing on the first Play (audit R-P2-18). `resolver.rs` docs now state the 1.5 s slow-YouTube threshold (audit N3).
- Audit N1 (download publish onto an existing file) refuted: Rust's `rename` on Windows replaces the target (`MOVEFILE_REPLACE_EXISTING`).
- Verification: Windows Rust suite 144 passed, 1 ignored; Clippy `-D warnings` clean; production Vite build; `audit.mjs` ALL PASS incl. 6 new artwork checks; Edge smoke suite 129 PASS, 0 console/page errors. Native release exe: playback local + online, Home/Favorites/Discover/now-playing screenshots (covers sharp), close to tray, reopen from a second launch with the page intact. CPU while playing was ~3–4 % of one core before and after (noise-level). Benchmarks live in the session scratchpad, not in the repo.
- **yt-dlp self-update made every lookup slow.** The weekly `yt-dlp -U` replaced the bundled unpacked build's 7.3 MB launcher with the 23.7 MB one-file exe (seen when a benchmark run updated both `windows-tauri/native/yt-dlp` and `release-artifacts/K4Audio-Windows/yt-dlp`). Measured start-up: 0.5 s before, 2.2 s after, on every lookup, which also pushed lookups past the 1.5 s slow-YouTube threshold into JioSaavn stand-ins. `resolver.rs` now updates from the official `yt-dlp_win.zip` (unpacked build) checked against the release's `SHA2-256SUMS`, unpacks it with Windows' `tar.exe` next to the folder, runs `--version` on the new copy and swaps folders under the existing lookup lock; a `.k4-release` note (hash + exe size) skips repeat downloads and notices when the installer puts its own copy back. Development runs with `K4_TOOLS_DIR` no longer self-update the pinned source copy. Both modified `yt-dlp.exe` copies were restored from the previous installer payload (byte-identical to it again).
- **Tray left the page "visible".** Hiding the window kept `document.visibilityState` at `visible`; the main WebView is now marked not visible while hidden/minimized (raw CDP check: `visible` → `hidden` in tray → `visible` after reopening). Playwright's focus emulation masks this, so the tray CPU figures above from Playwright runs were inflated; a raw-CDP run measured ~2 % of one core in tray (1.1 % of it mpv) with the GPU process idle.
- Added tests: `zip_sha256_picks_the_unpacked_windows_build`, `yt_dlp_zip_replaces_the_folder_and_keeps_the_unpacked_form` (local only, packs the pinned payload with Windows tar, installs it over a fake one-file folder, then checks a broken zip leaves the folder alone). Windows Rust suite now 146 passed, 1 ignored; Clippy clean.
- Rebuilt with Tauri CLI 2.13.1: `release-artifacts/K4 Audio_2.14.27_x64-setup.exe` (54,005,705 bytes) and `K4Audio-Windows/K4 Audio.exe`; hashes refreshed in `SHA256SUMS.txt`. The extracted installer's `yt-dlp` folder and `libmpv-2.dll` are identical to the previous installer's. The extracted executable passed playback, close to tray and reopen. The update download itself was not run end to end here (it fetches and runs a new yt-dlp); the install step was tested with the pinned payload.
- Not done: libmpv is still the 121 MB full build (disk/installer size only); no version bump or publication.

## 2026-12-18 · Release 2.14.30 (Android + Windows Rust app + website)

- Version 2.14.30 everywhere (`build.gradle.kts`, `windows/build.gradle.kts`, `K4Audio.iss`, Tauri `Cargo.toml`/`Cargo.lock`/`tauri.conf.json`, UI mock strings, smoke mock). Android `versionCode` default 2143000 → 2143030 (published 2.14.27 used 2143000).
- Android signing: the published 2.14.27 APK is signed with this PC's `~/.android/debug.keystore` (CN=Android Debug, SHA-256 `bed43ae8…b701`); 2.14.30 is signed with the same key through the `ci` signing env so it installs over 2.14.27. Emulator: installed published 2.14.27, then 2.14.30 over it (`Success`), launched, searched, played (media session PLAYING). A `libqjs.so` SIGSEGV appeared in a separate helper process on the x86_64 emulator (only an arm64 library ships; translated) — the app kept running; real-phone check not done.
- Android: permission note used raw newlines that Android collapses → `\n`. Home fallback queries are now this year's releases instead of evergreen lists. Genre tiles carry small shaded pictures (`res/drawable-nodpi/art_*.webp`). Unit tests 150 pass / 2 skipped (before the tile change), test task re-run green after; lint release 0 errors.
- Windows UI: Spotify-style Home (Jump back in tiles, Trending now, New for you from this year, new releases from Explore, Quick picks, related shelves; developer strip moved to the bottom), Search Browse-all tiles with pictures, auto load-more on scroll, result-type chips only once a query exists. Fixed: player-bar heart wrong for a restored song (queue arrives before the library → asks `library_is_liked`), low-contrast artist on Discover's top card. Empty states use the shaded pictures. 22 pictures, ~3–4 KB each, drawn as layered SVG and rasterised to WebP (no third-party generator: Pollinations watermarks, Perchance stalled on its verification).
- Website (`KartikLangwan/k4musicweb1`, cloned to `build/k4musicweb1`): 2.14.30 content, download links, What's new with icons, icons on the Windows feature list.
- Hindi lyrics: PC `ui/src/romanize.ts` (Devanagari → Hinglish on the device, checks in `audit.mjs`) and a Hindi / Hinglish / English chip in the lyrics tools; new `lyrics_translate` command (Google `clients5` dict-chrome-ex endpoint, one `q` per line so synced timing stays; `translate.googleapis.com` answered 429 from this network). Android `utils/HindiLyrics.kt` (same rules + HttpURLConnection, no new deps), menu entry in Lyrics, `HindiLyricsTest`. Live check: 4 Hindi lines translated correctly through the real exe. Android unit tests 152 pass. Emulator ANRs while opening lyrics traced to the software GPU (main thread waiting in HardwareRenderer.syncAndDrawFrame on swiftshader with an arm64-only APK under translation); Hinglish is now built lazily with precompiled regexes, and the same open-lyrics sequence then ran twice with 0 ANRs. Real-phone check not done.
- Checks: UI audit ALL PASS, Edge smoke 136 PASS / 0 errors. Developer block and the four shortcut tiles kept at the top of Home as before (briefly moved, restored on request). Windows updater now accepts the asset names GitHub actually serves (`K4Audio-Setup-<v>.exe`, `K4.Audio_<v>_x64-setup.exe`); the old exact `K4 Audio_…` name could never match because GitHub replaces spaces with dots, Windows Rust suite 146 pass earlier in the day.
