# k4-core design

Shared pure Rust core for K4Audio: one copy of the platform-independent
decision logic for the Windows Tauri backend and the Android app (Kotlin UI
stays; Rust is reached via the optional C-ABI surface). Sources were
**copied, not moved** — `windows-tauri/src-tauri/src/` is being changed by
another owner right now, and `app/`/`windows/` are untouched.

## Principles

- Pure parts only: no tauri, no tokio, no OS APIs, no network, no clock
  reads. Time is an input. Everything is deterministic and unit-testable.
- FFI-friendly public API: owned structs, `Result<_, CoreError>` / `Option<_>`
  returns, no lifetimes. `CoreError` has three `String` variants
  (`InvalidInput`, `NotFound`, `Parse`).
- No `unwrap()` on external input anywhere in non-test code (errors are
  values; lock poisoning recovers instead of panicking, as in Tauri).

## Modules ported (source → here)

| Module | Ported from | Contents |
|---|---|---|
| `url.rs` | Tauri `util.rs` | `parse_url`, percent encode/decode, `html_unescape`, `contains_word` |
| `cache.rs` | Tauri `cache.rs` + Kotlin `windows/.../BoundedCache.kt` | bounded LRU (`get`/`set`/`remove`/`remove_keys`/`len`/`clear`) |
| `clock.rs` | Kotlin `k4/K4Models.kt` + Tauri `models.rs` | `parse_clock_to_ms`, `format_duration` |
| `track.rs` | Tauri `models.rs` + Kotlin `k4/K4Models.kt` | `Track`, `normalize_for_match`, `rank_online_results`, `merge_online_results` |
| `matching.rs` | Kotlin `playlistimport/PlaylistImport.kt` via Tauri `models.rs` | `Candidate`, `pick_best_match`, `core_title` |
| `spotify.rs` | Tauri `spotify.rs` + Kotlin `k4/SpotifyApi.kt` + `playlistimport/SpotifySource.kt` parsers | `parse_link`, `playlist_id_of`, `embed_url`, `parse_embed`, `parse_playlist_embed`, `parse_preview_url`, `is_scdn_url`, `song_count_of`, `spotify_media_key` |
| `youtube.rs` | Tauri `innertube.rs` (pure parts) + Kotlin `YouTubeMusicSource.playlistIdOf` | `youtube_video_id`, `is_valid_youtube_id`, `youtube_playlist_id_of`, `pick_audio_url_json`, `has_audio_format_json`, `extract_visitor` |
| `saavn.rs` | Tauri `saavn.rs` (minus reqwest) + Kotlin `k4/SaavnKeys.kt` | catalogue ids, `stream_identity`, legacy aliases, trusted/preview rules, quality ladder + `variant_candidates`, DES decrypt, `parse_search_response`, `parse_song_details_stream` |
| `resolver.rs` | Tauri `resolver.rs` decision logic + Kotlin `StreamResolver` contract | tunables, the Spotify race state machine (`decide_spotify_race`, `next_deadline_ms`), preview-never-cached/downloaded invariant (`StreamChoice`), cache TTL, YouTube-block window, yt-dlp failure classification |
| `ffi.rs` (`ffi` feature) | new | plain `extern "C"` JSON-string exports (below) |

Tests: every Rust test from the source files above, plus every Kotlin test
covering this logic (`SpotifyApiTest`, `SaavnKeysTest`, `K4OnlineSearchTest`,
app + windows `PickBestMatchTest`, the matching/link cases in
`PlaylistImportTest`), adapted to the owned-struct API — plus edge cases the
originals didn't cover (overflow clocks, IPv6 hosts, race boundaries at
exactly 1.5 s / 6.5 s / 9.5 s, bad FFI inputs). Test counts are in WORKLOG.md.

## Divergences found during the port (cross-check results)

1. **Spotify preview port check (fixed).** Kotlin `isSpotifyPreviewUrl`
   requires https + `*.scdn.co` + no userinfo + port absent-or-443. The
   Tauri `is_scdn_url` dropped the port rule, accepting
   `https://p.scdn.co:8443/x.mp3`. k4-core follows Kotlin.
2. **YouTube id validation (added, deliberate).** Neither original validates
   the 11-char id: Tauri `youtube_video_id` returns any non-empty segment.
   k4-core adds `is_valid_youtube_id` (11 × `[A-Za-z0-9_-]`) and applies it
   in `youtube_video_id`. All original test ids are 11 chars, so parity
   tests are unaffected; junk ids now fail locally instead of at the API.
3. **Clock overflow (fixed).** Tauri `parse_clock_to_ms` wraps with
   `wrapping_mul` before saturating, so huge inputs collapse to small
   plausible durations. k4-core uses checked arithmetic → 0 ("unknown"),
   matching the callers' treatment of unparsable input.
4. **`parse_url` tightening.** Empty scheme/host now returns `None`
   (original returned `Some` with empty parts), and bracketed IPv6 hosts
   keep their colons (original split on the last `:`).
5. **Spotify track id shape.** Kotlin `K4Song.id` is `spotify_<id>` with
   `contentUri = spotify:<id>`; Tauri `Track.id` is `spotify:<id>`.
   `SpotifyTrack.id` follows Tauri (the resolver strips `spotify:`), and
   `spotify_media_key()` ports the Kotlin precedence so Kotlin callers can
   convert losslessly.
6. **`pick_best_match` payload.** Tauri is generic over the payload; k4-core
   pins it to an owned `String` (a media key) — the shape both FFI and the
   Android bridge need. Tauri integration adapts by mapping payload=id.

## FFI: plain C-ABI + JSON, not UniFFI

Chosen: feature `ffi` (default **off**) exporting `extern "C"` functions
that take NUL-terminated UTF-8 and return newly allocated JSON strings
(freed with `k4_free_string`), plus scalar-int functions for the race
decision. Default build has **zero extra dependencies** — the feature adds
no crates at all (`serde_json` is already a core dependency for the
Spotify/Saavn parsers, exactly as in Tauri).

Why not UniFFI:

- **Not available here.** UniFFI is not in the project-local cargo cache
  (`.tools/cargo/registry`), and this workspace builds offline on the
  `x86_64-pc-windows-gnu` target. Pulling UniFFI's proc-macro/generated-
  binding stack in sight-unseen would also fight the size-first release
  profile both apps share (`opt-level=z`, lto, strip, panic=abort).
- **The surface is small.** ~10 functions exchanging scalars and JSON
  documents. UniFFI's typed bindings earn their keep with many nested
  types and async/object lifecycles; we have none — decisions are pure
  functions and the *caller* owns all async/network state.
- **JSON is the lingua franca already.** Both apps already speak JSON to
  these parsers (embed pages, Saavn bodies, Innertube responses).

Revisit UniFFI if the API grows typed multi-field structs crossing the
boundary frequently, or when an Android build machine exists to verify it.
Exported symbols: `k4_free_string`, `k4_parse_spotify_link`,
`k4_parse_spotify_embed`, `k4_spotify_preview_url`, `k4_is_scdn_url`,
`k4_youtube_video_id`, `k4_is_valid_youtube_id`, `k4_parse_clock_to_ms`,
`k4_format_duration`, `k4_pick_best_match`, `k4_decide_spotify_race`.

## Kotlin call-site sketch (Android)

```kotlin
// app/src/main/kotlin/com/k4music/android/k4/K4Core.kt  (sketch, not wired)
object K4Core {
    init { System.loadLibrary("k4_core") }

    external fun k4_parse_spotify_link(text: String): String?
    external fun k4_pick_best_match(
        title: String, artist: String,
        durationMs: Long,               // -1 = unknown
        candidatesJson: String,         // [{"title","artist","durationMs","payload"}]
    ): String?
    external fun k4_decide_spotify_race(
        youtube: Int, saavn: Int, preview: Int,   // 0 pending 1 ready 2 empty 3 failed
        elapsedMs: Long, patient: Int, previewDeadlineMs: Long,
    ): Int                               // 0 wait 1 youtube 2 saavn 3 preview 4 fail -1 bad input

    fun pickBest(title: String, artist: String, durationMs: Long?, candidates: List<Candidate<String>>): Candidate<String>? {
        val json = JSONArray().apply {
            candidates.forEach { c -> put(JSONObject()
                .put("title", c.title).put("artist", c.artist)
                .put("durationMs", c.durationMs ?: JSONObject.NULL)
                .put("payload", c.payload)) }
        }.toString()
        val raw = k4_pick_best_match(title, artist, durationMs ?: -1, json) ?: return null
        val o = JSONObject(raw)
        return candidates.firstOrNull { it.payload == o.optString("payload") }
    }
}

// Spotify bridge guard: a decision code 3 (preview) must stay temporary —
// never cached, never downloaded (enforced in Rust via StreamChoice, and
// re-asserted here because the MediaItem is built in Kotlin):
val choice = k4_decide_spotify_race(yt, saavn, preview, elapsedMs, patient.toInt(), -1)
require(choice != 3 || !patient) { "preview is last-resort, non-patient only" }
```

## Android build steps — NOT VERIFIED

This machine has **no Android SDK/NDK** (only `x86_64-pc-windows-gnu` is
installed) and no global installs were made. On the Android build machine:

```bash
# 0. Prereqs (once): Android SDK + NDK installed; ANDROID_NDK_HOME set.
rustup target add aarch64-linux-android
cargo install cargo-ndk --locked          # build-machine tool, not run here

# 1. Build the .so straight into the app's jniLibs (arm64-v8a):
cd rust-core
cargo ndk -t aarch64-linux-android -o ../app/src/main/jniLibs \
  build --release --features ffi
# -> app/src/main/jniLibs/arm64-v8a/libk4_core.so

# 2. Sanity-check the artifact before committing it:
$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/<host>/bin/llvm-readelf -h \
  ../app/src/main/jniLibs/arm64-v8a/libk4_core.so   # expect: AArch64, DYN
```

Status: **NOT VERIFIED** — commands above are written from cargo-ndk's
documented interface, not executed here. First integration task on an
NDK machine: run it, load the library from the sketch above on a device,
and confirm `k4_pick_best_match` returns the same winner as Kotlin.

## Deliberately left out (needs network/OS — stays with callers)

- All HTTP: Spotify embed fetch, Saavn search/getDetails fetch + variant
  Range-probing, Innertube search/player/visitor fetch (URLs are built
  purely where needed: `spotify::embed_url`).
- Audio/output: mpv player, SMTC/media-keys, yt-dlp subprocess, stream
  disk cache, downloads, precache scheduling, flight coalescing.
- Persistence: settings store, library DB/pins (the pin *decisions* are
  pure inputs to the race; storing them is not).
- Innertube search-response renderer parsing (`parse_song_renderer`):
  pure, but it needs the Tauri `Track` extras (`album_id`, `artist_ids`,
  `artist_names`) this core deliberately trimmed. Port it when a caller
  needs those fields, together with the trimmed `Track` fields.
- `now_ms`/timers: callers pass elapsed/now values in.

## Next integration steps

**Windows (src-tauri, when its owner is ready):** add
`k4-core = { path = "../rust-core" }`, then replace in order:
`util::parse_url/percent_*` → `k4_core::url`, `cache::BoundedCache` →
`k4_core::cache`, `models::pick_best_match/normalize/rank/merge` →
`k4_core::matching/track`, `spotify::parse_*`, `saavn` pure fns, and
finally `resolver::race_spotify_sources/choose_spotify_preview` →
`k4_core::resolver::decide_spotify_race` driving the existing spawned
tasks. Each swap is behavior-identical per the parity tests above; the
501-line async resolver shell (flights, yt-dlp, pins) stays in Tauri.

**Android:** run the NOT VERIFIED build steps, drop the `.so` in
`jniLibs/arm64-v8a`, add the sketch bridge, and swap call sites one at a
time behind the existing unit tests (`SpotifyApiTest`, `PickBestMatchTest`,
`SaavnKeysTest`, `K4OnlineSearchTest` must stay green against the Rust
results). Kotlin `BoundedCache`/clock helpers can delegate last.
