# K4 Audio (Tauri) — backend API contract

**UI contract, v1 (2026-12-14).** This file is the source of truth for the Tauri bridge.
The backend exposes only the commands and events listed here; request keys and returned JSON
shapes are the TypeScript shapes below. `null` means unavailable/unknown, while command failures
reject with a human-readable string.

Rust backend in `src-tauri/`. The UI (owned by another agent in `windows-tauri/ui/`) talks to it
**only** through the Tauri commands and events below. Numbers/limits mirror the Kotlin Windows app
(`windows/src/main/kotlin/com/k4music/desktop/`) so behaviour stays the same.

- All commands are `async`. Errors reject with a plain string message (same wording as Kotlin where one exists).
- Command names are snake_case; arguments below are the JS object keys (Tauri maps camelCase JS keys to snake_case Rust args automatically — write JS keys in camelCase as shown).
- Every outbound HTTP/tool operation has an explicit timeout; commands are async. Search/resolve commands typically take 0.2–6.5 s first time, then cache hits are immediate.
- Version in `src-tauri/tauri.conf.json` is `2.14.27` — keep in sync with `build.gradle.kts` / `windows/build.gradle.kts` / installer per `AGENTS.md`.

## Shared types

```ts
interface Track {
  id: string;              // identity key, see "Track ids"
  title: string;
  artists: string | null;  // display string, e.g. "A, B"
  album: string | null;
  durationText: string | null;   // "3:45" / "1:02:03"
  durationMs: number | null;     // parsed from durationText, null when unknown/0
  thumbnailUrl: string | null;
  explicit: boolean;
  albumId: string | null;        // YouTube browse id
  artistIds: string[];           // YouTube browse ids, parallel to artistNames
  artistNames: string[];
}

interface SongRow extends Track {
  likedAtMs: number | null;
  totalPlayTimeMs: number;
  addedAtMs: number;
}

type StreamSource = "local" | "ytDlp" | "saavn" | "spotify";

interface Stream {
  url: string;             // http(s) URL, or absolute local file path when source === "local"
  source: StreamSource;
  headers: Record<string, string>;
  /// true: a stand-in while the real source was slow. Never cached, never downloaded.
  temporary: boolean;
}

interface AudioDevice { name: string; description: string }  // name: "auto" | "wasapi/{...}"

type RepeatMode = "Off" | "All" | "One";
type AudioQuality = "High" | "Balanced" | "DataSaver";  // High: Saavn 320 / YT itags 774,251,140 · Balanced: 160 / 140,251 · DataSaver: 96 / 250,249,139

interface Settings {        // subset persisted to settings.json (same file/keys as Kotlin); unknown keys are preserved verbatim
  smartFallback: boolean;      // default true — JioSaavn fallback allowed
  audioQuality: AudioQuality;  // default "High"
  ytCookies: "None" | "Chrome" | "Edge" | "Firefox"; // default "None" — browser yt-dlp borrows cookies from
  persistentQueue: boolean;    // default true
  resumeOnStart: boolean;      // default true
  repeatMode: RepeatMode;      // default "Off"
  shuffleEnabled: boolean;     // default false
  volume: number;              // 0..100, default 80 (forced to 50 at startup if saved 0 while unmuted)
  muted: boolean;              // default false
  audioDevice: string;         // default "auto"
  speed: number;               // 0.25..3, default 1
  // Audio effects: same Kotlin keys, passed through untouched in settings.json and applied
  // to mpv's `af` chain on every `update_settings` (Kotlin AudioEffects.chain()):
  equalizerEnabled?: boolean;  // default false
  equalizerGains?: string;     // default "0,0,0,0,0,0,0,0,0,0" — 10 comma-separated dB gains (31 Hz…16 kHz)
  bassBoost?: number;          // 0..100, default 0
  wideStage?: number;          // 0..100, default 0
  reverb?: "None" | "SmallRoom" | "LargeHall"; // default "None"
  volumeNormalization?: boolean; // default true — absent means true (dynaudnorm in the chain)
  skipSilence?: boolean;       // default false
  pitch?: number;              // default 1 — != 1 adds rubberband=pitch-scale
  minimizeToTray: boolean;     // default true — window close hides when the tray icon is available
  windowWidth: number; windowHeight: number; windowMaximized: boolean;
  localFolders: string;        // ';'-separated paths (Kotlin format)
  importedColorSchemes?: ImportedScheme[]; // also adopted from the Kotlin importedSchemes INI, max 8
  microAnimations?: boolean;    // default true
  // …any other Kotlin settings keys pass through untouched (appearance etc. is UI-owned).
}

interface ImportedScheme {
  name: string;                // color.ini section name (the scheme id)
  light: boolean;              // isLightColor(main) — Kotlin Theme.kt luma > 0.62
  colors: Record<string, string>; // every value "#rrggbb" (lowercase). Keys: the 15 Spicetify
                                 // keys (text, subtext, main, sidebar, player, card, shadow,
                                 // selected-row, button, button-active, button-disabled,
                                 // tab-active, notification, notification-error, misc) PLUS
                                 // the Tauri UI tile aliases bg (=main), line (=text), card, accent (=button)
}

interface YtdlpVersion {
  installed: string | null;    // bundled yt-dlp --version, null when missing/failed
  latest: string | null;       // tag_name of yt-dlp/yt-dlp latest GitHub release, null when unchecked/unavailable
  outdated: boolean;           // true only when both are known and latest is strictly newer (numeric dotted compare)
}

interface PlayerState {
  queue: Track[];
  index: number;               // -1 when queue empty
  current: Track | null;
  upNext: Track[];              // up to three automatic queue entries in playback order
  segmentLooping: boolean;     // an A–B loop currently keeps the song from advancing
  playing: boolean;
  buffering: boolean;
  durationSeconds: number;
  positionSeconds: number;     // snapshot only; live ticks come via player://position
  error: string | null;
  source: StreamSource | null;
  sleepAtMs: number | null;    // epoch ms when the sleep timer pauses playback
  waitingForNetwork: boolean;
  queueVersion: number;        // increments on every queue mutation (stale-write guard for link opens)
  repeatMode: RepeatMode;       // the committed playback mode
}

interface PlaylistSummary { id: number; name: string; songCount: number; createdAtMs: number; thumbnailUrl: string | null }
interface PlaylistDetail { id: number; name: string; createdAtMs: number; tracks: Track[] }

type DownloadPhase = "queued" | "resolving" | "downloading";
interface DownloadTransfer { track: Track; phase: DownloadPhase; bytes: number; totalBytes: number | null }
interface DownloadsState { doneIds: string[]; transfers: DownloadTransfer[]; failed: { id: string; message: string; track: Track }[] }
```

### Track ids

| Form | Meaning |
|---|---|
| `<11-char video id>` | YouTube / YouTube Music song |
| `saavn:id:<catalogue id>` | JioSaavn song (new searches) |
| `saavn:<https cdn url>` | JioSaavn song (legacy library entries) |
| `spotify:<22-char id>` | Spotify song — playable by matching the same recording; Spotify itself only ever serves a ~30 s preview (last resort) |
| `local:<absolute file path>` | file on this PC; must canonicalize under an approved library folder (see `library_scan_local`), otherwise resolve/download rejects it |

## Playback commands

| Command | Args | Returns | Notes |
|---|---|---|---|
| `player_play` | `{tracks, startIndex?, startSeconds?, autoplay?}` | `void` | Replaces queue. Defaults: index 0, 0 s, autoplay true. |
| `player_play_at` | `{index}` | `void` | |
| `player_toggle` | — | `void` | Play/pause; reloads when errored or nothing loaded. |
| `player_pause` | — | `void` | |
| `player_resume` | — | `void` | |
| `player_next` / `player_previous` | — | `void` | Previous restarts the song when past 3 s (else goes back; wraps only with repeat `All`). Next at queue end uses repeat-`All` wrap, else stops at end (rewind + pause). |
| `player_seek` | `{seconds}` | `void` | Absolute. |
| `player_stop` | — | `void` | Stops mpv, keeps queue; state `playing:false`. |
| `player_clear_queue` | — | `void` | |
| `player_add_to_queue` | `{tracks}` | `void` | Plays immediately if queue was empty. |
| `player_insert_next` | `{track}` | `void` | "Play next": right after current. |
| `player_remove_at` | `{index}` | `void` | No-op for the current index (as Kotlin). |
| `player_move` | `{from, to}` | `void` | |
| `player_set_shuffle` | `{enabled}` | `void` | Keeps current song first; off restores pre-shuffle order. |
| `player_set_repeat` | `{mode}` | `void` | Persists to settings. |
| `player_set_volume` | `{percent}` (0..100) | `void` | |
| `player_set_muted` | `{muted}` | `void` | |
| `player_set_speed` | `{speed}` (0.25..3) | `void` | |
| `player_set_audio_device` | `{device}` | `void` | `"auto"` follows the Windows default. |
| `player_audio_devices` | — | `AudioDevice[]` | `[]` while mpv is still loading. |
| `player_state` | — | `PlayerState` | Full snapshot (also pushed via event). |
| `player_stats` | — | `string \| null` | e.g. `"opus · 128 kbps · 48000 Hz"` ("stats for nerds"). |
| `player_cycle_ab_loop` | — | `{a: number\|null, b: number\|null}` | 1st call marks A, 2nd marks B and loops, 3rd clears. |
| `player_set_sleep_timer` | `{minutes: number\|null}` | `void` | Wall-clock deadline; `null` cancels. |
| `player_restore_saved_queue` | — | `boolean` | Re-reads persisted queue and restores it (paused, preloaded). Runs automatically at startup when enabled. |
| `resolve_stream` | `{track, patient?}` | `Stream` | Debug/diagnostics entry to the resolver (the player uses the same path). `patient:true` = for keeping: no temporary stand-ins, no Spotify preview. |
| `reject_stream` | `{track, stream}` | `void` | Tells the resolver the current stream was refused (drops caches/pins). |

Failure behaviour (as Kotlin): a failed stream is retried (bounded: 2 retries), then switched to the
JioSaavn fallback once, then the error is shown — a song is **never auto-skipped**. A lost connection
waits and resumes by itself. A stream ending >5 s early is resumed, not treated as finished.

## Search & catalogue commands

| Command | Args | Returns | Notes |
|---|---|---|---|
| `search_all` | `{query, limit?}` (default 40) | `Track[]` | YouTube Music **and** JioSaavn in parallel; YouTube copies win dedup; ranked. |
| `search_youtube` | `{query, filter?:"song"\|"video"}` (default `"song"`) | `Track[]` | YouTube Music search. |
| `search_saavn` | `{query}` | `Track[]` | JioSaavn catalogue search (ids `saavn:id:…`). |
| `search_suggestions` | `{query}` | `string[]` | YouTube Music autocomplete. |
| `get_youtube_song` | `{videoId}` | `Track \| null` | Metadata for one watch id. |
| `spotify_parse_link` | `{text}` | `{kind:"track"\|"album"\|"playlist", id:string} \| null` | Handles `https://open|play.spotify.com/[intl-xx/][embed/]track\|album\|playlist/<22>` and `spotify:track:<22>` URIs. Pure/local, no network. |
| `spotify_fetch_collection` | `{link}` | `{name, thumbnailUrl, tracks: Track[]} \| null` (error string on network failure) | `link` is a URL/URI string **or** a `{kind, id}` object (as produced by `spotify_parse_link`). Embed page parse. Track ids are `spotify:<id>`, album = collection name (single track: its own album). |
| `open_link` | `{text}` | `{handled: boolean, kind: "spotify"\|null, videoId: string\|null}` | YouTube watch / `youtu.be` / Spotify track·album·playlist links: starts playback itself (guarded by queue version, as Kotlin). Returns `handled:false` for anything else. |
| `library_scan_local` | `{folders: string[]}` | `Track[]` | Recursive (audio extensions only, symlinks skipped, capped at 10 000 files total / 128 folders / depth 12; embedded tags + covers read via lofty, file name as title fallback). Scans + upserts into the library (local songs). The folders become approved roots for `local:` playback, also seeded at startup from the saved `localFolders` setting. |

## Library & playlists commands (persisted)

Store: `%APPDATA%\K4 Audio\library.json` (atomic replace writes; corrupt file → kept as `library.json.bad`, starts empty).
Playlists keep insertion order; duplicate tracks in one playlist are ignored.

| Command | Args | Returns |
|---|---|---|
| `library_list_songs` | `{sort?:"dateAdded"\|"title"\|"playTime", order?:"asc"\|"desc", favoritesOnly?, localOnly?}` | `SongRow[]` (defaults: dateAdded desc) |
| `library_upsert_song` | `{track}` | `SongRow` |
| `library_toggle_like` | `{track, liked}` | `void` (upserts first when needed) |
| `library_is_liked` | `{id}` | `boolean` |
| `library_delete_song` | `{id}` | `void` |
| `library_record_play` | `{trackId, playedMs}` | `void` (player also calls this internally on track change) |
| `library_history` | `{limit?}` (default 100) | `Track[]` most-recent-first |
| `playlists_list` | — | `PlaylistSummary[]` |
| `playlists_create` | `{name, tracks?}` | `PlaylistSummary` |
| `playlists_get` | `{id}` | `PlaylistDetail \| null` |
| `playlists_rename` | `{id, name}` | `void` |
| `playlists_delete` | `{id}` | `void` |
| `playlists_add_tracks` | `{id, tracks}` | `number` added |
| `playlists_remove_track` | `{playlistId, trackId}` | `void` |
| `playlists_move_track` | `{playlistId, from, to}` | `void` |

Every mutation emits `library://changed` (below) so lists can refresh.

## Downloads & stream cache commands

Downloads resolve exactly like playback but **patient**: they never save a temporary stand-in and
never save a Spotify preview. Max 4 in parallel. Files land in `%LOCALAPPDATA%\K4 Audio\downloads\`
(`<sha256(trackId)>.<ext>`), indexed in `library.json`.

| Command | Args | Returns |
|---|---|---|
| `downloads_state` | — | `DownloadsState` |
| `download_start` | `{track}` | `void` (no-op if already done/running/local; errors for a `local:` file outside the approved library folders) |
| `download_cancel` | `{id}` | `void` |
| `download_delete` | `{id}` | `void` |
| `download_delete_all` | — | `void` |
| `download_file_path` | `{id}` | `string \| null` |
| `stream_cache_stats` | — | `{bytes: number, files: number, maxBytes: 1073741824}` |
| `stream_cache_clear` | — | `void` — deletes the precache folder contents (downloads are separate and untouched) |

The precache (current + next song, while playing) caps at **1 GiB total / 128 MiB per song**, LRU by
last-played mtime; `.part` leftovers older than 1 h are swept. YouTube streams are fetched in 10 MiB
Range pieces (one long request gets throttled to ~40 KB/s). Each stream/range request has a 10 min
timeout so slow bodies remain bounded without truncating a normal chunk.

## Settings & app commands

| Command | Args | Returns | Notes |
|---|---|---|---|
| `get_settings` | — | `Settings` | |
| `update_settings` | `{patch: Partial<Settings-ish>}` | `Settings` | Unknown keys preserved; known keys type-checked/clamped. Volume/mute/speed/device/repeat/shuffle apply to the live player immediately, as does the audio-effects chain (`equalizerEnabled`/`equalizerGains`/`bassBoost`/`wideStage`/`reverb`/`volumeNormalization`/`skipSilence`/`pitch`, mapped to mpv `af` exactly as Kotlin `AudioEffects.chain()`; empty chain clears `af`). |
| `app_info` | — | `{version, dataDir, localDir, toolsDir, cacheDir, downloadsDir, libmpvAvailable, ytDlpAvailable, qjsAvailable}` | Paths are absolute Windows paths. |
| `app_log_tail` | `{lines?}` (default 100, max 500) | `string[]` | In-memory ring + `logs\k4audio.log` is *not* tailed here (v1). |
| `startup_get` | — | `boolean` | Whether `K4Audio` exists under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (Kotlin `StartupManager.isEnabled`). |
| `startup_set` | `{enabled}` | `void` | Sets or removes the Windows login registration and remembers the choice. A standard profile without a saved choice enables startup on first launch and uses `startMinimizedOnStartup` to decide whether to show the window. |
| `scheme_import` | `{text}` (max 64 KiB) | `ImportedScheme[]` | Parses a Spicetify `color.ini` exactly like Kotlin `ColorSchemes.parse`/`build` (sections; `;`/`#` comments; `key = [#]RRGGBB[AA]` with `;` trailing comments; keys lowercased with space/`_`→`-`; sections need `main` or `text`; missing colours filled with Kotlin's defaults/lerps; UTF-8 BOM and CRLF handled). Junk/no usable section rejects. Persisted merged-by-name into `settings` under `importedColorSchemes` (**max 8** total; an import past the cap rejects and persists nothing). Returns the schemes read from *this* file. |
| `library_export` | `{path, sqlite?}` | `void` | Atomically writes a backup to an absolute local path. Uses Room v30 SQLite for a `.db` path and a portable JSON bundle `{format:"k4audio-backup", version:1, exportedAtMs, library, settings, lyrics}` otherwise. Both include plain and synced lyrics. JSON includes settings with secret-looking keys removed. SQLite includes only compatible library data. Destination guards protect the active library and recovery files. Backups are limited to 64 MiB. |
| `library_import` | `{path, stageSqlite?, sqliteOnly?}` | `boolean` | JSON backups replace the library and settings immediately and use startup recovery for interrupted writes. A present `lyrics` map replaces saved lyrics. Older backups without it preserve current lyrics. `library.json.bak` and its lyrics file remain available for recovery. Reads at most 64 MiB and validates versions and entry counts. With `stageSqlite: true`, validates and stages a read-only Room v30 snapshot and returns `true`. Omitting `stageSqlite` allows additive SQLite merge and returns `false`. `sqliteOnly: true` rejects JSON for the merge action. |
| `library_restore_status` | — | `{pending,error}` | Reports a staged SQLite restore and startup recovery errors for SQLite or JSON. |
| `library_cancel_restore` | — | `void` | Removes a staged restore. Leaves the current library and source file intact. |
| `library_restart_for_restore` | — | `void` | Requests a normal app restart. The next owning process commits the staged library, retains the previous library and lyrics for recovery, and leaves device-specific downloads and settings available. |
| `main_window_ready` | — | `boolean` | Main window acknowledges startup after rendering. Clears the GPU startup marker and returns `true` once when this session recovered from an unfinished GPU startup. |
| `window_set_caption` | `{dark,background,foreground}` | `void` | Applies the resolved theme to the main Windows caption and border. Colors use six-digit CSS hex. Pass `dark: null` to restore Windows colors for high-contrast mode. |
| `ytdlp_version` | — | `YtdlpVersion` | **Read-only check, never downloads.** `installed` runs the bundled `yt-dlp --version` (10 s cap, kill-on-drop); `latest` GETs the fixed `https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest` (10 s, no auth, response body never logged); either side failing yields `null` for that side with `outdated:false`, not a rejection. |

### Added 2026-12-14 (features of the Kotlin app)

| Command | Args | Returns | Notes |
|---|---|---|---|
| `play_radio` | `{track}` | `void` | Plays the song; YouTube Music's radio for it fills the queue and keeps it topped up. |
| `play_seed` | `{seed: {videoId, playlistId, params}}` | `void` | An artist page's Shuffle / Radio button. |
| `warm_track` | `{track}` | `void` | Looks up the link of a song the pointer rests on, so a click starts it at once. |
| `browse_page` | `{id, params?}` | `Page` | Album `MPREb_…`, artist `UC…`, playlist `VL…` (all pages), mood `FEmusic_…`. Other ids are refused. |
| `browse_related` | `{videoId}` | `Shelf[]` | Feeds Home. |
| `browse_explore` | — | `Shelf[]` | New releases, moods, trending. |
| `search_cards` | `{query, kind: "album"\|"artist"\|"playlist"}` | `Card[]` | |
| `search_page` | `{query, kind, cursor?}` | `{tracks: Track[], cards: Card[], next: string \| null}` | Filtered catalogue page. The first Songs page also includes JioSaavn results. Pass `next` as `cursor` to request more. |
| `lyrics_get` | `{track, refresh?}` | `{plain, synced}` | `synced` is LRC text. YouTube Music, LrcLib, KuGou; kept in `lyrics.json`. |
| `lyrics_translate` | `{lines}` | `string[]` | English meaning of each line (Google Translate free endpoint), same line count. Max 500 lines. |
| `lyrics_set` | `{id, lyrics}` | `void` | Hand edit; empty text forgets. |
| `library_saved` | — | `SavedCard[]` | Followed artists and saved albums. |
| `library_set_saved` | `{card, saved}` | `void` | |
| `library_clear_history` | — | `void` | |
| `import_match` | `{items: {title, artist, durationMs}[]}` (max 50) | `(Track \| null)[]` | Finds the songs of an imported list. |
| `pick_folder` | — | `string \| null` | Windows folder dialog. |
| `pick_backup_file` | `{save, sqlite?}` | `string \| null` | Save to JSON by default or to SQLite when `sqlite: true`. Restore can select either format. |
| `pick_image` | — | `string \| null` | Wallpaper; only that file becomes readable by the page. |
| `open_music_folder` | — | `void` | `Music\K4 Audio` in Explorer. |
| `open_url` | `{url}` | `void` | https only, default browser. |
| `update_check` | — | `{current, latest, newer, url, notes, installable}` | Newest GitHub release. The matching x64 NSIS asset, release URL, size and SHA-256 must be present for in-app installation. Portable apps and Kotlin-only releases open the releases page. |
| `update_install` | `{version}` | `boolean` | Downloads the offered version, checks size, SHA-256 and Authenticode, then launches NSIS and requests clean shutdown. Returns `false` after cancellation. The installer waits for the old process before replacing files, then relaunches K4 Audio. |
| `update_cancel` | — | `boolean` | Cancels a pending update before the installer is launched. The download is discarded. |
| `window_fullscreen` | `{enabled?}` | `boolean` | Sets fullscreen on the main window and returns the new state. Omit `enabled` to toggle. |
| `open_app_folder` | `{logs}` | `void` | Opens the log or data folder in Explorer. |
| `ytdlp_update` | — | `string` | Installs the official unpacked `yt-dlp_win.zip` after a SHA-256 check (not `yt-dlp -U`, which leaves a slow one-file exe); also runs by itself every week. |
| `startup_link` | — | `string \| null` | Link the app was started with (once). |
| `transfer_start` | — | `TransferState` | Phone transfer: QR rows, five minutes, one library. |
| `transfer_stop` | — | `void` | |
| `transfer_state` | — | `TransferState` | |
| `island_shape` | `{left?, width, height, hold}` | `void` | The dock’s mouse hit area in logical pixels. `left` defaults to a centered area. |
| `island_show_player` | — | `void` | Shows the main window and emits `open-player`. |

`player://state` carries `queue: null` when the queue is the same as in the last event.

Data dirs: `K4_DATA_DIR` env var overrides both dirs (`<dir>\roaming`, `<dir>\local`) for dev runs.
Native tools are searched in: `$K4_TOOLS_DIR`, exe dir, exe dir `tools\`, exe dir `windows-x64\`,
Tauri resource dir — looking for `libmpv-2.dll`, `yt-dlp\yt-dlp.exe`, `qjs.exe` (same layout the
Kotlin installer stages). **Packaging (bundling those files + Inno/NSIS) is a separate step — see
“Deferred” below.** `libmpv-2.dll` is loaded lazily on a background thread; until it loads,
`player_audio_devices` returns `[]` and playback commands wait for it.

## Events (backend → UI)

| Event | Payload | When |
|---|---|---|
| `player://state` | `PlayerState` | Queue/play/buffer/error/source/sleep changes (not position ticks). |
| `player://position` | `{positionSeconds, durationSeconds}` | Throttled to ≥0.2 s deltas (~5/s max). |
| `download://progress` | `{id, phase, bytes, totalBytes, fraction}` | ~10/s per transfer max. |
| `download://done` | `{id}` | |
| `download://failed` | `{id, error}` | |
| `open-player` | `null` | The music island's song was clicked. |
| `notice` | `string` | A short message for the user (YouTube blocked, speaker gone). |
| `update://progress` | `number` | Update download, 0..1. |
| `player://volume` | `{volume, muted}` | Volume or mute changed, in the app or on the island. |
| `island://hover` | `boolean` | Island only: the pointer came onto or left it. |
| `island://settings` | `Settings` | Island only: settings changed. |
| `library://changed` | `{reason: string}` | Any library/playlist/download-index mutation. |
| `open-link` | `{text, kind}` | A second app launch (or `media://` tray path) passed a link; UI should call `open_link`. |
| `media://button` | `{button: "play"\|"pause"\|"stop"\|"next"\|"previous"}` | SMTC/media-key press (also applied to the player directly). |

## Stream resolver — exact order (ported from `StreamResolver.kt`)

For `resolveStream(track, patient)`:

1. Downloaded file on disk → `local` (instant, offline-safe). Local file key → that file (error if missing).
2. JioSaavn-forced pin / sensible-fallback pin (see below), stream-cache file, then the in-memory
   resolver cache (**128 entries, 3 h TTL — cache hits are instant**). Temporary streams are never cached.
3. `saavn:` key → JioSaavn CDN stream directly.
4. `spotify:` key → **parallel race** (full songs only):
   - YouTube Music match (search + `pickBestMatch`) → whole-song link → yt-dlp, raced against
   - JioSaavn match (`findSaavnStream`).
   - YouTube gets a **1.5 s grace**; total race budget **6.5 s**; losers are cancelled. Unlike Kotlin, which stops considering YouTube after the grace and awaits JioSaavn alone, this race keeps YouTube alive as a candidate for the whole budget, so a late-but-in-budget YouTube answer can still win over a pending JioSaavn one.
   - Spotify's own embed preview is prefetched in parallel and used **only** if both full sources
     fail, only when `!patient`, marked `temporary:true` — **never downloaded, never precached**.
   - Errors inside the YouTube arm (dead connection) degrade to “no match” and never abort the race.
5. YouTube track (normal path): whole-song client link (VISIONOS + fresh visitor id; 8 s cap) →
   yt-dlp with bundled QuickJS (30 s cap; alternate client `android_sdkless,web_embedded` retried when
   bot-blocked) with a 7 s “slow YouTube” threshold after which JioSaavn plays immediately as a
   temporary stand-in while YouTube finishes in the background → JioSaavn fallback (pinned per song
   for 24 h, ≤1000 pins, only when `smartFallback` on; dropped when the pinned stream is refused).
   When YouTube is blocking the whole network, yt-dlp rests 10 min and JioSaavn plays unpinned-temporary.
6. Finder (only when no catalogue source matched): other YouTube uploads of the same song,
   then SoundCloud (`finder.rs`).

Matching (`pickBestMatch`, shared with Kotlin): core title must match (edition/remaster/live tails
stripped), recording-edition word sets must agree, artist phrase must match when both known
(a missing artist can be corroborated by duration ≤6 s), >10 s duration drift rejects; ties broken
by score, then closest duration, then search order.

Concurrent resolves of the same song share one flight (single-flight per track+patient flag).

## System integration

- **Tray**: icon + menu (Play/Pause, Next, Previous, Mute/Unmute, Show window, Quit). Created at startup.
  With `minimizeToTray` enabled and a tray icon available, closing the main window hides it while playback continues.
- **SMTC** (Windows media session: flyout, lock screen, Bluetooth, keyboard media keys) via raw COM
  (`combase.dll` vtable calls, same slots as `Smtc.kt`): title/artist/album/cover, play state,
  timeline. Button presses drive the player. If SMTC is unavailable, a fallback
  `RegisterHotKey` thread holds play/pause·next·previous **only while playing** (+10 min grace after
  pause, matching `Taskbar.kt`), so it never steals keys from a browser video.
- **Single instance**: second launch focuses the running app and forwards its argv; a Spotify/YouTube
  link in argv is emitted as `open-link`.
- **Startup registration** (`startup_get`/`startup_set`): HKCU Run key via lazy advapi32 FFI
  (same shape as the SMTC lazy `combase.dll` load), port of Kotlin `StartupManager`.
- **Persistent queue**: `queue.json` + `queue.pos` in the data dir (same names/format as Kotlin),
  written debounced; restored at startup (paused+preloaded, or autoplaying when it was playing and
  `resumeOnStart` is on).

## Hardening notes (2026-12-14 bug sweep)

Pure logic now lives in the shared `rust-core` crate (`k4-core`); where a swap changed
behaviour, the stricter/safer behaviour below wins. Command names/args/JSON payloads
are unchanged.

- URL parsing: empty scheme/host rejected; bracketed IPv6 hosts keep their colons.
- Duration text: overflowing values (e.g. `"9999999999999999:00"`) are unknown (`null`)
  instead of wrapping to a small plausible duration. Track matching duration gaps use
  checked arithmetic (no overflow panic on extreme `durationMs`).
- Spotify preview URLs: explicit non-default ports are rejected (`:443` still allowed).
- Search results with non-11-char video ids are dropped; non-11-char ids never reach
  the player API or yt-dlp.
- Catalogue/search/embed/player HTTP bodies over 16 MiB are treated as unavailable.
- Settings: `null` now resets **every** known key to its default (unknown keys are
  removed, as before). `audioDevice` values that are empty, over 512 chars, or contain
  control characters are refused. Corrupt settings/library files (bad JSON, invalid
  UTF-8, or a non-object settings file) are moved aside to `<name>.json.bad` — the
  original path no longer holds the corrupt bytes while defaults are in use. Library
  files are also de-duplicated on load (duplicate song rows / playlist memberships).
- Local scan: only the first 128 folders are scanned *and* approved for `local:` playback.
- `playlists_create` / `playlists_add_tracks` reject over 10 000 tracks (same cap/error
  as the queue commands) instead of building the playlist unboundedly.
- Stream cache: the 128 MiB per-song cap is enforced while writing, including chunked
  replies with no `Content-Length`. The failed-downloads list keeps at most 512 records.
- `open_link` for YouTube reports `handled:false` when the queue changed during the
  metadata fetch (matching the Spotify branch); nothing is played in that case.

## Not ported from the Kotlin app

Ported (verified against the Kotlin sources): bottom navigation + hidden nav buttons, all nine
background styles (CSS equivalents + Alpine/Aurora scenery images), taskbar thumbnail
Prev/Play/Next buttons, in-app installer update via `update_install` (SHA-256 + publisher
checked like `Updater.kt`), music island dock, Discord presence, synced lyrics with
edit/refetch, phone transfer, radio, SponsorBlock, local tags/covers, startup registration,
color.ini import, library backup/restore, yt-dlp weekly update + version check.

Still not ported:

- Direct Spotify audio is outside the original Windows Kotlin app’s playlist-import behavior.
  See `spotify-poc/AUDIO-KEY-STATUS.md`. The port can look for the same recording on YouTube,
  JioSaavn, another YouTube upload or SoundCloud. CSV import remains available for collections
  beyond the public Spotify metadata response.
- `--wait-for-pid` restart-after-install and the Kotlin dev CLI modes
  (`--selftest`/`--screenshots`/`--uitest`/`--dltest`/`--resumetest`/`--software`); dev
  verification here goes through `ui/scripts/{smoke,shots}.mjs`.
- Imported themes added in the Tauri picker are stored as structured JSON. The Kotlin picker’s
  INI is read when taking over settings. Full bidirectional theme-library synchronization
  remains separate from the mirrored appearance keys and Kotlin-compatible `themeMode`.

## Packaging

`npm run build` in `ui/`, then `cargo build --release` in `src-tauri/`. The native tools are copied from
`windows-tauri/native/` (not in git: `libmpv-2.dll`, `qjs.exe`, `yt-dlp/`) next to the exe. With the GNU
toolchain `WebView2Loader.dll` must ship beside the exe too.
