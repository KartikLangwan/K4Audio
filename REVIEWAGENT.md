# REVIEWAGENT.md — Independent review & consolidated deep audit

**App:** K4 Audio 2.14.27 (Android + Windows) · **Date:** 2026-12-15
**Repo audited:** `C:\Users\kumak\Downloads\K4Audio-main\K4Audio-main` — HEAD `8c5e985` on `main`, **dirty working tree as audited** (32 modified / 25 untracked / 0 deleted, 57 porcelain entries), plus the reference zip `K4Audio-main (1).zip` beside the repo (SHA-256 `b680aa784b6f37f9237ce3c7ea40908a0d4941384315fffe6854435b7b39a091`, reviewer- and agent-verified).

**Nature of this audit — read this first.** Every agent (including the reviewer) was **read-only: no edits, no builds, no tests run, no installs, no network calls**. "WORKING-IN-CODE" therefore means *fully wired end-to-end in source*, never *observed running*. Anything needing a device, a live provider, a real install, or a signed release is labelled **UNVERIFIED / needs-runtime** throughout (§11). Test-suite numbers below are counts of **artefacts already on disk**, not re-executions. This file is the only code-adjacent change the audit made (plus its `WORKLOG.md` entry). Paths below are relative to the repo root unless stated.

> Severity basis: **P0** = certain data loss / silent data divergence on a documented user path. **P1** = release-blocking or high-impact functional/integrity defect. **P2** = user-visible defect, overclaim, or integrity weakness with preconditions. **P3** = minor defect, drift, or hardening gap. **P4** = cosmetic / no user harm. Where agents disagreed on severity, §5 shows the final ruling and §6 records every change.

**Headline numbers:** 0 crash/security P0 · **2 data P0s** · 8 P1 · 18 P2 · 27 P3 · 6 P4 register items (61 total, §5) · 11 refuted/corrected round-1 draft claims (§6) · parity **33 Equal / 15 Partial / 8 Divergent / 5 Improved-in-Tauri / 1 Missing of 62 features (61% equal-or-better)**.

---

## 1. How this report was made — models used (provenance)

Seven sub-agents ran under two verified model IDs (`opencode` provider; the Paseo `muse` provider was unavailable, so the opencode-hosted Muse model was used). Model IDs were confirmed with `list_models` before launch — not guessed. All were instructed: read-only, cite `file:line`, do not trust `docs/AUDIT*`, `docs/compare/*`, or `WORKLOG.md` without re-verifying in code.

| # | Agent slice | Model (exact ID) | Session ID | Deliveries | Final status |
|---|---|---|---|---|---|
| 1 | Original Kotlin truth (Android + Windows-Kotlin + shared) | `opencode/muse-ember-1.1-free` | `ses_d86f4edfeffe2rXAS0zSMJjYB4` | 1 | Complete |
| 2 | Tauri/Rust truth (`windows-tauri/`, `rust-core/`) | `opencode/deepseek-v4.1-flash-free` | `ses_d86f4edf4ffeH6VMdhqSGCJeIU` | **3** (draft → revised → addendum; only the last two count) | Complete |
| 3 | Parity: Kotlin Windows vs Tauri + zip drift | `opencode/muse-ember-1.1-free` | `ses_d86f4eddfffeHWj4gI6qiqMRA4` | 1 | Complete |
| 4 | Cross-cutting: security, build/CI/release, test evidence | `opencode/deepseek-v4.1-flash-free` | `ses_d86f4edc3ffeMjDBZZt3xg2vWN` | 1 | Complete |
| 5 | Final sweep A (round 2): missed features, dead wiring, refutations | `opencode/muse-ember-1.1-free` | `ses_d86de18deffewFjL3HFopLNSoW` | 1 | Complete |
| 6 | Final sweep B (round 2): missed defects, subprocess/HTML/log/secrets recounts | `opencode/deepseek-v4.1-flash-free` | `ses_d86de18d0ffeaHhBXlt6FN9KU5` | 1 | Complete |
| 7 | Final adjudicator (round 2): severity rulings, warnings audit, README ledger | `opencode/muse-ember-1.1-free` | `ses_d86dc086fffegTnQRpvnd2FUt6` | 1 | Complete |
| 8 | **Reviewer agent (author of this file)** — dedup, severity rulings, spot-checks, synthesis | `opencode/muse-ember-1.1-free` (same harness model as agents 1, 3, 5, 7 — disclosed) | main session | — | This report |

### Which model performed best? (reviewer verdict, with bias caveat)

| Agent | First-delivery refuted load-bearing claims (reviewer-checked) | Revisions | Citation exactness on re-check |
|---|---|---|---|
| 1 Muse Kotlin | **0** | 0 | Exact (manifest :250, DB :40, zip SHA) |
| 3 Muse Parity | **0** | 0 | Exact (`lib.rs:490`, `updater.rs:95`, matrix arithmetic 33+15+8+5+1=62) |
| 5 Muse Sweep A | **0** (it *corrected* agent 1 on core/compose TODOs) | 0 | Exact (Shorts sites, command recount 106) |
| 7 Muse Adjudicator | **0** on reviewer-sampled rulings (3/3 exact) | 0 | Exact (`downloads.rs:163`, `main.ts:696`) |
| 2 DeepSeek Tauri | **5 in draft** (integrity P0, UriSegment, registry mismatch, http-fallback P0, build-artefact-inflated counts) — all self-corrected by the revision+addendum, whose citations then proved exact | **2** | Final version exact |
| 4 DeepSeek Cross-cutting | **0 refuted on checked items**; two counts superseded by Sweep B recounts (innerHTML 116→34 assignments by method; log sites 10→11) | 0 | Strong (`versionCode`, hashes, artefact tables) |
| 6 DeepSeek Sweep B | **0** | 0 | Exact (`resolver.rs:1013`, `SettingsScreen.kt:654`, pin-gate chain) |

**Verdict:** **Muse was the best overall model for judgement-heavy work** (feature truth, parity, adjudication) — correct on first delivery in all four of its passes, with the Parity agent singled out independently by the adjudicator for the hardest claim type (cross-codebase comparative equality, verified exact in both stacks). **DeepSeek was best for bulk evidence work** (artefact/hash/recount tables in agents 4 and 6 were excellent and single-pass), but its Tauri draft shows it needs a verification round on interpretive claims. Speed: the harness exposes no trustworthy per-agent wall-clock, so no latency claim is made; revision-count is the honest proxy, and Muse needed none. **Bias caveat:** the adjudicator (Muse) praised a Muse agent, and the reviewer is also Muse-family — three layers of the same family. The verdict above therefore rests on the *reproducible* metrics (refutation counts + line-exact re-checks any reader can rerun with grep), not on the adjudicator's opinion.

---

## 2. Executive verdict

1. **The original Kotlin app (Android + Windows Compose) is real and substantially complete.** Playback, resolvers, downloads, queue persistence, search, lyrics, import, transfer, and the Windows shell are genuine implementations on both platforms — no stubbed headline features, no mock UI in `main` code (Agent 1, reviewer-confirmed samples).
2. **The Rust/Tauri port is also real**: 106 commands defined = 106 registered, real libmpv FFI, real YouTube/JioSaavn/Spotify/SoundCloud resolution, JSON library, downloads, updater, transfer, lyrics, SMTC/taskbar, island, Discord (Agent 2 revised-final). Its browser mock is correctly gated and cannot mask a missing backend in the packaged app.
3. **Tauri is a near-superset of Kotlin Windows for playback/discovery/shell (61% equal-or-better of 62 features)** — and even *improves* on Kotlin in places (live search suggestions, slow-network stand-in race, SoundCloud last resort, OS reduced-motion/transparency, SQLite merge-restore).
4. **But Tauri is NOT a safe drop-in replacement where data interchange is concerned — the audit's only P0s live there.** The library splits into Room `data.db` (Kotlin) vs `library.json` (Tauri); switching apps silently resurrects the stale library and loses the other era's likes/playlists/history/lyrics/download-index, with **no disclosure in either UI**. Backups are mutually unreadable in the Kotlin direction, and Tauri JSON backups silently exclude all lyrics.
5. **The release pipeline is weaker than the runtime code.** `versionCode` is a frozen literal (next APK cannot upgrade over 2.14.27), Tauri native binaries are untracked/unpinned (shipped libmpv matches no pin — three builds in circulation), CI compiles/tests only Kotlin, and the on-disk release artefacts are unsigned/debug while the README table describes builds that don't exist locally.
6. **Security posture is genuinely good**: no secrets in git, crypto/URL/path validation solid, subprocess sites all safe, capabilities minimal (`core:default`), privacy clean (no telemetry, Discord/cookies opt-in, cleartext disabled). The weaknesses are supply-chain/pinning and redaction completeness, not cryptography.
7. **No P0 crash/security defect was confirmed in any stack.** Every "working" runtime behaviour (live providers, SMTC, installs, updater E2E, QR with a real phone) remains **unverified** — see §11. Static audit cannot prove the absence of undiscovered bugs; §12 states exactly what was swept.

---

## 3. Evidence classes used in this report

- **WIRED / SUPPORTED-IN-CODE** — mechanism read end-to-end in source (UI → command/handler → backend/provider). Runtime still UNVERIFIED.
- **ARTEFACT-BACKED** — a test/log artefact on disk from 2026-12-14/15 supports the claim (counts in §9). Artefacts were *read*, not re-run; src-tauri artefacts lag the dirty tree by 2 tests (R-P3-19).
- **REVIEWER-VERIFIED ✓R** — the reviewer personally re-grepped/read the cited lines during this synthesis (log in Appendix B).
- **ADJUDICATED** — agents disagreed; the final severity/verdict is the round-2 adjudicator's ruling as adopted (or, where marked, the reviewer's own ruling) with dissent recorded.

---

## 4. Feature state summary

### 4.1 Original Kotlin (Agent 1; reviewer-confirmed samples)

Wired on both platforms (static): Media3/ExoPlayer + libmpv playback; resolver chains (Innertube → yt-dlp/QuickJS → JioSaavn → similar); Spotify-as-catalogue with preview last-resort (post-release addition, §4.3); SponsorBlock; downloads with patient-resolve guards; precache; queue/play-next/shuffle/repeat/A-B/radio; persistent queue + position resume; wait-for-connection without source-switching; EQ/bass/wide/reverb/loudness (algorithms differ per platform); local scan/tags; Room DBs; backup/restore; 5-tab search + pagination; playlist import; synced lyrics; Android Auto (**implemented but disabled by default**, R-P2-1); SMTC/media keys/taskbar/tray/island/Discord; 11 colour schemes + `color.ini` import (Kotlin Windows); GPU fallback + `--software`; SHA-verified updater; single instance; encrypted QR transfer; haptics/sleep-timer/speed chips (Android). Platform gaps: no Windows suggestions/surround, Windows-English-only i18n, Android A-B loop is UI-bound (R-P2-12).

### 4.2 Tauri/Rust port (Agent 2 revised-final; reviewer-confirmed samples)

Wired: player/queue/A-B/sleep/radio, full resolver with caches/pins/races, Spotify race, search + suggestions + paged tabs (500-cap, R-P3-2), browse pages, library/playlists/history/saved cards, local scan with approved-roots gate, downloads/stream-cache, lyrics providers + editor, 10-band EQ chain (identical filters to Kotlin), settings store with unknown-key passthrough + restore journal, tray/single-instance/argv links, SMTC/hotkeys/taskbar, startup registration, island (default-on), Discord (default-off), updater (SHA-256 + publisher rules), QR transfer (AES-GCM), backup/export + legacy Room import + staged SQLite restore, `color.ini` import (capped), yt-dlp version/update, window caption/DWM, app folder/logs. Dead/unwired surface: 16 UI-unwired commands (R-P3-13), 10 unconsumed settings keys (R-P4-1), `spotify-poc/` orphan crate (R-P3-27), `media://button` event with no consumer (informational, documented).

### 4.3 Parity vs original Kotlin Windows (Agent 3 — 62 features)

**33 EQUAL · 15 PARTIAL · 8 DIVERGENT · 5 IMPROVED-IN-TAURI · 1 MISSING-IN-TAURI.**
Partial: search pagination (500-cap/manual), Home, Explore/moods, cold-start multi-link (first-only), queue persistence preload, library sorts, local scan (cover-name duplication), saved-cards data fields, restore atomicity mix, settings compatibility, lyrics persistence split, single-instance coexistence, GPU-notice surfacing, colour-scheme storage/cap, SponsorBlock exclusion.
Divergent: mixed search (always-merge vs fill-only), search-history storage, link acceptance (UI http/shorts/browse vs strict backend), backup formats, one-way legacy takeover, settings mirror-key staleness, updater asset eligibility, installer identity (Inno GUID vs NSIS), `R` shortcut behaviour.
Improved: live suggestions, slow-YouTube direct-link race, SoundCloud/similar-upload last resort, preview/temporary hard-refusal for downloads, OS motion/transparency honoring.
Missing: Kotlin headless DevTools flags (`--selftest/--screenshots/--uitest/--dltest/--resumetest`) — developer/QA only.

**Zip drift (verified by hashing, Agent 3):** the supplied zip is genuinely v2.14.27 (86 Windows `.kt` files); the working tree has 95 (+9, 0 deleted) and **exactly 19 of the 86 differ**. The changes are a coherent post-release wave (Spotify end-to-end — absent from the zip entirely — log redaction, serialized writes, bounded caches, Content-Range validation, single-host transfer, `totalPlayTimeMs` on both platforms), not random drift. **Parity verdicts in this report are against the current tree; against the zip release, Tauri's Spotify advantage is larger.**

---

## 5. Master issue register (final severities, deduplicated)

### P0 — data divergence on documented paths

| ID | Issue | Evidence | Impact / reviewer status |
|---|---|---|---|
| R-P0-1 | **Library split, one-way takeover.** Tauri imports `data.db` once read-only (`legacy.rs:44`, flagged `legacy_imported` `library.rs:124`), then writes only `library.json` (`paths.rs:54-56`). Kotlin keeps reading `data.db`, `downloads.properties`, Room lyrics, Saavn pin files — none updated by Tauri. The code comment "going back to the old app loses nothing" (`lib.rs:490` ✓R exact) is false for post-import edits. **No UI in either app discloses the split** (adjudicator warnings audit; import is log-line only, `lib.rs:502`). | Switching back resurrects the pre-Tauri library; Tauri-era likes/playlists/history/lyrics/download-index silently invisible in Kotlin (and vice versa for Kotlin-era Room changes after the flag). Downloads files are shared but indexes split → orphaned/stale entries. No file corruption (read-only import) — the damage is silent divergence. ✓R |
| R-P0-2 | **Backup schism + lyrics loss.** Kotlin backup = Room `.db` (incl. Lyrics/Format/SearchQuery). Tauri backup = JSON `{library, settings}` (`library.rs:184-195`, export strips `lyricsRevision` at :178 ✓R) — **no lyrics field exists**; Kotlin cannot read Tauri JSON at all. Tauri *can* restore `.db` (replace-staged or merge) and that path *does* commit lyrics atomically (`library.rs:318-325` ✓R). Restore dialogs disclose neither the lyrics exclusion (JSON dialog `main.ts:696` ✓R exact) nor, in Kotlin, any pre-action confirmation (`SettingsScreen.kt:770-778`). | Cross-restore loses the whole library (Kotlin direction) or all saved/edited lyrics (Tauri-JSON direction, silent-but-recoverable on same PC where `lyrics.json` remains). ADJUDICATED. |

### P1 — release-blocking / high impact

| ID | Issue | Evidence |
|---|---|---|
| R-P1-1 | **Android `versionCode` frozen.** `app/build.gradle.kts:56` = `env ANDROID_VERSION_CODE ?: 2143000`; the env var appears **once in the entire repo — that line** ✓R. Artefact `output-metadata.json` confirms 2143000. Parity script checks version *strings*, never the code. Next release without the env var cannot install over 2.14.27. (WORKLOG records this as deliberately deferred pending release history — known ceiling, still a stopper.) |
| R-P1-2 | **Windows Room has no migrations; backup pins v30 exactly.** `K4Database.kt:40 version=30` ✓R, zero `addMigrations/autoMigrations/fallback` (grep ✓R); `Maintenance.kt:38-40` rejects `user_version != 30`. Android has full 1→30 chain. Pre-v30 Android backups unrestorable on Windows despite compatibility claims; the *next* Windows schema bump without migrations makes Room throw on open. Tauri `legacy.rs` likewise pins schema 30. |
| R-P1-3 | **Tauri native tools untracked, unpinned, and mismatched.** `windows-tauri/native/` is gitignored (`.gitignore:52`); `tauri.conf.json:36-41` bundles `libmpv-2.dll/qjs.exe/yt-dlp/WebView2Loader.dll` by path with **no hash gate on the Tauri side** (grep: no sha256/fetch script). Three libmpv builds on disk — pin `f40293dc…` (gradle+CI), shipped `5080e00c…` (`SHA256SUMS.txt`, 120,969,728 B), `.tools` copy `faf61874…` (123,719,168 B) — **none matches the pin**; qjs matches its pin exactly. Cause documented (SourceForge 403 → community build, `BUILD-AND-RUN.md:242-244`) but prose-only. *Adjudicator dissented (umbrella P2: completeness P2 + pinning P3); reviewer ruling P1 because a non-pin binary currently ships through the newest channel with no gate.* |
| R-P1-4 | **CI validates a fraction of the product.** Sole workflow `.github/workflows/ci.yml` runs `verify-library-parity --source-only`, `:app:testDebugUnitTest :app:lintDebug` (:23 ✓R), `-p windows test` (:57 ✓R). Never run in CI: any Rust build (`rust-core`, `src-tauri`, `spotify-poc`), Tauri `npm build`/smoke/audit, `detekt` (configured `build.gradle.kts:31-41`, never invoked — Sweep B: wired but unreachable ✓R mechanism), installers, `verify-release.ps1` full mode, full parity (schema half). The 25 untracked Rust modules have never been compiled by CI. |
| R-P1-5 | **Signed release path not reproducible; on-disk artefacts are unsigned/debug.** No `signtool` step in `windows/build.gradle.kts:276-299` or Tauri bundle config; the only signer (`scripts/trust-and-sign.ps1`) mints a self-signed dev CA and says "not for production". `release-artifacts/README.txt` itself labels the installer "unsigned local build" and the APK "development APK". Android release signing is correctly gated but reads only `ANDROID_NIGHTLY_KEYSTORE*` (`app/build.gradle.kts:83-105`). |
| R-P1-6 | **Newest features exist only as uncommitted work.** 32 modified + 25 untracked files; HEAD's `lib.rs` lacks `browse/discord/finder/island/legacy/lyrics/taskbar/transfer/updater/windows_shell` modules. `git clean -fd` deletes half the port plus the NSIS hook `tauri.conf.json` references. Delivery risk, not a code defect — but it is the state every other finding was audited against. |
| R-P1-7 | **Settings mirrored-key staleness (shared `settings.json`).** Tauri adopts old Kotlin key names only if its mirror keys are missing (`settings.rs:521-555`) and mirrors Tauri→Kotlin on write (`:567-589`), but nothing refreshes Tauri keys when Kotlin later changes the old keys — theme/glass/EQ-preset/scheme/accent/reduced-motion changes made in Kotlin are silently ignored by Tauri after its first save. No UI disclosure either way. Cosmetic sub-facet: Tauri-only `BlueHour`/`Studio` backgrounds degrade to `BlurredArtwork` in Kotlin (R-P4-5). |
| R-P1-8 | **SQLite→JSON conversion drops fields.** `legacy.rs` conversion omits e.g. `loudnessBoost`/`blacklisted`, `SongAlbumMap.position`, `Playlist.browseId/thumbnail`, `Lyrics.startTime`, Album `year/description/shareUrl`, Artist `timestamp`, and whole tables (`Format`, `SearchQuery`, `QueuedMediaItem`, `PipedSession`). Any `.db` restored/imported into Tauri permanently loses these. |

### P2 — user-visible defects, overclaims, integrity weaknesses

| ID | Issue | Evidence / notes |
|---|---|---|
| R-P2-1 | **Android Auto off by default.** Complete `PlayerMediaBrowserService` declares `android:enabled="false"` (`AndroidManifest.xml:250` ✓R read); enabling requires the Settings→Other toggle (`OtherSettings.kt:76-94`). README lists Android Auto as a plain feature. *Final P2 (reviewer downgrade from source P1: implementation complete, toggle discoverable, caller-gating appears intentional).* |
| R-P2-2 | **"Interrupted downloads resume" broken in BOTH Windows stacks.** Kotlin: `.part` swept at startup (`Downloads.kt:82-84`), fetch always from byte 0 (`:208`), errors delete the part. Tauri identical: `sweep_partials()` `downloads.rs:163` ✓R, fresh temp part, `File::create` truncation, 3 in-session retries each from 0. Parity EQUAL is correct; the defect is a shared README overclaim. Android/Media3 genuinely resumes. *Adjudicated P1→P2 (no data loss; lost time/bandwidth).* |
| R-P2-3 | **Link-segment gaps (family).** **Shorts (headline, Sweep A NEW, ✓R-verified in all three stacks):** Android has no `/shorts/` VIEW filter (manifest grep: zero ✓R) and `handleUrl` falls to the error toast (`MainApplication.kt:634-638` ✓R read); Kotlin-Windows `Links.kt:53-75` accepts only `youtu.be`/`watch` → silent `false` (full-file read ✓R); Tauri handles shorts (`rust-core/src/youtube.rs:70` ✓R + tests). Sub-facets: Kotlin-Windows also lacks `/search` and `/c/` that Android has (`MainApplication.kt:600,625` ✓R); **reviewer extension:** `/live/` and `/embed/` video forms are unsupported in *all* stacks' video-id extraction (P3 sub-facet); `/@handle` unsupported in Kotlin stacks. Tauri UI additionally accepts http/schemeless/browse links the strict backend rejects (parity row 12, divergent-but-harmless). |
| R-P2-4 | **Updater functional degradation (fails safe).** Tauri installs only the exact asset `K4 Audio_{v}_x64-setup.exe` (`updater.rs:95` ✓R) from a registered NSIS install — the currently published asset naming (`K4Audio-Setup-2.14.27.exe`, README:28) is *not installable* (asserted by its own test `updater.rs:317-324`); Kotlin accepts that naming (`Updater.kt:40`). Both require GitHub `digest` (`sha256:…`) — if the API omits it, both silently degrade to "open release page" (needs one live-release proof, §11). Unsigned running exe ⇒ publisher check skipped entirely (`updater.rs:230-238` ≡ `Updater.kt:143-166`), and Kotlin collapses `HashMismatch` to "unsigned" (`Updater.kt:130-133`) — reachable in practice because released builds are unsigned (R-P1-5). |
| R-P2-5 | **README download table matches no local artefact.** Table: APK 26.4 MB `5265969A…`, EXE 116.2 MB `6BB412C7…` (Inno). Disk: debug APK 58,775,469 B `2c961537…`, NSIS setup 53,969,261 B `00701cc1…` — different hashes, sizes, and product (NSIS vs Inno). Table is unverifiable locally and disagrees with what this tree produces. |
| R-P2-6 | **Log redaction partial.** URL-query stripping works and is tested (`Bytes.kt:13-22`, `log.rs:63-107`), but **11** Android sites pass raw `Throwable` to logcat bypassing it (recount ✓ Sweep B): `MainApplication.kt:215,220,236,261,713`, `AudioEffects.kt:202,205`, `DatabaseSettings.kt:79,136`, `HomeLocalSongs.kt:184`, `PIP.kt:44`. Tokens outside `?query` (Cookie/Authorization shapes) survive; redactor also mangles innocent prose after `?`. |
| R-P2-7 | **LAN transfer: Android receiver binds all interfaces; merge uncapped.** `LibraryTransfer.kt:216` falls back to `ServerSocket(0)` = `0.0.0.0` (Rust side correctly binds the advertised LAN address only, `transfer.rs:99`). Neither `import` nor `merge_transfer` (`library.rs:668`) caps entry counts: holder of the QR (5-min window) can push up to 32 MiB JSON / 128 MiB decompressed of likes/playlists. Crypto itself is solid (128-bit code, AES-GCM+AAD, LAN-literal host validation). |
| R-P2-8 | **yt-dlp unpinned at runtime and build.** `download.py:70-72` runtime `pip install --upgrade "yt-dlp>=2026.08.19"` (mitigations real: `--only-binary=:all: --no-deps`, single package; integrity absent — no hashes). Build-time Chaquopy deps are ranges too (`app/build.gradle.kts:211-213`) → non-reproducible APK payload, silent drift. |
| R-P2-9 | **`verify-release.ps1` hollow in `-SkipBuild` mode + exports to repo root.** Skip mode skips Python regression, unit tests, lint, and the release build; what remains is metadata/signature/existence checks and a copy to `K4Audio-v…-RELEASE.apk` in the repo root (kept out of git only by `*.apk` in `.gitignore`). Never checks `versionCode`, the Windows installer, or parity. README:146 describes full mode only. |
| R-P2-10 | **`!!` force-unwraps on payload-parsing paths** (crash-if-shape-changes; confidence medium — reachability depends on upstream payloads). Real risks: Innertube item keys (`Innertube.kt:162,174,193,204,216`), Spotify embed parsing (`SpotifyApi.kt:115,161`, `SpotifySource.kt:188,204`). Others enumerated by Agent 1 are safe-by-construction (`Smtc.kt:233`, `StreamCache.kt:47`, `ExoPlayer.kt:286` with its call sites). |
| R-P2-11 | **Android A-B loop lives in the composable.** 50 ms poll only while `Controls` is composed (`Controls.kt:177-210`); leaving the player screen kills the loop. Windows uses mpv-native loop points independent of UI. |
| R-P2-12 | **Windows search suggestions dead.** Imports only (`SearchScreen.kt:70,72`), zero call sites ✓R-confirmed by Sweep A; top bar submits directly. Android live; Tauri improved (dropdown). |
| R-P2-13 | **Search history split.** Room `SearchQuery` (Kotlin) vs `localStorage` (Tauri): never migrated, absent from Tauri backups. *Reviewer downgrade Parity-P1→P2: recreatable, low-stakes data.* |
| R-P2-14 | **Coexistence race.** Kotlin mutex single-instance vs Tauri plugin single-instance do not detect *each other*, yet both share `settings.json`/`queue.json`/downloads dir — concurrent runs are last-writer-wins on shared files. |
| R-P2-15 | **Pin gate unreachable (mechanism behind R-P1-3).** Sweep B NEW: Gradle `verifyNativeTools` (:136 ✓R) is reachable only via `stageNativeTools` (:150) ← `prepareAppResources` (:192) ← packaging; CI's `-p windows test` (:57 ✓R) never touches that graph. CI's standalone libmpv check exists but is best-effort (`continue-on-error` :35; absent DLL = warn-and-skip :47), and its fetch target `windows/downloads/mpv/libmpv-2.dll` is **missing** locally (hash recount ✓ Sweep B), so local native tests silently skip. |
| R-P2-16 | **No end-to-end verification artefact.** Unit/smoke artefacts exist and are largely backed (§9), but nothing exercises the Rust/native paths end-to-end (smoke stubs Tauri internals); "native check" claims in the untracked `docs/compare/TAURI-PORT-AUDIT-2026-12-15.md` are not reproducible from this tree. |
| R-P2-17 | **`panic = "abort"` in release** (`src-tauri/Cargo.toml`): any panic kills the whole app instead of rejecting one promise. No panicking user path found (all 4 `panic!` sites are `#[cfg(test)]` — Sweep A ✓); blast radius is the concern. |
| R-P2-18 | **No libmpv preflight (Tauri).** `app_info` exposes `libmpvAvailable` and Settings shows "not found", but the app starts regardless and the first Play fails late via a generic toast. |

### P3 — minor defects, drift, hardening

| ID | Issue |
|---|---|
| R-P3-1 | **`assetProtocol` scope `["**"]`** (`tauri.conf.json:33` ✓R read). Final **P3 defence-in-depth** (adjudicated; Sweep B HTML audit: 34 `innerHTML` assignments — 30 `main.ts` + 4 `island.ts` — every remote interpolation `esc()`'d, no raw sink; CSP `script-src 'self'`/`connect-src 'self' ipc:` leaves no exfiltration channel). Scope should still narrow to app-data/cover dirs. |
| R-P3-2 | **Search 500-item cap + manual load-more** (Tauri `main.ts:995,1065,1080`) vs Kotlin unbounded auto-pagination (`SearchScreen.kt:227`). Adjudicated P3 regression. |
| R-P3-3 | **Tray-hidden-start queue preload** (Tauri always preloads incl. network resolve, `lib.rs:144-150`; Kotlin gates on window-shown). Reviewer downgrade P1→P3. |
| R-P3-4 | **Narrower Tauri library sorts** (title/playTime/added only, `library.rs:532-549`, vs Kotlin DAO sort set). Reviewer downgrade P2→P3. |
| R-P3-5 | **SponsorBlock:** Tauri lacks Kotlin's local/Saavn exclusion → useless fetch for local/Saavn tracks (empty result in practice). |
| R-P3-6 | **Local-cover duplication + tag re-reads:** Kotlin MD5 cover names vs Tauri SHA-256 names in same dir (duplication/orphans); Tauri scan cache is memory-only (tags re-read every launch). Also: Tauri approved-roots gate refuses restored `local:` queue entries whose folder was removed; Kotlin plays them. |
| R-P3-7 | **GPU-recovery notice surfacing differs** (marker dirs differ data-vs-local; notice path differs). Core recovery mechanism equal. |
| R-P3-8 | **Shortcut divergences & doc gaps** (Sweep A): Kotlin handlers (←/→/↑/↓/M/S/R/L/B, Ctrl+P) absent from its documented list (`desktop.xml:96-105`); Tauri-only bindings (N/Q/F/`/`/+/`?`); Tauri's own table omits its Ctrl+P/Ctrl+L/`?`/`=`/`_` aliases; `R` cycles repeat (Kotlin) vs opens repeat options (Tauri) — documented per-platform but divergent. |
| R-P3-9 | **StreamCache truncated-file edge:** with no server total (`total<=0`), completion check passes on length alone (`StreamCache.kt:138`, same pattern `Downloads.kt:225`); needs clean-EOF truncation to bite (low-medium confidence). |
| R-P3-10 | **PiP user guide documents the wrong gesture:** guide says pinch *outward* (`UserGuide.kt:131-132`); code enters PiP on pinch-*in* (`Player.kt:269-275`, threshold .95). Guide also omits auto-PiP-on-background (`MainApplication.kt:563-567`). |
| R-P3-11 | **Android TV declared, unsupported:** leanback not-required + `LEANBACK_LAUNCHER` + banner in manifest, zero TV/leanback code or `androidx.tv` dependency. |
| R-P3-12 | **Dead intent-filters** on non-exported `PlayerService` (`MEDIA_PLAY_FROM_SEARCH`/`MEDIA_BUTTON`, manifest :219-231; no `onStartCommand` — handled by exported activity/receiver instead). |
| R-P3-13 | **Dead/stale UI surface (3 facets):** 16th UI-unwired command `player_set_audio_device` (works via settings patch instead; stale popover comment `main.ts:2637` — Sweep A recount corrected round-1's 15→16); dead TS `api.resetSettings()` (`api.ts:1711-1714`, zero callers); stale "backend-gap" comment (`main.ts:2529`, items it describes have handlers). |
| R-P3-14 | **Unbounded child-process output — Rust:** `yt_dlp_lines` uses `cmd.output()` 20 s no byte cap (`resolver.rs:1013` ✓R), reachable via remote-influenced queries (`finder.rs:77,90`); siblings are capped (8 MiB / 64 KiB). |
| R-P3-15 | **Unbounded child-process output — Kotlin:** whole stdout `readText()` (`StreamResolver.kt:340` ✓R), entire stderr read then `takeLast(2_000)` (:343 ✓R), into a `-Xmx384m` heap. Rust caps both — asymmetric. |
| R-P3-16 | **Kotlin-Windows `color.ini` import uncapped:** `readText()` on user-chosen file (`SettingsScreen.kt:654` ✓R) → parse with no size/section/name caps. Tauri port of same feature is capped 3 ways (64 KiB, 8 schemes, ≤128 chars/no control chars). |
| R-P3-17 | **Detekt wired but never enforced** (mechanism facet of R-P1-4): plugin + `detekt.yml` + compose/ktlint plugins exist; CI and `verify-release.ps1` never invoke it. |
| R-P3-18 | **Test artefacts stale vs tree:** src-tauri has 137 test attrs (136 expected) but freshest log says 134 passed + 1 ignored → **2 unaccounted**; multiple log generations (128/130/134; smoke 105 vs 116). Round-1 numbers reproducible for their logs, not a property of the current tree. |
| R-P3-19 | *(numbering folded into R-P3-18 in final count — see §12 note)* |
| R-P3-20 | **Version literal duplication:** `'2.14.27'` hardcoded ×5 in `ui/src/api.ts` (1049,1478,1717,1720,1721) + smoke mock (`smoke.mjs:686`); `ui/package.json` is `0.1.0`. Parity script guards only 3 of ~13 version locations (§9). |
| R-P3-21 | **Manifest policy-sensitive entries:** `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` (:17 ✓R, Play-flagged), `com.nothing.ketchum.permission.ENABLE` (:40 ✓R, third-party signature permission), `MODIFY_AUDIO_SETTINGS` (:28 ✓R, justification comment :27-34 — *note: the Dec-14 WORKLOG entry claiming its removal is stale vs current tree*). `usesCleartextTraffic="false"` (:68 ✓R) and `allowBackup="false"` (:59 ✓R) are correct. |
| R-P3-22 | **Transfer host-range drift:** Android accepts 127/8, 169.254/16, 100.64/10; Rust only `is_private()` — a CGNAT/VPN phone can scan a code the PC refuses to advertise. No security delta. |
| R-P3-23 | **HTML templating relies on `esc()` discipline** (34 assignments, all currently escaped per Sweep B audit; CSP is backstop). Residual risk only; no raw sink found. |
| R-P3-24 | **Disk/toolchain footprint:** Tauri `target` 11.3 GB, `spotify-poc/target` ~400 MB, `.tools` 8.25 GB incl. a full second repo copy (`.tools/original/`), parent zip 8.9 MB. All gitignored (hygiene fine); clean clone needs ~8 GB untracked tooling to build. |
| R-P3-25 | **TODO inventory (corrected total 8, all cosmetic):** Android 6 (`ExoPlayer.kt:295`, `PlayerService.kt:1024`, `AlbumSongs.kt:44`, `LocalSongSearch.kt:145`, `HomePlaylists.kt:173`, `SeekBar.kt:73`) + `core/ui/.../Appearance.kt:112` ✓R + `compose/reordering/.../AnimateItemPlacement.kt:13` (Sweep A correction — round-1's "zero in core" was wrong). Windows/providers: genuinely zero. |
| R-P3-26 | **`PipedSession` dead entity** registered in both DBs + schemas 26–30, never queried/written anywhere (kept for schema parity). |
| R-P3-27 | **`spotify-poc/` orphaned crate** (own target dir + status docs; referenced by no workspace/build; plaintext OAuth token cache under user ACL; runtime itself unverified — separate PoC, do not ship confusion). Reviewer downgrade P2→P3 (no user-facing impact). |
| R-P3-28 | **i18n/accessibility unevenness + swallowed download error:** Android locales carry 303–360/624 strings (English fallback), Windows English-only; Android A-B/sleep chips are clickable `BasicText` without role/semantics (`Controls.kt:195-262`); Windows download retry swallows the second exception (`Downloads.kt:107`), hiding the later cause. |

### P4 — cosmetic / no user harm

| ID | Issue |
|---|---|
| R-P4-1 | **10 dead settings keys** (`crossfade`, `gapless`, `normalizeVolume`, `spatial`, `loudnessNormalize`, `eqEnabled`, `eqBands`, `autoScan`, `downloadQuality`, `cacheMb`): types/defaults in `api.ts:134-164,250-259` only; zero UI controls (`main.ts` grep ✓R zero) and zero backend consumers (Sweep A, incl. snake_case; mpv's unconditional `gapless-audio=weak` is not keyed to the setting). Adjudicated P4 — shared-settings pollution only. |
| R-P4-2 | **Island created on every launch by default** — confirmed default-on in both stacks and README-advertised. Feature, not bug. |
| R-P4-3 | **Mock-only silent scheme-cap drop** (`main.ts:352`): unreachable in the real app (backend error fires first); mock mode only. Relatedly, the real 8-scheme cap is disclosed only *after* a failed import (`system.rs:556`), never upfront ("Any Spicetify theme's color.ini works here", `main.ts:1817`). |
| R-P4-4 | **Discord "with cover" excludes local covers** (https-only, `discord.rs:123-124` + asserting test) — README claim overbroad for local tracks; behaviour parity across stacks is EQUAL. |
| R-P4-5 | **Tauri-only backgrounds degrade silently in Kotlin:** `BlueHour`/`Studio` → `BlurredArtwork` fallback (`Settings.kt:132-134`; Tauri coerces unknown → `GlowAura`, `api.ts:1644`). Cosmetic facet of R-P1-7. (Also: Tauri ships **13** built-in schemes vs Kotlin/README 11 — underclaim, but the 2 extra ids don't exist in Kotlin.) |
| R-P4-6 | **Stand-in cache size differs:** Tauri 512 vs Kotlin 128 (`resolver.rs:127-128` vs `k4/Saavn.kt:63-64`). No user-visible effect found. |

**Register count: P0×2 + P1×8 + P2×18 + P3×27 (R-P3-1…28 minus folded R-P3-19) + P4×6 = 61 items.** (P3 numbering keeps R-P3-19 as a folded placeholder so cross-references in working notes stay stable.)

---

## 6. Refuted & corrected claims (round-1 drafts — do not republish)

| # | Claim (source) | Final truth | Evidence |
|---|---|---|---|
| F1 | `settings.rs` hard-fails without `<data_dir>/integrity.rs`/`.ok-marker` — **P0** (Tauri draft) | **No such file/mechanism.** No `integrity*` file exists; only restore-time `PRAGMA integrity_check` guards (`legacy.rs:54-56`, `Maintenance.kt:35`, `Database.kt:122`) ✓R+SweepA+B | Refuted ×3 independent checks |
| F2 | TS `UriSegment` type breaks Spotify serde — **P1** (Tauri draft) | Zero occurrences repo-wide ✓R; TS uses `{kind,id}` strings | Refuted |
| F3 | ~90/98 commands registered; registry mismatch (Tauri draft) | **106 defined = 106 registered, 0 mismatch** (104 `commands.rs` + 2 `island.rs`; `generate_handler!` `lib.rs:187-294`); `API.md` has exactly 2 errors: `notice` (event, not command) + missing `player_previous` | Independent recounts ×2 |
| F4 | Browser mock can mask missing backend in packaged app (Tauri draft) | Mock gated by `isTauri` (`api.ts:269,298-305`); real residual issue is silent `.catch(()=>[])` empty states (~10 sites) | Refuted as framed; reframed |
| F5 | Updater https→http fallback — **P0** (Tauri draft) | Only `http://` in `updater.rs` is a loopback test server inside `#[tokio::test]` (:327-338 ✓R read); production URLs pinned to https + exact URL equality (`updater.rs:15-16,97-104`; Kotlin `Updater.kt:72-75`) | Refuted |
| F6 | `rust-core` "unused/orphaned" by Tauri (Tauri draft) | **Partially used:** constants + `youtube_blocked`/`blocked_until_ms`/`cache_is_fresh`/`classify_yt_dlp_error` shared (`src-tauri/resolver.rs:25-31,178,187,351,1230` ✓R). But the Spotify-race *decisions* (`decide_spotify_race`, `StreamChoice`) are dead in the Windows binary (own `race_spotify_sources`/`prefer_full_source` :482,705-709 ✓R); `ffi` off by default. Final severity P2 drift risk (Agent 2 addendum, reviewer-exact). `pickBestMatch` (`matching.rs`) *is* genuinely shared — do not conflate. |
| F7 | 116 `innerHTML` assignments (Cross-cutting) | **34 assignments** by assignment-method recount (30+4); every remote interpolation escaped. The 116 figure is not reproduced under that method (superseded, method mismatch) | Sweep B audit |
| F8 | "Zero TODO in core" (Kotlin agent) | 2 exist: `Appearance.kt:112` ✓R, `AnimateItemPlacement.kt:13`. Windows/providers zero stands | Sweep A + ✓R |
| F9 | Android raw-Throwable log sites = 10 (Cross-cutting) | **11** (`PIP.kt:44` missed) | Sweep B recount |
| F10 | 15 UI-unwired commands (Tauri final) | **16** (`player_set_audio_device` added; feature works via settings) | Sweep A exact-literal recount |
| F11 | Tauri source counts "164 .rs / 187 .ts" (Tauri draft) | Build-artefact-inflated (target/node_modules/poc vendoring). Source-only reality: ~15.4k LOC Rust backend + 4.0k `k4-core` + 5.9k TS (Agent 2 revised) | Methodology correction |

**Severity corrections adopted during adjudication** (source → final): downloads-resume P1→P2 (R-P2-2) · dead settings keys P2→P4 (R-P4-1) · assetProtocol P2→P3 (R-P3-1) · Auto P1→P2 (R-P2-1) · search history P1→P2 (R-P2-13) · tray preload P1→P3 (R-P3-3) · library sorts P2→P3 (R-P3-4) · search cap P2→P3 (R-P3-2) · spotify-poc P2→P3 (R-P3-27) · native-tools combined-P1 → split ruling recorded under R-P1-3 (reviewer kept P1; adjudicator's umbrella-P2 dissent preserved there). Everything not listed kept its source severity.

---

## 7. README claim ledger (summary — full per-line ledger by adjudicator, Agent 7)

**Overclaimed / divergent (code contradicts or narrows the claim):** interrupted-downloads resume on Windows (R-P2-2) · Android Auto presented as plain feature (R-P2-3/R-P2-1) · "11 colour schemes" for Tauri (ships 13, R-P4-5) · Tauri in-app update for the currently-named release asset (R-P2-4) · "lyrics never lost" for Tauri JSON backups (R-P0-2) · 3D/surround in the generic effects list (present on Android, absent on Windows — `spatial` is a dead key) · Discord "with cover" for local tracks (R-P4-4) · cross-version backup compatibility implied broader than the v30 pin allows (R-P1-2) · GPU "switches automatically" (reality: next-launch recovery, not in-session switch — mechanism supported, wording overbroad).

**Supported in code (static):** both resolver chains and fallbacks · Spotify-link playback (current tree) · SponsorBlock · patient-download guards · precache · persistent queue/resume · wait-for-connection · EQ family (minus Windows surround) · local scan/drop-in folder · Room backups (within v30) · 5-tab search · playlist import · synced lyrics · SMTC/taskbar/tray/island · colour import (capped in Tauri) · keyboard shortcuts (with doc gaps R-P3-8) · GPU `--software` + recovery · Kotlin SHA-verified updater · QR transfer (LAN, encrypted) · resume-after-close · Shorts on Tauri only (R-P2-3).

**Unverifiable statically (U):** all performance/memory figures ("~1 s/<2 s starts", "~270 MB", "40% less memory", "3-hour mix seeks <1 s", "28 MB APK") · historical bugfix narratives (no 0:30 stop, no colour flash, two-click likes, double-draw/leak absolutes) · no-ads/no-account negatives (no surface found; absence not exhaustively proven) · Android-side specifics several agents didn't reach (cover fallbacks, notification-once, mini-player swipe-lock). Treat every U as *unproven*, not *false*.

---

## 8. Security & privacy summary (Agents 4+6, reviewer samples ✓R)

No P0 security defect. **Clean:** no tracked secrets/keys/keystores (public Innertube/DES/Discord constants correctly identified as public); subprocess audit — **15 spawn sites, all safe** (no shell string-building; PowerShell Authenticode via env+`-LiteralPath`; yt-dlp argv uses `--` separator / URL-prefixed ids); path traversal defended (`is_plain_file_name`, `validate_backup_path`, approved-roots gate); JSON backup caps (64 MiB file; 100k songs/10k playlists/500k edges/100k history/pins); SQLite restore opens read-only + `trusted_schema=OFF`; Tauri capabilities `core:default` only, no shell/http/fs plugins; Rust logging funnels through query-stripping; caches bounded everywhere *except* the transfer merge (R-P2-7) and child-process outputs (R-P3-14/15). **Weaknesses are R-P2-6 (redaction), R-P2-7 (bind/caps), R-P2-8/R-P1-3 (supply-chain pinning), R-P3-1 (asset scope), R-P3-23 (esc discipline).** Privacy posture: no telemetry/analytics endpoints found; Discord off by default and opt-in; browser-cookie reads opt-in via yt-dlp; Android cleartext explicitly false.

## 9. Build / release / test evidence (Agents 4+6 recounts)

**Version sync:** `2.14.27` agrees at root gradle, `windows/build.gradle.kts`, `.iss`, `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`, `API.md` ✓ — but `versionCode` is frozen (R-P1-1), the parity script guards only 3 of ~13 locations, and the UI duplicates the literal ×5 (R-P3-20). Full literal list was recounted by Sweep B (incl. `smoke.mjs:686`, `AppUpdateTest.kt:12`, lockfile).

**Test artefacts on disk (read, not re-run):**

| Suite | Artefact result | Verdict |
|---|---|---|
| Android unit | 28 XMLs, **147 tests / 0 fail / 2 skipped** (live-gated) | Backed |
| Android lint | 418 issues = 416 Warning + 2 Hint + **0 Error** | Backed (WORKLOG "416 warnings" exact) |
| Windows-Kotlin unit | 29 XMLs, **80 / 0 / 5 skipped** (4 libmpv + 1 VisualQa) | Backed (WORKLOG 79 stale by one) |
| `rust-core` | **105 passed** (matches source attr count exactly) | Backed, freshest logs |
| `src-tauri` | freshest log **134 passed + 1 ignored**; tree has 137 attrs → **2 unaccounted** (R-P3-18) | Backed-for-its-log; stale vs tree |
| UI smoke | newest logs **116 PASS / 0 FAIL**; older generation 105 | Backed for newest; generations coexist |
| Python downloader tests | file exists, assertions match `download.py`; no artefact | Claim-only |
| Library parity (full) | no log; both KSP outputs exist | Runnable, never recorded |
| detekt | **no report ever** | Not enforced (R-P3-17) |

**CI** (§R-P1-4): Kotlin compile+test+lint only. **Artefacts:** unsigned/debug (R-P1-5); README table matches none of them (R-P2-5); `release-artifacts/` is gitignored and self-consistent (`SHA256SUMS.txt` hashes verify against present files per Agent 4).

## 10. Git / delivery / disk hygiene

Working tree is the product right now: HEAD `8c5e985` lacks the newest 10 Rust modules, island UI, installer hook, and 6 public images (25 untracked files) plus 32 modified files (full lists in Agent 2 §6). `windows-tauri/native/` (121 MB libmpv et al.) and `.tools/` (8.25 GB toolchains incl. a duplicate repo copy) are gitignored — correct for git, fatal for clean-clone builds (no fetch/provision script exists for Tauri natives; Kotlin side has the gradle pin pattern to copy). `local.properties` (machine SDK path) is gitignored. No secrets tracked. Disk cleanup candidates: Tauri `target` 11.3 GB, `spotify-poc/target` ~400 MB, `.tools/original/` duplicate, parent-folder zip — **keep `.tools` toolchains themselves** (the documented local build depends on them).

---

## 11. Needs-runtime (explicitly NOT verified by this audit)

1. Any actual playback: resolver timing/races vs live YouTube (incl. yt-dlp bot-wall), JioSaavn DES/CDN variants, Spotify embed parsing + 1.5 s/6.5 s race, SponsorBlock/lyrics providers live.
2. libmpv load/play/seek/device-switch on real audio hardware; Kotlin Windows with the *pinned* binaries (absent locally, R-P1-3).
3. Android: Auto E2E once enabled; Chaquopy/yt-dlp cold start on device; Media3 download resume across process death; **Room restore identity-hash behaviour** — staged DB has `room_master_table` dropped pre-validation (`Database.kt:116-119`, Sweep B residual): whether Room adopts it or destructive-migrates (wiping a just-restored library) needs a device run with a real backup. *Highest-value single runtime test in this list.*
4. Windows shell: SMTC flyout/timeline, media keys + Bluetooth routing, taskbar thumbnails, tray, island positioning, Discord live handshake, DWM captions, GPU-crash recovery trigger, single-instance across the *two different apps*, `--quit`/`--wait-for-pid` vs NSIS `/K4WAITPID` handoffs.
5. Updater/installers E2E: GitHub `digest` presence on the real release (R-P2-4), signed-installer upgrade + relaunch + uninstall for both Inno and NSIS, portable-vs-installed detection, SmartScreen behaviour on unsigned builds.
6. Phone↔PC QR transfer with a real phone on real LAN/firewall; `PrecacheService` RESTART delivery to non-exported DownloadService.
7. Local scan/tag/cover extraction on real files; `scheme_import` 64 MiB+ IPC behaviour; `yt_dlp_lines`/Kotlin `readText()` memory ceilings under a hostile extractor.
8. Accessibility (TalkBack/Narrator), PiP pinch direction on hardware, leanback-on-TV behaviour, shortcut precedence edge cases (Ctrl+B vs B).
9. Whether the dirty tree compiles as-is in every configuration (no build was run by any auditor; artefacts suggest it did on 2026-12-14/15, minus the 2 unaccounted tests).

## 12. Convergence statement (the "audit again at the last time" gate)

Round 1 (4 agents) was **not** accepted as final. A round-2 final sweep was then run *after* completeness was believed: Sweep A (Muse, missed features), Sweep B (DeepSeek, missed defects), and a Muse adjudicator (severity rulings + warnings audit + README ledger) — 3 further agents, disjoint scopes. Round 2 found **no new P0/P1**, but did find new material: Sweep B's pin-gate mechanism (R-P2-15), unbounded-output asymmetries (R-P3-14/15), uncapped Kotlin `color.ini` (R-P3-16), stale artefacts (R-P3-18); Sweep A's Shorts P2 (R-P2-3), 16th unwired command, dead `resetSettings`, shortcut-doc gaps, PiP-guide error, TV declaration, dead intent filters. **Every round-2 load-bearing claim listed in Appendix B was then targeted-verified by the reviewer with his own greps/reads** (including a full read of `Links.kt`, `MainApplication.kt:595-654`, and `rust-core/src/youtube.rs:29-77`, which added the `/live/`+`/embed/` P3 sub-facet to R-P2-3). Only after that verification was this file written. **Honest limit:** this proves "a full second sweep + adjudication + reviewer re-check found no further P0–P2 beyond what is recorded here" — it does not and cannot prove zero undiscovered runtime bugs (§11).

*(R-P3-19 placeholder: folded into R-P3-18 during dedup; numbering retained for traceability.)*

## 13. Recommended fix order (report only — nothing was fixed)

1. **Commit the tree, then provision natives reproducibly** (fetch+hash script for `windows-tauri/native/`; one pinned libmpv build) — unblocks CI and every clean build. (R-P1-6, R-P1-3)
2. **Disclose/mitigate the data split before any app-switching release:** UI warnings on legacy import + JSON-backup lyrics exclusion; decide the long-term single library store. (R-P0-1/2)
3. **Derive `versionCode` from version name** (+ assert in parity script) using the fastlane release history so no downgrade is created. (R-P1-1)
4. **Wire `verifyNativeTools` into the test/CI graph** and make CI's libmpv fetch fail-closed. (R-P2-15)
5. **CI: add Rust + Tauri UI + detekt jobs**; run full parity with both KSP outputs. (R-P1-4, R-P3-17)
6. **Sign the Windows installer in-build; fix artefacts-or-README** (publish the advertised signed Inno build or rewrite the table to the NSIS artefact actually produced). (R-P1-5, R-P2-5)
7. **Unify updater asset naming** across clients/release pipeline; prove `digest` on a live release; distinguish `HashMismatch` from `UNSIGNED`. (R-P2-4)
8. **Route the 11 raw-Throwable log sites through redaction**; extend redactor to `Authorization:`/`Cookie:` shapes. (R-P2-6)
9. **Bind Android transfer receiver to the advertised LAN IP; cap merge entry counts** both sides. (R-P2-7)
10. **Pin Python deps with hashes** (build + runtime `download.py`). (R-P2-8)
11. **Link segments everywhere:** add `shorts` (Android filter + handlers, Kotlin-Windows) and decide `live`/`embed`/`@handle` policy consistently across all three stacks. (R-P2-3)
12. **Cap the uncapped inputs:** child-process output (both stacks), Kotlin `color.ini` import. (R-P3-14/15/16)
13. **Dead-surface cleanup:** wire or delete the 16 unwired commands' UI surface, dead `resetSettings`, 10 dead settings keys, stale comments, PiP guide text, TV declaration. (R-P3-10…13, R-P4-1)
14. **Runtime-test the Android restore identity-hash path on a device** before the next release (§11.3). (Sweep B residual)
15. **Housekeeping:** delete `target/` dirs + `.tools/original/` duplicate + parent zip (keep `.tools` toolchains); dedupe version literals. (R-P3-20/24)

---

## Appendix A — Zip drift detail (Agent 3, hash-verified)

Zip = v2.14.27, 86 Windows `.kt` files. Current tree: 95 files (+9 new, 0 deleted). The 19 differing files: `AppLog.kt`, `Links.kt`, `Main.kt`, `data/K4Dao.kt`, `data/LibraryHooks.kt`, `data/LocalMusic.kt`, `data/Maintenance.kt`, `data/PhoneTransfer.kt`, `k4/Saavn.kt`, `player/DownloadIndex.kt`, `player/Downloads.kt`, `player/StreamCache.kt`, `player/StreamResolver.kt`, `player/Track.kt`, `ui/Glass.kt`, `ui/screens/SettingsScreen.kt`, tests `CopyStreamTest.kt`, `PersistenceTest.kt`, `PhoneTransferTest.kt`. New tests include `AppLogRedactionTest`, `PickBestMatchTest`, `ResolverCancellationTest`, `ShutdownTest`, `SpotifyApiTest`, `StreamFallbackTest`. Judgement: intentional post-release wave (Spotify, redaction, bounded caches, 206 validation, serialized writes, shutdown threading, parameterized migration SQL in Android `Database.kt`).

## Appendix B — Reviewer verification log (✓R items, all run 2026-12-15, read-only)

Re-grepped/read personally: `AndroidManifest.xml:248-262` (Auto disabled) + permission lines 17/28/40/59/68 · `K4Database.kt` v30/no-migrations grep · `integrity*` glob + `integrity`/`.ok-marker` greps (absent) · `UriSegment` greps (absent) · `lib.rs:490` comment + `legacy_imported` sites · `updater.rs:95` asset name + `:338` http-in-test read (:325-354) · `library.rs` lyricsRevision removal (:178) vs SQLite commit (:318-325) · `ANDROID_VERSION_CODE` whole-repo grep (1 hit, `app/build.gradle.kts:56`) · `tauri.conf.json:29-34` CSP+asset scope read · dead-key greps (`api.ts` only; `main.ts` zero) · `downloads.rs:163 sweep_partials` · `main.ts:696` restore dialog · `windows/build.gradle.kts` pin-gate chain (:136/:150/:192) · `ci.yml` jobs/fetch/skip lines · `resolver.rs:1013 cmd.output()` · `SettingsScreen.kt:654 readText()` · `StreamResolver.kt:340/343 readText()` · Shorts greps (manifest ∅, `Links.kt` ∅, `youtube.rs:70` ✓) · **full reads:** `Links.kt` (79 lines), `MainApplication.kt:595-654`, `rust-core/src/youtube.rs:29-77` · `core` TODO grep (`Appearance.kt:112`).

## Appendix C — Counting methodology (so numbers are reproducible)

Source counts exclude `build/`, `target/`, `node_modules/`, `dist/`, `.tools/`. Command recount = `#[tauri::command]` attributes per file + `generate_handler!` entries in `lib.rs`. UI-unwired = exact registered-name literals searched in `ui/src` (Sweep A: 90 wired incl. island helper, 16 unwired). `innerHTML` count = assignment sites (`main.ts` 30 + `island.ts` 4), not raw substring occurrences — the earlier 116 figure used a different (occurrence) method and is superseded for severity purposes by the assignment+sink audit. Test counts = parsed XML/log result lines on disk. Hashes = `Get-FileHash` read-only (Sweep B). No builds were run by any agent; timestamps on artefacts are the filesystem's own.
