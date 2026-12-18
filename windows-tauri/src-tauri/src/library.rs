//! Library + playlists + history + downloads index + Saavn fallback pins, persisted as one
//! small JSON file (`library.json`, atomic replace). The Kotlin app uses Room/SQLite
//! (`data.db`); porting that schema is deferred (see API.md) — this store mirrors the same
//! concepts: songs with liked/play-time, ordered playlist membership, history events.
//! Linear scans are fine at this scale (ponytail: a B-tree index when libraries get huge).

use crate::models::{SongRow, Track};
use crate::lyrics::LyricsStore;
use crate::paths::atomic_write;
use crate::settings::{SettingsData, SettingsStore};
use crate::system::BackupBundle;
use crate::{log, util};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

const HISTORY_CAP: usize = 100_000;
const PIN_LIMIT: usize = 1000;
/// Kotlin `LibraryHooks.MIN_LISTEN_MS`: skips under 10 s earn no history/play-time.
pub const MIN_LISTEN_MS: i64 = 10_000;
pub const PIN_TTL_MS: i64 = 24 * 60 * 60 * 1000;

fn restored_lyrics_path(file: &Path, revision: u64) -> PathBuf {
    file.with_file_name(format!("lyrics-{revision:016x}.json"))
}

fn remove_pending_restore(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Could not remove the staged restore: {e}")),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistRow {
    pub id: i64,
    pub name: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSongRow {
    pub playlist_id: i64,
    pub song_id: String,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub song_id: String,
    pub at_ms: i64,
    #[serde(default)]
    pub played_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinRow {
    pub url: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: i64,
    pub name: String,
    pub song_count: i64,
    pub created_at_ms: i64,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub id: i64,
    pub name: String,
    pub created_at_ms: i64,
    pub tracks: Vec<Track>,
}

/// A followed artist or a saved album.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCard {
    /// "artist" | "album"
    pub kind: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub saved_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LibraryFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    songs: Vec<SongRow>,
    #[serde(default)]
    playlists: Vec<PlaylistRow>,
    #[serde(default)]
    playlist_songs: Vec<PlaylistSongRow>,
    #[serde(default)]
    history: Vec<HistoryRow>,
    /// track id -> file name inside the downloads dir
    #[serde(default)]
    downloads: HashMap<String, String>,
    #[serde(default)]
    fallback_pins: HashMap<String, PinRow>,
    #[serde(default)]
    saved: Vec<SavedCard>,
    /// The old Kotlin library (`data.db`) was taken over; done once.
    #[serde(default)]
    legacy_imported: bool,
    /// Selects the lyrics written alongside a restored library. Older stores use lyrics.json.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lyrics_revision: Option<u64>,
    /// Identifies the settings recovery record committed by this JSON restore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backup_restore_id: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct PendingRestore {
    library: LibraryFile,
    lyrics: HashMap<String, crate::lyrics::Lyrics>,
}

pub struct LibraryStore {
    file: PathBuf,
    downloads_dir: PathBuf,
    data: Mutex<LibraryFile>,
    /// Canonicalized folders approved for `local:` playback (scanned/saved library folders).
    approved_roots: Mutex<Vec<PathBuf>>,
    local_scan: Mutex<HashMap<PathBuf, LocalScanEntry>>,
    restore: Mutex<()>,
    app: OnceLock<AppHandle>,
}

impl LibraryStore {
    pub fn new(file: PathBuf, downloads_dir: PathBuf) -> LibraryStore {
        let _ = std::fs::create_dir_all(&downloads_dir);
        let data = load(&file);
        LibraryStore {
            file,
            downloads_dir,
            data: Mutex::new(data),
            approved_roots: Mutex::new(Vec::new()),
            local_scan: Mutex::new(HashMap::new()),
            restore: Mutex::new(()),
            app: OnceLock::new(),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }

    /// The persisted library file (for backup `.bak`/overwrite guards).
    pub fn file_path(&self) -> PathBuf {
        self.file.clone()
    }

    fn export_library_value(data: &LibraryFile) -> Result<serde_json::Value, String> {
        let mut value = serde_json::to_value(data)
            .map_err(|e| format!("Could not encode library: {e}"))?;
        if let Some(object) = value.as_object_mut() {
            object.remove("lyricsRevision");
            object.remove("backupRestoreId");
        }
        Ok(value)
    }

    pub fn export_backup(&self, settings: &SettingsStore, lyrics: &LyricsStore) -> Result<Vec<u8>, String> {
        // Snapshot all stores under the same library lock used by restore.
        let data = util::lock(&self.data);
        let library = Self::export_library_value(&data)?;
        let settings = serde_json::to_value(settings.snapshot()).map_err(|e| format!("Could not encode settings: {e}"))?;
        let lyrics = Some(lyrics.snapshot());
        drop(data);
        let bundle = crate::system::build_bundle(BackupBundle { library, settings, lyrics }, util::now_ms())?;
        let bytes = serde_json::to_vec(&bundle).map_err(|e| format!("Could not encode backup: {e}"))?;
        if bytes.len() as u64 > crate::system::MAX_BACKUP_BYTES {
            return Err("The backup is too large (max 64 MiB)".into());
        }
        Ok(bytes)
    }

    pub fn export_kotlin_backup(&self, path: &Path, lyrics: &LyricsStore) -> Result<(), String> {
        let snapshot = {
            let data = util::lock(&self.data);
            let known: HashSet<_> = data.songs.iter().map(|s| s.track.id.as_str()).collect();
            let mut members: HashMap<i64, Vec<&PlaylistSongRow>> = HashMap::new();
            for row in &data.playlist_songs {
                if known.contains(row.song_id.as_str()) {
                    members.entry(row.playlist_id).or_default().push(row);
                }
            }
            let playlists = data.playlists.iter().map(|p| {
                let mut rows = members.remove(&p.id).unwrap_or_default();
                rows.sort_by_key(|row| row.position);
                (p.id, p.name.clone(), rows.into_iter().map(|row| row.song_id.clone()).collect())
            }).collect();
            let history = data.history.iter().filter(|row| known.contains(row.song_id.as_str()))
                .map(|row| (row.song_id.clone(), row.at_ms, row.played_ms)).collect();
            let mut songs = data.songs.clone();
            songs.sort_by_key(|s| s.added_at_ms);
            crate::legacy::Legacy { songs, playlists, history, lyrics: lyrics.snapshot(), saved: data.saved.clone() }
        };
        crate::legacy::write_backup(path, &snapshot)
    }

    pub fn restore_backup(&self, bundle: BackupBundle, settings: &SettingsStore, lyrics: &LyricsStore) -> Result<SettingsData, String> {
        use aes_gcm::aead::{rand_core::RngCore, OsRng};
        let _restore = util::lock(&self.restore);
        if self.has_pending_restore() {
            return Err("Cancel the staged SQLite restore before restoring a JSON backup".into());
        }
        let BackupBundle { library, settings: patch, lyrics: snapshot } = bundle;
        let mut data: LibraryFile = serde_json::from_value(library)
            .map_err(|e| format!("Damaged backup library: {e}"))?;
        data.version = 1;
        sanitize_loaded(&mut data);
        let mut g = util::lock(&self.data);
        let id = OsRng.next_u64();
        data.lyrics_revision = snapshot.as_ref().map(|_| id).or(g.lyrics_revision);
        data.backup_restore_id = Some(id);
        let bytes = serde_json::to_string(&data)
            .map_err(|e| format!("Could not encode library: {e}"))?;
        let commit = || settings.restore_with_library(&patch, id, || {
            match std::fs::read(&self.file) {
                Ok(previous) => atomic_write(&self.file.with_extension("json.bak"), &previous)
                    .map_err(|e| format!("Could not keep a backup of the current library: {e}"))?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Could not read the current library: {e}")),
            }
            atomic_write(&self.file, bytes.as_bytes())
                .map_err(|e| format!("Could not save the restored library: {e}"))
        });
        let snap = match snapshot {
            Some(entries) => lyrics.restore_with_library(restored_lyrics_path(&self.file, id), entries, commit),
            None => commit(),
        }?;
        *g = data;
        drop(g);
        self.changed("restore");
        Ok(snap)
    }

    pub fn recover_backup(file: &Path, settings: &Path) -> Result<(), String> {
        SettingsStore::recover_restore(settings, |id| {
            let bytes = match std::fs::read(file) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(format!("Could not read the library during restore recovery: {e}")),
            };
            let library: LibraryFile = serde_json::from_slice(&bytes)
                .map_err(|e| format!("Could not read the library during restore recovery: {e}"))?;
            Ok(library.backup_restore_id == Some(id))
        })
    }

    pub fn pending_restore_path(file: &Path) -> PathBuf {
        file.with_extension("json.restore")
    }

    pub fn has_pending_restore(&self) -> bool {
        Self::pending_restore_path(&self.file).is_file()
    }

    pub fn cancel_pending_restore(&self) -> Result<(), String> {
        let _guard = util::lock(&self.restore);
        remove_pending_restore(&Self::pending_restore_path(&self.file))
    }

    pub fn stage_sqlite_restore(&self, file: &Path) -> Result<(), String> {
        use aes_gcm::aead::{rand_core::RngCore, OsRng};
        let _guard = util::lock(&self.restore);
        let now_ms = util::now_ms();
        let old = crate::legacy::read_for_restore(file, now_ms)?;
        let mut library = LibraryFile {
            version: 1,
            legacy_imported: true,
            lyrics_revision: Some(OsRng.next_u64()),
            songs: old.songs,
            saved: old.saved,
            history: old.history.into_iter().map(|(song_id, at_ms, played_ms)| {
                HistoryRow { song_id, at_ms, played_ms }
            }).collect(),
            ..LibraryFile::default()
        };
        for (id, name, tracks) in old.playlists {
            library.playlists.push(PlaylistRow { id, name, created_at_ms: now_ms });
            library.playlist_songs.extend(tracks.into_iter().enumerate().map(|(position, song_id)| {
                PlaylistSongRow { playlist_id: id, song_id, position: position as i64 }
            }));
        }
        sanitize_loaded(&mut library);
        let snapshot = PendingRestore { library, lyrics: old.lyrics };
        let bytes = serde_json::to_vec(&snapshot).map_err(|e| format!("Could not encode restore: {e}"))?;
        if bytes.len() as u64 > crate::system::MAX_BACKUP_BYTES {
            return Err("The converted library is too large (max 64 MiB)".into());
        }
        atomic_write(&Self::pending_restore_path(&self.file), &bytes)
            .map_err(|e| format!("Could not stage restore: {e}"))
    }

    /// Called by the owning process before any library or lyrics writers start.
    pub fn apply_pending_restore(file: &Path) -> Result<(), String> {
        let pending = Self::pending_restore_path(file);
        let bytes = match std::fs::read(&pending) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("Could not read staged restore: {e}")),
        };
        let mut snapshot: PendingRestore = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Could not read staged restore: {e}"))?;
        let revision = snapshot.library.lyrics_revision.filter(|_| snapshot.library.version == 1)
            .ok_or_else(|| "Staged restore metadata is missing or invalid".to_string())?;
        let previous = match std::fs::read(file) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Could not read the current library: {e}")),
        };
        let current = previous.as_ref().and_then(|bytes| serde_json::from_slice::<LibraryFile>(bytes).ok());
        if current.as_ref().and_then(|data| data.lyrics_revision) == Some(revision) {
            // The last launch committed this restore and was interrupted before cleanup.
            return remove_pending_restore(&pending);
        }

        // Device-specific download links and stream pins live outside the Room backup.
        if let Some(data) = current {
            snapshot.library.downloads = data.downloads;
            snapshot.library.fallback_pins = data.fallback_pins;
        }
        sanitize_loaded(&mut snapshot.library);
        let library_bytes = serde_json::to_vec(&snapshot.library).map_err(|e| format!("Could not encode restored library: {e}"))?;
        let lyrics = serde_json::to_vec(&snapshot.lyrics).map_err(|e| format!("Could not encode restored lyrics: {e}"))?;
        atomic_write(&restored_lyrics_path(file, revision), &lyrics)
            .map_err(|e| format!("Could not save restored lyrics: {e}"))?;
        if let Some(previous) = previous {
            atomic_write(&file.with_extension("json.bak"), &previous)
                .map_err(|e| format!("Could not keep a backup of the current library: {e}"))?;
        }
        // Publishing this one file commits both the new library and its lyrics selection.
        atomic_write(file, &library_bytes).map_err(|e| format!("Could not publish restored library: {e}"))?;
        remove_pending_restore(&pending)
    }

    pub fn lyrics_path(&self) -> PathBuf {
        util::lock(&self.data).lyrics_revision.map_or_else(
            || self.file.with_file_name("lyrics.json"),
            |revision| restored_lyrics_path(&self.file, revision),
        )
    }

    /// Approves folders (passed to `library_scan_local` or saved as `localFolders`) as roots
    /// for `local:` playback. Non-existent/non-directory entries are ignored.
    pub fn approve_local_roots(&self, folders: &[String]) {
        let mut roots = util::lock(&self.approved_roots);
        // Same 128-folder cap as the scan path: update_settings re-approves on
        // every save, so an uncapped list means a stat per entry per save.
        for folder in folders.iter().take(128) {
            if roots.len() >= 128 {
                break;
            }
            let folder = folder.trim();
            if folder.is_empty() {
                continue;
            }
            if let Ok(canon) = std::fs::canonicalize(folder) {
                if canon.is_dir() && !roots.contains(&canon) {
                    roots.push(canon);
                }
            }
        }
    }

    /// True only when `path` exists and its canonical form is under an approved root
    /// (canonicalizing first rejects `..`/symlink escapes to outside files).
    pub fn local_path_approved(&self, path: &Path) -> bool {
        let Ok(canon) = std::fs::canonicalize(path) else {
            return false;
        };
        util::lock(&self.approved_roots)
            .iter()
            .any(|root| canon.starts_with(root))
    }

    fn save_locked(&self, data: &LibraryFile) {
        match serde_json::to_string(data) {
            Ok(s) => {
                if let Err(e) = atomic_write(&self.file, s.as_bytes()) {
                    log::warn("Library", &format!("Could not save library: {e}"));
                }
            }
            Err(e) => log::warn("Library", &format!("Could not encode library: {e}")),
        }
    }

    fn changed(&self, reason: &str) {
        if let Some(app) = self.app.get() {
            let _ = app.emit("library://changed", serde_json::json!({ "reason": reason }));
        }
    }

    // ---- songs ----

    /// Inserts or refreshes a song row, preserving liked/play-time/added. Returns the row.
    pub fn upsert_song(&self, track: &Track) -> SongRow {
        let mut g = util::lock(&self.data);
        let row = upsert_locked(&mut g, track);
        self.save_locked(&g);
        drop(g);
        self.changed("song");
        row
    }

    /// Scans can discover thousands of files. Persist the batch once instead of rewriting the
    /// full library JSON for each file.
    pub fn upsert_songs(&self, tracks: &[Track]) {
        if tracks.is_empty() {
            return;
        }
        let mut g = util::lock(&self.data);
        let mut indices: HashMap<String, usize> = g.songs.iter().enumerate()
            .map(|(index, song)| (song.track.id.clone(), index)).collect();
        let mut seen = HashSet::new();
        let mut changed = false;
        for track in tracks {
            if !seen.insert(track.id.as_str()) {
                continue;
            }
            if let Some(&index) = indices.get(&track.id) {
                let row = &mut g.songs[index];
                if row.track != *track {
                    let merged = merge_track(&row.track, track);
                    if row.track != merged {
                        row.track = merged;
                        changed = true;
                    }
                }
            } else {
                indices.insert(track.id.clone(), g.songs.len());
                g.songs.push(new_song_row(track));
                changed = true;
            }
        }
        if changed {
            self.save_locked(&g);
            drop(g);
            self.changed("local-scan");
        }
    }

    pub fn scan_local(&self, folders: &[String], covers: &Path, budget: usize) -> Vec<Track> {
        let mut previous = util::lock(&self.local_scan);
        let mut fresh = HashMap::new();
        let mut tracks = Vec::new();
        let mut complete_folders = Vec::new();
        for folder in folders {
            if tracks.len() >= budget {
                log::warn("Library", &format!("Local scan truncated at {budget} tracks"));
                break;
            }
            let (found, complete) = scan_folder_budget(Path::new(folder), budget - tracks.len(), |path, metadata| {
                let modified = metadata.modified().ok();
                let cached = fresh.get(path).or_else(|| previous.get(path))
                    .filter(|entry| modified.is_some() && entry.modified == modified && entry.bytes == metadata.len()
                        && entry.track.thumbnail_url.as_deref().is_none_or(|cover| Path::new(cover).is_file()));
                let track = cached.map(|entry| entry.track.clone()).unwrap_or_else(|| read_local(path, metadata, covers));
                fresh.insert(path.to_path_buf(), LocalScanEntry { modified, bytes: metadata.len(), track: track.clone() });
                track
            });
            if complete {
                complete_folders.push(folder.clone());
            }
            tracks.extend(found);
        }
        *previous = fresh;
        let mut seen = HashSet::new();
        tracks.retain(|track| seen.insert(track.id.to_lowercase()));
        self.approve_local_roots(folders);
        self.upsert_songs(&tracks);
        self.prune_local(&complete_folders);
        tracks
    }

    /// After a scan: forgets local songs whose file is gone from a scanned folder, unless the user
    /// liked, played or listed them. An unplugged drive (missing folder) removes nothing.
    pub fn prune_local(&self, folders: &[String]) {
        let roots: Vec<PathBuf> = folders.iter().map(PathBuf::from).filter(|f| f.is_dir()).collect();
        let mut g = util::lock(&self.data);
        let used: HashSet<String> = g.playlist_songs.iter().map(|p| p.song_id.clone())
            .chain(g.history.iter().map(|h| h.song_id.clone())).collect();
        let before = g.songs.len();
        g.songs.retain(|s| {
            let path = Path::new(s.track.local_path());
            !s.track.is_local() || s.liked_at_ms.is_some() || s.total_play_time_ms > 0 || used.contains(&s.track.id)
                || path.is_file() || !roots.iter().any(|r| path.starts_with(r))
        });
        let pruned = g.songs.len() != before;
        if pruned {
            self.save_locked(&g);
        }
        drop(g);
        if pruned {
            self.changed("local-prune");
        }
    }

    pub fn track(&self, id: &str) -> Option<Track> {
        util::lock(&self.data)
            .songs
            .iter()
            .find(|s| s.track.id == id)
            .map(|s| s.track.clone())
    }

    pub fn is_liked(&self, id: &str) -> bool {
        util::lock(&self.data)
            .songs
            .iter()
            .find(|s| s.track.id == id)
            .map(|s| s.liked_at_ms.is_some())
            .unwrap_or(false)
    }

    pub fn toggle_like(&self, track: &Track, liked: bool) {
        let mut g = util::lock(&self.data);
        let row = upsert_locked(&mut g, track);
        let at = if liked { Some(util::now_ms()) } else { None };
        if let Some(s) = g.songs.iter_mut().find(|s| s.track.id == row.track.id) {
            s.liked_at_ms = at;
        }
        self.save_locked(&g);
        drop(g);
        self.changed("like");
    }

    pub fn delete_song(&self, id: &str) {
        let mut g = util::lock(&self.data);
        g.songs.retain(|s| s.track.id != id);
        g.playlist_songs.retain(|p| p.song_id != id);
        g.history.retain(|h| h.song_id != id);
        renumber_locked(&mut g);
        self.save_locked(&g);
        drop(g);
        self.changed("song-delete");
    }

    pub fn list_songs(&self, sort: &str, descending: bool, favorites_only: bool, local_only: bool) -> Vec<SongRow> {
        let g = util::lock(&self.data);
        let mut rows: Vec<SongRow> = g
            .songs
            .iter()
            .filter(|s| (!favorites_only || s.liked_at_ms.is_some()) && (!local_only || s.track.is_local()))
            .cloned()
            .collect();
        match sort {
            "title" => rows.sort_by_key(|a| a.track.title.to_lowercase()),
            "playTime" => rows.sort_by_key(|a| a.total_play_time_ms),
            _ => rows.sort_by_key(|a| a.added_at_ms),
        }
        if descending {
            rows.reverse();
        }
        rows
    }

    /// A song started playing: upsert only. History/play-time wait for `record_play`
    /// to prove the song was actually listened to (Kotlin `onTrackStarted` = insert only).
    pub fn record_start(&self, track: &Track) {
        let mut g = util::lock(&self.data);
        upsert_locked(&mut g, track);
        self.save_locked(&g);
    }

    /// Real listening time for a song: adds to its total and writes a history row,
    /// but only at/above `MIN_LISTEN_MS` (Kotlin `onPlayed` guard) — skips earn nothing.
    /// Fills an open (played_ms == 0) history row left by an older build, if present.
    pub fn record_play(&self, track: &Track, played_ms: i64) {
        if played_ms < MIN_LISTEN_MS {
            return;
        }
        let mut g = util::lock(&self.data);
        upsert_locked(&mut g, track);
        if let Some(s) = g.songs.iter_mut().find(|s| s.track.id == track.id) {
            s.total_play_time_ms = s.total_play_time_ms.saturating_add(played_ms);
        }
        match g.history.iter_mut().rev().find(|h| h.song_id == track.id && h.played_ms == 0) {
            Some(h) => {
                h.played_ms = played_ms;
                h.at_ms = util::now_ms();
            }
            None => g.history.push(HistoryRow {
                song_id: track.id.clone(),
                at_ms: util::now_ms(),
                played_ms,
            }),
        }
        trim_history(&mut g);
        self.save_locked(&g);
        drop(g);
        self.changed("history");
    }

    pub fn clear_history(&self) {
        let mut g = util::lock(&self.data);
        g.history.clear();
        self.save_locked(&g);
        drop(g);
        self.changed("history");
    }

    // ---- followed artists and saved albums ----

    /// Newest first.
    pub fn saved(&self) -> Vec<SavedCard> {
        let mut list = util::lock(&self.data).saved.clone();
        list.sort_by_key(|c| std::cmp::Reverse(c.saved_at_ms));
        list
    }

    pub fn set_saved(&self, mut card: SavedCard, saved: bool) {
        let mut g = util::lock(&self.data);
        g.saved.retain(|c| c.id != card.id);
        if saved {
            card.saved_at_ms = util::now_ms();
            g.saved.push(card);
        }
        self.save_locked(&g);
        drop(g);
        self.changed("saved");
    }

    // ---- taking in other libraries (only ever adds) ----

    pub fn needs_legacy_import(&self) -> bool {
        !util::lock(&self.data).legacy_imported
    }

    /// Adds an old Kotlin/Android library: new songs, likes, playlists, history, follows and
    /// downloads. Nothing already here is changed or removed. Returns the number of new songs.
    pub fn merge_legacy(&self, old: crate::legacy::Legacy, downloads: HashMap<String, String>, mark_done: bool) -> usize {
        let mut g = util::lock(&self.data);
        let before = g.songs.len();
        let index: HashMap<String, usize> = g.songs.iter().enumerate().map(|(i, s)| (s.track.id.clone(), i)).collect();
        for song in old.songs {
            match index.get(&song.track.id) {
                Some(&i) => {
                    let mine = &mut g.songs[i];
                    if mine.track.thumbnail_url.as_deref().is_none_or(|url| url.trim().is_empty()) {
                        mine.track.thumbnail_url = song.track.thumbnail_url;
                    }
                    mine.liked_at_ms = mine.liked_at_ms.or(song.liked_at_ms);
                    mine.total_play_time_ms = mine.total_play_time_ms.max(song.total_play_time_ms);
                }
                None => g.songs.push(song),
            }
        }
        for (_, name, ids) in old.playlists {
            let id = playlist_by_name_locked(&mut g, &name);
            append_ids_locked(&mut g, id, &ids);
        }
        let known: HashSet<(String, i64)> = g.history.iter().map(|h| (h.song_id.clone(), h.at_ms)).collect();
        g.history.extend(old.history.into_iter().filter(|(id, at, _)| !known.contains(&(id.clone(), *at)))
            .map(|(song_id, at_ms, played_ms)| HistoryRow { song_id, at_ms, played_ms }));
        g.history.sort_by_key(|h| h.at_ms);
        for card in old.saved {
            if !g.saved.iter().any(|c| c.id == card.id) {
                g.saved.push(card);
            }
        }
        for (id, name) in downloads {
            if is_plain_file_name(&name) && self.downloads_dir.join(&name).is_file() {
                g.downloads.entry(id).or_insert(name);
            }
        }
        g.legacy_imported |= mark_done;
        sanitize_loaded(&mut g);
        let added = g.songs.len().saturating_sub(before);
        self.save_locked(&g);
        drop(g);
        self.changed("restore");
        added
    }

    /// The phone's likes and playlists (Kotlin `LibraryTransfer.import`): new likes, new playlists,
    /// and the missing songs of same-named ones. Returns (likes, playlists, songs) added.
    pub fn merge_transfer(&self, doc: &crate::transfer::TransferDoc) -> (usize, usize, usize) {
        // Files on the phone mean nothing here, and `local:` ids from outside must never open PC files.
        let usable = |id: &str| !id.is_empty() && id.len() <= 4096 && !id.starts_with(crate::models::LOCAL_KEY_PREFIX);
        let mut g = util::lock(&self.data);
        let mut rows: HashMap<String, usize> = g.songs.iter().enumerate().map(|(i, s)| (s.track.id.clone(), i)).collect();
        let mut ensure = |g: &mut LibraryFile, id: &str| -> usize {
            let meta = doc.songs.get(id);
            let i = *rows.entry(id.to_string()).or_insert_with(|| {
                let mut track = Track::new(id, meta.map_or(id, |m| m.title.as_str()));
                track.artists = meta.and_then(|m| m.artists.clone());
                track.duration_text = meta.and_then(|m| m.duration.clone());
                g.songs.push(new_song_row(&track));
                g.songs.len() - 1
            });
            let track = &mut g.songs[i].track;
            if track.thumbnail_url.as_deref().is_none_or(|url| url.trim().is_empty()) {
                track.thumbnail_url = meta.and_then(|m| m.thumbnail.as_deref()).map(str::trim)
                    .filter(|url| url.starts_with("https://") || url.starts_with("http://") || url.starts_with("//"))
                    .map(str::to_owned);
            }
            i
        };
        let (mut likes, mut playlists, mut songs) = (0, 0, 0);
        for (id, at) in doc.likes.iter().filter(|(id, _)| usable(id)) {
            let i = ensure(&mut g, id);
            if g.songs[i].liked_at_ms.is_none() {
                g.songs[i].liked_at_ms = Some(*at);
                likes += 1;
            }
        }
        for p in doc.playlists.iter().filter(|p| !p.name.trim().is_empty()) {
            let known = g.playlists.iter().any(|x| x.name.trim().to_lowercase() == p.name.trim().to_lowercase());
            let id = playlist_by_name_locked(&mut g, &p.name);
            let ids: Vec<String> = p.songs.iter().filter(|s| usable(s)).cloned().collect();
            for song in &ids {
                ensure(&mut g, song);
            }
            let added = append_ids_locked(&mut g, id, &ids);
            if added > 0 || !known {
                playlists += 1;
                songs += added;
            }
        }
        self.save_locked(&g);
        drop(g);
        self.changed("transfer");
        (likes, playlists, songs)
    }

    pub fn history(&self, limit: usize) -> Vec<Track> {
        if limit == 0 {
            return Vec::new();
        }
        let g = util::lock(&self.data);
        let songs: HashMap<&str, &Track> = g.songs.iter().map(|song| (song.track.id.as_str(), &song.track)).collect();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for h in g.history.iter().rev() {
            if !seen.insert(h.song_id.as_str()) {
                continue;
            }
            if let Some(&track) = songs.get(h.song_id.as_str()) {
                out.push(track.clone());
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    /// Legacy Saavn ids still in the library (for `preserveLegacySaavnKeys`).
    pub fn legacy_saavn_song_ids(&self) -> Vec<String> {
        util::lock(&self.data)
            .songs
            .iter()
            .map(|s| s.track.id.clone())
            .filter(|id| id.starts_with("saavn:http"))
            .collect()
    }

    // ---- playlists ----

    pub fn playlists_list(&self) -> Vec<PlaylistSummary> {
        let g = util::lock(&self.data);
        g.playlists.iter().map(|p| summary_locked(&g, p)).collect()
    }

    pub fn playlists_create(&self, name: &str, tracks: &[Track]) -> PlaylistSummary {
        let mut g = util::lock(&self.data);
        // max+1 would overflow at i64::MAX (hand-edited file): wrap to an unused id.
        let mut id = g.playlists.iter().map(|p| p.id).max().unwrap_or(0).checked_add(1).unwrap_or(1);
        while g.playlists.iter().any(|p| p.id == id) {
            id = id.wrapping_add(1);
        }
        let row = PlaylistRow {
            id,
            name: {
                let n = name.trim();
                if n.is_empty() {
                    "Imported playlist".to_string()
                } else {
                    n.to_string()
                }
            },
            created_at_ms: util::now_ms(),
        };
        g.playlists.push(row.clone());
        let _added = add_tracks_locked(&mut g, id, tracks);
        self.save_locked(&g);
        let summary = summary_locked(&g, &row);
        drop(g);
        // Creating the playlist is itself a mutation, even when empty.
        self.changed("playlist");
        summary
    }

    pub fn playlists_get(&self, id: i64) -> Option<PlaylistDetail> {
        let g = util::lock(&self.data);
        let p = g.playlists.iter().find(|p| p.id == id)?;
        Some(PlaylistDetail {
            id: p.id,
            name: p.name.clone(),
            created_at_ms: p.created_at_ms,
            tracks: playlist_tracks_locked(&g, id),
        })
    }

    pub fn playlists_rename(&self, id: i64, name: &str) {
        let mut g = util::lock(&self.data);
        if let Some(p) = g.playlists.iter_mut().find(|p| p.id == id) {
            p.name = name.trim().to_string();
        }
        self.save_locked(&g);
        drop(g);
        self.changed("playlist");
    }

    pub fn playlists_delete(&self, id: i64) {
        let mut g = util::lock(&self.data);
        g.playlists.retain(|p| p.id != id);
        g.playlist_songs.retain(|p| p.playlist_id != id);
        self.save_locked(&g);
        drop(g);
        self.changed("playlist-delete");
    }

    pub fn playlists_add_tracks(&self, playlist_id: i64, tracks: &[Track]) -> i64 {
        let mut g = util::lock(&self.data);
        if !g.playlists.iter().any(|p| p.id == playlist_id) {
            return 0;
        }
        let added = add_tracks_locked(&mut g, playlist_id, tracks);
        self.save_locked(&g);
        drop(g);
        if added > 0 {
            self.changed("playlist");
        }
        added
    }

    pub fn playlists_remove_track(&self, playlist_id: i64, track_id: &str) {
        let mut g = util::lock(&self.data);
        g.playlist_songs
            .retain(|p| !(p.playlist_id == playlist_id && p.song_id == track_id));
        renumber_locked(&mut g);
        self.save_locked(&g);
        drop(g);
        self.changed("playlist");
    }

    pub fn playlists_move_track(&self, playlist_id: i64, from: i64, to: i64) {
        let mut g = util::lock(&self.data);
        let mut entries: Vec<PlaylistSongRow> = g
            .playlist_songs
            .iter()
            .filter(|p| p.playlist_id == playlist_id)
            .cloned()
            .collect();
        entries.sort_by_key(|p| p.position);
        if from < 0 || to < 0 || (from as usize) >= entries.len() || (to as usize) >= entries.len() || from == to {
            return;
        }
        let item = entries.remove(from as usize);
        entries.insert(to as usize, item);
        for (i, e) in entries.iter().enumerate() {
            if let Some(slot) = g.playlist_songs.iter_mut().find(|p| p.playlist_id == playlist_id && p.song_id == e.song_id) {
                slot.position = i as i64;
            }
        }
        self.save_locked(&g);
        drop(g);
        self.changed("playlist");
    }

    // ---- downloads index ----

    pub fn download_path(&self, id: &str) -> Option<PathBuf> {
        let g = util::lock(&self.data);
        let name = g.downloads.get(id)?;
        if !is_plain_file_name(name) {
            return None;
        }
        let path = self.downloads_dir.join(name);
        if path.is_file() {
            Some(path)
        } else {
            None
        }
    }

    pub fn is_downloaded(&self, id: &str) -> bool {
        self.download_path(id).is_some()
    }

    pub fn done_ids(&self) -> Vec<String> {
        let g = util::lock(&self.data);
        g.downloads
            .keys()
            .filter(|id| {
                g.downloads
                    .get(*id)
                    .map(|name| is_plain_file_name(name) && self.downloads_dir.join(name).is_file())
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    pub fn set_download(&self, id: &str, filename: &str) -> Result<(), String> {
        if !is_plain_file_name(filename) {
            return Err("Invalid download file name".to_string());
        }
        let mut g = util::lock(&self.data);
        g.downloads.insert(id.to_string(), filename.to_string());
        self.save_locked(&g);
        drop(g);
        self.changed("download");
        Ok(())
    }

    pub fn remove_download(&self, id: &str) {
        let mut g = util::lock(&self.data);
        g.downloads.remove(id);
        self.save_locked(&g);
        drop(g);
        self.changed("download");
    }

    /// Removes every download index entry; returns the plain file names safe to remove from disk
    /// (a poisoned index entry like `../x` is dropped from the index but never joined/removed).
    pub fn clear_downloads(&self) -> Vec<String> {
        let mut g = util::lock(&self.data);
        let names: Vec<String> = g
            .downloads
            .values()
            .filter(|name| is_plain_file_name(name))
            .cloned()
            .collect();
        g.downloads.clear();
        self.save_locked(&g);
        drop(g);
        self.changed("download");
        names
    }

    // ---- Saavn fallback pins (persisted; forced/stand-in sets live in the resolver) ----

    pub fn pin_get(&self, id: &str) -> Option<String> {
        let mut g = util::lock(&self.data);
        let pin = g.fallback_pins.get(id)?;
        if util::now_ms().saturating_sub(pin.at_ms) > PIN_TTL_MS {
            g.fallback_pins.remove(id);
            self.save_locked(&g);
            return None;
        }
        Some(pin.url.clone())
    }

    pub fn pin_drop(&self, id: &str) {
        let mut g = util::lock(&self.data);
        if g.fallback_pins.remove(id).is_some() {
            self.save_locked(&g);
        }
    }

    pub fn pin_set(&self, id: &str, url: &str) {
        if url.is_empty() {
            self.pin_drop(id);
            return;
        }
        let mut g = util::lock(&self.data);
        // ponytail: wholesale reset at the limit (Kotlin does the same); a dropped song re-resolves.
        if g.fallback_pins.len() >= PIN_LIMIT && !g.fallback_pins.contains_key(id) {
            g.fallback_pins.clear();
        }
        g.fallback_pins.insert(
            id.to_string(),
            PinRow {
                url: url.to_string(),
                at_ms: util::now_ms(),
            },
        );
        self.save_locked(&g);
    }
}

/// Id of the playlist called `name` (any case), created when missing.
fn playlist_by_name_locked(g: &mut LibraryFile, name: &str) -> i64 {
    let name = name.trim();
    if let Some(p) = g.playlists.iter().find(|p| p.name.trim().to_lowercase() == name.to_lowercase()) {
        return p.id;
    }
    let id = g.playlists.iter().map(|p| p.id).max().unwrap_or(0).saturating_add(1);
    g.playlists.push(PlaylistRow { id, name: name.to_string(), created_at_ms: util::now_ms() });
    id
}

/// Appends known songs by id, skipping ones already in the playlist; returns how many were added.
fn append_ids_locked(g: &mut LibraryFile, playlist_id: i64, ids: &[String]) -> usize {
    let mine = || g.playlist_songs.iter().filter(|p| p.playlist_id == playlist_id);
    let mut have: HashSet<String> = mine().map(|p| p.song_id.clone()).collect();
    let mut position = mine().map(|p| p.position).max().map_or(0, |m| m.saturating_add(1));
    let before = g.playlist_songs.len();
    for id in ids {
        if have.insert(id.clone()) {
            g.playlist_songs.push(PlaylistSongRow { playlist_id, song_id: id.clone(), position });
            position = position.saturating_add(1);
        }
    }
    g.playlist_songs.len() - before
}

/// Upserts + appends `tracks` (deduped, in order) to a playlist already in `g`. Caller saves.
fn add_tracks_locked(g: &mut LibraryFile, playlist_id: i64, tracks: &[Track]) -> i64 {
    let mut added = 0i64;
    let mut seen: Vec<String> = Vec::new();
    for track in tracks {
        if seen.contains(&track.id) {
            continue;
        }
        seen.push(track.id.clone());
        upsert_locked(g, track);
        let already = g
            .playlist_songs
            .iter()
            .any(|p| p.playlist_id == playlist_id && p.song_id == track.id);
        if already {
            continue;
        }
        let position = g
            .playlist_songs
            .iter()
            .filter(|p| p.playlist_id == playlist_id)
            .map(|p| p.position)
            .max()
            .map(|m| m.saturating_add(1))
            .unwrap_or(0);
        g.playlist_songs.push(PlaylistSongRow {
            playlist_id,
            song_id: track.id.clone(),
            position,
        });
        added += 1;
    }
    added
}

fn upsert_locked(g: &mut LibraryFile, track: &Track) -> SongRow {
    if let Some(s) = g.songs.iter_mut().find(|s| s.track.id == track.id) {
        s.track = merge_track(&s.track, track);
        return s.clone();
    }
    let row = new_song_row(track);
    g.songs.push(row.clone());
    row
}

fn new_song_row(track: &Track) -> SongRow {
    SongRow {
        track: track.clone(),
        liked_at_ms: None,
        total_play_time_ms: 0,
        added_at_ms: util::now_ms(),
    }
}

fn merge_track(old: &Track, track: &Track) -> Track {
    // A queue entry or link may carry fewer fields than the library record.
    let mut merged = track.clone();
    merged.artists = merged.artists.or_else(|| old.artists.clone());
    merged.album = merged.album.or_else(|| old.album.clone());
    merged.album_id = merged.album_id.or_else(|| old.album_id.clone());
    merged.duration_text = merged.duration_text.or_else(|| old.duration_text.clone());
    merged.duration_ms = merged.duration_ms.or(old.duration_ms);
    merged.thumbnail_url = merged.thumbnail_url.filter(|url| !url.trim().is_empty()).or_else(|| old.thumbnail_url.clone());
    if merged.artist_ids.is_empty() {
        merged.artist_ids.clone_from(&old.artist_ids);
        merged.artist_names.clone_from(&old.artist_names);
    }
    merged
}

fn trim_history(g: &mut LibraryFile) {
    if g.history.len() > HISTORY_CAP {
        let excess = g.history.len() - HISTORY_CAP;
        g.history.drain(0..excess);
    }
}

fn renumber_locked(g: &mut LibraryFile) {
    let ids: HashSet<i64> = g.playlists.iter().map(|p| p.id).collect();
    let mut entries: Vec<_> = g.playlist_songs.iter_mut().filter(|p| ids.contains(&p.playlist_id)).collect();
    entries.sort_unstable_by(|a, b| (a.playlist_id, a.position, &a.song_id).cmp(&(b.playlist_id, b.position, &b.song_id)));
    let mut playlist = None;
    let mut position = 0;
    for entry in entries {
        if playlist != Some(entry.playlist_id) {
            playlist = Some(entry.playlist_id);
            position = 0;
        }
        entry.position = position;
        position += 1;
    }
}

fn playlist_tracks_locked(g: &LibraryFile, playlist_id: i64) -> Vec<Track> {
    let mut entries: Vec<&PlaylistSongRow> = g
        .playlist_songs
        .iter()
        .filter(|p| p.playlist_id == playlist_id)
        .collect();
    entries.sort_by_key(|p| p.position);
    entries
        .iter()
        .filter_map(|e| g.songs.iter().find(|s| s.track.id == e.song_id).map(|s| s.track.clone()))
        .collect()
}

fn summary_locked(g: &LibraryFile, p: &PlaylistRow) -> PlaylistSummary {
    let tracks = playlist_tracks_locked(g, p.id);
    PlaylistSummary {
        id: p.id,
        name: p.name.clone(),
        song_count: tracks.len() as i64,
        created_at_ms: p.created_at_ms,
        thumbnail_url: tracks.first().and_then(|t| t.thumbnail_url.clone()),
    }
}

fn load(file: &Path) -> LibraryFile {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            // Invalid UTF-8 means the file exists but is corrupt: preserve it
            // exactly like a JSON syntax error instead of silently discarding
            // it on the next save. A missing file is just a fresh start.
            if e.kind() == std::io::ErrorKind::InvalidData {
                log::warn("Library", &format!("Unreadable library (not UTF-8), starting empty: {e}"));
                crate::paths::preserve_corrupt(file);
            }
            return LibraryFile::default();
        }
    };
    match serde_json::from_str::<LibraryFile>(&text) {
        Ok(mut data) => {
            data.version = 1;
            sanitize_loaded(&mut data);
            data
        }
        Err(e) => {
            log::warn("Library", &format!("Unreadable library, starting empty: {e}"));
            crate::paths::preserve_corrupt(file);
            LibraryFile::default()
        }
    }
}

/// Drops duplicate song rows (same id, first wins), duplicate playlist memberships
/// (same playlist+song, first wins) and memberships pointing at deleted playlists,
/// then renumbers positions. The API can never mint these, but a hand-edited or
/// crash-torn file could; normalising on load stops duplicates living forever.
fn sanitize_loaded(data: &mut LibraryFile) {
    let mut seen_songs: HashSet<String> = HashSet::new();
    data.songs
        .retain(|s| !s.track.id.is_empty() && s.track.id.chars().count() <= 4096 && seen_songs.insert(s.track.id.clone()));
    let mut seen_playlists: HashSet<i64> = HashSet::new();
    data.playlists.retain(|p| seen_playlists.insert(p.id));
    // Import trust boundary: download names must be plain file names (never
    // joined outside the downloads dir) and fallback pins must be https URLs.
    data.downloads.retain(|_, name| is_plain_file_name(name));
    data.fallback_pins.retain(|_, pin| {
        pin.url.starts_with("https://")
            && pin.url.len() <= 2048
            && !pin.url.chars().any(|c| c.is_control() || c == ' ')
    });
    trim_history(data);
    let playlist_ids: HashSet<i64> = data.playlists.iter().map(|p| p.id).collect();
    let mut seen_pairs: HashSet<(i64, String)> = HashSet::new();
    data.playlist_songs.retain(|p| {
        playlist_ids.contains(&p.playlist_id)
            && seen_pairs.insert((p.playlist_id, p.song_id.clone()))
    });
    renumber_locked(data);
}

/// True only for a single plain file name (`abc.mp3`): no separators, `..`/`.`, drive/ADS
/// colon, or absolute prefix. Stored download names are joined/removed under the downloads
/// dir, so anything else (e.g. a poisoned `library.json`) must never reach those paths.
pub fn is_plain_file_name(name: &str) -> bool {
    if name.is_empty() || name.contains(':') {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(c)) if c == name) && components.next().is_none()
}

pub fn is_image_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "avif"))
}

fn is_symlink_or_reparse_point(metadata: &std::fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Recursive audio-file scan for local folders (bounded: 10 000 files, depth 12).
/// Symlink/reparse-point entries are skipped (never followed outside the asked folder).
/// Tags come from the files themselves; embedded covers are saved once to `covers`.
/// Scans one folder with a shared remaining-file `budget` (so a multi-folder
/// scan stops at the global cap instead of parsing every folder's tags first),
/// and reports whether the folder was fully read: any unreadable directory,
/// over-deep subtree or budget exhaustion makes it incomplete, and incomplete
/// folders must not feed `prune_local` (Kotlin `completeRoots`).
struct LocalScanEntry {
    modified: Option<std::time::SystemTime>,
    bytes: u64,
    track: Track,
}

fn scan_folder_budget(
    root: &Path,
    budget: usize,
    mut track_for: impl FnMut(&Path, &std::fs::Metadata) -> Track,
) -> (Vec<Track>, bool) {
    const MAX_DEPTH: usize = 12;
    let mut complete = true;
    let mut out: Vec<Track> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            complete = false;
            continue;
        }
        if out.len() >= budget {
            complete = false;
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            match entry {
                Ok(e) => paths.push(e.path()),
                Err(_) => complete = false,
            }
        }
        paths.sort();
        for path in paths {
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            if is_symlink_or_reparse_point(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                stack.push((path, depth + 1));
            } else if is_audio_path(&path) {
                out.push(track_for(&path, &metadata));
                if out.len() >= budget {
                    complete = false;
                    break;
                }
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    (out, complete)
}

/// One local file as a song. Unreadable tags leave the file name as the title.
fn read_local(path: &Path, _metadata: &std::fs::Metadata, covers: &Path) -> Track {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::picture::{MimeType, PictureType};
    use lofty::tag::Accessor;
    use sha2::{Digest, Sha256};
    let name = path.file_stem().map_or_else(|| path.display().to_string(), |s| s.to_string_lossy().into_owned());
    let mut t = Track::new(format!("local:{}", path.display()), name);
    let Ok(file) = lofty::read_from_path(path) else { return t };
    let ms = i64::try_from(file.properties().duration().as_millis()).unwrap_or(0);
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else { return t.with_duration_ms(ms) };
    let clean = |v: Option<std::borrow::Cow<str>>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(title) = clean(tag.title()) {
        t.title = title;
    }
    t.artists = clean(tag.artist());
    t.album = clean(tag.album());
    let mut pictures = file.tags().iter().flat_map(|tag| tag.pictures());
    let picture = pictures.clone().find(|picture| picture.pic_type() == PictureType::CoverFront)
        .or_else(|| tag.pictures().first()).or_else(|| pictures.next());
    if let Some(picture) = picture {
        let ext = match picture.mime_type() {
            Some(MimeType::Png) => "png",
            Some(MimeType::Bmp) => "bmp",
            Some(MimeType::Gif) => "gif",
            Some(MimeType::Unknown(mime)) if mime == "image/webp" => "webp",
            _ => "jpg",
        };
        let cover = covers.join(format!("{:x}.{ext}", Sha256::digest(picture.data())));
        if cover.is_file() || atomic_write(&cover, picture.data()).is_ok() {
            t.thumbnail_url = Some(cover.display().to_string());
        }
    }
    t.with_duration_ms(ms)
}

pub fn is_audio_path(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(
            ext.to_ascii_lowercase().as_str(),
            "mp3" | "flac" | "m4a" | "ogg" | "opus" | "wav" | "aac" | "wma" | "aif" | "aiff" | "ape" | "webm" | "mp4"
        ),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_lyrics(library: &LibraryStore) -> LyricsStore {
        let http = reqwest::Client::new();
        LyricsStore::new(library.lyrics_path(), http.clone(), std::sync::Arc::new(crate::innertube::Innertube::new(http)))
    }

    #[test]
    fn sqlite_restore_stages_a_wal_snapshot_and_commits_library_and_lyrics_once() {
        let dir = std::env::temp_dir().join(format!("k4-staged-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("library.json");
        let downloads = dir.join("downloads");
        let store = LibraryStore::new(file.clone(), downloads.clone());
        store.upsert_song(&Track::new("pc-only", "Current library"));
        std::fs::write(store.lyrics_path(), b"{}").unwrap();

        let backup = dir.join("phone.db");
        crate::legacy::tests::sample(&backup, 30);
        let db = rusqlite::Connection::open(&backup).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
            UPDATE Song SET title='Committed in WAL' WHERE id='aaaaaaaaaaa';
            INSERT INTO Playlist VALUES(6,'Mix');
            INSERT INTO SongPlaylistMap VALUES('aaaaaaaaaaa',6,0);").unwrap();
        store.stage_sqlite_restore(&backup).unwrap();
        assert!(store.has_pending_restore());
        assert!(store.track("pc-only").is_some());
        store.cancel_pending_restore().unwrap();
        LibraryStore::apply_pending_restore(&file).unwrap();
        assert!(!store.has_pending_restore());
        assert!(store.track("pc-only").is_some());

        store.stage_sqlite_restore(&backup).unwrap();
        db.execute_batch("UPDATE Song SET title='Changed after staging' WHERE id='aaaaaaaaaaa';").unwrap();
        db.pragma_update(None, "user_version", 31).unwrap();
        assert!(store.stage_sqlite_restore(&backup).unwrap_err().contains("schema 31"));

        store.set_download("aaaaaaaaaaa", "cached.m4a").unwrap();
        let previous = std::fs::read(&file).unwrap();
        let rollback = file.with_extension("json.bak");
        let pending = LibraryStore::pending_restore_path(&file);
        let staged = std::fs::read(&pending).unwrap();
        std::fs::create_dir(&rollback).unwrap();
        assert!(LibraryStore::apply_pending_restore(&file).unwrap_err().contains("backup of the current library"));
        assert_eq!(std::fs::read(&file).unwrap(), previous);
        assert_eq!(std::fs::read(&pending).unwrap(), staged);
        std::fs::remove_dir(&rollback).unwrap();

        LibraryStore::apply_pending_restore(&file).unwrap();
        let restored = LibraryStore::new(file.clone(), downloads);
        assert!(!restored.has_pending_restore());
        assert!(!restored.needs_legacy_import());
        assert!(restored.track("pc-only").is_none());
        assert_eq!(restored.track("aaaaaaaaaaa").unwrap().title, "Committed in WAL");
        assert_eq!(restored.playlists_get(4).unwrap().tracks[0].title, "Two");
        assert_eq!(restored.playlists_get(6).unwrap().name, "Mix");
        assert_eq!(restored.history(1)[0].id, "aaaaaaaaaaa");
        let exported = LibraryStore::export_library_value(&util::lock(&restored.data)).unwrap();
        assert_eq!(exported["downloads"]["aaaaaaaaaaa"], "cached.m4a");
        assert!(exported.get("lyricsRevision").is_none());
        assert_eq!(std::fs::read(&rollback).unwrap(), previous);
        let lyrics: serde_json::Value = serde_json::from_slice(&std::fs::read(restored.lyrics_path()).unwrap()).unwrap();
        assert_eq!(lyrics["aaaaaaaaaaa"]["plain"], "la");

        // Simulate a crash after publishing the library, before removing the staged file.
        std::fs::write(&pending, staged).unwrap();
        std::fs::write(restored.lyrics_path(), b"{}").unwrap();
        LibraryStore::apply_pending_restore(&file).unwrap();
        assert_eq!(std::fs::read(restored.lyrics_path()).unwrap(), b"{}");
        assert_eq!(std::fs::read(&rollback).unwrap(), previous);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlist_order_and_dedup() {
        // Pure position logic via a temp store file.
        let dir = std::env::temp_dir().join(format!("k4-lib-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        let a = Track::new("vid_a", "A");
        let b = Track::new("vid_b", "B");
        let c = Track::new("vid_c", "C");
        let pl = store.playlists_create("Mix", &[a.clone(), b.clone(), a.clone(), c.clone()]);
        assert_eq!(pl.song_count, 3);
        let detail = store.playlists_get(pl.id).expect("playlist");
        let ids: Vec<String> = detail.tracks.iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids, vec!["vid_a", "vid_b", "vid_c"]);
        store.playlists_move_track(pl.id, 2, 0);
        let detail = store.playlists_get(pl.id).expect("playlist");
        let ids: Vec<String> = detail.tracks.iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids, vec!["vid_c", "vid_a", "vid_b"]);
        store.playlists_remove_track(pl.id, "vid_a");
        let detail = store.playlists_get(pl.id).expect("playlist");
        assert_eq!(detail.tracks.len(), 2);
        // like + play counters survive re-upsert
        store.toggle_like(&b, true);
        assert!(store.is_liked("vid_b"));
        store.record_play(&b, 15_000);
        let rows = store.list_songs("playTime", false, false, false);
        let brow = rows.iter().find(|r| r.track.id == "vid_b").expect("b row");
        assert_eq!(brow.total_play_time_ms, 15_000);
        assert!(brow.liked_at_ms.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_songs_sorts_by_title_playtime_and_default() {
        let dir = std::env::temp_dir().join(format!("k4-lib-sort-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        store.upsert_song(&Track::new("vid_b", "banana"));
        store.upsert_song(&Track::new("vid_a", "Apple"));
        store.upsert_song(&Track::new("vid_c", "cherry"));
        store.record_play(&Track::new("vid_b", "banana"), 30_000);
        store.record_play(&Track::new("vid_a", "Apple"), 10_000);
        store.record_play(&Track::new("vid_c", "cherry"), 20_000);
        let ids = |rows: Vec<SongRow>| rows.iter().map(|r| r.track.id.clone()).collect::<Vec<_>>();
        // Case-insensitive title order.
        assert_eq!(ids(store.list_songs("title", false, false, false)), vec!["vid_a", "vid_b", "vid_c"]);
        assert_eq!(ids(store.list_songs("title", true, false, false)), vec!["vid_c", "vid_b", "vid_a"]);
        assert_eq!(ids(store.list_songs("playTime", false, false, false)), vec!["vid_a", "vid_c", "vid_b"]);
        assert_eq!(ids(store.list_songs("playTime", true, false, false)), vec!["vid_b", "vid_c", "vid_a"]);
        // Unknown sort keys fall back to added_at_ms (insertion order here).
        assert_eq!(ids(store.list_songs("dateAdded", false, false, false)), vec!["vid_b", "vid_a", "vid_c"]);
        // favoritesOnly filter still applies after sorting.
        store.toggle_like(&Track::new("vid_c", "cherry"), true);
        assert_eq!(ids(store.list_songs("title", false, true, false)), vec!["vid_c"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_listen_writes_no_history_or_play_time_but_start_upserts() {
        let dir = std::env::temp_dir().join(format!("k4-lib-minlisten-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        let track = Track::new("vid_skip", "Skip");
        store.record_start(&track);
        // Start still upserts the song…
        assert!(store.track("vid_skip").is_some());
        // …but a 9.999 s skip earns no history row and no play-time.
        store.record_play(&track, MIN_LISTEN_MS - 1);
        assert!(store.history(10).is_empty());
        let row = store.list_songs("playTime", false, false, false).into_iter().next().expect("row");
        assert_eq!(row.total_play_time_ms, 0);
        // At exactly 10 s it counts.
        store.record_play(&track, MIN_LISTEN_MS);
        assert_eq!(store.history(10).len(), 1);
        let row = store.list_songs("playTime", false, false, false).into_iter().next().expect("row");
        assert_eq!(row.total_play_time_ms, MIN_LISTEN_MS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_download_names_only() {
        assert!(is_plain_file_name("abc123.mp3"));
        for bad in ["", ".", "..", "../evil.mp3", "a/b.mp3", "a\\b.mp3", "C:\\evil.mp3", "a:b.mp3", "/abs.mp3"] {
            assert!(!is_plain_file_name(bad), "must reject {bad:?}");
        }
        // A poisoned stored name is never joined (path lookup) nor handed back for removal.
        let dir = std::env::temp_dir().join(format!("k4-lib-plain-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        assert!(store.set_download("vid", "../evil.mp3").is_err());
        util::lock(&store.data)
            .downloads
            .insert("vid".to_string(), "../evil.mp3".to_string());
        assert!(store.download_path("vid").is_none());
        assert!(store.done_ids().is_empty());
        assert!(store.clear_downloads().is_empty(), "poisoned name must not be returned for removal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_approval_requires_canonical_path_under_an_approved_root() {
        let dir = std::env::temp_dir().join(format!("k4-lib-approve-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("music");
        std::fs::create_dir_all(&root).unwrap();
        let inside = root.join("song.mp3");
        let outside = dir.join("outside.mp3");
        std::fs::write(&inside, b"x").unwrap();
        std::fs::write(&outside, b"x").unwrap();
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        assert!(!store.local_path_approved(&inside), "nothing approved yet");
        store.approve_local_roots(&[root.to_string_lossy().into_owned()]);
        assert!(store.local_path_approved(&inside));
        assert!(!store.local_path_approved(&outside));
        // `..` traversal out of the root is still outside after canonicalization.
        assert!(!store.local_path_approved(&root.join("..").join("outside.mp3")));
        assert!(!store.local_path_approved(&root.join("missing.mp3")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_library_is_preserved_as_bad_and_starts_empty() {
        // Both failure shapes: invalid UTF-8 bytes and syntactically bad JSON.
        for (tag, bytes) in [("utf8", &[0xff, 0xfe, 0x00][..]), ("json", b"{broken")] {
            let dir = std::env::temp_dir().join(format!("k4-lib-corrupt-{tag}-test-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("library.json");
            std::fs::write(&file, bytes).unwrap();
            let store = LibraryStore::new(file.clone(), dir.join("downloads"));
            assert!(store.list_songs("dateAdded", false, false, false).is_empty(), "{tag}: starts empty");
            assert!(!file.exists(), "{tag}: corrupt original moved aside, not left to be overwritten");
            assert_eq!(std::fs::read(dir.join("library.json.bad")).unwrap(), bytes, "{tag}: bytes preserved");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn load_dedupes_songs_memberships_and_drops_orphans() {
        let dir = std::env::temp_dir().join(format!("k4-lib-dedupe-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let json = r#"{
          "version":1,
          "songs":[
            {"id":"vid_a","title":"A","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":1},
            {"id":"vid_a","title":"A duplicate","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":2},
            {"id":"vid_b","title":"B","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":3}
          ],
          "playlists":[{"id":7,"name":"Mix","createdAtMs":1}],
          "playlistSongs":[
            {"playlistId":7,"songId":"vid_a","position":0},
            {"playlistId":7,"songId":"vid_a","position":5},
            {"playlistId":7,"songId":"vid_b","position":9},
            {"playlistId":99,"songId":"vid_b","position":0}
          ],
          "history":[],"downloads":{},"fallbackPins":{}
        }"#;
        std::fs::write(dir.join("library.json"), json).unwrap();
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        assert_eq!(store.list_songs("dateAdded", false, false, false).len(), 2, "duplicate song dropped");
        let detail = store.playlists_get(7).expect("playlist");
        let titles: Vec<&str> = detail.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B"], "duplicate/orphan memberships dropped, order kept");
        assert!(store.history(0).is_empty(), "limit 0 means no history");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlist_id_does_not_overflow_at_i64_max() {
        let dir = std::env::temp_dir().join(format!("k4-lib-plid-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        let first = store.playlists_create("First", &[]);
        util::lock(&store.data)
            .playlists
            .iter_mut()
            .find(|p| p.id == first.id)
            .expect("row")
            .id = i64::MAX;
        let second = store.playlists_create("Second", &[]);
        assert_ne!(second.id, i64::MAX);
        assert!(store.playlists_get(i64::MAX).is_some());
        assert!(store.playlists_get(second.id).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_replaces_dedupes_sanitises_and_keeps_bak() {
        let dir = std::env::temp_dir().join(format!("k4-lib-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        let settings = SettingsStore::new(dir.join("settings.json"));
        let lyrics = open_lyrics(&store);
        let previous_lyrics = crate::lyrics::Lyrics { plain: "User edit".into(), synced: "[00:10]User edit".into() };
        lyrics.put("old_one", previous_lyrics.clone());
        let patch = serde_json::json!({"volume":35});
        store.upsert_song(&Track::new("old_one", "Old"));
        let before = std::fs::read(dir.join("library.json")).unwrap();
        // Hand-poisoned bundle library: duplicate song/playlist ids, a
        // traversal download name and a non-https pin must not survive.
        let incoming = serde_json::json!({
          "version": 1,
          "songs": [
            {"id":"vid_a","title":"A","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":1},
            {"id":"vid_a","title":"A dup","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":2},
            {"id":"","title":"no id","likedAtMs":null,"totalPlayTimeMs":0,"addedAtMs":3}
          ],
          "playlists": [{"id":7,"name":"Mix","createdAtMs":1},{"id":7,"name":"Dup","createdAtMs":2}],
          "playlistSongs": [
            {"playlistId":7,"songId":"vid_a","position":0},
            {"playlistId":7,"songId":"vid_a","position":1}
          ],
          "history": [{"songId":"vid_a","atMs":5,"playedMs":1000}],
          "downloads": {"vid_a": "../evil.mp3"},
          "fallbackPins": {"vid_a": {"url":"http://insecure.test/x","atMs":1}}
        });
        store.restore_backup(BackupBundle { library: incoming, settings: patch.clone(), lyrics: None }, &settings, &lyrics).expect("import");
        assert_eq!(lyrics.snapshot()["old_one"], previous_lyrics);
        assert_eq!(settings.snapshot().volume, 35);
        let rows = store.list_songs("dateAdded", false, false, false);
        assert_eq!(rows.len(), 1, "duplicate + empty-id songs dropped");
        assert_eq!(rows[0].track.title, "A", "first duplicate wins");
        assert_eq!(store.playlists_list().len(), 1, "duplicate playlist id dropped");
        assert_eq!(store.playlists_get(7).expect("pl").tracks.len(), 1);
        assert_eq!(std::fs::read(dir.join("library.json.bak")).unwrap(), before, "previous library kept as .bak");
        assert!(store.pin_get("vid_a").is_none(), "non-https pin dropped");
        assert!(!store.is_downloaded("vid_a"), "traversal download name dropped");
        // Export after import carries the sanitised shape.
        let BackupBundle { library: exported, settings: exported_settings, lyrics: exported_lyrics } =
            crate::system::parse_bundle(&store.export_backup(&settings, &lyrics).unwrap()).unwrap();
        assert_eq!(exported_lyrics.unwrap()["old_one"], previous_lyrics);
        assert_eq!(exported_settings["volume"], 35);
        assert!(exported.get("backupRestoreId").is_none());
        assert_eq!(exported["songs"].as_array().map(Vec::len), Some(1));
        assert!(exported["downloads"].as_object().map(|d| d.is_empty()).unwrap_or(false));
        // A damaged library value is an error, never a panic or partial wipe.
        let damaged = BackupBundle { library: serde_json::json!({"songs": "nope"}), settings: patch.clone(), lyrics: None };
        assert!(store.restore_backup(damaged, &settings, &lyrics).is_err());
        assert_eq!(store.list_songs("dateAdded", false, false, false).len(), 1, "current library untouched");

        let base_lyrics = std::fs::read(store.lyrics_path()).unwrap();
        let replacement = BackupBundle { library: exported, settings: patch, lyrics: Some(HashMap::new()) };
        store.restore_backup(replacement, &settings, &lyrics).unwrap();
        assert!(lyrics.snapshot().is_empty());
        assert_eq!(std::fs::read(dir.join("lyrics.json")).unwrap(), base_lyrics);
        let loaded = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        assert!(open_lyrics(&loaded).snapshot().is_empty());
        assert_ne!(loaded.lyrics_path(), dir.join("lyrics.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_failure_keeps_both_live_stores_and_their_original_bytes() {
        let dir = std::env::temp_dir().join(format!("k4-json-restore-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("library.json");
        let settings_file = dir.join("settings.json");
        let library = LibraryStore::new(file.clone(), dir.join("downloads"));
        let settings = SettingsStore::new(settings_file.clone());
        let lyrics = open_lyrics(&library);
        let lyric = crate::lyrics::Lyrics { plain: "Keep this lyric".into(), ..Default::default() };
        lyrics.put("before", lyric.clone());
        library.upsert_song(&Track::new("before", "Keep this"));
        settings.try_update_patch(&serde_json::json!({"volume":40})).unwrap();
        let before_library = std::fs::read(&file).unwrap();
        let before_settings = std::fs::read(&settings_file).unwrap();
        let replacement = || BackupBundle {
            library: serde_json::json!({"songs":[]}),
            settings: serde_json::json!({"volume":15}),
            lyrics: Some(HashMap::new()),
        };
        let held = dir.join("held-settings.json");
        std::fs::rename(&settings_file, &held).unwrap();
        std::fs::create_dir(&settings_file).unwrap();
        assert!(library.restore_backup(replacement(), &settings, &lyrics).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before_library);
        assert!(library.track("before").is_some());

        std::fs::remove_dir(&settings_file).unwrap();
        std::fs::rename(&held, &settings_file).unwrap();
        std::fs::create_dir(file.with_extension("json.bak")).unwrap();
        assert!(library.restore_backup(replacement(), &settings, &lyrics).is_err());
        assert_eq!(std::fs::read(&settings_file).unwrap(), before_settings);
        assert_eq!(std::fs::read(&file).unwrap(), before_library);
        assert_eq!(settings.snapshot().volume, 40);
        assert!(library.track("before").is_some());
        assert_eq!(lyrics.snapshot()["before"], lyric);
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("lyrics-")).count(), 0);
        assert!(!SettingsStore::restore_journal_path(&settings_file).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_scan_skips_symlinks() {
        #[cfg(windows)]
        {
            let dir = std::env::temp_dir().join(format!("k4-lib-scanlink-test-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let real_dir = dir.join("real");
            std::fs::create_dir_all(&real_dir).unwrap();
            std::fs::write(real_dir.join("real.mp3"), b"x").unwrap();
            std::fs::write(dir.join("top.mp3"), b"x").unwrap();
            let file_link = std::os::windows::fs::symlink_file(real_dir.join("real.mp3"), dir.join("linked.mp3"));
            let dir_link = std::os::windows::fs::symlink_dir(&real_dir, dir.join("linked-dir"));
            if file_link.is_ok() && dir_link.is_ok() {
                let ids: Vec<String> = scan_folder_budget(&dir, 10_000, |path, metadata| read_local(path, metadata, &dir.join("covers"))).0.iter().map(|t| t.id.clone()).collect();
                assert!(ids.iter().any(|id| id.ends_with("top.mp3")), "{ids:?}");
                assert!(ids.iter().any(|id| id.ends_with("real.mp3")), "{ids:?}");
                assert!(!ids.iter().any(|id| id.contains("linked")), "symlinks must be skipped: {ids:?}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    fn temp_store(name: &str) -> (PathBuf, LibraryStore) {
        let dir = std::env::temp_dir().join(format!("k4-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("downloads")).unwrap();
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        (dir, store)
    }

    #[test]
    fn old_library_is_added_once_and_never_overwrites() {
        let (dir, store) = temp_store("legacy-merge");
        let mine = Track::new("aaaaaaaaaaa", "One");
        store.toggle_like(&mine, true);
        let liked = store.list_songs("title", false, true, false)[0].liked_at_ms;
        store.playlists_create("mix", std::slice::from_ref(&mine));
        let db = dir.join("data.db");
        crate::legacy::tests::sample(&db, 30);
        std::fs::write(dir.join("downloads").join("b.m4a"), b"x").unwrap();
        let downloads = HashMap::from([("bbbbbbbbbbb".to_string(), "b.m4a".to_string()), ("ccccccccccc".to_string(), "../evil".to_string()), ("d".to_string(), "gone.m4a".to_string())]);
        assert!(store.needs_legacy_import());
        assert_eq!(store.merge_legacy(crate::legacy::read(&db, 10).unwrap(), downloads, true), 1);
        // A restart remembers it, and repeating the import changes nothing.
        let store = LibraryStore::new(dir.join("library.json"), dir.join("downloads"));
        assert!(!store.needs_legacy_import());
        assert_eq!(store.merge_legacy(crate::legacy::read(&db, 10).unwrap(), HashMap::new(), true), 0);
        assert_eq!(store.list_songs("title", false, true, false)[0].liked_at_ms, liked, "my like time is kept");
        assert_eq!(store.playlists_get(1).unwrap().tracks[0].thumbnail_url.as_deref(), Some("https://lh3.googleusercontent.com/album"));
        assert_eq!(store.playlists_list().len(), 1, "same-named playlists are joined");
        let ids: Vec<String> = store.playlists_get(1).unwrap().tracks.into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert_eq!(store.done_ids(), ["bbbbbbbbbbb"]);
        assert_eq!(store.history(10).len(), 1);
        assert_eq!(store.saved().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_library_only_adds_and_cannot_name_pc_files() {
        let (dir, store) = temp_store("transfer-merge");
        let mut doc = crate::transfer::TransferDoc::default();
        doc.likes.insert("aaaaaaaaaaa".into(), 7);
        doc.likes.insert("local:C:\\secret.mp3".into(), 7);
        doc.playlists.push(crate::transfer::TransferPlaylist { name: "Gym".into(), songs: vec!["aaaaaaaaaaa".into(), "bbbbbbbbbbb".into(), "aaaaaaaaaaa".into()] });
        doc.songs.insert("bbbbbbbbbbb".into(), crate::transfer::SongMeta { title: "Two".into(), duration: Some("1:00".into()), ..Default::default() });
        assert_eq!(store.merge_transfer(&doc), (1, 1, 2));
        doc.songs.get_mut("bbbbbbbbbbb").unwrap().thumbnail = Some("http://c.saavncdn.com/cover.jpg".into());
        assert_eq!(store.merge_transfer(&doc), (0, 0, 0), "sending twice adds nothing");
        let songs = store.list_songs("title", false, false, false);
        assert_eq!(songs.len(), 2);
        assert!(songs.iter().any(|s| s.track.title == "Two" && s.track.duration_ms_value() == Some(60_000)));
        assert_eq!(songs[1].track.thumbnail_url.as_deref(), Some("http://c.saavncdn.com/cover.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lean_copy_does_not_wipe_album_and_artist_links() {
        let (dir, store) = temp_store("lean-upsert");
        let mut full = Track::new("aaaaaaaaaaa", "One");
        full.album_id = Some("MPREb_x".into());
        full.artist_ids = vec!["UCa".into()];
        full.artist_names = vec!["A".into()];
        store.upsert_song(&full);
        let row = store.upsert_song(&Track::new("aaaaaaaaaaa", "One (new title)"));
        assert_eq!(row.track.title, "One (new title)");
        assert_eq!((row.track.album_id.as_deref(), row.track.artist_ids.len()), (Some("MPREb_x"), 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_forgets_only_unused_missing_files_of_present_folders() {
        let (dir, store) = temp_store("prune");
        let folder = dir.join("music");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("here.mp3"), b"x").unwrap();
        let id = |p: &Path| format!("local:{}", p.display());
        store.upsert_songs(&[
            Track::new(id(&folder.join("here.mp3")), "here"), Track::new(id(&folder.join("gone.mp3")), "gone"),
            Track::new(id(&dir.join("unplugged").join("x.mp3")), "x"),
        ]);
        store.toggle_like(&Track::new(id(&folder.join("liked.mp3")), "liked"), true);
        store.prune_local(&[folder.display().to_string(), dir.join("unplugged").display().to_string()]);
        let mut left: Vec<String> = store.list_songs("title", false, false, false).into_iter().map(|s| s.track.title).collect();
        left.sort();
        assert_eq!(left, ["here", "liked", "x"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
