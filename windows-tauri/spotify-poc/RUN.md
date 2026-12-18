# Try the Spotify POC (user run — runtime NOT VERIFIED)

This POC was compile-checked (`cargo check`/`test`/`clippy --locked
-- -D warnings` pass on windows-gnu, re-verified 2026-12-14) but
**has never been run against Spotify**:
login needs your interactive browser OAuth and playback depends on your
account's audio-key eligibility (see `AUDIO-KEY-STATUS.md`). Nothing here
rips, saves, or DRM-bypasses audio; the demo counts decoded PCM chunks and
discards them. Tokens are never printed.

## 1. Build (project-local toolchain, no global installs)

Git Bash:

```bash
source /c/Users/kumak/Downloads/K4Audio-main/K4Audio-main/.tools/env.sh
cd /c/Users/kumak/Downloads/K4Audio-main/K4Audio-main/windows-tauri/spotify-poc
cargo build --locked
```

PowerShell equivalent:

```powershell
$env:PATH = "$PWD\.tools\mingw64\bin;$PWD\.tools\cargo\bin;$env:PATH"
$env:RUSTUP_HOME = "$PWD\.tools\rustup"; $env:CARGO_HOME = "$PWD\.tools\cargo"
cargo build --locked --manifest-path windows-tauri/spotify-poc/Cargo.toml
```

Keep `--locked`: `Cargo.lock` pins `vergen 9.0.6`. Newer `vergen` (9.1.x)
resolves today alongside `vergen-gitcl 1.0.8` and breaks librespot-core's
build script — upstream dependency drift, not this code. Don't
`cargo update -p vergen` until upstream fixes it. First build takes a few
minutes (librespot + protobuf codegen); it already ran once here, so
rebuilds are incremental (`target/` in this folder).

## 2. First run: browser login, then one track

```bash
./target/debug/spotify-poc.exe spotify:track:5sWHDYs0csV6RS48xBl0tH
```

(any track id/URI/URL works). Expected sequence:

1. `spotify-poc: logging in (browser OAuth on first run)...`
2. Your browser opens Spotify's consent page (librespot-oauth also prints
   a `Browse to: https://accounts.spotify.com/authorize?...` URL — use
   that if the browser didn't open). Approve with **your Premium account**.
   Spotify redirects to `http://127.0.0.1:5588/login`, served locally by
   the POC; the browser page says "Go back to your terminal :)".
3. `spotify-poc: logged in...` then `event: Loading/Started ...`,
   `event: Playing ...`, periodic `Position` events, and
   `pcm so far: N chunks, M samples` with N/M growing. **No sound is
   expected** — this POC has no audio device backend by design; growing
   PCM counters + position ticks are the proof playback works.
4. At track end: `event: Ended`, then the demo exits (one-shot mode).

If instead you see librespot log lines `error audio key 0 1` /
`Unable to load key, continuing without decryption` and then
`event: Unavailable {...}` with pcm stuck at 0, your account is on the
Spotify-refused side (AUDIO-KEY-STATUS.md) — nothing to configure, and
full-track librespot playback is not available for that account.

Later runs skip the browser: the token is cached in
`%APPDATA%\K4 Audio\spotify-poc\tokens.json` and refreshed silently.
Delete that file (or set `K4_SPOTIFY_POC_DIR` to a fresh dir) to force a
fresh login. Never share or upload that file.

Token-file permissions: on Windows the file inherits the per-user
`%APPDATA%` directory ACL (Rust std has no ACL API to tighten it
further) — keep `K4_SPOTIFY_POC_DIR` pointed at a private folder, never
a shared one. On Unix the file is written mode `0600` (set before the
secret bytes are written). Tokens are never printed: the cached-token
type's `Debug` output is redacted.

OAuth loopback, as actually implemented (librespot-oauth 0.8.0, checked
2026-12-14): the listener binds `127.0.0.1:5588` only (our redirect URI
is hard-coded `http://127.0.0.1:<port>/login`), serves the first
connection only, and PKCE is genuine (verifier sent on code exchange).
Two upstream gaps this POC cannot patch without reimplementing the
exchange: upstream generates a `state` CSRF token and discards it
without verifying the callback's `state`, and its listener has no
timeout. The POC therefore bounds its *await* — interactive login
300 s, token refresh 30 s — but the blocking listener thread cannot be
cancelled, so after a login timeout the port may stay bound until a
callback arrives or the process exits; don't retry login in-process
after that error, restart the demo.

PCM backpressure: decoded PCM now goes through a bounded
`sync_channel(64)` and the sink `try_send`s — if the counting thread
ever lags, chunks are dropped (counters may undercount) instead of
memory growing without bound. Nothing is saved either way.

## 3. Interactive mode

```bash
./target/debug/spotify-poc.exe
```

Commands on stdin: `play <id|uri|url>`, `pause`, `resume`, `seek <secs>`,
`stop`, `pos`, `search <query>`, `meta <id>`, `quit`.
`search` uses the Spotify Web API with the login token and is **unverified**
(the session token may be rejected — see FEATURES.md); `meta` resolves via
the librespot session and should work whenever login works.

Optional env: `K4_SPOTIFY_OAUTH_PORT` (default 5588),
`K4_SPOTIFY_CLIENT_ID` (your own Spotify app client id; register the
redirect URI `http://127.0.0.1:5588/login` in its dashboard settings —
note a custom client id doesn't fix audio-key eligibility),
`K4_SPOTIFY_POC_DIR` (token cache location).

## 4. Reporting back

Tell the integrator: (a) browser login succeeded or the exact error,
(b) one track reached `Playing` with growing PCM counters, or the
`Unavailable` + audio-key log lines, (c) whether `search`/`meta` worked.
That decides whether integration into `src-tauri` is worth doing at all.
