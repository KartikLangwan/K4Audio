//! Tauri command surface. Keep the JSON names and shapes in `windows-tauri/API.md` in sync.

use crate::downloads::DownloadsState;
use crate::library::{PlaylistDetail, PlaylistSummary};
use crate::models::{SongRow, Stream, Track};
use crate::settings::{RepeatMode, SettingsData};
use crate::state::AppServices;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tauri::State;
use tokio::io::AsyncReadExt;

const MAX_TRACKS: usize = 10_000;
const MAX_FOLDERS: usize = 128;
const YTDLP_LATEST_URL: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";

/// Lexical path equality (case-insensitive, separator-normalised): both
/// sides have no `..` (backup paths are validated), so this is enough to
/// refuse overwriting the live library/settings files with an export.
fn same_file_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

/// Seconds from the UI: non-finite becomes 0, negatives clamp to 0 (a NaN/inf
/// start position otherwise poisons player state and the position event JSON).
fn finite_seconds(v: Option<f64>) -> f64 {
    v.filter(|x| x.is_finite()).map(|x| x.max(0.0)).unwrap_or(0.0)
}

/// Folders a local scan may touch/approve (the documented 128 cap applies to
/// approval too — previously folders past the cap were approved for `local:`
/// playback without ever being scanned).
fn capped_folders(folders: &[String]) -> Vec<String> {
    folders.iter().take(MAX_FOLDERS).cloned().collect()
}

/// The shared 10 000-track cap for queue commands: over it is an error, never a silent no-op.
fn check_track_cap(count: usize) -> Result<(), String> {
    if count > MAX_TRACKS {
        Err(format!("Too many tracks (max {MAX_TRACKS})"))
    } else {
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLinkResult {
    pub handled: bool,
    pub kind: Option<String>,
    pub video_id: Option<String>,
}

/// Called by second-instance startup code before the UI listener is attached.
pub fn classify_link(text: &str) -> Option<&'static str> {
    if crate::spotify::parse_link(text).is_some() {
        Some("spotify")
    } else if crate::innertube::youtube_video_id(text).is_some() || k4_core::youtube::youtube_playlist_id_of(text).is_some() {
        Some("youtube")
    } else {
        None
    }
}

#[tauri::command]
pub async fn player_play(
    state: State<'_, AppServices>,
    tracks: Vec<Track>,
    start_index: Option<i32>,
    start_seconds: Option<f64>,
    autoplay: Option<bool>,
) -> Result<(), String> {
    check_track_cap(tracks.len())?;
    state.player.play(tracks, start_index.unwrap_or(0), finite_seconds(start_seconds), autoplay.unwrap_or(true)).await;
    Ok(())
}
#[tauri::command]
pub async fn player_play_at(state: State<'_, AppServices>, index: i32) -> Result<(), String> { state.player.play_at(index).await; Ok(()) }
#[tauri::command]
pub async fn player_toggle(state: State<'_, AppServices>) -> Result<(), String> { state.player.toggle().await; Ok(()) }
#[tauri::command]
pub async fn player_pause(state: State<'_, AppServices>) -> Result<(), String> { state.player.pause().await; Ok(()) }
#[tauri::command]
pub async fn player_resume(state: State<'_, AppServices>) -> Result<(), String> { state.player.resume().await; Ok(()) }
#[tauri::command]
pub async fn player_next(state: State<'_, AppServices>) -> Result<(), String> { state.player.next().await; Ok(()) }
#[tauri::command]
pub async fn player_previous(state: State<'_, AppServices>) -> Result<(), String> { state.player.previous().await; Ok(()) }
#[tauri::command]
pub async fn player_seek(state: State<'_, AppServices>, seconds: f64) -> Result<(), String> { if seconds.is_finite() { state.player.seek(seconds.max(0.0)).await; } Ok(()) }
#[tauri::command]
pub async fn player_stop(state: State<'_, AppServices>) -> Result<(), String> { state.player.stop().await; Ok(()) }
#[tauri::command]
pub async fn player_clear_queue(state: State<'_, AppServices>) -> Result<(), String> { state.player.clear_queue().await; Ok(()) }
#[tauri::command]
pub async fn player_add_to_queue(state: State<'_, AppServices>, tracks: Vec<Track>) -> Result<(), String> { check_track_cap(tracks.len())?; state.player.add_to_queue(tracks).await; Ok(()) }
#[tauri::command]
pub async fn player_insert_next(state: State<'_, AppServices>, track: Track) -> Result<(), String> { state.player.insert_next(track).await; Ok(()) }
#[tauri::command]
pub async fn player_remove_at(state: State<'_, AppServices>, index: i32) -> Result<(), String> { state.player.remove_at(index).await; Ok(()) }
#[tauri::command]
pub async fn player_move(state: State<'_, AppServices>, from: i32, to: i32) -> Result<(), String> { state.player.move_item(from, to).await; Ok(()) }
#[tauri::command]
pub async fn player_set_shuffle(state: State<'_, AppServices>, enabled: bool) -> Result<(), String> { state.player.set_shuffle(enabled).await; Ok(()) }
#[tauri::command]
pub async fn player_set_repeat(state: State<'_, AppServices>, mode: RepeatMode) -> Result<(), String> { state.player.set_repeat(mode).await }
#[tauri::command]
pub async fn player_set_volume(state: State<'_, AppServices>, percent: i64) -> Result<(), String> { state.player.set_volume(percent.clamp(0, 100)).await; Ok(()) }
#[tauri::command]
pub async fn player_set_muted(state: State<'_, AppServices>, muted: bool) -> Result<(), String> { state.player.set_muted(muted).await; Ok(()) }
#[tauri::command]
pub async fn player_set_speed(state: State<'_, AppServices>, speed: f64) -> Result<(), String> { state.player.set_speed(speed).await; Ok(()) }
#[tauri::command]
pub async fn player_set_audio_device(state: State<'_, AppServices>, device: String) -> Result<(), String> {
    if device.len() <= 512 && (device == "auto" || device.starts_with("wasapi/")) { state.player.set_audio_device(device).await; }
    Ok(())
}
#[tauri::command]
pub async fn player_audio_devices(state: State<'_, AppServices>) -> Result<Vec<crate::mpv::AudioDevice>, String> { Ok(state.player.audio_devices().await) }
#[tauri::command]
pub async fn player_state(state: State<'_, AppServices>) -> Result<crate::player::PlayerState, String> { Ok(state.player.state()) }
#[tauri::command]
pub async fn player_stats(state: State<'_, AppServices>) -> Result<Option<String>, String> { Ok(state.player.stats().await) }
#[tauri::command]
pub async fn player_cycle_ab_loop(state: State<'_, AppServices>) -> Result<Value, String> {
    let (a, b) = state.player.cycle_ab_loop().await;
    Ok(json!({"a":a,"b":b}))
}
#[tauri::command]
pub async fn player_set_sleep_timer(state: State<'_, AppServices>, minutes: Option<i64>) -> Result<(), String> { state.player.set_sleep_timer(minutes.map(|m|m.clamp(0, 24*60))).await; Ok(()) }
#[tauri::command]
pub async fn player_restore_saved_queue(state: State<'_, AppServices>) -> Result<bool, String> { Ok(state.player.restore_saved(true).await) }

#[tauri::command]
pub async fn resolve_stream(state: State<'_, AppServices>, track: Track, patient: Option<bool>) -> Result<Stream, String> {
    state.resolver.resolve(&track, patient.unwrap_or(false)).await
}
#[tauri::command]
pub async fn reject_stream(state: State<'_, AppServices>, track: Track, stream: Stream) -> Result<(), String> {
    state.resolver.reject(&track, &stream);
    Ok(())
}

#[tauri::command]
pub async fn search_all(state: State<'_, AppServices>, query: String, limit: Option<usize>) -> Result<Vec<Track>, String> {
    let limit = limit.unwrap_or(40).clamp(1, 100);
    let legacy = state.library.legacy_saavn_song_ids();
    let (youtube, saavn) = tokio::join!(
        state.innertube.search_songs(&query),
        state.saavn.search_songs(&query, limit as i64, 1, &legacy),
    );
    Ok(crate::models::merge_online_results(&query, youtube, saavn, limit))
}
#[tauri::command]
pub async fn search_youtube(state: State<'_, AppServices>, query: String, filter: Option<String>) -> Result<Vec<Track>, String> {
    let filter = if filter.as_deref() == Some("video") { crate::innertube::SEARCH_FILTER_VIDEO } else { crate::innertube::SEARCH_FILTER_SONG };
    Ok(state.innertube.search(&query, filter).await.into_iter().take(100).collect())
}
#[tauri::command]
pub async fn search_saavn(state: State<'_, AppServices>, query: String) -> Result<Vec<Track>, String> {
    let legacy = state.library.legacy_saavn_song_ids();
    Ok(state.saavn.search_songs(&query, 40, 1, &legacy).await)
}
#[tauri::command]
pub async fn search_suggestions(state: State<'_, AppServices>, query: String) -> Result<Vec<String>, String> { Ok(state.innertube.suggestions(&query).await) }
#[tauri::command]
pub async fn get_youtube_song(state: State<'_, AppServices>, video_id: String) -> Result<Option<Track>, String> { Ok(state.innertube.song(&video_id).await) }
#[tauri::command]
pub async fn spotify_parse_link(text: String) -> Option<crate::spotify::SpotifyLink> { crate::spotify::parse_link(&text) }
#[tauri::command]
pub async fn spotify_fetch_collection(state: State<'_, AppServices>, link: Value) -> Result<crate::spotify::SpotifyCollection, String> {
    let collection = if let Some(text) = link.as_str() {
        crate::spotify::fetch_collection(&state.http, text).await
    } else if let Ok(parsed) = serde_json::from_value::<crate::spotify::SpotifyLink>(link) {
        crate::spotify::fetch_collection_link(&state.http, &parsed).await
    } else {
        return Err("Invalid Spotify collection link".into());
    };
    collection.ok_or_else(|| "Spotify collection unavailable".into())
}
#[tauri::command]
pub async fn open_link(state: State<'_, AppServices>, text: String) -> Result<OpenLinkResult, String> {
    if crate::spotify::parse_link(&text).is_some() {
        let expected_version = state.player.status().queue_version;
        let collection = crate::spotify::fetch_collection(&state.http, &text).await.ok_or_else(|| "Spotify collection unavailable".to_string())?;
        let handled = state.player.play_if_unchanged(collection.songs, expected_version).await;
        return Ok(OpenLinkResult { handled, kind: Some("spotify".into()), video_id: None });
    }
    if let Some(video_id) = crate::innertube::youtube_video_id(&text) {
        let expected_version = state.player.status().queue_version;
        let track = state.innertube.song(&video_id).await.ok_or_else(|| "Song unavailable".to_string())?;
        // Report the real outcome (the Spotify branch already did): if the queue
        // changed while fetching, nothing was played and `handled` must say so.
        let played = state.player.play_if_unchanged(vec![track], expected_version).await;
        return Ok(OpenLinkResult { handled: played, kind: None, video_id: Some(video_id) });
    }
    Ok(OpenLinkResult { handled: false, kind: None, video_id: None })
}

#[tauri::command]
pub async fn library_scan_local(state: State<'_, AppServices>, folders: Vec<String>) -> Result<Vec<Track>, String> {
    let mut all = state.settings.snapshot().music_folders();
    all.extend(folders);
    let folders = capped_folders(&all);
    let covers = state.paths.covers_dir();
    let library = state.library.clone();
    tokio::task::spawn_blocking(move || library.scan_local(&folders, &covers, MAX_TRACKS))
        .await.map_err(|_| "Library scan stopped unexpectedly".to_string())
}

#[tauri::command]
pub async fn library_list_songs(state: State<'_, AppServices>, sort: Option<String>, order: Option<String>, favorites_only: Option<bool>, local_only: Option<bool>) -> Result<Vec<SongRow>, String> {
    Ok(state.library.list_songs(sort.as_deref().unwrap_or("dateAdded"), order.as_deref().unwrap_or("desc") != "asc", favorites_only.unwrap_or(false), local_only.unwrap_or(false)))
}
#[tauri::command]
pub async fn library_upsert_song(state: State<'_, AppServices>, track: Track) -> Result<SongRow, String> { Ok(state.library.upsert_song(&track)) }
#[tauri::command]
pub async fn library_toggle_like(state: State<'_, AppServices>, track: Track, liked: bool) -> Result<(), String> { state.library.toggle_like(&track, liked); Ok(()) }
#[tauri::command]
pub async fn library_is_liked(state: State<'_, AppServices>, id: String) -> Result<bool, String> { Ok(state.library.is_liked(&id)) }
#[tauri::command]
pub async fn library_delete_song(state: State<'_, AppServices>, id: String) -> Result<(), String> { state.library.delete_song(&id); Ok(()) }
#[tauri::command]
pub async fn library_record_play(state: State<'_, AppServices>, track_id: String, played_ms: i64) -> Result<(), String> {
    if let Some(track) = state.library.track(&track_id) { state.library.record_play(&track, played_ms.clamp(0, 7 * 24 * 60 * 60 * 1000)); }
    Ok(())
}
#[tauri::command]
pub async fn library_history(state: State<'_, AppServices>, limit: Option<usize>) -> Result<Vec<Track>, String> { Ok(state.library.history(limit.unwrap_or(100).clamp(1,500))) }
#[tauri::command]
pub async fn playlists_list(state: State<'_, AppServices>) -> Result<Vec<PlaylistSummary>, String> { Ok(state.library.playlists_list()) }
#[tauri::command]
pub async fn playlists_create(state: State<'_, AppServices>, name: String, tracks: Option<Vec<Track>>) -> Result<PlaylistSummary, String> { if let Some(t) = &tracks { check_track_cap(t.len())?; } Ok(state.library.playlists_create(&name, tracks.as_deref().unwrap_or_default())) }
#[tauri::command]
pub async fn playlists_get(state: State<'_, AppServices>, id: i64) -> Result<Option<PlaylistDetail>, String> { Ok(state.library.playlists_get(id)) }
#[tauri::command]
pub async fn playlists_rename(state: State<'_, AppServices>, id: i64, name: String) -> Result<(), String> { state.library.playlists_rename(id,&name); Ok(()) }
#[tauri::command]
pub async fn playlists_delete(state: State<'_, AppServices>, id: i64) -> Result<(), String> { state.library.playlists_delete(id); Ok(()) }
#[tauri::command]
pub async fn playlists_add_tracks(state: State<'_, AppServices>, id: i64, tracks: Vec<Track>) -> Result<i64, String> { check_track_cap(tracks.len())?; Ok(state.library.playlists_add_tracks(id,&tracks)) }
#[tauri::command]
pub async fn playlists_remove_track(state: State<'_, AppServices>, playlist_id: i64, track_id: String) -> Result<(), String> { state.library.playlists_remove_track(playlist_id,&track_id); Ok(()) }
#[tauri::command]
pub async fn playlists_move_track(state: State<'_, AppServices>, playlist_id: i64, from: i64, to: i64) -> Result<(), String> { state.library.playlists_move_track(playlist_id,from,to); Ok(()) }

#[tauri::command]
pub async fn downloads_state(state: State<'_, AppServices>) -> Result<DownloadsState, String> { Ok(state.downloads.state()) }
#[tauri::command]
pub async fn download_start(state: State<'_, AppServices>, track: Track) -> Result<(), String> {
    if track.is_local() && !state.library.local_path_approved(Path::new(track.local_path())) {
        return Err("Local file is not in an approved library folder".to_string());
    }
    state.downloads.download(track);
    Ok(())
}
#[tauri::command]
pub async fn download_cancel(state: State<'_, AppServices>, id: String) -> Result<(), String> { state.downloads.cancel(&id); Ok(()) }
#[tauri::command]
pub async fn download_delete(state: State<'_, AppServices>, id: String) -> Result<(), String> { state.downloads.delete(id); Ok(()) }
#[tauri::command]
pub async fn download_delete_all(state: State<'_, AppServices>) -> Result<(), String> { state.downloads.delete_all(); Ok(()) }
#[tauri::command]
pub async fn download_file_path(state: State<'_, AppServices>, id: String) -> Result<Option<String>, String> { Ok(state.downloads.file(&id).map(|p|p.to_string_lossy().into_owned())) }
#[tauri::command]
pub async fn stream_cache_stats(state: State<'_, AppServices>) -> Result<Value, String> {
    let (bytes, files) = state.stream_cache.stats();
    Ok(json!({"bytes":bytes,"files":files,"maxBytes":1_073_741_824u64}))
}
#[tauri::command]
pub async fn stream_cache_clear(state: State<'_, AppServices>) -> Result<(), String> { state.stream_cache.clear(); Ok(()) }

#[tauri::command]
pub async fn get_settings(state: State<'_, AppServices>) -> Result<SettingsData, String> { Ok(state.settings.snapshot()) }
#[tauri::command]
pub async fn update_settings(app: tauri::AppHandle, state: State<'_, AppServices>, patch: Value) -> Result<SettingsData, String> {
    let files = patch.get("localFolders").is_some();
    let audio = ["audioDevice", "volume", "muted", "speed", "equalizerEnabled", "equalizerGains",
        "bassBoost", "wideStage", "reverb", "volumeNormalization", "skipSilence", "pitch"]
        .iter().any(|key| patch.get(key).is_some());
    let dock = patch.as_object().is_some_and(|keys| keys.keys().any(|key|
        key.starts_with("island") || matches!(key.as_str(), "playerDockEnabled" | "reduceMotion" | "reducedMotion" | "volume" | "muted")));
    let store = state.settings.clone();
    let settings = tokio::task::spawn_blocking(move || store.try_update_patch(&patch))
        .await.map_err(|e| format!("Could not save settings: {e}"))??;
    if files { state.library.approve_local_roots(&settings.music_folders()); }
    if audio { state.player.apply_settings().await; }
    if dock { crate::island::apply(&app, &settings); }
    Ok(settings)
}

async fn apply_live_settings(app: &tauri::AppHandle, state: &AppServices, settings: &SettingsData) {
    state.library.approve_local_roots(&settings.music_folders());
    state.player.apply_settings().await;
    crate::island::apply(app, settings);
}
#[tauri::command]
pub async fn app_info(state: State<'_, AppServices>) -> Result<Value, String> {
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": state.paths.data,
        "localDir": state.paths.local,
        "toolsDir": state.paths.tools_dir(),
        "cacheDir": state.paths.stream_cache_dir(),
        "downloadsDir": state.paths.downloads_dir(),
        "libmpvAvailable": state.mpv.dll_available(&state.paths),
        "ytDlpAvailable": state.paths.find_tool("yt-dlp/yt-dlp.exe").is_some(),
        "qjsAvailable": state.paths.find_tool("qjs.exe").is_some(),
    }))
}
#[tauri::command]
pub async fn app_log_tail(lines: Option<usize>) -> Vec<String> { crate::log::tail(lines.unwrap_or(100).clamp(1,500)) }

#[tauri::command]
pub async fn startup_get() -> Result<bool, String> { crate::system::startup_is_enabled() }
#[tauri::command]
pub async fn startup_set(state: State<'_, AppServices>, enabled: bool) -> Result<(), String> {
    let settings = state.settings.clone();
    tokio::task::spawn_blocking(move || crate::system::startup_set_preference(&settings, enabled))
        .await.map_err(|e| format!("Could not change Windows startup: {e}"))?
}

/// Imports a Spicetify `color.ini` (see `system::parse_color_ini` for the
/// exact Kotlin parsing rules) and persists the schemes, merged by name,
/// under `importedColorSchemes` in settings.extra (max 8). Returns the
/// schemes read from this file.
#[tauri::command]
pub async fn scheme_import(state: State<'_, AppServices>, text: String) -> Result<Vec<crate::system::ImportedScheme>, String> {
    let incoming = crate::system::parse_color_ini(&text)?;
    let existing = state.settings.snapshot().extra.get(crate::system::IMPORTED_SCHEMES_KEY).cloned().unwrap_or(Value::Null);
    let merged = crate::system::merge_imported_schemes(&existing, &incoming)?;
    let value = serde_json::to_value(&merged).map_err(|e| format!("Could not encode imported schemes: {e}"))?;
    let mut patch = serde_json::Map::new();
    patch.insert(crate::system::IMPORTED_SCHEMES_KEY.to_string(), value);
    state.settings.try_update_patch(&Value::Object(patch))?;
    Ok(incoming)
}

/// Writes a Windows JSON bundle or a Room-compatible SQLite library backup.
#[tauri::command]
pub async fn library_export(state: State<'_, AppServices>, path: String, sqlite: Option<bool>) -> Result<(), String> {
    let target = crate::system::validate_backup_path(&path)?;
    let db_extension = target.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("db"));
    let sqlite = sqlite.unwrap_or(db_extension);
    if sqlite != db_extension {
        return Err(if sqlite { "Use a .db filename for a Kotlin backup" } else { "Use a .json filename for a Windows backup" }.into());
    }
    let library_path = state.library.file_path();
    let canonical_target = target.canonicalize().ok();
    let canonical_parent = target.parent().and_then(|parent| parent.canonicalize().ok())
        .zip(target.file_name()).map(|(parent, name)| parent.join(name));
    let canonical_data = state.paths.data.canonicalize().ok();
    let destinations = [Some(target.as_path()), canonical_parent.as_deref(), canonical_target.as_deref()];
    if destinations.into_iter().flatten().any(|path| {
        let in_data = path.parent().is_some_and(|parent| {
            same_file_path(parent, &state.paths.data)
                || canonical_data.as_deref().is_some_and(|data| same_file_path(parent, data))
        });
        in_data && path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            matches!(name.as_str(), "data.db" | "data.db-wal" | "data.db-shm" | "data.db-journal" | "data.db.restore")
                || name.starts_with("data-before-restore-")
                || name.strip_prefix("lyrics-").and_then(|part| part.strip_suffix(".json"))
                .is_some_and(|revision| revision.len() == 16 && revision.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    }) {
        return Err("Cannot overwrite a library or recovery file".into());
    }
    for protected in [
        library_path.clone(),
        library_path.with_extension("json.bak"),
        crate::library::LibraryStore::pending_restore_path(&library_path),
        state.library.lyrics_path(),
        state.paths.lyrics_file(),
        state.paths.settings_file(),
        crate::settings::SettingsStore::restore_journal_path(&state.paths.settings_file()),
    ] {
        let canonical_protected = protected.canonicalize().ok();
        if destinations.into_iter().flatten().any(|target| {
            same_file_path(target, &protected)
                || canonical_protected.as_deref().is_some_and(|protected| same_file_path(target, protected))
        }) {
            return Err("Cannot overwrite a library or recovery file".to_string());
        }
    }
    let library = state.library.clone();
    let settings = state.settings.clone();
    let lyrics = state.lyrics.clone();
    tokio::task::spawn_blocking(move || {
        if sqlite {
            return library.export_kotlin_backup(&target, &lyrics);
        }
        let bytes = library.export_backup(&settings, &lyrics)?;
        crate::paths::atomic_write(&target, &bytes).map_err(|e| format!("Could not save backup: {e}"))
    }).await.map_err(|e| format!("Could not save backup: {e}"))?
}

/// Restores a bundle written by `library_export`: validates size/version/
/// shape, keeps the previous library as `library.json.bak`, and commits
/// the bundled library and settings with startup recovery for interrupted writes.
#[tauri::command]
pub async fn library_import(app: tauri::AppHandle, state: State<'_, AppServices>, path: String, stage_sqlite: Option<bool>, sqlite_only: Option<bool>) -> Result<bool, String> {
    let target = crate::system::validate_backup_path(&path)?;
    let mut file = tokio::fs::File::open(&target).await.map_err(|e| format!("Could not read backup: {e}"))?;
    let meta = file.metadata().await.map_err(|e| format!("Could not read backup: {e}"))?;
    if !meta.is_file() {
        return Err("Backup file not found".to_string());
    }
    if meta.len() > crate::system::MAX_BACKUP_BYTES {
        return Err("Backup file is too large (max 64 MiB)".to_string());
    }
    let mut bytes = Vec::with_capacity(16);
    (&mut file).take(16).read_to_end(&mut bytes).await.map_err(|e| format!("Could not read backup: {e}"))?;
    if crate::legacy::is_sqlite(&bytes) {
        let library = state.library.clone();
        let lyrics = state.lyrics.clone();
        let restore_error = state.restore_error.clone();
        let stage = stage_sqlite.unwrap_or(false);
        return tokio::task::spawn_blocking(move || {
            if stage {
                library.stage_sqlite_restore(&target)?;
                *crate::util::lock(&restore_error) = None;
            } else {
                let mut old = crate::legacy::read_for_restore(&target, crate::util::now_ms())?;
                lyrics.import(std::mem::take(&mut old.lyrics));
                library.merge_legacy(old, Default::default(), false);
            }
            Ok(stage)
        }).await.map_err(|e| format!("Could not process SQLite backup: {e}"))?;
    }
    if sqlite_only.unwrap_or(false) {
        return Err("Choose a SQLite backup from Android or the old Windows app to merge".into());
    }
    file.take(crate::system::MAX_BACKUP_BYTES + 1 - bytes.len() as u64)
        .read_to_end(&mut bytes).await.map_err(|e| format!("Could not read backup: {e}"))?;
    let library = state.library.clone();
    let settings = state.settings.clone();
    let lyrics = state.lyrics.clone();
    let snap = tokio::task::spawn_blocking(move || {
        let bundle = crate::system::parse_bundle(&bytes)?;
        library.restore_backup(bundle, &settings, &lyrics)
    }).await.map_err(|e| format!("Could not restore backup: {e}"))??;
    *crate::util::lock(&state.restore_error) = None;
    apply_live_settings(&app, &state, &snap).await;
    Ok(false)
}

#[tauri::command]
pub async fn library_restore_status(state: State<'_, AppServices>) -> Result<Value, String> {
    let pending = state.library.has_pending_restore();
    let error = crate::util::lock(&state.restore_error);
    Ok(json!({ "pending": pending, "error": error.as_deref() }))
}

#[tauri::command]
pub async fn library_cancel_restore(state: State<'_, AppServices>) -> Result<(), String> {
    let library = state.library.clone();
    let restore_error = state.restore_error.clone();
    tokio::task::spawn_blocking(move || {
        library.cancel_pending_restore()?;
        *crate::util::lock(&restore_error) = None;
        Ok(())
    }).await.map_err(|e| format!("Could not cancel restore: {e}"))?
}

#[tauri::command]
pub async fn library_restart_for_restore(app: tauri::AppHandle, state: State<'_, AppServices>) -> Result<(), String> {
    if !state.library.has_pending_restore() {
        return Err("There is no staged library restore".into());
    }
    crate::save_window(&app);
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub async fn main_window_ready(window: tauri::WebviewWindow, state: State<'_, AppServices>) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("Only the main window can confirm startup".into());
    }
    state.paths.clear_graphics_marker();
    // Say it now rather than on the first Play: without libmpv nothing can be heard.
    if !state.mpv.dll_available(&state.paths) {
        crate::notice("The audio engine (libmpv-2.dll) is missing. Reinstall K4 Audio to play music.");
    }
    Ok(state.graphics_recovered.swap(false, std::sync::atomic::Ordering::Relaxed))
}

#[tauri::command]
pub async fn window_set_caption(window: tauri::WebviewWindow, dark: Option<bool>, background: String, foreground: String) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the main window has a themed caption".into());
    }
    #[cfg(windows)]
    {
        let palette = dark.map(|dark| {
            Ok::<_, String>((dark, crate::windows_shell::color_ref(&background)?, crate::windows_shell::color_ref(&foreground)?))
        }).transpose()?;
        let main = window.clone();
        window.run_on_main_thread(move || crate::windows_shell::apply_caption(&main, palette))
            .map_err(|e| format!("Could not update the Windows caption: {e}"))?;
    }
    #[cfg(not(windows))]
    let _ = (dark, background, foreground);
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtdlpVersion {
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub outdated: bool,
}

/// Read-only yt-dlp update check: installed version from the bundled tool,
/// latest from the fixed GitHub releases URL. Unknowns degrade to `null`
/// (never an error, never any downloading or body logging).
#[tauri::command]
pub async fn ytdlp_version(state: State<'_, AppServices>) -> Result<YtdlpVersion, String> {
    #[derive(Deserialize)]
    struct LatestRelease {
        tag_name: Option<String>,
    }
    let http = state.http.clone();
    let latest_fut = async move {
        let resp = match http
            .get(YTDLP_LATEST_URL)
            .header(reqwest::header::USER_AGENT, format!("K4Audio/{}", env!("CARGO_PKG_VERSION")))
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            Ok(r) => r,
            Err(_) => return None,
        };
        if !resp.status().is_success() {
            crate::log::warn("YtdlpVersion", &format!("GitHub release check failed (HTTP {})", resp.status().as_u16()));
            return None;
        }
        let release: LatestRelease = match resp.json().await {
            Ok(r) => r,
            Err(_) => return None,
        };
        release.tag_name.as_deref().and_then(crate::resolver::parse_latest_tag)
    };
    let (installed, latest) = tokio::join!(crate::resolver::yt_dlp_version(&state.paths), latest_fut);
    let outdated = match (&installed, &latest) {
        (Some(i), Some(l)) => crate::resolver::version_outdated(i, l),
        _ => false,
    };
    Ok(YtdlpVersion { installed, latest, outdated })
}

/// A successful `yt-dlp -U` counts for a week.
pub fn remember_ytdlp_update(state: &AppServices) {
    state.settings.update_patch(&json!({
        "ytDlpCheckedAt": crate::util::now_ms(), "ytDlpCheckedVersion": env!("CARGO_PKG_VERSION")
    }));
}

#[tauri::command]
pub async fn ytdlp_update(state: State<'_, AppServices>) -> Result<String, String> {
    let line = crate::resolver::yt_dlp_update(&state.paths, &state.http).await?;
    remember_ytdlp_update(&state);
    Ok(line)
}

/// The pointer rests on this song: get its link ready.
#[tauri::command]
pub async fn warm_track(state: State<'_, AppServices>, track: Track) -> Result<(), String> { state.resolver.warm(vec![track]); Ok(()) }

/// Finds the songs of an imported list (at most 50 per call, so the page can show progress).
#[tauri::command]
pub async fn import_match(state: State<'_, AppServices>, items: Vec<crate::finder::Wanted>) -> Result<Vec<Option<Track>>, String> {
    if items.len() > 50 {
        return Err("Too many songs in one step (max 50)".into());
    }
    Ok(crate::finder::find_all(&state.innertube, &state.saavn, items).await)
}

/// The link this app was started with (once).
#[tauri::command]
pub async fn startup_link(state: State<'_, AppServices>) -> Result<Option<String>, String> {
    Ok(state.startup_link.lock().await.take())
}

// ---- YouTube Music pages, radio, lyrics ----

const OFFLINE: &str = "Could not reach YouTube Music. Check your connection and try again.";

#[tauri::command]
pub async fn play_radio(state: State<'_, AppServices>, track: Track) -> Result<(), String> {
    state.player.play_radio(track).await;
    Ok(())
}
#[tauri::command]
pub async fn play_seed(state: State<'_, AppServices>, seed: crate::browse::RadioSeed) -> Result<(), String> {
    if state.player.play_seed(seed).await { Ok(()) } else { Err(OFFLINE.into()) }
}
#[tauri::command]
pub async fn browse_page(state: State<'_, AppServices>, id: String, params: Option<String>) -> Result<crate::browse::Page, String> {
    state.innertube.page(&id, params.as_deref()).await.ok_or_else(|| OFFLINE.into())
}
#[tauri::command]
pub async fn browse_related(state: State<'_, AppServices>, video_id: String) -> Result<Vec<crate::browse::Shelf>, String> {
    state.innertube.related(&video_id).await.ok_or_else(|| OFFLINE.into())
}
#[tauri::command]
pub async fn browse_explore(state: State<'_, AppServices>) -> Result<Vec<crate::browse::Shelf>, String> {
    state.innertube.explore().await.ok_or_else(|| OFFLINE.into())
}
#[tauri::command]
pub async fn search_cards(state: State<'_, AppServices>, query: String, kind: String) -> Result<Vec<crate::browse::Card>, String> {
    Ok(state.innertube.search_cards(&query, &kind).await)
}
#[tauri::command]
pub async fn search_page(state: State<'_, AppServices>, query: String, kind: String, cursor: Option<String>) -> Result<crate::browse::SearchPage, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 2048 {
        return Err("Enter a search query of up to 2048 bytes.".into());
    }
    if kind != "song" || cursor.is_some() {
        return state.innertube.search_page(query, &kind, cursor.as_deref()).await;
    }
    let legacy = state.library.legacy_saavn_song_ids();
    let (youtube, saavn) = tokio::join!(
        state.innertube.search_page(query, "song", None),
        state.saavn.search_songs(query, 40, 1, &legacy),
    );
    let mut page = match youtube {
        Ok(page) => page,
        Err(error) if saavn.is_empty() => return Err(error),
        Err(_) => crate::browse::SearchPage::default(),
    };
    page.tracks = crate::models::merge_online_results(query, page.tracks, saavn, 100);
    Ok(page)
}
#[tauri::command]
pub async fn lyrics_get(state: State<'_, AppServices>, track: Track, refresh: Option<bool>) -> Result<crate::lyrics::Lyrics, String> {
    Ok(state.lyrics.get(&track, refresh.unwrap_or(false)).await)
}
#[tauri::command]
pub async fn lyrics_set(state: State<'_, AppServices>, id: String, lyrics: crate::lyrics::Lyrics) -> Result<(), String> {
    if lyrics.plain.len() + lyrics.synced.len() > 200_000 {
        return Err("These lyrics are too long".into());
    }
    state.lyrics.put(&id, lyrics);
    Ok(())
}

// ---- followed artists, saved albums, history ----

#[tauri::command]
pub async fn library_saved(state: State<'_, AppServices>) -> Result<Vec<crate::library::SavedCard>, String> { Ok(state.library.saved()) }
#[tauri::command]
pub async fn library_set_saved(state: State<'_, AppServices>, card: crate::library::SavedCard, saved: bool) -> Result<(), String> {
    if !matches!(card.kind.as_str(), "artist" | "album") || crate::browse::kind_of(&card.id) != Some(card.kind.as_str()) {
        return Err("This page cannot be saved".into());
    }
    state.library.set_saved(card, saved);
    Ok(())
}
#[tauri::command]
pub async fn library_clear_history(state: State<'_, AppServices>) -> Result<(), String> { state.library.clear_history(); Ok(()) }

// ---- Windows dialogs and Explorer ----

fn picked(file: Option<rfd::FileHandle>) -> Option<String> {
    file.map(|f| f.path().to_string_lossy().into_owned())
}
#[tauri::command]
pub async fn pick_folder() -> Option<String> {
    picked(rfd::AsyncFileDialog::new().set_title("Choose a music folder").pick_folder().await)
}
#[tauri::command]
pub async fn pick_backup_file(save: bool, sqlite: Option<bool>) -> Option<String> {
    let dialog = rfd::AsyncFileDialog::new();
    picked(if save && sqlite == Some(true) {
        dialog.add_filter("K4 Audio SQLite backup", &["db"]).set_file_name("k4audio-kotlin-backup.db").save_file().await
    } else if save {
        dialog.add_filter("K4 Audio backup", &["json"]).set_file_name("k4audio-backup.json").save_file().await
    } else {
        dialog.add_filter("K4 Audio backup", &["json", "db"]).pick_file().await
    })
}
/// A wallpaper for the background; only the chosen picture becomes readable by the page.
#[tauri::command]
pub async fn pick_image(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri::Manager;
    let path = picked(rfd::AsyncFileDialog::new().add_filter("Picture", &["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"]).pick_file().await);
    if let Some(p) = &path {
        if !crate::library::is_image_path(Path::new(p)) {
            return Err("Choose a picture file".into());
        }
        app.asset_protocol_scope().allow_file(p).map_err(|e| e.to_string())?;
    }
    Ok(path)
}
/// Music\\K4 Audio: songs dropped there show up under Library → Local.
#[tauri::command]
pub async fn open_music_folder() -> Result<(), String> {
    let home = std::env::var_os("USERPROFILE").ok_or("No user folder")?;
    let dir = Path::new(&home).join("Music").join("K4 Audio");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the folder: {e}"))?;
    std::process::Command::new("explorer.exe").arg(&dir).spawn().map_err(|e| format!("Could not open Explorer: {e}"))?;
    Ok(())
}
/// Opens a web page in the default browser; https only, never a file or another program.
#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    let ok = crate::util::parse_url(&url).is_some_and(|u| u.scheme == "https" && !u.has_userinfo)
        && url.len() <= 2048 && !url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"');
    if !ok {
        return Err("Only https links can be opened".into());
    }
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn()
        .map_err(|e| format!("Could not open the browser: {e}"))?;
    Ok(())
}

/// The newest K4 Audio release, its notes, and whether it can be installed from here.
#[tauri::command]
pub async fn update_check(state: State<'_, AppServices>) -> Result<crate::updater::Update, String> { crate::updater::check(&state.http).await }
/// Downloads and starts the installer of the newest release; `update://progress` carries 0..1.
#[tauri::command]
pub async fn update_install(app: tauri::AppHandle, state: State<'_, AppServices>, version: String) -> Result<bool, String> {
    use tauri::Emitter;
    let shown = std::sync::atomic::AtomicI64::new(-1);
    let launched = state.update_job.install(&state.http, &state.paths.updates_dir(), &version, |p| {
        let percent = (p * 100.0) as i64;
        if shown.swap(percent, std::sync::atomic::Ordering::Relaxed) != percent {
            let _ = app.emit("update://progress", p);
        }
    }).await?;
    if launched {
        crate::save_window(&app);
        app.exit(0);
    }
    Ok(launched)
}

#[tauri::command]
pub async fn update_cancel(state: State<'_, AppServices>) -> Result<bool, String> {
    Ok(state.update_job.cancel())
}

/// Full screen on or off (F11); returns what it is now.
#[tauri::command]
pub async fn window_fullscreen(app: tauri::AppHandle, window: tauri::WebviewWindow, enabled: Option<bool>) -> Result<bool, String> {
    if window.label() != "main" { return Err("Only the main window can enter fullscreen".into()); }
    let current = window.is_fullscreen().map_err(|e| e.to_string())?;
    let on = enabled.unwrap_or(!current);
    if on == current { return Ok(current); }
    if on { crate::save_window(&app); }
    window.set_fullscreen(on).map_err(|e| e.to_string())?;
    Ok(on)
}

/// Opens the folder with the app's data or its log files in Explorer.
#[tauri::command]
pub async fn open_app_folder(state: State<'_, AppServices>, logs: bool) -> Result<(), String> {
    let dir = if logs { state.paths.data.join("logs") } else { state.paths.data.clone() };
    let dir = if dir.is_dir() { dir } else { state.paths.data.clone() };
    std::process::Command::new("explorer.exe").arg(&dir).spawn().map_err(|e| format!("Could not open Explorer: {e}"))?;
    Ok(())
}

// ---- phone transfer ----

#[tauri::command]
pub async fn transfer_start(state: State<'_, AppServices>) -> Result<crate::transfer::TransferState, String> { Ok(state.transfer.start().await) }
#[tauri::command]
pub async fn transfer_stop(state: State<'_, AppServices>) -> Result<(), String> { state.transfer.stop(); Ok(()) }
#[tauri::command]
pub async fn transfer_state(state: State<'_, AppServices>) -> Result<crate::transfer::TransferState, String> { Ok(state.transfer.state()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_seconds_sanitizes_ui_values() {
        assert_eq!(finite_seconds(Some(12.5)), 12.5);
        assert_eq!(finite_seconds(Some(-3.0)), 0.0);
        assert_eq!(finite_seconds(Some(f64::NAN)), 0.0);
        assert_eq!(finite_seconds(Some(f64::INFINITY)), 0.0);
        assert_eq!(finite_seconds(None), 0.0);
    }

    #[test]
    fn folder_cap_limits_approval_to_scanned_folders() {
        let folders: Vec<String> = (0..200).map(|i| format!("f{i}")).collect();
        let capped = capped_folders(&folders);
        assert_eq!(capped.len(), MAX_FOLDERS);
        assert_eq!(capped[0], "f0");
        assert_eq!(capped[MAX_FOLDERS - 1], "f127");
        assert_eq!(capped_folders(&folders[..3]).len(), 3);
    }

    #[test]
    fn same_file_path_is_case_and_separator_insensitive() {
        assert!(same_file_path(Path::new(r"C:\Data\library.json"), Path::new("c:/data/library.json")));
        assert!(same_file_path(Path::new(r"C:\Data\library.json"), Path::new(r"C:\Data\library.json\")));
        assert!(!same_file_path(Path::new(r"C:\Data\library.json"), Path::new(r"C:\Data\library.json.bak")));
        assert!(!same_file_path(Path::new(r"C:\Data\a.json"), Path::new(r"D:\Data\a.json")));
    }

    #[test]
    fn track_cap_is_an_error_over_the_limit_not_a_silent_noop() {
        assert_eq!(MAX_TRACKS, 10_000);
        assert!(check_track_cap(0).is_ok());
        assert!(check_track_cap(MAX_TRACKS).is_ok());
        let err = check_track_cap(MAX_TRACKS + 1).expect_err("over the cap must error");
        assert!(err.contains("10000") || err.contains("10_000"), "unexpected message: {err}");
    }
}


/// English meaning of lyric lines from Google's free translate endpoint (no key). Each line is sent
/// as its own `q`, so synced lyrics keep their timing; blank lines stay blank.
#[tauri::command]
pub async fn lyrics_translate(state: State<'_, AppServices>, lines: Vec<String>) -> Result<Vec<String>, String> {
    if lines.len() > 500 || lines.iter().map(String::len).sum::<usize>() > 40_000 {
        return Err("These lyrics are too long to translate.".into());
    }
    let mut out = lines.clone();
    let wanted: Vec<usize> = (0..lines.len()).filter(|&i| !lines[i].trim().is_empty()).collect();
    for batch in wanted.chunks(25) {
        let mut query = vec![("client", "dict-chrome-ex"), ("sl", "auto"), ("tl", "en")];
        query.extend(batch.iter().map(|&i| ("q", lines[i].as_str())));
        let reply: serde_json::Value = state.http.get("https://clients5.google.com/translate_a/t").query(&query)
            .send().await.map_err(|e| format!("Could not reach Google Translate: {}", e.without_url()))?
            .error_for_status().map_err(|e| format!("Google Translate refused: {}", e.without_url()))?
            .json().await.map_err(|_| "Google Translate sent an unexpected answer.".to_string())?;
        let parts = reply.as_array().ok_or("Google Translate sent an unexpected answer.")?;
        if parts.len() != batch.len() {
            return Err("Google Translate skipped some lines; try again.".into());
        }
        for (&i, part) in batch.iter().zip(parts) {
            let text = part.get(0).and_then(|t| t.as_str()).or_else(|| part.as_str());
            if let Some(text) = text {
                out[i] = text.trim().to_string();
            }
        }
    }
    Ok(out)
}
