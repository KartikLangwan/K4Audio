//! Offline downloads (port of `player/Downloads.kt`): resolve patient (= exactly like
//! playback, but never a temporary stand-in and never a Spotify preview), write to
//! `<id>.part`, rename on success. Max 4 parallel; a broken download never shows as done.

use crate::library::LibraryStore;
use crate::models::{StreamSource, Track};
use crate::paths::safe_name;
use crate::resolver::StreamResolver;
use crate::settings::SettingsStore;
use crate::stream_cache::{save_stream, SavedMeta};
use crate::{log, util};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Notify, Semaphore};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPhase {
    Queued,
    Resolving,
    Downloading,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTransfer {
    pub track: Track,
    pub phase: DownloadPhase,
    pub bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedDownload {
    pub id: String,
    pub message: String,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsState {
    pub done_ids: Vec<String>,
    pub transfers: Vec<DownloadTransfer>,
    pub failed: Vec<FailedDownload>,
}

/// Failed-download records kept for the UI; older ones are evicted (they are
/// suggestions to retry, not user data) so the map cannot grow without bound.
const MAX_FAILED: usize = 512;

/// Notifies `done` on drop: at normal task end, and when cancel()'s abort
/// drops the future. notify_one stores a permit, so a waiter registering
/// its notified() future afterwards still wakes.
struct DoneGuard(Arc<Notify>);

impl Drop for DoneGuard {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

struct JobEntry {
    token: u64,
    handle: tauri::async_runtime::JoinHandle<()>,
    done: Arc<Notify>,
    /// The in-flight `.part` file, if any (set by `fetch`); `cancel()` removes it
    /// because an aborted task never runs the cleanup that would.
    part: Arc<Mutex<Option<PathBuf>>>,
}

pub struct Downloads {
    resolver: Arc<StreamResolver>,
    library: Arc<LibraryStore>,
    settings: Arc<SettingsStore>,
    http: reqwest::Client,
    dir: PathBuf,
    permits: Arc<Semaphore>,
    jobs: Mutex<HashMap<String, JobEntry>>,
    transfers: Mutex<HashMap<String, DownloadTransfer>>,
    failed: Mutex<HashMap<String, FailedDownload>>,
    removing: Mutex<HashSet<String>>,
    deleting_all: std::sync::atomic::AtomicBool,
    next_token: Mutex<u64>,
    app: OnceLock<AppHandle>,
}

impl Downloads {
    pub fn new(
        resolver: Arc<StreamResolver>,
        library: Arc<LibraryStore>,
        settings: Arc<SettingsStore>,
        http: reqwest::Client,
        dir: PathBuf,
    ) -> Downloads {
        let _ = std::fs::create_dir_all(&dir);
        Downloads {
            resolver,
            library,
            settings,
            http,
            dir,
            permits: Arc::new(Semaphore::new(4)),
            jobs: Mutex::new(HashMap::new()),
            transfers: Mutex::new(HashMap::new()),
            failed: Mutex::new(HashMap::new()),
            removing: Mutex::new(HashSet::new()),
            deleting_all: std::sync::atomic::AtomicBool::new(false),
            next_token: Mutex::new(0),
            app: OnceLock::new(),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        if let Some(app) = self.app.get() {
            let _ = app.emit(event, payload);
        }
    }

    fn emit_progress(&self, t: &DownloadTransfer) {
        let fraction = match t.total_bytes {
            Some(total) if total > 0 => Some((t.bytes as f64 / total as f64).clamp(0.0, 1.0)),
            _ => None,
        };
        let phase = match t.phase {
            DownloadPhase::Queued => "queued",
            DownloadPhase::Resolving => "resolving",
            DownloadPhase::Downloading => "downloading",
        };
        self.emit(
            "download://progress",
            serde_json::json!({
                "id": t.track.id,
                "phase": phase,
                "bytes": t.bytes,
                "totalBytes": t.total_bytes,
                "fraction": fraction,
            }),
        );
    }

    pub fn file(&self, id: &str) -> Option<PathBuf> {
        self.library.download_path(id)
    }

    pub fn state(&self) -> DownloadsState {
        DownloadsState {
            done_ids: self.library.done_ids(),
            transfers: util::lock(&self.transfers).values().cloned().collect(),
            failed: util::lock(&self.failed).values().cloned().collect(),
        }
    }

    /// Interrupted downloads leave `.part` files; at start nothing is running, so they are all garbage.
    pub fn sweep_partials(&self) {
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.flatten() {
                if e.file_name().to_str().is_some_and(is_download_partial) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    pub fn download(self: &Arc<Self>, track: Track) {
        if self.deleting_all.load(std::sync::atomic::Ordering::Relaxed)
            || track.is_local()
            || util::lock(&self.removing).contains(&track.id)
            || self.file(&track.id).is_some()
        {
            return;
        }
        let token = {
            let mut g = util::lock(&self.next_token);
            *g += 1;
            *g
        };
        let done = Arc::new(Notify::new());
        let part_slot: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
        let part_task = part_slot.clone();
        let id = track.id.clone();
        let initial = DownloadTransfer {
            track: track.clone(),
            phase: DownloadPhase::Queued,
            bytes: 0,
            total_bytes: None,
        };
        // Register the job under the jobs lock BEFORE spawning releases it:
        // spawning first (the old order) let a fast-finishing task run its
        // cleanup before its JobEntry existed, stranding a phantom queued
        // transfer + job entry that blocked every later retry. Concurrency
        // also used to slip two tasks for one id past the contains-check.
        {
            let mut jobs = util::lock(&self.jobs);
            if jobs.contains_key(&id) || self.deleting_all.load(std::sync::atomic::Ordering::Relaxed)
                || util::lock(&self.removing).contains(&id)
            {
                return;
            }
            util::lock(&self.failed).remove(&id);
            util::lock(&self.transfers).insert(id.clone(), initial.clone());
            let owner = self.clone();
            let id_for_task = id.clone();
            let done_guard = DoneGuard(done.clone());
            let handle = tauri::async_runtime::spawn(async move {
                // Fires when this future completes OR is dropped by abort()
                // in cancel() — the only moment waiters may proceed. (The old
                // cancel()-side notify_one woke delete() while the aborted
                // task could still publish/set_download behind its back.)
                let _done_guard = done_guard;
                let result = owner.run_download(track, token, part_task).await;
                if let Err(e) = result {
                    log::warn("Downloads", &format!("Download failed for {id_for_task}: {e}"));
                    // `track` was moved into run_download; recover it from the transfer record.
                    let failed_track = {
                        let transfers = util::lock(&owner.transfers);
                        transfers
                            .get(&id_for_task)
                            .map(|t| t.track.clone())
                            .unwrap_or_else(|| Track::new(id_for_task.clone(), String::new()))
                    };
                    owner.emit(
                        "download://failed",
                        serde_json::json!({ "id": id_for_task, "error": e.clone() }),
                    );
                    let mut failed = util::lock(&owner.failed);
                    insert_failed(
                        &mut failed,
                        FailedDownload {
                            id: id_for_task.clone(),
                            message: e,
                            track: failed_track,
                        },
                        MAX_FAILED,
                    );
                }
                {
                    let mut jobs = util::lock(&owner.jobs);
                    let mine = jobs.get(&id_for_task).map(|j| j.token == token).unwrap_or(false);
                    if mine {
                        jobs.remove(&id_for_task);
                        util::lock(&owner.transfers).remove(&id_for_task);
                    }
                }
            });
            jobs.insert(
                id,
                JobEntry {
                    token,
                    handle,
                    done,
                    part: part_slot,
                },
            );
        }
        self.emit_progress(&initial);
    }

    async fn run_download(self: &Arc<Self>, track: Track, _token: u64, part_slot: Arc<Mutex<Option<PathBuf>>>) -> Result<(), String> {
        let permit = match self.permits.clone().acquire_owned().await {
            Ok(p) => p,
            Err(_) => return Err("download cancelled".to_string()),
        };
        let _permit = permit;
        if self.file(&track.id).is_some() {
            return Ok(());
        }
        // A refused/dropped URL is rejected in fetch, so the retry gets a fresh link;
        // only then JioSaavn, and not for a lost connection. The first error stays the one shown.
        match self.fetch(&track, &part_slot).await {
            Ok(()) => Ok(()),
            Err(first) => {
                tokio::time::sleep(std::time::Duration::from_millis(1_000)).await;
                match self.fetch(&track, &part_slot).await {
                    Ok(()) => Ok(()),
                    Err(second) => {
                        if is_io_like(&second) {
                            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                        } else if self.settings.snapshot().smart_fallback && !track.is_saavn() {
                            self.resolver.force_fallback(&track.id, true);
                        }
                        match self.fetch(&track, &part_slot).await {
                            Ok(()) => Ok(()),
                            Err(_) => Err(first),
                        }
                    }
                }
            }
        }
    }

    async fn fetch(self: &Arc<Self>, track: &Track, part_slot: &Arc<Mutex<Option<PathBuf>>>) -> Result<(), String> {
        self.set_phase(track, DownloadPhase::Resolving, 0, None);
        self.library.upsert_song(track);
        let stream = self.resolver.resolve(track, true).await?;
        if stream.temporary || stream.source == StreamSource::Spotify {
            // Patient resolves never produce these; refuse loudly if one ever slips through.
            return Err("refusing to save a temporary stream".to_string());
        }
        // Heard it already: a saved copy is the song, no need to fetch it again.
        if Path::new(&stream.url).is_file() {
            let part = self.temp_part(track);
            *util::lock(part_slot) = Some(part.clone());
            if let Err(e) = tokio::fs::copy(&stream.url, &part).await {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(format!("io error: {e}"));
            }
            let ext = sniff_audio_extension(&part).await;
            let published = self.publish(track, &part, &ext).await;
            *util::lock(part_slot) = None;
            return published;
        }
        let part = self.temp_part(track);
        *util::lock(part_slot) = Some(part.clone());
        let owner = self.clone();
        let track_cb = track.clone();
        let last_emit = std::sync::Mutex::new(std::time::Instant::now() - std::time::Duration::from_millis(200));
        let progress: Arc<dyn Fn(u64, Option<u64>) + Send + Sync> = Arc::new(move |bytes, total| {
            let mut g = util::lock(&last_emit);
            if g.elapsed() >= std::time::Duration::from_millis(100) || Some(bytes) == total {
                *g = std::time::Instant::now();
                owner.set_phase(&track_cb, DownloadPhase::Downloading, bytes, total);
            }
        });
        let saved = save_stream(&self.http, &stream, &part, None, Some(&*progress)).await;
        let meta: SavedMeta = match saved {
            Ok(m) => m,
            Err(e) => {
                if e.starts_with("HTTP ") {
                    self.resolver.reject(track, &stream); // retry gets a new link
                }
                let _ = tokio::fs::remove_file(&part).await;
                return Err(e);
            }
        };
        let len = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
        if len == 0 {
            let _ = tokio::fs::remove_file(&part).await;
            return Err("Empty audio response".to_string());
        }
        if let Some(total) = meta.total {
            if len != total {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(format!("Download was cut off (expected {total} bytes, got {len})"));
            }
        }
        let ext = extension_for(meta.content_type.as_deref(), &stream.url);
        let published = self.publish(track, &part, &ext).await;
        *util::lock(part_slot) = None;
        published
    }

    async fn publish(&self, track: &Track, part: &Path, extension: &str) -> Result<(), String> {
        let name = format!("{}.{}", safe_name(&track.id), extension);
        let target = self.dir.join(&name);
        if let Err(e) = tokio::fs::rename(part, &target).await {
            let _ = tokio::fs::remove_file(part).await;
            return Err(format!("io error: {e}"));
        }
        if let Err(e) = self.library.set_download(&track.id, &name) {
            let _ = tokio::fs::remove_file(&target).await;
            return Err(e);
        }
        let kb = tokio::fs::metadata(&target).await.map(|m| m.len() / 1024).unwrap_or(0);
        log::info("Downloads", &format!("Downloaded {} ({kb} KB)", track.id));
        self.emit("download://done", serde_json::json!({ "id": track.id }));
        Ok(())
    }

    fn temp_part(&self, track: &Track) -> PathBuf {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.dir
            .join(format!("{}-{}.part", safe_name(&track.id), n))
    }

    fn set_phase(&self, track: &Track, phase: DownloadPhase, bytes: u64, total: Option<u64>) {
        let mut g = util::lock(&self.transfers);
        let entry = g.entry(track.id.clone()).or_insert(DownloadTransfer {
            track: track.clone(),
            phase,
            bytes: 0,
            total_bytes: None,
        });
        entry.phase = phase;
        entry.bytes = bytes;
        entry.total_bytes = total;
        let snapshot = entry.clone();
        drop(g);
        self.emit_progress(&snapshot);
    }

    pub fn cancel(&self, id: &str) {
        let mut jobs = util::lock(&self.jobs);
        let job = jobs.remove(id);
        if let Some(j) = job {
            j.handle.abort();
            remove_pending_part(&j.part);
            // The transfer entry is removed here (an aborted task never runs
            // its cleanup tail). Waiters are woken by the task's DoneGuard
            // drop, which happens when the aborted future is dropped.
            util::lock(&self.transfers).remove(id);
        }
    }

    pub fn delete(self: &Arc<Self>, id: String) {
        {
            let mut removing = util::lock(&self.removing);
            if self.deleting_all.load(std::sync::atomic::Ordering::Relaxed) || !removing.insert(id.clone()) {
                return;
            }
        }
        let done = util::lock(&self.jobs).get(&id).map(|j| j.done.clone());
        self.cancel(&id);
        let owner = self.clone();
        let removing_id = id.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(d) = done {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(15), d.notified()).await;
            }
            if let Some(path) = owner.library.download_path(&removing_id) {
                let _ = tokio::fs::remove_file(&path).await;
            }
            owner.library.remove_download(&removing_id);
            util::lock(&owner.failed).remove(&removing_id);
            util::lock(&owner.removing).remove(&removing_id);
        });
    }

    pub fn delete_all(self: &Arc<Self>) {
        if self.deleting_all.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let dones: Vec<Arc<Notify>> = util::lock(&self.jobs).values().map(|j| j.done.clone()).collect();
        let ids: Vec<String> = util::lock(&self.jobs).keys().cloned().collect();
        for id in &ids {
            self.cancel(id);
        }
        let owner = self.clone();
        tauri::async_runtime::spawn(async move {
            // One overall deadline for all jobs (was 15 s *per job*, sequential:
            // many cancelled jobs whose cleanup never ran could stall for minutes).
            let _ = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                for d in &dones {
                    d.notified().await;
                }
            })
            .await;
            let names = owner.library.clear_downloads();
            for name in names {
                if crate::library::is_plain_file_name(&name) {
                    let _ = tokio::fs::remove_file(owner.dir.join(name)).await;
                }
            }
            util::lock(&owner.failed).clear();
            owner.deleting_all.store(false, std::sync::atomic::Ordering::Relaxed);
        });
    }

    pub async fn close(&self) {
        let dones: Vec<Arc<Notify>> = util::lock(&self.jobs).values().map(|j| j.done.clone()).collect();
        let ids: Vec<String> = util::lock(&self.jobs).keys().cloned().collect();
        for id in &ids {
            self.cancel(id);
        }
        let _ = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            for d in &dones {
                d.notified().await;
            }
        })
        .await;
    }
}

fn is_download_partial(name: &str) -> bool {
    name.strip_suffix(".part").and_then(|stem| stem.split_once('-')).is_some_and(|(hash, sequence)| {
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && sequence.parse::<u64>().is_ok()
    })
}

/// Removes the job's in-flight `.part` file (called from `cancel()` after abort;
/// an aborted task never runs `fetch`'s own remove-on-error paths).
fn remove_pending_part(slot: &Mutex<Option<PathBuf>>) {
    let part = util::lock(slot).take();
    if let Some(p) = part {
        let _ = std::fs::remove_file(p);
    }
}

/// Inserts a failed record, evicting arbitrary older records past `cap`
/// (the just-inserted id is never the victim). Keeps the failed map bounded.
fn insert_failed(map: &mut HashMap<String, FailedDownload>, failed: FailedDownload, cap: usize) {
    if cap == 0 {
        return;
    }
    if map.contains_key(&failed.id) {
        map.insert(failed.id.clone(), failed);
        return;
    }
    while map.len() >= cap {
        let Some(victim) = map.keys().find(|k| *k != &failed.id).cloned() else {
            break;
        };
        map.remove(&victim);
    }
    map.insert(failed.id.clone(), failed);
}

fn is_io_like(message: &str) -> bool {
    // Kotlin classifies by exception type (IOException); the Rust errors are strings, so match
    // the shapes save_stream/resolver produce for transport failures.
    message.contains("io error")
        || message.contains("connect")
        || message.contains("timed out")
        || message.contains("Connection")
        || message == crate::resolver::NO_ANSWER_MSG
}

/// File extension from a download's content type / URL (Kotlin `Downloads.fetch`).
pub fn extension_for(content_type: Option<&str>, url: &str) -> String {
    let ct = content_type.unwrap_or("").to_lowercase();
    if ct.contains("webm") {
        "webm".to_string()
    } else if url.contains(".mp4") || ct.contains("mp4") {
        "m4a".to_string()
    } else if ct.contains("mpeg") {
        "mp3".to_string()
    } else if ct.contains("ogg") || ct.contains("opus") {
        "ogg".to_string()
    } else if ct.contains("aac") {
        "aac".to_string()
    } else {
        "audio".to_string()
    }
}

/// A saved stream's name does not say what it holds; its first bytes do.
pub async fn sniff_audio_extension(path: &Path) -> String {
    use tokio::io::AsyncReadExt;
    let mut f = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(_) => return "audio".to_string(),
    };
    let mut head = vec![0u8; 12];
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..]).await {
            Ok(0) => break,
            Ok(r) => n += r,
            Err(_) => break,
        }
    }
    head.truncate(n);
    if head.len() >= 4 && head[0] == 0x1A && head[1] == 0x45 && head[2] == 0xDF && head[3] == 0xA3 {
        "webm".to_string()
    } else if head.len() >= 8 && &head[4..8] == b"ftyp" {
        "m4a".to_string()
    } else {
        "audio".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_before_first_poll_still_notifies() {
        let done = Arc::new(Notify::new());
        let guard = DoneGuard(done.clone());
        let handle = tokio::spawn(async move {
            let _guard = guard;
            std::future::pending::<()>().await;
        });
        handle.abort();
        tokio::time::timeout(std::time::Duration::from_secs(1), done.notified()).await.unwrap();
    }

    #[test]
    fn startup_sweep_recognizes_only_download_partials() {
        assert!(is_download_partial(&format!("{}-0.part", safe_name("example"))));
        assert!(!is_download_partial("my-export.part"));
        assert!(!is_download_partial(&format!("{}.part", safe_name("example"))));
    }

    #[test]
    fn extension_mapping() {
        assert_eq!(extension_for(Some("audio/webm; codecs=opus"), "https://x/y"), "webm");
        assert_eq!(extension_for(Some("audio/mp4"), "https://x/y"), "m4a");
        assert_eq!(extension_for(None, "https://h/file.mp4"), "m4a");
        assert_eq!(extension_for(Some("audio/mpeg"), "https://x/y"), "mp3");
        assert_eq!(extension_for(Some("audio/ogg"), "https://x/y"), "ogg");
        assert_eq!(extension_for(Some("audio/aac"), "https://x/y"), "aac");
        assert_eq!(extension_for(None, "https://x/y"), "audio");
    }

    #[test]
    fn cancel_removes_the_pending_part_file() {
        // Regression: cancel() aborted the task, which never ran its cleanup,
        // leaving the in-flight `.part` on disk until the next startup sweep.
        let part = std::env::temp_dir().join(format!("k4-cancel-part-test-{}.part", std::process::id()));
        std::fs::write(&part, b"partial").unwrap();
        let slot: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(Some(part.clone())));
        remove_pending_part(&slot);
        assert!(!part.exists(), ".part removed");
        assert!(util::lock(&slot).is_none(), "slot cleared");
        // No pending part (cancel before fetch created one) is a harmless no-op.
        remove_pending_part(&slot);
    }

    #[test]
    fn failed_records_are_capped() {
        // Regression: the failed map grew by one entry per distinct failed
        // song forever (retry/delete were the only ways out).
        let mut map: HashMap<String, FailedDownload> = HashMap::new();
        for i in 0..8 {
            insert_failed(
                &mut map,
                FailedDownload {
                    id: format!("id{i}"),
                    message: "boom".into(),
                    track: Track::new(format!("id{i}"), "T"),
                },
                4,
            );
        }
        assert_eq!(map.len(), 4);
        assert!(map.contains_key("id7"), "newest survives");
        // Re-inserting an existing id at cap does not evict anything else away.
        insert_failed(
            &mut map,
            FailedDownload {
                id: "id7".into(),
                message: "again".into(),
                track: Track::new("id7", "T"),
            },
            4,
        );
        assert_eq!(map.len(), 4);
        assert_eq!(map.get("id7").expect("id7").message, "again");
    }
}
