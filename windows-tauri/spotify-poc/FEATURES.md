# Feature survey: spotify-player / ncspot → K4 Audio (windows-tauri/API.md)

Surveyed from the projects' READMEs (fetched 2026-12-14): spotify-player
(`aome510/spotify-player`, "full feature parity", streaming via librespot +
Connect remote-control, Web API via rspotify, synced lyrics, daemon, CLI),
ncspot (`hrkfdn/ncspot`, librespot-native TUI: tracks/albums/playlists/
genres/search, queue, saved library, share/save, IPC socket).
`API.md` command names below are the Tauri contract in
`../API.md`. "POC" = what `windows-tauri/spotify-poc/` implements today.

First, the gate that overrides everything: **audio-key eligibility**
(`AUDIO-KEY-STATUS.md`). On a refused account none of the playback rows
work through librespot, whatever the UI offers.

| Feature (survey) | spotify-player / ncspot | K4 API.md today | POC status / mapping |
|---|---|---|---|
| Play full track | Streaming via librespot Player | `player_play` plays `spotify:` ids via YT/Saavn match (preview last resort only) | **POC core**: `play_track()` → librespot `Player::load`. Integration = route `spotify:` ids to librespot when logged in + eligible, else keep current resolver. |
| Queue (add/next/remove/reorder, play-next) | Both have a queue page; add-to-queue actions | `player_add_to_queue`, `player_insert_next`, `player_remove_at`, `player_move`, `player_clear_queue`, persistent queue | POC is a bare single-track `Player` (no queue). Keep K4's queue as the owner; on `Ended` advance via existing queue logic. librespot `Player::preload` + `TimeToPreloadNextTrack` can prefetch next for gapless. |
| Playlists (browse/play user's Spotify playlists) | Library page, create/edit/import/fork (spotify-player CLI `playlist`) | Local playlists only: `playlists_*`; `spotify_fetch_collection` reads a Spotify playlist/album embed into local tracks | POC: no playlist support. Gap: Web API playlist reads/writes (`playlist-read*` scopes already requested). Integration can reuse `spotify_fetch_collection` output and play ids through librespot. |
| Saved/liked tracks | Liked page, add-to-library/liked actions | Local likes: `library_toggle_like`, `library_is_liked`, `library_list_songs(favoritesOnly)` | POC: scopes include `user-library-read/modify` but no calls implemented. Gap: sync Spotify "Liked Songs" ↔ local library is a product decision, not free. |
| Search | Search page (tracks/albums/artists/playlists), fuzzy (spotify-player `fzf`) | `search_all`/`search_youtube`/`search_saavn` (no Spotify search) | POC `search()` hits Web API `/v1/search?type=track` with the OAuth token — **unverified** (session/keymaster token may be rejected by Web API; spotify-player mints a separate Web API token, plus an ncspot-client fallback for quota/extended-mode endpoints). Proposed integration command: `search_spotify` returning `spotify:<id>` tracks merged into `search_all`. |
| Metadata (track/album/artist pages) | Browse/top/recently-played pages | `get_youtube_song`, `spotify_fetch_collection` | POC `resolve_metadata()` via librespot-metadata works off the session (no Web API token needed). Direct map onto a future `spotify_track_meta` command. |
| Spotify Connect (be a device; push playback to other devices) | Both: register device via librespot-connect (Spirc), list/switch devices | None (mpv is local-only; SMTC is Windows-side) | **Not in POC.** Bare `Player` ≠ Connect. Adding it means depending on `librespot-connect` + discovery (mDNS) crates and running Spirc — do only if remote-control is a wanted feature. spotify-player's device-switch UI maps to new commands (`connect_devices`, `connect_transfer`). |
| Lyrics (synced) | spotify-player synced lyrics page; ncspot none built-in | Deferred in API.md ("lyrics fetching" not in port list) | librespot-metadata exposes `Lyrics::get` + `Track.has_lyrics` (surfaced in POC metadata). Cheap future command `spotify_lyrics`; needs session, no Web API. |
| Gapless | librespot Player gapless + preload | mpv path: gapless within mpv queue | POC sets `PlayerConfig.gapless = true`. Real gapless needs the queue-owner to `preload()` the next track on `TimeToPreloadNextTrack`/`Ended` timing — integration work, not a flag alone. |
| Volume normalisation | librespot normalisation (track/album, basic/dynamic) | mpv/ReplayGain-less; settings has no normalisation key | POC `PocConfig.normalisation` (default off, upstream default). Player applies it pre-sink, so free once integrated; expose as a settings key later. |
| Shuffle/repeat, next/prev | Both | `player_set_shuffle`, `player_set_repeat`, `player_next/previous` | Unchanged: K4 queue owns order; librespot bare Player has no shuffle/repeat state (those live in connect/Spirc). Map `Ended` → existing next/repeat logic. |
| Seek/pause/resume/stop, position ticks | Both | `player_seek/pause/resume/stop/toggle`, `player://position` (~5/s) | POC implements all (`seek(Duration)`, `position()`, 250 ms `Position` events). Direct 1:1 mapping onto existing commands/events when the source is librespot. |
| Media keys / SMTC | spotify-player media-control (MPRIS/Windows events) | SMTC + hotkey fallback (`media://button`), `player://state` | POC events can feed the same SMTC timeline; no new OS integration needed from librespot side. |
| Audio visualisation | spotify-player (streaming-only, FFT bars) | None | Possible only because POC exposes raw PCM (`PcmChunk` channel). Would need an FFT in the Tauri backend; skip unless wanted. Note the mpv path can't do this — another reason the sink choice matters. |
| Daemon / CLI / IPC remote | spotify-player daemon + CLI socket; ncspot IPC socket | Single-instance `open-link` event; Tauri commands | Not applicable: Tauri commands already are the IPC. No daemon needed. |
| Podcasts/episodes | Both play episodes via librespot | `spotify:` ids are tracks only in API.md | librespot Player loads `Episode` URIs too, but POC `parse_track_uri` deliberately accepts tracks only. Extend parser if episodes are wanted. |
| Local files through same player | spotify-player local files (librespot local-file lookup dirs) | `local:*` via mpv | POC doesn't set `local_file_directories`. Skip: mpv already plays local files. |
| Crossfade | Neither (librespot has none) | None | N/A unless built in the sink/mixer layer. |
| Radio/auto-play context | spotify-player radio actions; librespot connect autoplay | Deferred ("Radio / queue-ending continuation") in API.md | Needs connect/context resolution; out of POC scope. |

## Recommended integration plan (only if RUN.md test passes on the user's account)

1. **Gate**: user runs RUN.md one-track test. `Unavailable` + audio-key log
   ⇒ stop; keep API.md's current Spotify handling untouched.
2. Add this crate as a path dependency of `src-tauri` behind a Cargo
   feature (e.g. `spotify-librespot`), compiled out by default. Never
   bundle tokens; reuse the `%APPDATA%\K4 Audio\spotify-poc` cache or move
   it into the app's roaming dir.
3. New commands beside the existing ones: `spotify_login_status`,
   `spotify_login` (opens browser), `spotify_logout` (delete token file),
   `search_spotify`, `spotify_track_meta`, `spotify_lyrics` (later).
   Route `player_play` for `spotify:` tracks to librespot when logged in;
   on `Unavailable`, fall back to the existing YT/Saavn resolver instead
   of erroring (matches API.md's never-auto-skip behaviour).
4. Audio output decision (the one real fork): (a) swap `ChannelSink` for
   librespot's rodio/cpal backend in the Tauri build (upstream-supported
   on Windows, but adds cpal and bypasses mpv device/volume/SMTC plumbing
   for Spotify tracks), or (b) keep the PCM channel and feed libmpv/your
   own WASAPI sink from it (keeps one audio path for all sources; more
   work: pacing, device switching `player_set_audio_device`, volume).
   Prototype (a) first to validate end-to-end, then judge (b).
5. Two-token split (spotify-player's lesson) only if `search_spotify`
   hits 401/quota problems with the session token: add a Web API OAuth
   flow with the user's own registered Spotify app client id.
6. Connect (Spirc) only on explicit demand; it's a separate crate,
   discovery stack, and device-model surface.
