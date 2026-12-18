# Privacy / security scan — K4Audio

Date: 2026-12-14. Static scan only. **No network was used** (strict scope: repo only).

## Scope & method

Root: `K4Audio-main\K4Audio-main`. Scanned all files except `.tools`, `.git`, `build`, `node_modules`, `target`, `dist`, `.gradle`, `.kotlin`, `.cxx`, `release-artifacts` (per request). Methods: `rg` over source/manifests/Cargo/Gradle/npm manifests, then manual reads of every hit's context. Modules covered: `app/`, `windows/` (Kotlin desktop), `windows-tauri/src-tauri`, `windows-tauri/spotify-poc`, `rust-core`, plus shared `providers/`, `core/`, `compose/`, `ktor-client-brotli/`.

Severity key: **High** = exploitable user-data exposure / secret with real impact; **Medium** = plausible leak requiring conditions; **Low** = limited impact or unconfirmed; **Info** = hygiene / context; **Positive** = verified good control.

---

## Findings table

| # | Severity | File:line | Evidence | Fix |
|---|----------|-----------|----------|-----|
| F1 | Low | `providers/innertube/.../Innertube.kt:103`; `providers/innertube/.../models/Context.kt:145,163,177`; `windows-tauri/src-tauri/src/innertube.rs:12,13` | Three hard-coded Google `AIzaSy…` client API keys: `AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30` (Innertube.kt:103, Tauri `MUSIC_API_KEY`), `AIzaSyB-63vPrdThhKuerbB2N_l7Kwwcxj6yUAc` (Context.kt:145 iOS, :163 visionOS, Tauri `VISIONOS_API_KEY`), `AIzaSyAOghZGza2MQSZkY_zfZ370N-PUdXEo8AI` (Context.kt:177 Android Music). Sent as `X-Goog-Api-Key` header **and** `key=` query param (Context.kt:78,83; Innertube.kt:93,97; innertube.rs:139,229). These are public keys extracted from official YouTube clients, **not user credentials** — verified: no user data, no secret rotation path in repo. | Move to build-time/env injection (`BuildConfig`/env/`tauri.conf` secret) so a revoked key can be replaced without a release. Low priority: impact is quota abuse / breakage on rotation, not privacy. |
| F2 | Info | `providers/innertube/.../models/Context.kt:118`; `windows-tauri/src-tauri/src/innertube.rs:14` | Hard-coded YouTube visitor token `CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D` used as fallback `visitorData` / `X-Goog-Visitor-Id`. Public anonymous client token, not user-linked. | Keep as fallback; refresh path already exists (`Player.kt:27-29`, `innertube.rs:96-118`). |
| F3 | Info | `app/src/main/kotlin/com/k4music/android/k4/JioSaavnApi.kt:169`; `rust-core/src/saavn.rs:218`; `windows/src/test/kotlin/com/k4music/desktop/SaavnIdentityTest.kt:79` | Hard-coded DES key `b"38346591"` / `"38346591"` used to decrypt JioSaavn `encrypted_media_url`. Well-known public service key, required for the protocol; not a user secret. | Document as public protocol constant; no change needed. |
| F4 | Medium *(unverified data content)* | `windows/src/main/kotlin/com/k4music/desktop/AppLog.kt:19`; callers `ui/screens/SearchScreen.kt:184`, `Links.kt:42,68`, `player/StreamResolver.kt:142,281,312,356,397,415,432`, `player/PlayerController.kt:640,679`, `player/Downloads.kt:115` | Unlike Android (`bytes.kt` `redactedStackTrace()`), Kotlin desktop `AppLog.write` appends the **raw** `Throwable` stack trace (`error.printStackTrace`) with no redaction. Callers pass raw exception objects from HTTP/link/stream operations. A Ktor/reqwest-style exception can embed a full URL (incl. `?key=`/`?token=` query strings). Written unredacted to `%APPDATA%\K4 Audio\logs\k4audio.log` and echoed to stderr. **Unverified:** no live exception capture in this static scan, so actual leakage of a user query/token is inferred, not proven. | Apply the same `?query` strip as Tauri `log.rs:62-97` inside `AppLog.write` (one shared guard fixes every caller), or pass `redactedStackTrace()` messages only. |
| F5 | Low | `windows/src/main/kotlin/com/k4music/desktop/data/LocalMusic.kt:65` (`"Folder was not fully scanned: $path"`); `data/Maintenance.kt:71` (`"Library saved to $target"`), `:125,148` (`$rollback`); `player/DownloadIndex.kt:18` (`"Unreadable index preserved at $source"`) | Local filesystem paths written to the app log (`AppLog`). Reveals user's directory structure to anyone who reads/shares the log; not uploaded. | Log file name/basename only, or drop the path from the message. |
| F6 | Low *(unverified)* | `windows/src/main/kotlin/com/k4music/desktop/player/StreamResolver.kt:142,281,397,415,432,435`; `PlayerController.kt:640,662,679`; `Downloads.kt:115,253`; identity format at `rust-core/src/saavn.rs:39-45` | `${track.id}` is logged. Legacy JioSaavn IDs are `saavn:<full content URI>` (rust-core `saavn.rs:45`), so a signed stream URL with `?token=…` can appear in the message. Tauri's `log::write` strips URL queries (`log.rs:100`); Kotlin desktop does not (see F4). **Unverified:** depends on a legacy ID actually being played. | Same shared redaction in `AppLog.write` (F4) covers this too — one fix. |
| F7 | Info / Low *(unverified)* | `app/src/main/kotlin/com/k4music/android/utils/Credentials.kt:43`; `MainApplication.kt:762`; `CrashGuard.kt:32`; `Nothing.kt:71,83,92,108`; `Lyrics.kt:266,720`; `LocalPlaylistSongs.kt:390`; `ExoPlayer.kt:263-267` | Several raw `printStackTrace()` / `Log.e(TAG,msg,tr)` calls bypass `redactedStackTrace()`. Most are local parse/credential crashes; `ExoPlayer.kt` raw logging is opt-in (`printStackTrace` defaults `false` at :298,306). No confirmed user-data payload. | Replace raw throwable logs with `redactedStackTrace()` where exceptions may carry URLs — especially `Credentials.kt:43`. |
| F8 | Low | `windows-tauri/spotify-poc/src/lib.rs:487-495,510-542`; `RUN.md:63-72` | OAuth access/refresh tokens cached to `%APPDATA%\K4 Audio\spotify-poc\tokens.json` (or `$K4_SPOTIFY_POC_DIR`). Unix: mode `0600` set **before** writing (`:521-530`). Windows: inherits per-user `%APPDATA%` ACL; std has no ACL API — documented limitation. Redacting `Debug` (`:459-465`) and round-trip test (`:970-1003`). App writes no cookie file; client ID is env/default librespot public ID, no client secret. **Unverified:** live Windows ACL not checked; POC runtime not verified (per `RUN.md`). | If ever shipped, apply an explicit Windows ACL to `tokens.json`; keep `K4_SPOTIFY_POC_DIR` private. POC-only today. |
| F9 | Info | `app/src/main/kotlin/com/k4music/android/models/PipedSession.kt:9-27`; `app/schemas/.../28-30.json` | Room table `PipedSession` has a plaintext `token` column, but the class comment states "Piped was removed from the app. The table stays (empty)". **No live token storage** — dead schema retained for backup compatibility. | Drop the column at next schema migration; no privacy action now. |
| F10 | Info | `windows/src/main/kotlin/com/k4music/desktop/prefs/Settings.kt:145,150`; `windows-tauri/src-tauri/src/settings.rs:72-94`; `StreamResolver.kt:328`; `windows-tauri/src-tauri/src/resolver.rs:1010-1011` | `ytCookies` setting stores only a browser *name* (`Chrome`/`Edge`/`Firefox`/`None`); yt-dlp reads the browser's cookie store directly at runtime via `--cookies-from-browser`. The app does not persist cookie bytes. | None; document that enabling this delegates cookie access to yt-dlp. |
| F11 | Info | `app/src/main/AndroidManifest.xml:59,68,75,239-252;40,276-278` | `allowBackup="false"`, `usesCleartextTraffic="false"` — good. Exported: `MainActivity` (launcher/deep links), `MediaButtonReceiver` (system media buttons), `PlayerMediaBrowserService` `exported="true"` but **`enabled="false"`**; all other components `exported="false"`. Deep-link filters use `autoVerify="false"`. Custom `com.nothing.ketchum.permission.ENABLE` + `NothingKey="test"` meta-data for Nothing OS integration. No permission clearly beyond need; no cleartext, no backup. Note `tools:ignore="ExportedReceiver"` on an already non-exported receiver is stale but harmless. | Optionally set `android:autoVerify="true"` + asset links if verified app links are wanted; remove stale `tools:ignore`. Nothing-specific entries are device features. |
| F12 | Info | `windows-tauri/src-tauri/tauri.conf.json:25-27`; `windows-tauri/src-tauri/capabilities/default.json:4-6` | CSP is tight: `default-src 'self'`, `script-src 'self'` (no unsafe-inline), `object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`, `connect-src 'self' ipc: http://ipc.localhost` (all network in Rust). `style-src 'unsafe-inline'` and `img-src` wildcards (`*.googleusercontent.com`, `*.scdn.co`, `*.saavncdn.com`) are needed for Vite/compose styles and remote cover art. Capability grants only `core:default` to window `main` — no filesystem, shell, HTTP or dialog plugin permissions. | None. Keep `core:default` only; do not add broad plugins. |

### Verified positive controls (no finding)

- **Signing:** `app/build.gradle.kts:83-88` reads keystore path/password/alias from `ANDROID_NIGHTLY_KEYSTORE*` env vars; `:286-290` rejects unsigned release builds; no keystore/`.pem`/`.p12`/`.env` file present in repo; CI (`.github/workflows/ci.yml`) uses no secrets.
- **URL/query redaction:** `core/data/.../Bytes.kt:13-21` `redactedStackTrace()` + tests `app/src/test/.../RedactedStackTraceTest.kt:8-27`; Tauri `windows-tauri/src-tauri/src/log.rs:60-97,153-163`. Both strip `?query` from URLs before logging.
- **Local-player analytics only:** `androidx.media3.exoplayer.analytics.{AnalyticsListener,PlaybackStatsListener}` in `PlayerService.kt:53-56,376,681` is local playback stats for the listening-time display — no remote sink.
- **Backup sanitization:** `windows-tauri/src-tauri/src/system.rs:577-617` strips keys containing `token|secret|password|api_key|authorization|private_key` from exported settings bundles.
- **Local-only crash handling:** `MainApplication.kt` / `CrashGuard.kt` / desktop `Main.kt:94` log uncaught exceptions locally; no crash-reporting SDK or upload.
- **LAN transfer:** `providers/sync/.../LibraryTransfer.kt:60-90` accepts only LAN IPv4 literals, one-shot key, encrypted via `SyncCrypto` — no server, no internet host.

---

## Outbound network hosts contacted by the apps

"Runtime" = app contacts it during normal use. "Link-only" = opened in browser/user click, not fetched by app. "Build/CI" = not app runtime. Host list is from source literals; hostnames returned by APIs (stream/CDN URLs) are included with the module that consumes them.

| Host | Purpose | Module(s) | Trigger / notes |
|------|---------|-----------|-----------------|
| `music.youtube.com` | YouTube Music Innertube API — browse/search/next/queue/player/suggestions; referer/origin | `providers/innertube` (`Innertube.kt:90`; all `requests/*.kt` POSTs); `windows-tauri/src-tauri/src/innertube.rs:133,139`; `windows` Kotlin desktop | Runtime; user search/browse/play |
| `www.youtube.com` | Visitor-id scrape (`/sw.js_data`), share URL, yt-dlp source, deep links | `providers/innertube/requests/Player.kt:28`; `windows-tauri/src-tauri/src/innertube.rs:107`; `windows/.../StreamResolver.kt:330`; `app/src/main/python/download.py:32` | Runtime; also link handling |
| `youtubei.googleapis.com` | Innertube player endpoint | `providers/innertube/Innertube.kt:108`; `windows-tauri/src-tauri/src/innertube.rs:222` | Runtime; playback |
| `youtu.be` | Short-link parsing | `rust-core/src/youtube.rs`; manifest deep links | Link handling; no direct fetch |
| `i.ytimg.com` | YouTube thumbnails | `windows-tauri/src-tauri/src/innertube.rs:313`; Tauri CSP `img-src` | Runtime; image load |
| `yt3.ggpht.com`, `yt3.googleusercontent.com`, `lh3.googleusercontent.com` | Artist/channel avatars returned by YouTube | `providers/innertube/.../Thumbnail.kt:15-17`; `app/.../utils/Utils.kt:132-134`; Tauri CSP wildcard | Runtime; image load (host from API) |
| `api.github.com` | Update check — latest release JSON | `app/.../utils/AppUpdate.kt:24`; `providers/github/GitHub.kt:40`; `windows/.../Updater.kt:57` | Runtime; Android at most every 6 h while on screen, desktop on demand |
| `github.com` | Release page / APK + installer download | `AppUpdate.kt:25,55,59`; `windows/.../SettingsScreen.kt:1092`; UI links | Link-only / user tap |
| `open.spotify.com` | Spotify embed HTML (`/embed/...`) for playlist & track metadata | `app/.../playlistimport/SpotifySource.kt:62,69`; `app/.../k4/SpotifyApi.kt:59,79`; `rust-core/src/spotify.rs:183`; manifest deep links | Runtime when user imports/opens Spotify links (no account) |
| `play.spotify.com` | Legacy Spotify link handling | manifest `AndroidManifest.xml:194-204`; `rust-core/src/spotify.rs:461,505` | Link-only; embed fetch uses `open.spotify.com` |
| `api.spotify.com` | Spotify Web API search | `windows-tauri/spotify-poc/src/lib.rs:869` | POC only, with user's own OAuth token |
| `accounts.spotify.com` | OAuth authorize/token exchange (via `librespot-oauth`) | `windows-tauri/spotify-poc` dependency (not a source literal) | POC only — **unverified** (handled inside dependency) |
| `i.scdn.co`, `p.scdn.co` | Spotify cover art / 30 s preview URLs from API | `rust-core/src/spotify.rs:529-581`; Tauri CSP wildcard | Runtime if such URLs appear; only `https` accepted (`spotify.rs:584,608`) |
| `lrclib.net` | Lyrics lookup | `providers/lrclib/.../LrcLib.kt:41` | Runtime |
| `sponsor.ajay.app` | SponsorBlock segment lookup — sends watched **YouTube video ID** | `providers/sponsorblock/.../SponsorBlock.kt:28`; `PlayerService.kt:1040-1044` | Runtime **only when opt-in setting enabled** (default `false`, `PlayerPreferences.kt:75-76`); never sends local/JioSaavn tracks (`PlayerService.kt:1040`) |
| `krcs.kugou.com`, `mobileservice.kugou.com` | Kugou lyrics / search | `providers/kugou/.../KuGou.kt:64,140` | Runtime |
| `www.jiosaavn.com` | JioSaavn search & `song.getDetails` (query in URL) | `app/.../k4/JioSaavnApi.kt:62,106` | Runtime; query string stripped by log redaction |
| `saavncdn.com` + `h.saavncdn.com`, `aac.saavncdn.com`, `new.saavncdn.com` | JioSaavn media streams | From API response; trusted-host validation in `rust-core/src/saavn.rs:404-414`; Tauri CSP wildcard | Runtime; host returned by JioSaavn, not hard-coded as an endpoint |
| `k4audio.vercel.app` | Discord rich-presence logo URL (Discord fetches it) + website link | `windows/.../DiscordPresence.kt:41,153`; `windows/.../SettingsScreen.kt:1091`; Tauri UI link | Discord IPC (local pipe) only; app itself does not fetch |
| `kartiklangwan.vercel.app` | Creator site | `app/.../Brand.kt:9`; UI links | Link-only |
| `www.instagram.com` | Social link | `app/.../Brand.kt:8`; Tauri UI link | Link-only |
| `dontkillmyapp.com` | Battery-optimization help | `app/.../settings/OtherSettings.kt:252` | Link-only |
| `127.0.0.1` | OAuth loopback redirect `http://127.0.0.1:<port>/login` | `windows-tauri/spotify-poc/src/lib.rs:664` | POC only |
| dynamic LAN IPv4 | Phone↔PC library transfer (raw TCP, encrypted) | `providers/sync/.../LibraryTransfer.kt` | Runtime, LAN-only; IPv4 literals validated (`:84-88`) — not an internet host |
| `bellard.org` | QuickJS source tarball | `app/src/main/cpp/CMakeLists.txt:5` | Build-time only |
| `sourceforge.net` | Pinned libmpv dev archive | `.github/workflows/ci.yml:39` | CI only |
| `timestamp.digicert.com` | Authenticode timestamp | `scripts/trust-and-sign.ps1:105` | Dev-signing script only |
| `ipc.localhost` / `ipc:`; `discord-ipc-N` | Tauri IPC; Discord named pipe | `tauri.conf.json:26`; `DiscordPresence.kt:179` | Local IPC, **not** outbound network |

Not outbound (test/doc noise explicitly excluded): `evil.example`, `notyoutube.com`, `youtube.com.evil.*`, `saavncdn.com.evil.com`, `user@…`, `https://x/…` — all appear only in negative tests / URL-parser unit tests / comments.

---

## Verdict on "no telemetry"

**Supported (static analysis).** No telemetry, analytics, or crash-reporting SDK or endpoint was found:

- No Firebase, Crashlytics, Sentry, Mixpanel, PostHog, Google Analytics, ACRA, Amplitude, Segment, Datadog, Bugsnag, Flurry, Countly or AppMetrica dependency in any `build.gradle.kts`, `gradle/libs.versions.toml`, `Cargo.toml`, `Cargo.lock`, `package.json` or source file.
- All HTTP POSTs go to YouTube Innertube content APIs; all GETs go to content/metadata providers (YouTube, GitHub releases, JioSaavn, Kugou, LrcLib, SponsorBlock, Spotify) — see host table. No POST/upload to a first-party or third-party analytics host.
- Crash/uncaught-exception handlers write to the local log only (`CrashGuard.kt`, `MainApplication.kt`, desktop `Main.kt:94`); no crash-reporting transport.
- `androidx.media3…analytics` is local ExoPlayer playback statistics used for the in-app listening-time display, with no network reporter.
- The codebase explicitly documents "no telemetry" (`windows-tauri/spotify-poc/src/lib.rs:13`) and "no ads, no account and no tracking" (`app/src/main/res/values/faq.xml:8`); no contradicting code found.

**Caveats (marked unverified):** (1) No dynamic traffic capture was possible — no network was used, per scope; this is a source/manifest audit. (2) Bundled third-party binaries (`yt-dlp`, `libmpv`, QuickJS, `librespot`) were not audited for their own network behaviour; e.g. yt-dlp fetches from YouTube and can auto-update (`Maintenance.kt:216-230`). (3) The Spotify POC's OAuth/`apresolve` traffic lives inside `librespot-*` dependencies and was not inspected. (4) The privacy-relevant exception is opt-in **SponsorBlock**: when enabled, watched YouTube video IDs are sent to `sponsor.ajay.app` — not telemetry in the analytics sense, but a third-party disclosure worth disclosing in user-facing docs.

**Bottom line:** the "no telemetry" claim holds for the shipped Android app, Kotlin desktop app and Tauri app as authored. The residual risks in this report are log hygiene (F4–F7), public hard-coded client keys (F1–F3), and the POC token cache (F8) — not hidden tracking.
