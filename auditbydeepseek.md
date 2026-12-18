# K4 Audio 2.14.27 — independent deep audit

**Repo:** `C:\Users\kumak\Downloads\K4Audio-main\K4Audio-main` · HEAD `8c5e985` · **56 modified + 31 untracked files, 7,406 insertions / 1,605 deletions — all Dec 15–16 work is uncommitted.**  
Baseline: [`REVIEWAGENT.md`](REVIEWAGENT.md) (61-item register, 2026-12-15), re-verified against the current dirty tree. Read-only audit; nothing in the repo was edited.

## 1. What I actually ran

| Check | Result |
|---|---|
| `rust-core` tests | **106 passed, 0 failed** |
| `windows-tauri` lib tests | **144 passed, 0 failed, 1 ignored**, exit 0 |
| Android `:app:testDebugUnitTest --offline` (current tree) | **BUILD SUCCESSFUL, exit 0**; 29 result XMLs = **149 tests, 0 failures, 2 skipped** |
| UI `npm run build` | exit 0, Vite build OK |
| UI `node scripts/audit.mjs` | **ALL PASS** (palette/contrast audit) |
| Release APK signature (`apksigner`) | V2 signer **`CN=K4 Audio Local Release`**, cert SHA-256 `a8fb7792…` — not debug-signed |
| `scripts/verify-tauri-native.ps1` | **not run** (needs PowerShell 7; no `pwsh` here) |
| UI Edge smoke suite | not rerun here (needs `playwright-core` install; now in CI) |

Artefacts inspected: `build/audit/release-delivery/` contains `K4Audio-2.14.27-Android-Release.apk` (27,777,315 B), `K4 Audio_2.14.27_x64-setup.exe` (54,000,020 B), `K4 Audio.exe` (8,548,352 B); `release-artifacts/SHA256SUMS.txt` still lists the **debug** APK (`2c9615…`), the setup (`654c93…`) and portable exe (`35e481…`), plus the three native files.

## 2. New defects in the uncommitted Dec 15–16 work

### N1 — P2: Tauri download publish is permanently stuck if the target file already exists
`windows-tauri/src-tauri/src/downloads.rs:361-372`

```rust
let name = format!("{}.{}", safe_name(&track.id), extension);
let target = self.dir.join(&name);
if let Err(e) = tokio::fs::rename(part, &target).await {
    let _ = tokio::fs::remove_file(part).await;
    return Err(format!("io error: {e}"));
}
```
On Windows `rename` fails when `target` exists. `run_download` only skips when the library index points at the file (`self.file(&track.id)`), so an orphaned download file (crash after rename but before `set_download`, or a reset/re-imported library with the downloads folder retained) makes every retry fail, deletes the fresh `.part`, and never replaces the target. The WORKLOG line “stopped removing an existing file when publishing a new download fails” describes the fix that caused this: preserving the old file also removed target replacement/retry. Fix: replace the target atomically (or remove/`ReplaceFile` first) when the target belongs to the same hash name, then commit the index.

### N2 — P2: `Player::restore()` does not invalidate in-flight radio fill
`windows-tauri/src-tauri/src/player.rs:1420-1439` vs `:774-776`, `:828-845`, `:966-968`

`restore()` clears `g.radio = None` and bumps `queue_version`, but **does not bump `radio_version` or clear `radio_filling`**. `play_inner` (`:774-776`) and `clear_queue` (`:966-968`) bump both. If `fill_radio` is awaiting `radio.next(&self.innertube)` (`:834`) while a queue restore runs, its version check `if g.radio_version != version` (`:839`) passes, so it runs `g.radio_filling = false; g.radio = Some(radio); if !append_radio(...)` (`:840-845`) and appends the **old queue’s** radio tracks into the freshly restored queue, reattaching the old radio seed. Fix: bump `radio_version` and set `radio_filling = false` in `restore()`.

### N3 — P3: Slow-YouTube timeout changed to 1.5 s, but header/docs and Kotlin still say 7 s
- `rust-core/src/resolver.rs:22`: `pub const SLOW_YOUTUBE_MS: u64 = 1_500;` (test asserts 1,500 at `:345`)
- `windows-tauri/src-tauri/src/resolver.rs:3-4`: header still documents “**7 s slow-YouTube threshold**”
- legacy Kotlin `windows/.../player/StreamResolver.kt:456`: `SLOW_YOUTUBE_MS = 7_000L`
- `resolver.rs:591-603`: comment says “yt-dlp normally answers in 2–3 s. When it is slow…” but the timeout wrapper uses `SLOW_YOUTUBE_MS` (1.5 s), so a normal cold yt-dlp resolution always trips the “YouTube is slow” branch and launches the JioSaavn stand-in race (`Stream::temporary()`). Intent may be deliberate, but the documented threshold, the comment and Kotlin parity all disagree. Either raise the timeout to match real yt-dlp timing or update the docs and accept temporary-stream fallbacks on every cold resolve.

### N4 — P3: `yt-dlp -U` output remains uncapped
`yt_dlp_lines` is now capped correctly (`resolver.rs:1006-1021`, 256 KiB via `read_capped`), fixing R-P3-14, but `yt_dlp_update` (`resolver.rs:1026-1054`) still calls `cmd.output()` with a 900 s timeout and no byte cap. Low reachability, same class of hardening gap.

### Refuted suspicion
`Controls.kt`’s new `collectAsStateWithLifecycle` use is **not** a missing dependency — many pre-existing files use it, and the current tree compiles and passes Android unit tests.

## 3. Prior 61-item register — current delta

### P0
| ID | Status | Evidence |
|---|---|---|
| R-P0-1 Library split, one-way takeover | **OPEN** | Rust still owns `library.json`, Kotlin `data.db`; legacy import is read-only/once (`legacy.rs`, `library.rs`); WORKLOG admits “Rust and Kotlin still have separate live libraries.” |
| R-P0-2 Backup schism + lyrics loss | **PARTIAL → mostly fixed** | Rust JSON export now includes `lyrics` (`library.rs:138, 186-193`), restore commits lyrics atomically (`:225-253, 320-365`), and new `export_kotlin_backup` (`:201-223`) writes a Room v30 SQLite file. Remaining: Kotlin still cannot read Rust JSON backups; library split remains. |

### P1
| ID | Status | Evidence |
|---|---|---|
| R-P1-1 `versionCode` frozen | **OPEN** | `app/build.gradle.kts:56` still `?: 2143000`; `output-metadata.json` confirms `2143000`. |
| R-P1-2 Windows Room no migrations, v30 pin | **OPEN** | `K4Database.kt:33-41` still `version = 30`, no migrations; Android has migrations. |
| R-P1-3 Tauri native tools unmanaged/mismatched | **PARTIAL** | New untracked `scripts/verify-tauri-native.ps1` pins `libmpv 5080e00c…`, `qjs`, `WebView2`, and the 140-file yt-dlp tree digest — good. But it is referenced **only** in `docs/BUILD-AND-RUN.md:154` (not CI/Gradle/bundle), and CI still pins `f40293dc…` (`ci.yml:35-53`), a different libmpv from shipped/script pin `5080e00c…`. Clean-checkout acquisition/provenance still open. |
| R-P1-4 CI validates a fraction | **MOSTLY FIXED** | `ci.yml` now adds `rust-core` (`cargo test --locked --all-features`) and `windows-tauri` (npm ci/build/audit, Edge smoke, `cargo test --locked --lib`, clippy `-D warnings`). Still missing: Tauri installer/release build, `verify-tauri-native.ps1`, detekt, full parity with KSP outputs, `verify-release.ps1`. |
| R-P1-5 Signed release path / debug artefacts | **PARTIAL** | `build/audit/release-delivery/K4Audio-2.14.27-Android-Release.apk` (27.77 MB) is V2-signed `CN=K4 Audio Local Release` (verified). But it is self-signed/local, absent from `release-artifacts/` and `SHA256SUMS.txt` (which still lists `K4Audio-android-debug.apk`), and the Windows installer remains unsigned. |
| R-P1-6 Newest features uncommitted | **OPEN / worse** | 56 modified + 31 untracked (87 entries) vs 57 at baseline; HEAD still lacks new Rust modules/UI. |
| R-P1-7 Settings mirrored-key staleness | **FIXED in working tree** | `settings.rs:569 adopt_old_names`, `:628 mirror_appearance_key`, called on load `:545`; shared-appearance test claimed in WORKLOG; code present. Not yet committed. |
| R-P1-8 SQLite↔JSON conversion drops fields | **OPEN** (Rust→Kotlin mitigated) | `legacy.rs` import still omits Song `loudnessBoost`/`blacklisted`, Album extras, Playlist `browseId`/thumbnail, `SongAlbumMap.position`, Lyrics `startTime`, tables `Format`/`SearchQuery`/`PipedSession` (verified in insert statements). New `export_kotlin_backup` helps the reverse direction only. |

### P2
| ID | Status | Notes / evidence |
|---|---|---|
| R-P2-1 Android Auto off by default | **OPEN** | Manifest `:255-256` `android:enabled="false"`; README still lists Auto as a feature. |
| R-P2-2 “Interrupted downloads resume” | **DOC FIXED; capability absent** | README now says retry “starts the file again”; both Windows stacks still restart from byte 0 (no Range resume). Feature gap only. |
| R-P2-3 Shorts/live/embed/link gaps | **FIXED** | New shared `YouTubeLink.kt` (watch/shorts/live/embed/youtu.be + strict https/host/11-char validation), wired into Android `MainApplication.handleUrl`, Kotlin-Windows `Links.kt`, manifest `:168-178`; Tauri `rust-core/youtube.rs:40-97` already matches. New `PlaybackAndLinksTest` passes. Residual: `/@handle` unsupported everywhere; Kotlin-Windows `Links.kt` still handles only playlist/channel (no `/search`, `/c/`). |
| R-P2-4 Updater degradation | **PARTIAL** | Legacy `Updater.kt` now rejects non-`Valid`/non-`NotSigned` Authenticode and finds Windows PowerShell module path (fixes HashMismatch-as-unsigned). Tauri still requires exact `K4 Audio_{v}_x64-setup.exe` (`updater.rs:95`) while README/published release uses legacy `K4Audio-Setup-2.14.27.exe`; live release digest unverified. |
| R-P2-5 README table matches no local artefact | **OPEN** | README still lists 26.4 MB APK `5265969A…` and 116.2 MB Inno `6BB412C7…`; local delivery is 27.77 MB release APK + 54.0 MB NSIS; `SHA256SUMS` still keys debug APK. |
| R-P2-6 Log redaction partial (Android 11 sites) | **MOSTLY FIXED** | 7/11 fixed: 5 `MainApplication.kt` sites + 2 `DatabaseSettings.kt` sites now use `redactedStackTrace()`. Remaining 4: `AudioEffects.kt:202,205`, `HomeLocalSongs.kt:184`, `PIP.kt:44`. (Kotlin-Windows `AppLog` call sites still pass raw exceptions too, e.g. `Downloads.kt:115`, `PlayerController.kt:640`.) |
| R-P2-7 LAN transfer bind/merge caps | **PARTIAL** | Shared `Receiver` accepts `bindHost` (`LibraryTransfer.kt:214-216`) and Windows passes `hosts.firstOrNull()` (`PhoneTransfer.kt:67`); wildcard fallback `ServerSocket(0)` remains when no host is known. `library.rs:703-760 merge_transfer` still has no entry-count caps beyond 32 MiB/128 MiB wire caps. |
| R-P2-8 yt-dlp unpinned | **OPEN** | `app/build.gradle.kts:209-212` ranges (`yt-dlp>=2026.08.19`, `yt-dlp-ejs>=0.8.0`); `app/src/main/python/download.py:70-72` runtime `pip install --upgrade --only-binary=:all: --no-deps "yt-dlp>=2026.08.19"` — still no hashes. |
| R-P2-9 `verify-release.ps1` hollow `-SkipBuild`, root export | **OPEN** | `scripts/verify-release.ps1:13-65`: SkipBuild still skips Python tests/Gradle/lint/build; copies to repo-root `K4Audio-v$version-RELEASE.apk`; never checks `versionCode`, Windows installer, or parity. |
| R-P2-10 `!!` force-unwraps on payloads | **OPEN** | `Innertube.kt:162,174,193,204,216`; `SpotifyApi.kt:115-116,161-162`; `SpotifySource.kt:188-189,204`, etc. unchanged. |
| R-P2-11 Android A-B loop UI-bound | **FIXED** | Moved to `PlaybackService` + `PlaybackSegment.kt` (`PlayerService.kt:277, 525-532, 1499-1505`); `Controls.kt:198-213` reflects service state; regression test in `PlaybackAndLinksTest`. |
| R-P2-12 Windows search suggestions dead | **OPEN** | Unchanged. |
| R-P2-13 Search history split | **OPEN** | Unchanged. |
| R-P2-14 Coexistence race | **OPEN** | Unchanged. |
| R-P2-15 Pin gate unreachable | **PARTIAL** | `verify-tauri-native.ps1` exists but unwired; CI libmpv fetch still `continue-on-error: true`, verify step warns + `exit 0` if DLL absent (`ci.yml:29-42`), so silent skip persists; hash mismatch fails only when the file exists. Gradle `verifyNativeTools` still not run by CI. |
| R-P2-16 No E2E artefact | **OPEN (manual only)** | WORKLOG describes isolated native checks; no committed E2E automation beyond the Edge smoke suite now in CI. |
| R-P2-17 `panic = "abort"` | **OPEN** | `src-tauri/Cargo.toml` `[profile.release] panic = "abort"`. |
| R-P2-18 No libmpv preflight | **OPEN** | Unchanged. |

### P3 / P4 (changes from baseline)
- **Fixed / addressed:** R-P3-3 (hidden/tray start now `restore_saved(startup_link.is_none() && !hidden)`, `lib.rs:152`), R-P3-5 (SponsorBlock requires `is_valid_youtube_id`, `lyrics.rs:222`), R-P3-7 (Tauri now has GPU marker/recovery notice: `lib.rs:62-66,121`, `commands.rs:485-490`, `main.ts:4289`, matching Kotlin `Main.kt:374-376`), R-P3-14 (`yt_dlp_lines` capped 256 KiB, `resolver.rs:1006-1021`; residual `yt_dlp_update` above), R-P3-18 (fresh tests rerun and match WORKLOG counts), R-P3-27 (`spotify-poc/` removed).
- **Partial:** R-P3-6 (per-file embedded artwork on Android `LocalArtwork.kt` + Windows `fillMissingSongArtwork`; Tauri scan prefers CoverFront and SHA-256 cover names `library.rs:1331-1341`, but `local_scan` is still an in-memory `Mutex<HashMap>` `library.rs:147,161` and Kotlin-Windows MD5 naming remains → cross-app duplicate covers and tag re-reads persist), R-P3-8 (README now documents B, divergences remain), R-P3-28 (A-B chip gains `clickable(role = Role.Button)` `Controls.kt:213`; remaining a11y gaps and Kotlin download-error swallow unchanged).
- **Still open:** R-P3-1 (`assetProtocol.scope ["**"]`, `tauri.conf.json:31-33`), R-P3-2 (500 cap), R-P3-4 library sorts only title/playTime/added (`library.rs:573-575`), R-P3-9 stream-cache truncation edge, R-P3-10 PiP guide still “Pinch **outward**” (`UserGuide.kt:132`) and omits auto-PiP, R-P3-11 leanback declared/no TV support (`AndroidManifest.xml:6,89`), R-P3-12 dead PlayerService intent filters (`:225-238`), R-P3-13 `player_set_audio_device` still unwired (only comment `main.ts:2761`), `api.resetSettings` still dead (`api.ts:1718`), R-P3-15 Kotlin resolver unbounded `readText()` (`StreamResolver.kt:340,343`), R-P3-16 Kotlin `color.ini` uncapped (`SettingsScreen.kt:654`), R-P3-17 detekt not in CI, R-P3-20 version literals still hardcoded in `api.ts` (`:1055,1484,1724,1727-1728`), R-P3-21 policy manifest entries still present (`:17,28,40`), R-P3-22 transfer host-range drift, R-P3-23 HTML-escaping discipline (no raw sink found in sampled sinks; CSP backstop), R-P3-24 disk footprint (not re-measured), R-P3-26 `PipedSession` dead entity.
- **P4 unchanged:** R-P4-1 ten dead settings keys (`api.ts` only; `main.ts` only writes `cacheMb`), R-P4-2 island default-on, R-P4-3 mock scheme cap, R-P4-4 Discord cover excludes local, R-P4-5 Kotlin degrades `BlueHour`/`Studio`, R-P4-6 stand-in cache size (512 vs 128).

## 4. Other uncommitted work confirmed sound

- **Backup/restore journaling:** JSON export carries lyrics; staged SQLite restore/recovery logic (`library.rs:225-365`) and `export_kotlin_backup`; UI disclosure updated per WORKLOG.
- **Download cancel fix + strict `.part` sweep:** `downloads.rs` `DoneGuard` and `is_download_partial` (`:483`) only remove `64-hex-<seq>.part` (`temp_part` `:378` pairs with `safe_name` `paths.rs:182`), avoiding deletion of unrelated files.
- **Settings shared appearance aliases:** `settings.rs:569-628`.
- **Android AppUpdate:** asset URL whitelist, response cap, mutex; `UpdateCard.kt` prevents double checks and reports failed link open.
- **Timer:** `TimerJob.kt` uses `elapsedRealtime`.
- **yt-dlp update:** `-U` serialized with lookup RwLock (`resolver.rs:1003-1006`), 15 min timeout.
- **Tauri commands/API:** 104 `#[tauri::command]` functions = 104 registered in `lib.rs`; every `api.ts` invoke maps to a registered command; only non-command helpers (`classify_link`, `remember_ytdlp_update`) lack API.md entries. Contract is clean.
- **browse.rs:** video-id/host validation, 50-page cap, cursor validation, no defect found.
- **Main.ts HTML sinks sampled:** all dynamic interpolations use `esc()`/`coverImage()`; no raw interpolation sink found (consistent with `audit.mjs` pass).
- **Kotlin desktop link/updater fixes:** shared strict YouTube link parser; PowerShell path/module fix; DAO `fillMissingSongArtwork` changes no schema (still v30).

## 5. README / WORKLOG / artefact drift ledger

1. **README download table** still points to old APK/Inno sizes/hashes while Dec 16 delivery produced a 27.77 MB locally signed release APK and 54 MB NSIS setup; `SHA256SUMS.txt` still lists the debug APK (`2c9615…`) and has no entry for the release APK.
2. **WORKLOG “Verified all 143 pinned native resource inputs”** — `verify-tauri-native.ps1` exists and matches `SHA256SUMS` for libmpv/qjs/WebView2, but it is not wired into CI/Gradle and its libmpv pin (`5080e00c…`) disagrees with CI/Gradle pin (`f40293dc…`); script unrun here (no pwsh 7).
3. **WORKLOG “resolver.rs caps yt-dlp lookup output”** — true for `yt_dlp_lines`, not for `yt_dlp_update` output.
4. **WORKLOG “Android logs use redacted formatter”** — true for startup/backup paths (7 sites), but 4 raw-Throwable sites remain (`AudioEffects.kt:202,205`, `HomeLocalSongs.kt:184`, `PIP.kt:44`).
5. **WORKLOG “Music island fixed / draws once per frame…”** — runtime claim, not independently verifiable here; UI build/audit passed, runtime unverified.
6. **README “11 built-in colour schemes”** vs Tauri 13 schemes (prior P4) still stands; README shortcut list improved with B but still omits divergences.
7. **CI new jobs are uncommitted** — `.github/workflows/ci.yml` has the new rust-core/windows-tauri jobs only in the dirty tree, not in HEAD; workflow has never run on GitHub per WORKLOG.

## 6. Recommended order

1. Commit the tree first (87 uncommitted entries) so CI actually sees the new modules/UX.
2. Fix **N1** `downloads.rs` publish replacement and **N2** `player.rs` `restore()` radio-version bump — both are small, high-value fixes.
3. Resolve P0 data split: either single store or two-way sync/disclosure; keep Kotlin-compatible export + lyrics in JSON.
4. Derive `versionCode` from version, add Windows Room migrations, wire `verify-tauri-native.ps1` into CI/release and reconcile the libmpv pin.
5. Sign Windows installer in-build; align updater asset name (`K4 Audio_{v}_x64-setup.exe`) with release pipeline; update README table/`SHA256SUMS.txt` to the artefacts actually shipped.
6. Clean remaining hardening/redaction/dead-surface items from §3 (the 4 raw log sites, transfer caps, Kotlin output/color.ini caps, detekt, `!!` payload parsing, unwired commands/settings, PiP guide, TV declaration, shortcut docs).

**Limits:** Static/code + unit-test verification only; live playback/resolver races, libmpv playback, Android device/emulator behavior (including Room restore identity), QR transfer on real LAN, updater against a real GitHub release, Windows installer interaction, and UI smoke in Edge were not re-run in this audit.
