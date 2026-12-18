# Regression audit — current tree vs original (`.tools/original/K4Audio-main`)

Static audit of every changed hunk under the shipped sources
(`app/`, `windows/`, `core/`, `providers/`, `scripts/`, `.github/`).
Scope: 72 modified files, 15 added files, 1 removed file. Line numbers below are from
each tree as of this audit; original lines are `orig:…`, current lines are `cur:…`.

Verdicts: **(a)** deliberate improvement, **(b)** behaviour change that could regress
existing users, **(c)** bug. This session ran no builds, tests or devices — every
verdict below is from reading code, schemas and Room's generated output only.
Items that could not be confirmed without running something are marked *unverifiable*.

---

## Ranked findings — (b)/(c)

### B1. (b) Queue-save rollback rethrow can kill the process
`app/src/main/kotlin/com/k4music/android/service/PlayerService.kt` — `maybeSavePlayerQueue()`
(cur:867–892; orig:866–881) · helper `Database.kt` `transaction()` (cur:1291–1294; orig:1284–1287)

- Original: `transaction { runCatching { clearQueue(); insert(...) } }` — the `runCatching`
  swallowed the failure, the transaction committed, and the queue was cleared without the
  insert: **silent queue loss** on the next start. Real bug.
- Current: `try/catch` logs and **rethrows** so `runInTransaction` rolls back. Rollback is
  correct — but `transaction()` posts the block onto Room's `transactionExecutor`
  (`Database.kt:1291`), and an exception escaping `runInTransaction` on that pool thread is
  uncaught: with the default uncaught-exception handler that is a **process crash**.
  `maybeSavePlayerQueue()` has four call sites (cur:502, 516, 629, 735); the `runCatching` at
  629 cannot catch an async throw. Original had the same crash path only for errors thrown by
  `runInTransaction` itself; the current code deliberately raises one on every insert failure
  (e.g. a `MediaItem` blob that fails to parcel, or a full disk), trading silent data loss for
  a crash.
- Fix: catch *outside* `runInTransaction`, on the executor thread, e.g. replace the
  `transaction { try { … } catch { throw } }` body with:
  ```kotlin
  with(DatabaseDependency.instance) {
      transactionExecutor.execute {
          runCatching {
              runInTransaction { Database.clearQueue(); Database.insert(mediaItems.mapIndexed { … }) }
          }.onFailure { Log.w(TAG, "Could not save player queue (${it.javaClass.simpleName})") }
      }
  }
  ```
  (rollback still happens because the exception passes through `runInTransaction`, but it is
  caught before it can leave the thread).
- *Unverifiable:* whether Room 2.8.5's transaction executor swallows or propagates the
  escaping exception at runtime (propagation is the documented `ThreadPoolExecutor`
  behaviour); no runtime run in this audit.

### B2. (b) Phone-transfer receiver binds one address while the invite still advertises two
`providers/sync/src/main/kotlin/com/k4music/providers/sync/LibraryTransfer.kt` (cur:211–218; orig:189–193)
`windows/src/main/kotlin/com/k4music/desktop/data/PhoneTransfer.kt` (cur:67; orig:64–65)

- Original: `ServerSocket(0)` (wildcard) — the phone could connect to **any** advertised host.
- Current: `Receiver(bindHost = hosts.firstOrNull())` binds only the first address
  (`ServerSocket(0, 50, InetAddress.getByName(it))`), but `r.invite(hosts)` still advertises
  both entries of `localAddresses()` (primary + first LAN, `LibraryTransfer.kt:176–189`).
  `send()` tries hosts in order (cur:192–201): if the first is unreachable (VPN/TAP adapter,
  or a Windows virtual adapter that `isVirtual` does not flag — `isVirtual` is unreliable on
  Windows), the phone's second attempt hits the real LAN address where **nothing is
  listening** → transfer fails where the wildcard bind used to succeed.
- Fix (one of):
  - advertise exactly what was bound: `r.invite(hosts.take(1))` in `PhoneTransfer.start()`;
  - or try each candidate for the bind and fall back to the wildcard on failure;
  - or keep the wildcard bind and rely on the new LAN-literal invite filtering for safety.
- The related change in the same file — `Invite.parse` now accepts only private/loopback/
  link-local IPv4 literals (cur:84–110) — is a genuine security improvement (a), covered by
  `PhoneTransferTest`.

### B3. (b, low) `MODIFY_AUDIO_SETTINGS` permission removed while audio effects remain
`app/src/main/AndroidManifest.xml` (orig:18, removed in current) ·
`app/src/main/kotlin/com/k4music/android/service/AudioEffects.kt` (unchanged; Equalizer,
BassBoost, Virtualizer, PresetReverb) · `PlayerService.kt:965` (`LoudnessEnhancer`)

- All effects are created on the app's **own** audio session (`player.audioSessionId`), and the
  `AudioEffect` documentation requires the permission only for the global output mix /
  foreign sessions, so removal is most likely safe.
- Risk: several OEM effect stacks and the
  `ACTION_DISPLAY_AUDIO_EFFECT_CONTROL_SETTINGS` control flow historically expect the
  permission; if any device enforces it, equalizer/bass/virtualizer/loudness-boost fail for
  existing users with no in-app error path (`AudioEffects` failures are swallowed into
  `Result` logging).
- Fix: restore `<uses-permission android:name="android.permission.MODIFY_AUDIO_SETTINGS" />`
  (normal install-time permission, no user-visible cost) **or** verify EQ + loudness boost on
  a real device before shipping without it. *Unverifiable without a device run.*

### B4. (c, low) MediaBrowserService disconnect/rebind can leak a ServiceConnection
`app/src/main/kotlin/com/k4music/android/service/PlayerMediaBrowserService.kt`
(cur:50, 55–58, 69–70, 77–80; orig:57–58, 64, 74)

- `onServiceDisconnected` sets `playerBindingRequested = false` (cur:69–70) while the old
  binding still exists (Media3 keeps a binding after disconnect, awaiting auto-reconnect).
  A later `onGetRoot` calls `bindService` again (cur:77–80) → two live bindings; `onDestroy`
  unbinds only once (cur:55–58) → "leaked ServiceConnection" for the life of the process.
  The original never rebound but also could never double-bind.
- Fix: in `onServiceDisconnected`, leave the flag `true` (the binding still exists), or call
  `runCatching { unbindService(this) }` there before resetting it.

### B5. (b, low) Stack traces stripped from error logs app-wide
`PlayerService.kt` (cur:262, 598–601, 763, 808, 935, 1007–1009, 1089–1090, 1538+, 1895, 1900,
1763, 2188–2194; orig carried the throwable), `ServiceNotifications.kt` (cur:33; orig:31),
`PrecacheService.kt` (cur:54, 321; orig:53, 312–313), `JioSaavnApi.kt` (cur:146; orig:145),
`SpotifySource.kt` (cur:126).

- Every `Log.*(msg, error)` became `Log.*(msg (${error.javaClass.simpleName}))`. This is
  clearly deliberate de-identification, and several spots simultaneously gained correct
  `CancellationException` rethrows — but the effect is that notification failures, playback
  failures, yt-dlp failures and background crashes now log **only the exception class name**,
  no message, no stack. Diagnosing B1/B3-class field reports becomes guesswork, and messages
  (which carried the useful part, e.g. HTTP responses) are gone too.
- Fix: keep the terse first line but add `Log.w(TAG, Log.getStackTraceString(error))` behind
  `if (BuildConfig.DEBUG)`, or include `error.message` where it is not user-identifying.

### B6. (c, low) End-of-queue rewind also fires when a radio is already loaded
`app/src/main/kotlin/com/k4music/android/service/PlayerService.kt` `continueAfterQueueEnd()`
(cur:551–558; orig:545–553)

- Original: only when `radio == null` did local/Saavn items rewind; with a radio loaded the
  queue continued the radio. Current: the `isLocal || isSaavnKey || isSpotifyKey → rewindQueue()`
  check moved **outside** the `radio == null` block, so a queue that exhausts on a
  local/Saavn/Spotify item now rewinds even when a radio is loaded, while YouTube items still
  continue the radio — inconsistent autoplay semantics, and a user-visible playback-order
  change for existing local/Saavn users.
- The Spotify part is right (a `spotify:` id is not a YouTube radio seed); the regression is
  the relocation of the existing local/Saavn check.
- Fix: keep the original shape and add only Spotify inside the `radio == null` block:
  `if (last.isLocal || isSaavnKey(last.mediaId) || isSpotifyKey(last.mediaId)) return rewindQueue()`
  moved back inside `if (radio == null) { … }`.

### C7. (c, low, new-feature gaps — flagged, cannot regress pre-Spotify users)
`app/src/main/kotlin/com/k4music/android/service/PlayerService.kt` (cur:2011–2036),
`app/src/main/kotlin/com/k4music/android/k4/SpotifyBridge.kt` (cur:52–140, 163–176)

- **No yt-dlp backstop for Spotify-resolved YouTube links**: the resolver pushes the
  `wholeSongPlayer` direct URL into `uriCache` (cur:2036) but a `spotify:` id never enters
  `limitedStreams`, so the "direct Innertube link may stop early → yt-dlp full link" machinery
  (cur:1990–2010, 2113–2120) never engages on this path. `wholeSongPlayer` URLs are normally
  full-length and `StreamFallback` → JioSaavn covers refusals (cur:1979–1980 is generic), but a
  link that silently stops early has no mitigation here. *Unverifiable without live playback.*
- **Downloads need library metadata**: on the download/precache factory `findMediaItem = { null }`
  (`PrecacheService.kt:165`), so a Spotify download's title/artist come only from
  `Database.song(mediaId)` (cur:2018–2023). If the song is not in the local database the title
  is blank and `resolveSpotifyStream` returns null (`SpotifyBridge.kt:56`) → the download fails
  with `IOException("No playable stream")`. Fix: pass the track metadata through the download
  request (or insert the Song row when the download is enqueued).
- The headline invariant **does hold**: previews are refused for downloads/preload
  (`allowPreview = chunkLength != null`, and both those factories use `chunkLength = null` —
  `PlayerService.kt:616`, `PrecacheService.kt:169`), previews are never written to the stream
  cache (`shouldCache = { !it.isLocal && !SpotifyApi.isSpotifyPreviewUrl(it.uri.toString()) }`,
  cur:1846–1847, evaluated after `ResolvingDataSource` has applied the final URL) and are never
  pushed into `uriCache` (cur:2035). Desktop mirrors this: preview only when `patient=false`,
  `Downloads` resolves with `patient = true` (`Downloads.kt:177`), and `StreamCache.store` is
  called only from the patient precache loop (`StreamResolver.kt:130–137`).

---

## Verified non-issues (checked because the task asked)

- **Room migrations, every path 1 → 30** (`app/src/main/kotlin/com/k4music/android/Database.kt`
  cur:940–1252; schemas `app/schemas/com.k4music.android.DatabaseInitializer/*.json`, unchanged):
  - `From8To9` / `From10To11` album & author updates: interpolated `execSQL` → parameterised
    `db.update(..., CONFLICT_IGNORE, …)` (the same API the original already used at orig:1030,
    so it compiles). `CONFLICT_IGNORE` vs ABORT can only differ on a constraint violation,
    where the original *crashed* the migration; the `WHERE albumId = <long>` vs `?`/string
    comparison is affinity-equivalent (TEXT column vs integer literal). Verdict (a).
  - `From14To15`: `contentLength` now read as `getLong` instead of `getFloatOrNull` — fixes
    Float-mantissa precision loss above 16 MiB in the copied `Format` rows. Verdict (a).
  - `From22To23` + `From23To24` — the load-bearing fix. Room's exported **schema 23 already
    contains `Song.loudnessBoost`** (`23.json`), and the generated auto-migration for 23→24
    only recreates the `SortedSongPlaylistMap` view (`DatabaseInitializer_AutoMigration_23_24_Impl.kt`;
    23.json and 24.json are identical, same identityHash). The **original** `From22To23`
    rebuilt `Song` *without* `loudnessBoost` (mismatching the expected v23 schema) and
    `From23To24` unconditionally `ADD COLUMN loudnessBoost` — which crashes with
    *duplicate column name* for any database that already has the column, and leaves the
    schema wrong for 22→23→24 upgraders if Room's runtime picks the (no-op) auto migration
    over the manual one for that range. The current tree rebuilds `Song` **with**
    `loudnessBoost` (matching 23.json exactly: id, title, artistsText, durationText,
    thumbnailUrl, likedAt, totalPlayTimeMs, loudnessBoost) and guards `From23To24` with a
    `PRAGMA table_info` check, so **every** upgrade path (1…22 via autos+manuals, 22 direct,
    23 with-or-without the column, 24…29) converges on the expected v30 Song schema
    (loudnessBoost, blacklisted, explicit). Both trees ship identical 30.json, so databases
    opened by original builds open cleanly under the current build. Verdict (a) — fixes real
    crash paths; the only assumption (which of auto/manual Room prefers for the duplicated
    23→24 range) no longer matters in the current tree, and could not be settled from inside
    the repo (*unverifiable*; it only changes how broken the **original** was).
  - Additive DAO queries `totalPlayTimeMs()` / `totalPlayTimeMsSince()` (cur:736–742), mirrored
    in `windows/.../data/K4Dao.kt` (cur:610–615) — additive, nullable-handled at call sites
    (`BuiltInPlaylistSongs.kt` `totalPlayTimeMs ?: 0L`). Verdict (a).
- **`startForeground` type vs manifest**: `ServiceNotifications.kt:91–92` now passes
  `FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK` on Android 10+ (constant exists since 29; 2-arg
  call kept below), and `AndroidManifest.xml:211` declares
  `android:foregroundServiceType="mediaPlayback"` on `PlayerService` with
  `FOREGROUND_SERVICE_MEDIA_PLAYBACK` (manifest:22). Type matches → Android 14 requirement
  satisfied; PrecacheService keeps `dataSync` (manifest:284) via Media3's own foreground path.
  Verdict (a). Also `isNotificationStarted` is now set only on success (cur:1247–1253), so a
  refused foreground start is retried on the next event instead of never. Verdict (a).
- **Settings keys**: only additive keys appear — `liquidGlass`, `glassBlurLevel`, `glassSheen`,
  `reduceMotion`, `compactRows` (`AppearancePreferences.kt:46–50`); no key was renamed or
  removed anywhere in the diff. Verdict (a) (the glass redesign defaults **on** — deliberate
  visual change with per-part off switches).
- **windows/ shared-source sync**: `windows/build.gradle.kts:34` adds shared
  `com/k4music/android/k4/SpotifyApi.kt` to the desktop source set; desktop `k4/Spotify.kt` is
  a documented port of `SpotifyBridge.kt`; the new DAO queries are mirrored and enforced by
  `scripts/verify-library-parity.py` (now also run in CI, `--source-only`). No drift found.

---

## (a) Deliberate improvements — short list

1. **Database.kt** — parameterised + `CONFLICT_IGNORE` migration updates (8→9, 10→11);
   exact `contentLength` copy (14→15); `From22To23`/`From23To24` schema fix (above); additive
   play-time DAO queries.
2. **ServiceNotifications** — typed `startForeground`, MIN_VALUE notification-id guard.
3. **PlayerService** — queue-save rollback (see B1 caveat); foreground flag on success;
   `CancellationException` rethrows; yt-dlp run map no longer re-serves cancelled jobs or
   caches failures for 2 h, caps at 64 with eviction and a `Semaphore(2)` Python cap;
   `limitedStreams` synchronised + capped; radio `try/finally` resets `isLoadingRadio`;
   `onSkipToQueueItem` range check; Spotify resolution (YT → Saavn → preview).
4. **PrecacheService** — `DownloadPins.add` only after the DB insert commits (no orphan pins);
   toast moved to the main thread (was a latent crash); failed-download map capped at 128.
5. **Manifest** — Spotify deep links (`open.spotify.com`/`play.spotify.com` +
   `spotify:` handling in `MainApplication.kt:576–590`), explicit
   `usesCleartextTraffic="false"` (no-op at targetSdk 37).
6. **ProGuard** — keeps for `DatabaseInitializer(_Impl)` constructors (Room instantiates the
   `_Impl` by name) and `VersionCheckWorker` (WorkManager persists worker class names);
   `isMinifyEnabled = true` makes these meaningful. *Whether original release builds actually
   crashed without them depends on Room's consumer rules/R8 output — unverifiable here.*
7. **JioSaavnApi / K4Models** — duration overflow/negative guards; checked-math
   `parseClockToMs`.
8. **PlaylistImport** — duration tie-break in `pickBestMatch` (unknown never beats known);
   `withTimeout` → `withTimeoutOrNull` with a proper `Network` error + retry (the original
   leaked `TimeoutCancellationException` through the `CancellationException` rethrow);
   hardened JSON parsing; one bad candidate no longer discards the whole search;
   per-page 20 s timeout and 10 k cap on synthetic hidden rows.
9. **UI (app + windows)** — liquid-glass surface redesign behind per-part settings;
   reduce-motion honoured (including the system animator scale, `K4Theme.kt:47–58`); haptics;
   tokenised spacing/radii; API<31 blur fallback; sleep-timer chip + `TIME_UNSET` overflow
   guards (`MediaItemMenu.kt:594–604`, `Controls.kt:229–244`); clear-queue confirmation;
   transfer-code confirmation dialog; local-search empty state; stable LazyColumn keys and
   guarded `song.key` (`PlaylistSongList.kt`); settings dashboard/highlight; listening-time
   header; fallback artwork for null thumbnails.
10. **CallValidator** — XML parser closed (leak), bounded synchronised LRU cache
    (the original `mutableMapOf` was unsynchronised and unbounded).
11. **LibraryTransfer** — invites restricted to LAN IPv4 literals (canonical, ASCII-only) so a
    scanned code can never send the library to an internet host (see B2 for the bind half).
12. **Windows player** — `copyStream` strict `Content-Range` validation + `maxBytes` cap (a
    piece can never be saved as a whole song; no unbounded writes); `streamLength` 206 fix;
    bounded caches (`BoundedCache`) for `directRefused`/`badFiles`/`StreamFallback`;
    like-writes serialised (`limitedParallelism(1)`) with an ordered pending-like cache;
    `LibraryHooks.close()` drains writes before the DB closes; structured, per-step isolated
    background shutdown with cancellable housekeeping; `boundedLatest` failure-history cap.
13. **CI / build** — QuickJS download SHA256-pinned with corrupt-cache re-download and extract
    failure check; libmpv pin bumped + hash enforced in CI (silent-skip removed); parity check
    in CI (`--source-only`) + version-drift check across the three version strings;
    `test_downloader_update.py` aligned with the **unchanged** production args in
    `download.py:71` (the original test asserted different flags and was failing).
14. **Tests** — new/updated coverage on both platforms for every guard above (clock parsing,
    embed parsing, pickBestMatch, Spotify API, copy-stream range checks, LAN invite parsing,
    pending likes, resolver cancellation, shutdown, bounded persistence); throwaway
    `ParityProbeTest` (a render probe requiring `K4_COMPARE_OUT`) removed.
15. **Workspace-only additions** (not shipped sources): `RESEARCH.md`, `WORKLOG.md`,
    `local.properties`, `.claude/`, `ui-screenshots/`, `.quickjs_cache/`, `windows/downloads/`,
    `scripts/__pycache__/`, `.gitignore` entries for them.

---

## Unverifiable in this audit (no build, test or device was run)

1. Which of the duplicated auto/manual 23→24 migrations Room 2.8.5 prefers at runtime (harmless
   in the current tree; decides how severe the original's 22/23-upgrade bug was).
2. Whether original **minified release** builds crashed for lack of the
   `DatabaseInitializer_Impl` keep rule.
3. B1's crash-on-failure path (Room transaction-executor propagation) and B2's multi-homed
   transfer failure — both reasoned from code and platform docs.
4. B3: equalizer/effects behaviour without `MODIFY_AUDIO_SETTINGS` on real devices.
5. C7: whether `wholeSongPlayer` links for Spotify-matched songs ever stop early, and whether
   a Spotify download can ever see its metadata via `Database.song`.
