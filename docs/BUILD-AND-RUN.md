# Build and run K4Audio on Windows

A plain how-to for a Windows user. Everything (Rust, mingw, Android SDK, Gradle
cache) lives **inside this repo** in `.tools/` — no global installs needed.
Version in this checkout: **2.14.27**.

Every command below was taken from this repo's files or from `WORKLOG.md`
entries dated 2026-12-14. Where a command was never actually run here, it says
**not verified**.

Two shells are used below:

- **Git Bash** — `source .tools/env.sh` works (bash syntax).
- **PowerShell** — `source` does not exist; set the same variables by hand
  (this machine's WORKLOG runs used PowerShell this way).

---

## 1. Project-local toolchains in `.tools/`

### Rust (windows-gnu + mingw)

`.tools/env.sh` (3 lines) puts the local toolchain on PATH:

```bash
source .tools/env.sh
```

It exports:

```
PATH="$T/mingw64/bin:$T/cargo/bin:$PATH"  RUSTUP_HOME="$T/rustup"  CARGO_HOME="$T/cargo"
```

The installed toolchain is `stable-x86_64-pc-windows-gnu` (GNU ABI, mingw
linker) — there is **no MSVC toolchain** on this machine.

PowerShell equivalent (exactly what the WORKLOG used):

```powershell
$env:PATH = "$PWD\.tools\mingw64\bin;$PWD\.tools\cargo\bin;$env:PATH"
$env:RUSTUP_HOME = "$PWD\.tools\rustup"; $env:CARGO_HOME = "$PWD\.tools\cargo"
```

### Android SDK

- SDK lives at `.tools/android-sdk` (Android 37 + NDK 29 + CMake 4.1.2).
- `local.properties` (repo root) already points at it. The value uses **forward
  slashes with an escaped drive colon** — this exact line is what is in the
  repo:

  ```properties
  sdk.dir=C\:/Users/kumak/Downloads/K4Audio-main/K4Audio-main/.tools/android-sdk
  ```

  If you move the folder, rewrite it the same way (`C\:/...` or forward-slash
  `C:/...`), never backslashes.
- The WORKLOG runs also set `ANDROID_HOME=.tools/android-sdk`.

### Gradle

- Always set the cache inside the repo and disable the daemon, as the WORKLOG
  runs did:

  ```powershell
  $env:GRADLE_USER_HOME = "$PWD\.tools\gradle-home"
  ```

  ```bash
  export GRADLE_USER_HOME="$PWD/.tools/gradle-home"
  ```

- Gradle wrapper downloads go to `.tools/gradle-home` (gradle-9.8.0 already
  cached there).
- Pass `--no-daemon` on every Gradle invocation (all recorded runs used it).

### Other things in `.tools/`

- `.tools/mpv/libmpv-2.dll` — a community build, downloaded but **never
  executed** here (see section 3).
- `.tools/android-sdk/platform-tools/adb.exe` — adb (section 4).

---

## 2. Build and test each part

Run each block from the repo root unless it says otherwise. All commands below
are from Git Bash after `source .tools/env.sh`; PowerShell works the same if
you set the env vars above.

### 2.1 Tauri UI (`windows-tauri/ui`)

```bash
cd windows-tauri/ui
npm install          # local only, no globals
npm run build        # = tsc --noEmit && vite build  ->  dist/
node scripts/audit.mjs
```

`package.json` has only `dev`, `build`, `preview` scripts — `audit` and
`smoke` are **not** npm scripts; run them with `node` directly.

Smoke test needs a dev server. Start vite on port 1421 (stop **only** the
process you started; never kill a pre-existing listener on 1420):

```bash
node node_modules/vite/bin/vite.js --port 1421
```

Then, in a second terminal:

```bash
K4_PORT=1421 node scripts/smoke.mjs
K4_PORT=1421 node scripts/shots.mjs     # optional: screenshots into shots/
```

PowerShell: `$env:K4_PORT = "1421"; node scripts\smoke.mjs`.

Notes:

- The WORKLOG's recorded invocations were `npx vite --port 1421 --strictPort`
  (same local vite, started in background) and `K4_PORT=1421 node scripts/smoke.mjs`
  — the exact `node node_modules/vite/bin/vite.js` form is the same binary run
  directly; that exact line is **not verified** as run here.
- Recorded results: `npm run build` PASS (~58 kB gzip), `audit.mjs` ALL PASS,
  `smoke.mjs` 72/72 PASS.
- Stop the dev server you started by its own PID; the recorded runs confirmed
  with netstat that only their own port was freed afterwards.

### 2.2 Rust backend (`windows-tauri/src-tauri`)

```bash
cd windows-tauri/src-tauri
source ../../.tools/env.sh        # if not sourced yet

cargo test --lib
cargo clippy --lib --tests -- -D warnings
cargo check --lib --tests
cargo build --release
```

Recorded results: `cargo test --lib` → **125 passed, 0 failed, 1 ignored**;
clippy clean. The release build produces `target/release/k4-audio.exe`
(windows-gnu build). The local portable folder is
`release-artifacts/K4Audio-Windows/` — the exe plus `libmpv-2.dll`,
`qjs.exe`, `yt-dlp\` and `WebView2Loader.dll` copied next to it from
`windows-tauri/native/` — with sha256 sums in
`release-artifacts/SHA256SUMS.txt`.

From `windows-tauri/` with that toolchain on PATH and the release executable
built, generate the local Windows x64 installer with the same native files:

```powershell
& ../scripts/verify-tauri-native.ps1
npm.cmd exec --yes --package @tauri-apps/cli@2.13.1 -- tauri bundle --bundles nsis --ci --no-sign --no-binary-patching
```

Run the two commands in PowerShell 7 and proceed with bundling after the resource check succeeds. The verifier checks three standalone files and the full yt-dlp directory against the locally tested payload.

The first run downloads Tauri’s NSIS tooling. The setup executable appears
under `src-tauri/target/release/bundle/nsis/`. This command produces an
unsigned local installer. Distribution signing uses a release certificate.

**Rebuilding the UI first?** `build.rs` runs `tauri_build::build()`, which
embeds `frontendDist` (`../ui/dist`, see `tauri.conf.json`) into the binary.
After `npm run build` changes `ui/dist`, run:

```bash
touch build.rs
```

so cargo re-runs the build script and re-embeds the new `ui/dist`. Without it,
a release build can keep serving the stale embedded UI.

### 2.3 Shared Rust core (`rust-core/`, crate `k4-core`)

```bash
cd rust-core
source ../.tools/env.sh

cargo test
cargo test --features ffi
cargo clippy --all-targets -- -D warnings
```

Recorded results: `cargo test` → 97 passed (104 with `--features ffi`),
clippy clean for both feature sets.

### 2.4 Windows Kotlin app (`windows/`)

From the repo root:

```powershell
$env:GRADLE_USER_HOME = "$PWD\.tools\gradle-home"
.\gradlew.bat -p windows test --no-daemon --console=plain
```

Recorded result: **BUILD SUCCESSFUL — 79 tests, 0 failures, 0 errors,
5 skipped** (NativePlayback ×4 need libmpv present locally; VisualQa ×1 needs
a desktop).

Development run (from `windows/README.md`, **not verified** as run here):

```bash
gradlew -p windows run        # data in windows/build/dev-data
```

### 2.5 Android app (`app/`)

From the repo root, with `local.properties` pointing at `.tools/android-sdk`
and `GRADLE_USER_HOME=.tools/gradle-home`:

```bash
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug --no-daemon --console=plain
```

(Windows: `.\gradlew.bat ...`.) Recorded result: **BUILD SUCCESSFUL — 147
unit tests, 0 failures (2 skipped); lint 0 errors (416 warnings, mostly
MissingTranslation/UnusedResources, pre-existing).** The debug APK lands at
`app/build/outputs/apk/debug/app-debug.apk`.

---

## 3. Running the exe

The built app is `release-artifacts/K4Audio-Windows/K4 Audio.exe` (the
portable folder; or `windows-tauri/src-tauri/target/release/k4-audio.exe`
run from that folder, where the native tools already sit beside it).

**`libmpv-2.dll`, `qjs.exe`, `yt-dlp\` and `WebView2Loader.dll` must sit in
the same folder as the exe** — they ship in the portable folder. Without
libmpv the app starts (SMTC, queue restore) but has **no audio**.

Native tools currently in `windows-tauri/native/` (gitignored; copied into
the portable folder next to the exe):

| File | SHA-256 |
| --- | --- |
| `libmpv-2.dll` | `5080e00cd114f3dfc0eb87f35068fec70afc8bfd6fc29dca4b79c874a42485ee` |
| `qjs.exe` | `2aeabf0092c3262d6b2609824418f7dd7ed1f1df939f73b2b15645230cac0d77` |
| `WebView2Loader.dll` | `86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5` |

Notes:

- The Kotlin-pinned libmpv (`f40293dc…`, `mpv-dev-x86_64-20261101-git-48fca90e8c.7z`
  in `windows/build.gradle.kts`) returned **403** from this network, so the
  folder ships the community build above instead; playback with it was
  verified in live runs. `qjs.exe` matches the Kotlin pin.
- A clean clone needs the three tools and `yt-dlp\` staged in the
  gitignored `windows-tauri/native/` folder. Run `tauri build` from
  `windows-tauri/` so the build hook finds the Vite package in `ui/`.
- The exe looks for `libmpv-2.dll` next to itself (also `tools\`,
  `windows-x64\`, `resources\` subfolders — see `paths.rs` `find_tool`).
- Expected mingw linker warning, harmless: `.rsrc merge failure: multiple
  non-default manifests`.
- **WebView2 runtime is required** (preinstalled on Windows 11).
- Known-good local copy with hashes: `release-artifacts/README.txt` +
  `SHA256SUMS.txt` (both artifacts are unsigned, local, unreleased builds).

### App data and logs

Same layout as the Kotlin app (`paths.rs`):

- `%APPDATA%\K4 Audio` — `settings.json`, `library.json`, `queue.json`,
  `queue.pos`, and `logs\k4audio.log` (rotated at ~1 MB).
- `%LOCALAPPDATA%\K4 Audio` — `downloads\`, `stream-cache\`.
- Set `K4_DATA_DIR=<dir>` for an isolated profile. It uses `<dir>\roaming`
  and `<dir>\local`, runs alongside the standard profile, and skips automatic
  Windows login registration.

The integrator's test run wrote to your real `%APPDATA%\K4 Audio` — that is
normal app-data behaviour.

### Moving a library between Rust and Kotlin

In Windows K4 Audio, open **Settings → Backup & restore**. **Back up** saves
a Windows JSON bundle with your library, lyrics and settings. **Export for
Kotlin** saves a Room v30 `.db` file for the original Windows app or a matching
Android build. Open that file with the other app's restore command.

To move in the other direction, export a `.db` backup from Kotlin, choose
**Restore** in the Rust app and restart when prompted. Use **Merge a SQLite
backup** to add its library entries to your current library. Each app keeps
its own database. SQLite export carries the common library fields, including
playlist order and saved lyrics. Copy audio files separately and use the JSON
bundle to bring Windows settings to another Rust installation.

---

## 4. Installing the debug APK

adb is at `.tools/android-sdk/platform-tools/adb.exe` (verified present).
Plug in a device with USB debugging on (or start an emulator — **none is
installed** in `.tools/android-sdk`), then:

```powershell
.tools\android-sdk\platform-tools\adb.exe install -r app\build\outputs\apk\debug\app-debug.apk
```

or use the kept copy `release-artifacts\K4Audio-android-debug.apk`
(58.8 MB, sha256 in `SHA256SUMS.txt`).

- **Debug-signed only** — there is no release keystore in this repo, so this
  APK is for sideloading/testing only, not for release.
- No `adb install` run is recorded in `WORKLOG.md` — this exact command is
  **not verified** in this repo.

---

## 5. Spotify Premium PoC (librespot)

Full step-by-step: **`windows-tauri/spotify-poc/RUN.md`**. Short version:

```bash
source .tools/env.sh
cd windows-tauri/spotify-poc
cargo build --locked          # keep --locked: lockfile pins vergen 9.0.6

./target/debug/spotify-poc.exe spotify:track:5sWHDYs0csV6RS48xBl0tH
```

- First run opens your browser for Spotify OAuth (**your Premium account**);
  tokens are cached in `%APPDATA%\K4 Audio\spotify-poc\tokens.json` and never
  printed.
- Success = `event: Playing` with growing `pcm so far:` counters (no sound is
  expected — no audio backend by design). If you see `error audio key 0 1` /
  `event: Unavailable` with pcm stuck at 0, your account is on the
  Spotify-refused side (see `AUDIO-KEY-STATUS.md`) — nothing to configure.
- Runtime against Spotify is **NOT verified** (compile/test/clippy pass only).
- Never rip, save, or bypass DRM; the demo discards all audio.

---

## 6. Verification and known limits

- The local Windows x64 package uses MinGW and bundles libmpv, QuickJS, yt-dlp
  and the WebView2 loader. Both the optimized executable and a local audio
  fixture ran in WebView2. The MinGW linker reports an existing warning
  about multiple resource manifests.
- Tested Windows flows include closing to the system tray during playback,
  reopening the same window, queue controls, the dock, appearance controls
  and library backup and restore. The
  [Windows port audit](compare/TAURI-PORT-AUDIT-2026-12-15.md) records the
  scope of those checks and pending provider, device and installer checks.
- The installer is an unsigned local build. See
  `release-artifacts/SHA256SUMS.txt` for the current artifact hashes.
- Android verification in this checkout has used Gradle tests and lint.
  Device installation, Android Auto, foreground-service behavior and
  Android-to-Windows transfer need device testing.
