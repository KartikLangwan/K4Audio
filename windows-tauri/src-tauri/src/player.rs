//! The single owner of playback (port of `player/PlayerController.kt` + `QueueStore.kt` +
//! `Recovery.kt`): queue edits, loads and mpv events are serialised, failures follow the
//! Kotlin recovery budgets (retry ≤2, fallback once, never skip), and the queue is persisted
//! debounced (`queue.json` + `queue.pos`, same format as the Kotlin app).
//! A queue that runs out continues as a radio; SponsorBlock segments are jumped over when enabled.

use crate::browse::{Radio, RadioSeed};
use crate::innertube::Innertube;
use crate::library::LibraryStore;
use crate::models::{Stream, StreamSource, Track};
use crate::mpv::{Mpv, MpvEventMsg};
use crate::paths::AppPaths;
use crate::resolver::{StreamResolver, NO_ANSWER_MSG};
use crate::settings::{RepeatMode, SettingsStore};
use crate::{log, util};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

const RECOVERY_DELAY_MS: u64 = 300;
const SEEK_STALL_MS: u64 = 15_000;
const RETRIES_BACK_AFTER_MS: i64 = 30_000;
const MAX_AUDIO_RETRIES: i32 = 3;
const NETWORK_POLL_MS: u64 = 3_000;
const FAST_SKIP_MS: i64 = 400;
const EARLY_END_SECONDS: f64 = 5.0;
const RADIO_RETRY_MS: u64 = 3_000;
/// An endless radio must not keep every song ever played.
const MAX_QUEUE: usize = 500;
const KEEP_PLAYED: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState<Q = Vec<Track>> {
    pub queue: Q,
    pub index: i32,
    pub current: Option<Track>,
    pub up_next: Vec<Track>,
    pub segment_looping: bool,
    pub playing: bool,
    pub buffering: bool,
    pub duration_seconds: f64,
    pub position_seconds: f64,
    pub error: Option<String>,
    pub source: Option<StreamSource>,
    pub sleep_at_ms: Option<i64>,
    pub waiting_for_network: bool,
    pub queue_version: u64,
    pub repeat_mode: RepeatMode,
}

/// Terminal-error recovery is bounded per track (Kotlin `PlaybackRetryBudget`).
#[derive(Debug, Clone)]
pub struct PlaybackRetryBudget {
    media_id: Option<String>,
    pub attempts: i32,
    limit: i32,
}

impl PlaybackRetryBudget {
    pub fn new(limit: i32) -> PlaybackRetryBudget {
        PlaybackRetryBudget {
            media_id: None,
            attempts: 0,
            limit,
        }
    }
    pub fn on_media_transition(&mut self, id: Option<&str>) {
        if self.media_id.as_deref() != id {
            self.media_id = id.map(|s| s.to_string());
            self.attempts = 0;
        }
    }
    pub fn reset(&mut self) {
        self.media_id = None;
        self.attempts = 0;
    }
    pub fn try_acquire(&mut self, id: &str) -> bool {
        self.on_media_transition(Some(id));
        if self.attempts >= self.limit {
            return false;
        }
        self.attempts += 1;
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Network,
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Retry,
    Fallback,
    None,
}

/// What to do about a failed stream (Kotlin `chooseRecovery`): a lost connection retries the
/// same source; a broken source switches to the fallback once; then plain retries; then error.
/// Never a skip.
pub fn choose_recovery(
    failure: FailureKind,
    id: &str,
    fallback_allowed: bool,
    retries: &mut PlaybackRetryBudget,
    fallbacks: &mut PlaybackRetryBudget,
) -> Recovery {
    if (failure == FailureKind::Network || retries.attempts == 0) && retries.try_acquire(id) {
        return Recovery::Retry;
    }
    if fallback_allowed && fallbacks.try_acquire(id) {
        return Recovery::Fallback;
    }
    if retries.try_acquire(id) {
        return Recovery::Retry;
    }
    Recovery::None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueue {
    pub queue: Vec<Track>,
    pub index: i32,
    pub position: f64,
    #[serde(default)]
    pub playing: bool,
}

/// Debounced queue persistence (Kotlin `QueueStore`): full JSON on queue change,
/// cheap `queue.pos` text on position-only updates (every ≥5 s of playback).
pub struct QueueSaver {
    file: PathBuf,
    pos_file: PathBuf,
    state: Arc<Mutex<QueueSaverState>>,
}

/// Pending value + whether the writer loop is running, under ONE lock: scheduling is
/// decided in the same critical section that stores/takes the value, so a save can
/// never slip between "loop saw nothing" and "loop cleared the flag" (the old race).
#[derive(Default)]
struct QueueSaverState {
    latest: Option<SavedQueue>,
    scheduled: bool,
}

impl QueueSaverState {
    /// Stores `saved`; returns true iff the caller must spawn the writer loop.
    fn offer(&mut self, saved: SavedQueue) -> bool {
        self.latest = Some(saved);
        let spawn = !self.scheduled;
        self.scheduled = true;
        spawn
    }

    /// Takes the pending value; finding none clears `scheduled` in the same lock,
    /// so the next `offer` spawns a fresh loop instead of stranding its value.
    fn take(&mut self) -> Option<SavedQueue> {
        let next = self.latest.take();
        if next.is_none() {
            self.scheduled = false;
        }
        next
    }
}

impl QueueSaver {
    pub fn new(file: PathBuf, pos_file: PathBuf) -> QueueSaver {
        QueueSaver {
            file,
            pos_file,
            state: Arc::new(Mutex::new(QueueSaverState::default())),
        }
    }

    pub fn save(&self, saved: SavedQueue) {
        if !util::lock(&self.state).offer(saved) {
            return;
        }
        let file = self.file.clone();
        let pos_file = self.pos_file.clone();
        let state = self.state.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                // Bind first: in edition 2021 a match scrutinee temporary (the
                // guard) would live through the arms, holding the lock across
                // the fsync'd writes below.
                let next = util::lock(&state).take();
                match next {
                    Some(s) => write_saved(&file, &pos_file, &s),
                    None => break,
                }
            }
        });
    }

    pub fn save_position(&self, index: i32, position: f64, playing: bool) {
        let text = format!("{index} {position} {playing}");
        if let Err(e) = crate::paths::atomic_write(&self.pos_file, text.as_bytes()) {
            log::warn("Queue", &format!("Could not save queue position: {e}"));
        }
    }

    /// Synchronously flushes any pending queue save (called on close).
    pub fn flush(&self) {
        let pending = util::lock(&self.state).take();
        if let Some(s) = pending {
            write_saved(&self.file, &self.pos_file, &s);
        }
    }

    pub fn load_saved(&self) -> Option<SavedQueue> {
        let text = std::fs::read_to_string(&self.file).ok()?;
        let mut saved: SavedQueue = serde_json::from_str(&text).ok()?;
        if let Ok(pos) = std::fs::read_to_string(&self.pos_file) {
            let parts: Vec<&str> = pos.trim().split(' ').collect();
            if parts.len() >= 2 {
                if let Ok(idx) = parts[0].parse::<i32>() {
                    if idx == saved.index {
                        if let Ok(p) = parts[1].parse::<f64>() {
                            saved.position = p;
                        }
                        if parts.len() >= 3 {
                            saved.playing = parts[2].parse::<bool>().unwrap_or(saved.playing);
                        }
                    }
                }
            }
        }
        Some(saved)
    }
}

fn write_saved(file: &Path, pos_file: &Path, saved: &SavedQueue) {
    match serde_json::to_string(saved) {
        Ok(text) => {
            if let Err(e) = crate::paths::atomic_write(file, text.as_bytes()) {
                log::warn("Queue", &format!("Could not save queue safely: {e}"));
            }
        }
        Err(e) => log::warn("Queue", &format!("Could not encode queue: {e}")),
    }
    let pos = format!("{} {} {}", saved.index, saved.position, saved.playing);
    let _ = crate::paths::atomic_write(pos_file, pos.as_bytes());
}

enum PlayerEvent {
    Tick(f64),
    DurationChanged(f64),
    PausedChanged(bool),
    BufferingChanged(bool),
    Loaded,
    Ended(Option<String>),
    AudioOutputFailed,
    Failure {
        generation: u64,
        kind: FailureKind,
        message: Option<String>,
        reject_stream: bool,
    },
}

struct Inner {
    queue: Vec<Track>,
    unshuffled: Option<Vec<Track>>,
    index: i32,
    duration_seconds: f64,
    position_seconds: f64,
    playing: bool,
    buffering: bool,
    error: Option<String>,
    source: Option<StreamSource>,
    sleep_at_ms: Option<i64>,
    waiting_for_network: bool,
    queue_version: u64,
    generation: u64,
    want_playing: bool,
    recovering: bool,
    file_ready: bool,
    pending_seek: Option<f64>,
    seeking: bool,
    current_stream: Option<Stream>,
    listened_track: Option<Track>,
    listened_ms: i64,
    last_position: f64,
    last_saved_position: f64,
    stable_ms: i64,
    retries: PlaybackRetryBudget,
    fallbacks: PlaybackRetryBudget,
    audio_retries: i32,
    ab_a: Option<f64>,
    ab_b: Option<f64>,
    closed: bool,
    last_load_at_ms: i64,
    last_audio_recovery_ms: i64,
    /// The radio feeding the queue, if it came from one.
    radio: Option<Radio>,
    /// Bumped whenever the radio changes, so a late answer cannot feed another queue.
    radio_version: u64,
    radio_filling: bool,
    /// Last position sent to the pages, in quarter seconds (mpv reports far more often).
    emitted_quarter: i64,
    /// SponsorBlock parts of the current song.
    skip_segments: Vec<(f64, f64)>,
}

impl Inner {
    fn current(&self) -> Option<Track> {
        if self.index < 0 {
            None
        } else {
            self.queue.get(self.index as usize).cloned()
        }
    }
}

fn next_index(index: i32, count: usize, repeat: RepeatMode, automatic: bool) -> Option<usize> {
    let current = usize::try_from(index).ok().filter(|&i| i < count);
    if automatic && repeat == RepeatMode::One {
        return current;
    }
    current.and_then(|i| (i + 1 < count).then_some(i + 1))
        .or_else(|| (repeat == RepeatMode::All && count > 0).then_some(0))
}

pub struct Player {
    mpv: Arc<Mpv>,
    resolver: Arc<StreamResolver>,
    library: Arc<LibraryStore>,
    settings: Arc<SettingsStore>,
    paths: Arc<AppPaths>,
    innertube: Arc<Innertube>,
    http: reqwest::Client,
    queue_saver: Arc<QueueSaver>,
    events_tx: mpsc::UnboundedSender<PlayerEvent>,
    inner: Arc<Mutex<Inner>>,
    app: OnceLock<AppHandle>,
    load_handle: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    sleep_handle: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    seek_handle: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    smtc: Mutex<Option<Arc<crate::smtc::Smtc>>>,
    media_keys: Mutex<Option<Arc<crate::mediakeys::MediaKeys>>>,
    media_release_handle: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    was_playing_for_keys: AtomicBool,
    /// Serializes event snapshots and remembers the last successfully emitted queue.
    sent_queue: Mutex<Option<u64>>,
}

impl Player {
    pub fn new(
        mpv: Arc<Mpv>,
        resolver: Arc<StreamResolver>,
        library: Arc<LibraryStore>,
        settings: Arc<SettingsStore>,
        paths: Arc<AppPaths>,
        innertube: Arc<Innertube>,
        http: reqwest::Client,
    ) -> Arc<Player> {
        // Volume 0 while not muted is almost always an accident (Kotlin init).
        {
            let snap = settings.snapshot();
            if snap.volume == 0 && !snap.muted {
                settings.put_one("volume", serde_json::json!(50));
            }
        }
        let queue_saver = Arc::new(QueueSaver::new(paths.queue_file(), paths.queue_pos_file()));
        let inner = Arc::new(Mutex::new(Inner {
            queue: Vec::new(),
            unshuffled: None,
            index: -1,
            duration_seconds: 0.0,
            position_seconds: 0.0,
            playing: false,
            buffering: false,
            error: None,
            source: None,
            sleep_at_ms: None,
            waiting_for_network: false,
            queue_version: 0,
            generation: 0,
            want_playing: false,
            recovering: false,
            file_ready: false,
            pending_seek: None,
            seeking: false,
            current_stream: None,
            listened_track: None,
            listened_ms: 0,
            last_position: 0.0,
            last_saved_position: 0.0,
            stable_ms: 0,
            retries: PlaybackRetryBudget::new(2),
            fallbacks: PlaybackRetryBudget::new(1),
            audio_retries: 0,
            ab_a: None,
            ab_b: None,
            closed: false,
            last_load_at_ms: 0,
            last_audio_recovery_ms: 0,
            radio: None,
            radio_version: 0,
            radio_filling: false,
            emitted_quarter: -1,
            skip_segments: Vec::new(),
        }));
        let (mpv_tx, mpv_rx) = std::sync::mpsc::channel::<MpvEventMsg>();
        mpv.set_listener(mpv_tx);
        let (events_tx, events_rx) = mpsc::unbounded_channel::<PlayerEvent>();
        // Bridge: mpv's std thread -> this channel -> tokio consumer. Never blocks mpv.
        let bridge_tx = events_tx.clone();
        std::thread::Builder::new()
            .name("mpv-bridge".to_string())
            .spawn(move || {
                while let Ok(msg) = mpv_rx.recv() {
                    let ev = match msg {
                        MpvEventMsg::Position(s) => PlayerEvent::Tick(s),
                        MpvEventMsg::Duration(s) => PlayerEvent::DurationChanged(s),
                        MpvEventMsg::Paused(p) => PlayerEvent::PausedChanged(p),
                        MpvEventMsg::Buffering(b) => PlayerEvent::BufferingChanged(b),
                        MpvEventMsg::Loaded => PlayerEvent::Loaded,
                        MpvEventMsg::Ended(e) => PlayerEvent::Ended(e),
                        MpvEventMsg::Log { level, text } => {
                            if level == "error" && text.contains("audio device") {
                                PlayerEvent::AudioOutputFailed
                            } else {
                                continue;
                            }
                        }
                    };
                    if bridge_tx.send(ev).is_err() {
                        break;
                    }
                }
            })
            .ok();

        let player = Arc::new(Player {
            mpv,
            resolver,
            library,
            settings,
            paths,
            innertube,
            http,
            queue_saver,
            events_tx: events_tx.clone(),
            inner: inner.clone(),
            app: OnceLock::new(),
            load_handle: Mutex::new(None),
            sleep_handle: Mutex::new(None),
            seek_handle: Mutex::new(None),
            smtc: Mutex::new(None),
            media_keys: Mutex::new(None),
            media_release_handle: Mutex::new(None),
            was_playing_for_keys: AtomicBool::new(false),
            sent_queue: Mutex::new(None),
        });
        // Event consumer + initial mpv configuration, both off the constructing thread.
        let consumer = player.clone();
        let mut rx = events_rx;
        tauri::async_runtime::spawn(async move {
            let mut last_tick = -1.0f64;
            while let Some(ev) = rx.recv().await {
                match ev {
                    PlayerEvent::Tick(seconds) => {
                        // ~5 updates/sec keep the seek bar smooth for a fraction of the redraws.
                        if (seconds - last_tick).abs() < 0.2 {
                            continue;
                        }
                        last_tick = seconds;
                        consumer.on_tick(seconds).await;
                    }
                    PlayerEvent::DurationChanged(s) => {
                        let changed = {
                            let mut g = util::lock(&consumer.inner);
                            if g.closed || g.current_stream.is_none() || !s.is_finite() {
                                false
                            } else {
                                g.duration_seconds = s.max(0.0);
                                true
                            }
                        };
                        if changed {
                            consumer.emit_state().await;
                        }
                    }
                    PlayerEvent::PausedChanged(p) => {
                        let changed = {
                            let mut g = util::lock(&consumer.inner);
                            if g.closed || g.current_stream.is_none() {
                                false
                            } else {
                                g.playing = !p;
                                true
                            }
                        };
                        if changed {
                            consumer.emit_state().await;
                        }
                    }
                    PlayerEvent::BufferingChanged(b) => {
                        // Take/abort the seek-stall handle outside the inner lock
                        // (no inner -> seek_handle nesting).
                        let seek_handle = if !b { util::lock(&consumer.seek_handle).take() } else { None };
                        let changed = {
                            let mut g = util::lock(&consumer.inner);
                            if g.closed || g.current_stream.is_none() {
                                false
                            } else {
                                if !b {
                                    g.seeking = false;
                                }
                                g.buffering = b;
                                true
                            }
                        };
                        if let Some(h) = seek_handle {
                            h.abort();
                        }
                        if changed {
                            consumer.emit_state().await;
                        }
                    }
                    PlayerEvent::Loaded => consumer.on_loaded().await,
                    // Recovery can wait minutes for the connection to come back. It runs beside this
                    // loop (guarded by the load generation), so a song picked meanwhile still gets its events.
                    PlayerEvent::Ended(err) => {
                        let owner = consumer.clone();
                        let generation = util::lock(&consumer.inner).generation;
                        tauri::async_runtime::spawn(async move { owner.on_ended(err, generation).await });
                    }
                    PlayerEvent::AudioOutputFailed => consumer.on_audio_output_failed().await,
                    PlayerEvent::Failure { generation, kind, message, reject_stream } => {
                        let current = {
                            let g = util::lock(&consumer.inner);
                            !g.closed && g.generation == generation
                        };
                        if current {
                            let owner = consumer.clone();
                            tauri::async_runtime::spawn(async move { owner.on_failure(kind, message, reject_stream).await });
                        }
                    }
                }
            }
        });
        let applier = player.clone();
        tauri::async_runtime::spawn(async move {
            applier.apply_settings().await;
        });
        player
    }

    pub fn set_app(self: &Arc<Self>, app: AppHandle) {
        let _ = self.app.set(app);
    }

    pub fn attach_smtc(self: &Arc<Self>, smtc: Arc<crate::smtc::Smtc>) {
        *util::lock(&self.smtc) = Some(smtc);
    }

    pub fn attach_media_keys(self: &Arc<Self>, keys: Arc<crate::mediakeys::MediaKeys>) {
        *util::lock(&self.media_keys) = Some(keys);
    }

    fn emit(self: &Arc<Self>, event: &str, payload: serde_json::Value) {
        if let Some(app) = self.app.get() {
            let _ = app.emit(event, payload);
        }
    }

    pub fn state(self: &Arc<Self>) -> PlayerState {
        let g = util::lock(&self.inner);
        self.snapshot(&g, g.queue.clone(), true)
    }

    pub fn status(&self) -> PlayerState<()> {
        self.snapshot(&util::lock(&self.inner), (), false)
    }

    fn snapshot<Q>(&self, g: &Inner, queue: Q, preview: bool) -> PlayerState<Q> {
        let repeat_mode = self.settings.repeat_mode();
        let up_next = if preview {
            let limit = if repeat_mode == RepeatMode::One { 1 } else { g.queue.len().min(3) };
            std::iter::successors(next_index(g.index, g.queue.len(), repeat_mode, true), |&index| {
                next_index(index as i32, g.queue.len(), repeat_mode, true)
            })
            .take(limit)
            .filter_map(|i| g.queue.get(i))
            .cloned()
            .collect()
        } else {
            Vec::new()
        };
        PlayerState {
            queue,
            index: g.index,
            current: g.current(),
            up_next,
            segment_looping: g.ab_b.is_some(),
            playing: g.playing,
            buffering: g.buffering,
            duration_seconds: g.duration_seconds,
            position_seconds: g.position_seconds,
            error: g.error.clone(),
            source: g.source,
            sleep_at_ms: g.sleep_at_ms,
            waiting_for_network: g.waiting_for_network,
            queue_version: g.queue_version,
            repeat_mode,
        }
    }

    async fn emit_state(self: &Arc<Self>) {
        let st = {
            let mut sent = util::lock(&self.sent_queue);
            let st = {
                let g = util::lock(&self.inner);
                let queue = (*sent != Some(g.queue_version)).then(|| g.queue.clone());
                self.snapshot(&g, queue, true)
            };
            if let Some(app) = self.app.get() {
                if app.emit("player://state", &st).is_ok() {
                    *sent = Some(st.queue_version);
                }
            }
            st
        };
        // Bind first, drop the guard, then call: in edition 2021 an if-let
        // scrutinee temporary lives for the whole body, which held these
        // mutexes across the COM / media-key calls below.
        let smtc = util::lock(&self.smtc).clone();
        if let Some(smtc) = smtc {
            smtc.update(
                st.current.as_ref(),
                st.playing,
                st.buffering,
                st.duration_seconds,
                st.position_seconds,
            );
        }
        // Media-key holding follows playback (Taskbar.followPlayback), unless SMTC owns the keys.
        let was = self.was_playing_for_keys.swap(st.playing, Ordering::SeqCst);
        if st.playing {
            let release_handle = util::lock(&self.media_release_handle).take();
            if let Some(h) = release_handle {
                h.abort();
            }
            let keys = util::lock(&self.media_keys).clone();
            if let Some(keys) = keys {
                keys.set_wanted(true);
            }
        } else if was {
            let keys = util::lock(&self.media_keys).clone();
            if let Some(keys) = keys {
                let owner = self.clone();
                let handle = tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                    // Re-check at fire time: abort() cannot stop a task that
                    // already passed its sleep, and unwanting while playing
                    // would silently drop the media keys until the next emit.
                    if !owner.status().playing {
                        keys.set_wanted(false);
                    }
                });
                *util::lock(&self.media_release_handle) = Some(handle);
            }
        }
    }

    /// Caller reads `persistent` from settings *before* locking `inner`, so no
    /// settings snapshot (RwLock) is taken inside that critical section.
    fn persist_queue(self: &Arc<Self>, g: &Inner, persistent_queue: bool) {
        if !persistent_queue {
            let _ = std::fs::remove_file(self.paths.queue_file());
            let _ = std::fs::remove_file(self.paths.queue_pos_file());
            return;
        }
        self.queue_saver.save(SavedQueue {
            queue: g.queue.clone(),
            index: g.index,
            position: g.position_seconds,
            playing: g.want_playing,
        });
    }

    /// Queue/version bump + persist + emit + prefetch check (Kotlin `changed()`).
    async fn changed(self: &Arc<Self>) {
        let persistent_queue = self.settings.snapshot().persistent_queue;
        let snapshot = {
            let mut g = util::lock(&self.inner);
            g.queue_version = g.queue_version.wrapping_add(1);
            self.persist_queue(&g, persistent_queue);
            (g.queue.clone(), g.index, g.playing)
        };
        let _ = snapshot;
        self.emit_state().await;
        self.prefetch_next().await;
    }

    async fn prefetch_next(self: &Arc<Self>) {
        let near: Vec<Track> = {
            let g = util::lock(&self.inner);
            if !g.playing || g.index < 0 {
                Vec::new()
            } else {
                let i = g.index as usize;
                // Next ones first, then the one before: skipping either way starts at once.
                g.queue.iter().skip(i + 1).take(3).chain(i.checked_sub(1).and_then(|p| g.queue.get(p))).cloned().collect()
            }
        };
        let next = near.first().cloned();
        self.resolver.warm(near);
        if let Some(track) = next {
            self.resolver.precache(vec![track]);
        }
    }

    /// Applies volume/mute/device/speed and the audio filter chain from settings to mpv
    /// (also used at startup; runs on every `update_settings`).
    pub async fn apply_settings(self: &Arc<Self>) {
        let snap = self.settings.snapshot();
        let chain = audio_filter_chain(&snap.extra);
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || {
            mpv.set_volume(snap.volume);
            mpv.set_muted(snap.muted);
            mpv.set_audio_device(&snap.audio_device);
            mpv.set_speed(snap.speed.clamp(0.25, 3.0));
            mpv.set_audio_filters(&chain);
        })
        .await;
    }

    // ---- queue operations ----

    pub async fn play(self: &Arc<Self>, tracks: Vec<Track>, start_index: i32, start_seconds: f64, autoplay: bool) {
        let _ = self.play_inner(tracks, start_index, start_seconds, autoplay, None).await;
    }

    /// Plays `tracks` only when the queue is unchanged since `expected_version` (link opens).
    /// The version check and the queue replacement happen in the same critical
    /// section — checking, dropping the lock, then calling play() (the old
    /// order) let a queue change slip in between and be clobbered anyway.
    pub async fn play_if_unchanged(self: &Arc<Self>, tracks: Vec<Track>, expected_version: u64) -> bool {
        self.play_inner(tracks, 0, 0.0, true, Some(expected_version)).await
    }

    async fn play_inner(
        self: &Arc<Self>,
        tracks: Vec<Track>,
        start_index: i32,
        start_seconds: f64,
        autoplay: bool,
        expected_version: Option<u64>,
    ) -> bool {
        if tracks.is_empty() {
            return false;
        }
        let settings = self.settings.snapshot();
        {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return false;
            }
            if let Some(expected) = expected_version {
                if g.queue_version != expected {
                    return false;
                }
            }
            g.queue_version = g.queue_version.wrapping_add(1);
            g.radio = None;
            g.radio_version = g.radio_version.wrapping_add(1);
            let mut queue = tracks;
            let mut index = start_index.clamp(0, queue.len() as i32 - 1);
            g.unshuffled = None;
            if settings.shuffle_enabled {
                g.unshuffled = Some(queue.clone());
                let current = queue.remove(index as usize);
                shuffle_tracks(&mut queue);
                queue.insert(0, current);
                index = 0;
            }
            g.queue = queue;
            g.index = index;
        }
        self.load(start_seconds, autoplay, true).await;
        true
    }

    /// Plays `track` and lets related songs follow, as tapping a song does on Android.
    pub async fn play_radio(self: &Arc<Self>, track: Track) {
        let seed = RadioSeed { video_id: Some(track.id.clone()), ..RadioSeed::default() };
        let has_radio = k4_core::youtube::is_valid_youtube_id(&track.id);
        self.play(vec![track], 0, 0.0, true).await;
        if has_radio {
            self.set_radio(Radio::new(seed));
            self.fill_radio().await;
        }
    }

    /// Plays the radio or shuffle of an artist page. False when nothing came back.
    pub async fn play_seed(self: &Arc<Self>, seed: RadioSeed) -> bool {
        let version = util::lock(&self.inner).queue_version;
        let mut radio = Radio::new(seed);
        let first = radio.next(&self.innertube).await;
        if first.is_empty() || !self.play_if_unchanged(first, version).await {
            return false;
        }
        self.set_radio(radio);
        true
    }

    fn set_radio(&self, radio: Radio) {
        let mut g = util::lock(&self.inner);
        g.radio = Some(radio);
        g.radio_version = g.radio_version.wrapping_add(1);
        g.radio_filling = false;
    }

    /// Appends the radio's next songs once three or fewer are left.
    async fn fill_radio(self: &Arc<Self>) {
        let (mut radio, version) = {
            let mut g = util::lock(&self.inner);
            if g.closed || g.radio_filling || g.queue.len() as i32 - g.index > 4 {
                return;
            }
            let Some(radio) = g.radio.clone() else { return };
            g.radio_filling = true;
            (radio, g.radio_version)
        };
        let more = radio.next(&self.innertube).await;
        let shuffle = self.settings.snapshot().shuffle_enabled;
        {
            let mut g = util::lock(&self.inner);
            if g.radio_version != version {
                return; // another queue took over; its own fill owns the flag
            }
            g.radio_filling = false;
            g.radio = Some(radio);
            if !append_radio(&mut g, more, shuffle) {
                return;
            }
        }
        self.changed().await;
    }

    pub async fn play_at(self: &Arc<Self>, index: i32) {
        {
            let mut g = util::lock(&self.inner);
            if index < 0 || (index as usize) >= g.queue.len() {
                return;
            }
            g.index = index;
            g.queue_version = g.queue_version.wrapping_add(1);
        }
        self.persist_and_emit_quick().await;
        self.load(0.0, true, true).await;
    }

    pub async fn add_to_queue(self: &Arc<Self>, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        let play_tracks = {
            let mut g = util::lock(&self.inner);
            if g.queue.is_empty() {
                Some(tracks)
            } else {
                if let Some(u) = g.unshuffled.as_mut() {
                    u.extend(tracks.clone());
                }
                g.queue.extend(tracks);
                None
            }
        };
        if let Some(tracks) = play_tracks {
            self.play(tracks, 0, 0.0, true).await;
        } else {
            self.changed().await;
        }
    }

    pub async fn insert_next(self: &Arc<Self>, track: Track) {
        let track_to_play = {
            let mut g = util::lock(&self.inner);
            if g.queue.is_empty() {
                Some(track)
            } else {
                let at = if g.index < 0 { 0 } else { (g.index as usize) + 1 };
                let queue_len = g.queue.len();
                if let Some(u) = g.unshuffled.as_mut() {
                    u.push(track.clone());
                }
                g.queue.insert(at.min(queue_len), track);
                None
            }
        };
        if let Some(track) = track_to_play {
            self.play(vec![track], 0, 0.0, true).await;
        } else {
            self.changed().await;
        }
    }

    pub async fn remove_at(self: &Arc<Self>, index: i32) {
        {
            let mut g = util::lock(&self.inner);
            if index < 0 || (index as usize) >= g.queue.len() || index == g.index {
                return;
            }
            let removed = g.queue.remove(index as usize);
            if let Some(u) = g.unshuffled.as_mut() {
                if let Some(at) = u.iter().position(|t| *t == removed) {
                    u.remove(at);
                }
            }
            if index < g.index {
                g.index -= 1;
            }
        }
        self.changed().await;
    }

    pub async fn move_item(self: &Arc<Self>, from: i32, to: i32) {
        {
            let mut g = util::lock(&self.inner);
            let len = g.queue.len() as i32;
            if from < 0 || to < 0 || from >= len || to >= len || from == to {
                return;
            }
            let moved = g.queue.remove(from as usize);
            g.queue.insert(to as usize, moved.clone());
            let next = g.queue.get((to as usize) + 1).cloned();
            if let Some(u) = g.unshuffled.as_mut() {
                if let Some(at) = u.iter().position(|t| *t == moved) {
                    let item = u.remove(at);
                    let before = next.and_then(|n| u.iter().position(|t| *t == n));
                    match before {
                        Some(b) => u.insert(b, item),
                        None => u.push(item),
                    }
                }
            }
            g.index = match g.index {
                i if i == from => to,
                i if i > from && i <= to => i - 1,
                i if i < from && i >= to => i + 1,
                i => i,
            };
        }
        self.changed().await;
    }

    pub async fn clear_queue(self: &Arc<Self>) {
        // Record honest listening for the outgoing song, then reset every
        // per-song field — stale A-B/retry/seek state used to survive a clear
        // into whatever played next (mpv.stop does not clear ab-loop props).
        self.flush_listening();
        {
            let mut g = util::lock(&self.inner);
            g.generation = g.generation.wrapping_add(1);
            g.queue_version = g.queue_version.wrapping_add(1);
            g.radio = None;
            g.radio_version = g.radio_version.wrapping_add(1);
            g.skip_segments = Vec::new();
            g.sleep_at_ms = None;
            g.queue = Vec::new();
            g.index = -1;
            g.current_stream = None;
            g.unshuffled = None;
            g.playing = false;
            g.buffering = false;
            g.position_seconds = 0.0;
            g.duration_seconds = 0.0;
            g.error = None;
            g.source = None;
            g.want_playing = false;
            g.recovering = false;
            g.file_ready = false;
            g.pending_seek = None;
            g.seeking = false;
            g.last_position = 0.0;
            g.last_saved_position = 0.0;
            g.stable_ms = 0;
            g.audio_retries = 0;
            g.ab_a = None;
            g.ab_b = None;
            g.retries.reset();
            g.fallbacks.reset();
        }
        if let Some(h) = util::lock(&self.sleep_handle).take() {
            h.abort();
        }
        if let Some(h) = util::lock(&self.load_handle).take() {
            h.abort();
        }
        self.resolver.precache(Vec::new());
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || {
            mpv.set("ab-loop-a", "no");
            mpv.set("ab-loop-b", "no");
            mpv.stop();
        })
        .await;
        self.changed().await;
    }

    pub async fn set_shuffle(self: &Arc<Self>, enabled: bool) {
        let settings = self.settings.snapshot();
        if settings.shuffle_enabled == enabled {
            return;
        }
        self.settings.put_one("shuffleEnabled", serde_json::json!(enabled));
        {
            let mut g = util::lock(&self.inner);
            let Some(current) = g.current() else { return };
            if enabled {
                g.unshuffled = Some(g.queue.clone());
                let idx = g.index as usize;
                if idx < g.queue.len() {
                    let cur = g.queue.remove(idx);
                    shuffle_tracks(&mut g.queue);
                    g.queue.insert(0, cur);
                    g.index = 0;
                }
            } else {
                let unshuffled = g.unshuffled.take().unwrap_or_default();
                let restored: Vec<Track> = unshuffled
                    .iter()
                    .filter(|t| g.queue.contains(t))
                    .cloned()
                    .chain(g.queue.iter().filter(|t| !unshuffled.contains(t)).cloned())
                    .collect();
                // Same song queued twice: land on the playing occurrence (the
                // nth equal track up to the old index), not the first match.
                let idx = (g.index.max(0) as usize).min(g.queue.len().saturating_sub(1));
                let occurrence = g.queue[..=idx].iter().filter(|t| *t == &current).count();
                g.index = restored
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| **t == current)
                    .nth(occurrence.saturating_sub(1))
                    .map(|(p, _)| p as i32)
                    .unwrap_or(0);
                g.queue = restored;
            }
        }
        self.changed().await;
    }

    pub async fn set_repeat(self: &Arc<Self>, mode: RepeatMode) -> Result<(), String> {
        let settings = self.settings.clone();
        tokio::task::spawn_blocking(move || settings.try_update_patch(&serde_json::json!({ "repeatMode": mode })))
            .await.map_err(|error| format!("Could not set repeat mode: {error}"))??;
        self.emit_state().await;
        Ok(())
    }

    // ---- transport ----

    pub async fn toggle(self: &Arc<Self>) {
        // Snapshot the handle flag outside the inner lock (no inner->handle nesting).
        let load_active = util::lock(&self.load_handle).as_ref().is_some_and(|h| !h.inner().is_finished());
        let (current, error, has_stream, recovering, want) = {
            let g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            (
                g.current(),
                g.error.clone(),
                g.current_stream.is_some(),
                g.recovering,
                g.want_playing,
            )
        };
        if current.is_none() {
            return;
        }
        if error.is_some() {
            let pos = util::lock(&self.inner).position_seconds;
            self.load(pos, true, true).await;
            return;
        }
        // Still resolving/recovering: flip the intent only (Kotlin).
        if load_active || recovering || !has_stream {
            if !has_stream && !load_active {
                let pos = util::lock(&self.inner).position_seconds;
                self.load(pos, true, true).await;
            } else {
                self.set_paused(want).await;
            }
            return;
        }
        let mpv = self.mpv.clone();
        let paused = tokio::task::spawn_blocking(move || mpv.is_paused()).await.unwrap_or(true);
        self.set_paused(!paused).await;
    }

    pub async fn pause(self: &Arc<Self>) {
        if util::lock(&self.inner).current().is_some() {
            self.set_paused(true).await;
        }
    }

    pub async fn resume(self: &Arc<Self>) {
        let has_stream = util::lock(&self.inner).current_stream.is_some();
        if has_stream {
            self.set_paused(false).await;
        } else {
            let pos = util::lock(&self.inner).position_seconds;
            self.load(pos, true, true).await;
        }
    }

    async fn set_paused(self: &Arc<Self>, paused: bool) {
        let persistent_queue = self.settings.snapshot().persistent_queue;
        {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            g.want_playing = !paused;
            g.playing = !paused;
            self.persist_queue(&g, persistent_queue);
        }
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.set_paused(paused)).await;
        self.emit_state().await;
        if !paused {
            self.prefetch_next().await;
        }
    }

    pub async fn next(self: &Arc<Self>) {
        let action = {
            let mut g = util::lock(&self.inner);
            if g.closed || g.queue.is_empty() {
                return;
            }
            if let Some(i) = next_index(g.index, g.queue.len(), self.settings.repeat_mode(), false) {
                g.index = i as i32;
                NextAction::Load
            } else {
                NextAction::AfterQueue
            }
        };
        match action {
            NextAction::Load => {
                self.persist_and_emit_quick().await;
                self.load(0.0, true, true).await;
            }
            NextAction::AfterQueue => self.continue_after_queue().await,
        }
    }

    pub async fn previous(self: &Arc<Self>) {
        enum Act {
            SeekZero,
            Load,
        }
        let act = {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            g.pending_seek = None;
            if g.position_seconds > 3.0 || g.queue.is_empty() {
                Act::SeekZero
            } else if g.index > 0 {
                g.index -= 1;
                Act::Load
            } else if self.settings.snapshot().repeat_mode == RepeatMode::All && !g.queue.is_empty() {
                g.index = (g.queue.len() - 1) as i32;
                Act::Load
            } else {
                Act::SeekZero
            }
        };
        match act {
            Act::SeekZero => {
                let mpv = self.mpv.clone();
                let _ = tokio::task::spawn_blocking(move || mpv.seek(0.0)).await;
            }
            Act::Load => {
                self.persist_and_emit_quick().await;
                self.load(0.0, true, true).await;
            }
        }
    }

    pub async fn seek(self: &Arc<Self>, seconds: f64) {
        let Some(target) = seek_target(seconds) else { return };
        let (has_stream, ready) = {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            g.position_seconds = target;
            g.last_position = target;
            (g.current_stream.is_some(), g.file_ready)
        };
        if !has_stream {
            return; // the load starts from the position just set
        }
        if !ready {
            util::lock(&self.inner).pending_seek = Some(target);
            return;
        }
        self.seek_now(target).await;
    }

    async fn seek_now(self: &Arc<Self>, seconds: f64) {
        let generation = {
            let mut g = util::lock(&self.inner);
            g.seeking = true;
            g.buffering = true;
            g.generation
        };
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.seek(seconds)).await;
        if let Some(h) = util::lock(&self.seek_handle).take() {
            h.abort();
        }
        let owner = self.clone();
        let handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(SEEK_STALL_MS)).await;
            let stalled = {
                let mut g = util::lock(&owner.inner);
                if !g.closed && g.generation == generation && g.buffering {
                    g.seeking = false;
                    true
                } else {
                    false
                }
            };
            if stalled {
                owner.on_failure(FailureKind::Network, Some("Seek stalled".to_string()), false).await;
            }
        });
        *util::lock(&self.seek_handle) = Some(handle);
    }

    pub async fn stop(self: &Arc<Self>) {
        let persistent_queue = self.settings.snapshot().persistent_queue;
        {
            let mut g = util::lock(&self.inner);
            g.generation = g.generation.wrapping_add(1);
            g.current_stream = None;
            g.playing = false;
            g.want_playing = false;
            g.buffering = false;
            self.persist_queue(&g, persistent_queue);
        }
        if let Some(h) = util::lock(&self.load_handle).take() {
            h.abort();
        }
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.stop()).await;
        self.emit_state().await;
    }

    /// "Stats for nerds": codec, bitrate and sample rate of what is playing now.
    pub async fn stats(self: &Arc<Self>) -> Option<String> {
        let mpv = self.mpv.clone();
        tokio::task::spawn_blocking(move || {
            let codec = mpv.get_string("audio-codec-name")?;
            let bitrate = mpv
                .get_string("audio-bitrate")
                .and_then(|s| s.parse::<f64>().ok())
                .map(|it| format!("{} kbps", (it / 1000.0) as i64));
            let rate = mpv.get_string("audio-params/samplerate").map(|it| format!("{it} Hz"));
            let parts: Vec<String> = [Some(codec), bitrate, rate].into_iter().flatten().collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(" · "))
            }
        })
        .await
        .ok()
        .flatten()
    }

    pub async fn set_volume(self: &Arc<Self>, percent: i64) {
        let v = percent.clamp(0, 100);
        self.settings.put_one("volume", serde_json::json!(v));
        if v > 0 && self.settings.snapshot().muted {
            self.set_muted(false).await; // turning it up means "I want to hear it"
        }
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.set_volume(v)).await;
        self.emit_volume();
    }

    /// The app and the island both show the volume: a change in one reaches the other.
    fn emit_volume(self: &Arc<Self>) {
        let s = self.settings.snapshot();
        self.emit("player://volume", serde_json::json!({ "volume": s.volume, "muted": s.muted }));
    }

    pub async fn set_muted(self: &Arc<Self>, muted: bool) {
        self.settings.put_one("muted", serde_json::json!(muted));
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.set_muted(muted)).await;
        self.emit_volume();
    }

    pub async fn set_speed(self: &Arc<Self>, speed: f64) {
        let v = if speed.is_finite() { speed.clamp(0.25, 3.0) } else { 1.0 };
        self.settings.put_one("speed", serde_json::json!(v));
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.set_speed(v)).await;
    }

    pub async fn audio_devices(self: &Arc<Self>) -> Vec<crate::mpv::AudioDevice> {
        let mpv = self.mpv.clone();
        tokio::task::spawn_blocking(move || mpv.audio_devices()).await.unwrap_or_default()
    }

    pub async fn set_audio_device(self: &Arc<Self>, device: String) {
        self.settings.put_one("audioDevice", serde_json::json!(device));
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.set_audio_device(&device)).await;
    }

    /// First call marks A, second marks B and loops, third clears (Kotlin `cycleAbLoop`).
    pub async fn cycle_ab_loop(self: &Arc<Self>) -> (Option<f64>, Option<f64>) {
        let (a, b) = {
            let g = util::lock(&self.inner);
            (g.ab_a, g.ab_b)
        };
        let here = util::lock(&self.inner).position_seconds;
        let mpv = self.mpv.clone();
        let result = if a.is_none() {
            let _ = tokio::task::spawn_blocking({
                let mpv = mpv.clone();
                move || mpv.set("ab-loop-a", &format!("{here:.3}"))
            })
            .await;
            {
                let mut g = util::lock(&self.inner);
                g.ab_a = Some(here);
                g.ab_b = None;
            }
            (Some(here), None)
        } else if b.is_none() && here > a.unwrap_or(0.0) + 0.5 {
            let _ = tokio::task::spawn_blocking({
                let mpv = mpv.clone();
                move || {
                    mpv.set("ab-loop-b", &format!("{here:.3}"));
                    // Playback is already past B by now, and mpv only loops when it crosses B.
                    mpv.seek(a.unwrap_or(0.0));
                }
            })
            .await;
            {
                let mut g = util::lock(&self.inner);
                g.ab_b = Some(here);
            }
            (a, Some(here))
        } else {
            let _ = tokio::task::spawn_blocking(move || {
                mpv.set("ab-loop-a", "no");
                mpv.set("ab-loop-b", "no");
            })
            .await;
            {
                let mut g = util::lock(&self.inner);
                g.ab_a = None;
                g.ab_b = None;
            }
            (None, None)
        };
        self.emit_state().await;
        result
    }

    pub async fn set_sleep_timer(self: &Arc<Self>, minutes: Option<i64>) {
        if let Some(h) = util::lock(&self.sleep_handle).take() {
            h.abort();
        }
        let deadline = match minutes {
            None => {
                util::lock(&self.inner).sleep_at_ms = None;
                self.emit_state().await;
                return;
            }
            Some(m) if m <= 0 => {
                util::lock(&self.inner).sleep_at_ms = None;
                self.emit_state().await;
                return;
            }
            Some(m) => sleep_deadline(util::now_ms(), m),
        };
        util::lock(&self.inner).sleep_at_ms = Some(deadline);
        self.emit_state().await;
        let owner = self.clone();
        let handle = tauri::async_runtime::spawn(async move {
            // Wall-clock deadline in short sleeps: a PC that slept through it still pauses on waking.
            loop {
                let remaining = deadline - util::now_ms();
                if remaining <= 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis((remaining as u64).clamp(250, 15_000))).await;
            }
            owner.set_paused(true).await;
            util::lock(&owner.inner).sleep_at_ms = None;
            owner.emit_state().await;
        });
        *util::lock(&self.sleep_handle) = Some(handle);
    }

    /// Puts back a saved queue at the same moment; preloads paused so Play is instant.
    pub async fn restore(self: &Arc<Self>, tracks: Vec<Track>, index: i32, position_seconds: f64, autoplay: bool, preload: bool) {
        if tracks.is_empty() {
            return;
        }
        // Saved queue.pos is a text file: a hand-edited NaN/inf must not poison state.
        let position_seconds = sanitize_position(position_seconds);
        let i = index.clamp(0, tracks.len() as i32 - 1);
        let duration = tracks[i as usize].duration_ms_value().map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
        {
            let mut g = util::lock(&self.inner);
            g.queue = tracks;
            // A restored queue is not shuffled and has no radio seed; stale
            // shuffle/radio state from the replaced queue must not leak in.
            g.unshuffled = None;
            g.radio = None;
            // A radio fill still waiting for the network belongs to the replaced queue.
            g.radio_version = g.radio_version.wrapping_add(1);
            g.radio_filling = false;
            g.queue_version = g.queue_version.wrapping_add(1);
            g.index = i;
            g.duration_seconds = duration;
            g.position_seconds = position_seconds;
        }
        self.emit_state().await;
        if autoplay || preload {
            self.load(position_seconds, autoplay, true).await;
        }
    }

    pub async fn restore_saved(self: &Arc<Self>, preload: bool) -> bool {
        let settings = self.settings.snapshot();
        if !settings.persistent_queue {
            return false;
        }
        let saved = match self.queue_saver.load_saved() {
            Some(s) if !s.queue.is_empty() => s,
            _ => return false,
        };
        let autoplay = saved.playing && settings.resume_on_start;
        self.restore(saved.queue, saved.index, saved.position, autoplay, preload).await;
        true
    }

    pub async fn close(self: &Arc<Self>) {
        {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            g.closed = true;
            g.current_stream = None;
            g.generation = g.generation.wrapping_add(1);
        }
        if let Some(h) = util::lock(&self.load_handle).take() {
            h.abort();
        }
        if let Some(h) = util::lock(&self.sleep_handle).take() {
            h.abort();
        }
        if let Some(h) = util::lock(&self.seek_handle).take() {
            h.abort();
        }
        if let Some(h) = util::lock(&self.media_release_handle).take() {
            h.abort();
        }
        self.flush_listening();
        let persistent_queue = self.settings.snapshot().persistent_queue;
        {
            let g = util::lock(&self.inner);
            self.persist_queue(&g, persistent_queue);
        }
        self.queue_saver.flush();
        self.resolver.close();
        let mpv = self.mpv.clone();
        let _ = tokio::task::spawn_blocking(move || mpv.close()).await;
    }

    // ---- loading and recovery ----

    fn flush_listening(self: &Arc<Self>) {
        let (track, ms) = {
            let mut g = util::lock(&self.inner);
            let t = g.listened_track.take();
            let ms = g.listened_ms;
            g.listened_ms = 0;
            (t, ms)
        };
        if let (Some(t), ms) = (track, ms) {
            if ms > 0 {
                self.library.record_play(&t, ms);
            }
        }
    }

    async fn load(self: &Arc<Self>, start_seconds: f64, autoplay: bool, fresh: bool) {
        let start_seconds = sanitize_position(start_seconds);
        let persistent_queue = self.settings.snapshot().persistent_queue;
        let (track, generation, had_stream, previous_listened, clear_ab) = {
            let mut g = util::lock(&self.inner);
            if g.closed {
                return;
            }
            g.generation = g.generation.wrapping_add(1);
            let generation = g.generation;
            let Some(track) = g.current() else { return };
            let mut previous_listened: Option<(Track, i64)> = None;
            let mut clear_ab = false;
            if g.listened_track.as_ref().map(|t| &t.id) != Some(&track.id) {
                // Flush the previous song after dropping the lock (record_play takes the library lock).
                previous_listened = g.listened_track.take().map(|t| (t, g.listened_ms));
                g.listened_track = Some(track.clone());
                g.listened_ms = 0;
                // A-B loop belongs to one song. The mpv props are cleared after
                // the lock drops (blocking FFI under the lock stalls the event
                // consumer, and ensure_started may join the start thread).
                if g.ab_a.is_some() || g.ab_b.is_some() {
                    g.ab_a = None;
                    g.ab_b = None;
                    clear_ab = true;
                }
            }
            g.last_position = start_seconds;
            g.position_seconds = start_seconds;
            g.want_playing = autoplay;
            g.recovering = false;
            g.file_ready = false;
            g.pending_seek = None;
            g.seeking = false;
            g.skip_segments = Vec::new();
            let had = g.current_stream.is_some();
            g.current_stream = None;
            if fresh {
                g.retries.reset();
                g.fallbacks.reset();
            }
            let tid = track.id.clone();
            g.retries.on_media_transition(Some(&tid));
            g.fallbacks.on_media_transition(Some(&tid));
            g.buffering = true;
            g.playing = autoplay;
            g.error = None;
            g.waiting_for_network = false;
            g.duration_seconds = track.duration_ms_value().map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
            self.persist_queue(&g, persistent_queue);
            (track, generation, had, previous_listened, clear_ab)
        };
        if let Some((prev, ms)) = previous_listened {
            if ms > 0 {
                self.library.record_play(&prev, ms);
            }
        }
        if clear_ab || had_stream {
            let mpv = self.mpv.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if clear_ab {
                    mpv.set("ab-loop-a", "no");
                    mpv.set("ab-loop-b", "no");
                }
                if had_stream {
                    mpv.stop();
                }
            })
            .await;
        }
        if let Some(h) = util::lock(&self.load_handle).take() {
            h.abort();
        }
        // Skipping fast through a list: only the song it stops on gets a resolve run.
        let now = util::now_ms();
        let skipping_fast = {
            let mut g = util::lock(&self.inner);
            let was = now - g.last_load_at_ms < FAST_SKIP_MS;
            g.last_load_at_ms = now;
            was
        };
        self.emit_state().await;
        let owner = self.clone();
        let handle = tauri::async_runtime::spawn(async move {
            if skipping_fast {
                tokio::time::sleep(std::time::Duration::from_millis(FAST_SKIP_MS as u64)).await;
            }
            let stream = match owner.resolver.resolve(&track, false).await {
                Ok(s) => s,
                Err(e) => {
                    let current = {
                        let g = util::lock(&owner.inner);
                        !g.closed && g.generation == generation
                    };
                    if !current {
                        return;
                    }
                    log::warn("Player", &format!("Could not resolve {}: {e}", track.id));
                    let kind = if e == NO_ANSWER_MSG || !online().await {
                        FailureKind::Network
                    } else {
                        FailureKind::Source
                    };
                    let _ = owner.events_tx.send(PlayerEvent::Failure {
                        generation,
                        kind,
                        message: Some(e),
                        reject_stream: true,
                    });
                    return;
                }
            };
            let mpv_failure = owner.mpv_failure();
            let loaded_state = {
                let mut g = util::lock(&owner.inner);
                if g.closed || g.generation != generation {
                    return;
                }
                if let Some(f) = mpv_failure {
                    g.buffering = false;
                    g.playing = false;
                    g.error = Some(f);
                    None
                } else {
                    g.current_stream = Some(stream.clone());
                    g.source = Some(stream.source);
                    Some((g.want_playing, g.position_seconds))
                }
            };
            let Some((want, position)) = loaded_state else {
                owner.emit_state().await;
                return;
            };
            if stream.source != StreamSource::Saavn {
                owner.load_segments(&track, generation);
            }
            {
                let mpv = owner.mpv.clone();
                let _ = tokio::task::spawn_blocking(move || mpv.set_paused(!want)).await;
            }
            {
                let mut g = util::lock(&owner.inner);
                g.last_position = position;
            }
            let load_result = owner.mpv_load(&stream, position).await;
            if let Err(e) = load_result {
                let still_current = {
                    let g = util::lock(&owner.inner);
                    !g.closed && g.generation == generation
                };
                if still_current {
                    let _ = owner.events_tx.send(PlayerEvent::Failure {
                        generation,
                        kind: FailureKind::Source,
                        message: Some(e),
                        reject_stream: true,
                    });
                }
                return;
            }
            owner.emit_state().await;
            if want {
                owner.prefetch_next().await;
            }
        });
        *util::lock(&self.load_handle) = Some(handle);
    }

    fn load_segments(self: &Arc<Self>, track: &Track, generation: u64) {
        let extra = self.settings.snapshot().extra;
        if !extra.get("sponsorBlockEnabled").and_then(|v| v.as_bool()).unwrap_or(false) {
            return;
        }
        let categories = extra.get("sponsorBlockCategories").and_then(|v| v.as_str())
            .unwrap_or("sponsor,selfpromo,intro,outro,music_offtopic").to_string();
        let (owner, id) = (self.clone(), track.id.clone());
        tauri::async_runtime::spawn(async move {
            let found = crate::lyrics::sponsor_segments(&owner.http, &id, &categories).await;
            let mut g = util::lock(&owner.inner);
            if g.generation == generation {
                g.skip_segments = found;
            }
        });
    }

    fn mpv_failure(self: &Arc<Self>) -> Option<String> {
        self.mpv.failure()
    }

    async fn mpv_load(self: &Arc<Self>, stream: &Stream, position: f64) -> Result<(), String> {
        let mpv = self.mpv.clone();
        let stream = stream.clone();
        match tokio::task::spawn_blocking(move || mpv.load(&stream.url, position, &stream.headers)).await {
            Ok(result) => result,
            Err(e) => Err(format!("mpv load task failed: {e}")),
        }
    }

    async fn on_failure(self: &Arc<Self>, failure: FailureKind, message: Option<String>, reject_stream: bool) {
        let (track, stream, generation, want_playing) = {
            let mut g = util::lock(&self.inner);
            g.stable_ms = 0;
            let track = g.current();
            let stream = g.current_stream.clone();
            let gen = g.generation;
            let want = g.want_playing;
            (track, stream, gen, want)
        };
        let Some(track) = track else { return };
        // Paused or only getting ready: nobody waits for sound; next Play loads again.
        if !want_playing {
            if let Some(s) = &stream {
                if reject_stream {
                    self.resolver.reject(&track, s);
                }
            }
            {
                let mut g = util::lock(&self.inner);
                // The user may have skipped during the reject above; a stale
                // failure must not clear the new song's stream/state.
                if g.generation == generation {
                    g.current_stream = None;
                    g.buffering = false;
                }
            }
            self.emit_state().await;
            return;
        }
        {
            let mut g = util::lock(&self.inner);
            if g.generation == generation {
                g.recovering = true;
            }
        }
        // No connection is nobody's fault: nothing rejected or spent; resumes when back.
        let saved_file = stream.as_ref().map(|s| std::path::Path::new(&s.url).is_file()).unwrap_or(false);
        if !track.is_local() && !saved_file && !online().await {
            log::warn("Player", &format!("No connection; waiting to resume {}", track.id));
            {
                let mut g = util::lock(&self.inner);
                if g.generation == generation {
                    g.buffering = true;
                    g.waiting_for_network = true;
                }
            }
            self.emit_state().await;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(NETWORK_POLL_MS)).await;
                let stop = {
                    let g = util::lock(&self.inner);
                    g.closed || g.generation != generation
                };
                if stop {
                    return;
                }
                if online().await {
                    break;
                }
            }
            let current_gen = util::lock(&self.inner).generation;
            if current_gen == generation {
                let pos = util::lock(&self.inner).position_seconds;
                self.load(pos, want_playing, false).await;
            }
            return;
        }
        if let Some(s) = &stream {
            if reject_stream {
                self.resolver.reject(&track, s);
            }
        }
        let recovery = {
            let mut g = util::lock(&self.inner);
            let fallback_allowed = !track.is_saavn()
                && !track.is_local()
                && self.settings.snapshot().smart_fallback;
            let Inner { retries, fallbacks, .. } = &mut *g;
            choose_recovery(failure, &track.id, fallback_allowed, retries, fallbacks)
        };
        log::warn(
            "Player",
            &format!("Playback failure for {} ({failure:?}: {}) -> {recovery:?}", track.id, message.as_deref().unwrap_or("")),
        );
        match recovery {
            Recovery::Retry => {
                let attempts = util::lock(&self.inner).retries.attempts.max(1) as u64;
                tokio::time::sleep(std::time::Duration::from_millis(RECOVERY_DELAY_MS * attempts * attempts)).await;
                let still_current = { util::lock(&self.inner).generation == generation };
                if still_current {
                    let pos = { util::lock(&self.inner).position_seconds };
                    self.load(pos, want_playing, false).await;
                }
            }
            Recovery::Fallback => {
                tokio::time::sleep(std::time::Duration::from_millis(RECOVERY_DELAY_MS)).await;
                let still_current = { util::lock(&self.inner).generation == generation };
                if still_current {
                    self.resolver.force_fallback(&track.id, failure == FailureKind::Source);
                    let pos = { util::lock(&self.inner).position_seconds };
                    self.load(pos, want_playing, false).await;
                }
            }
            Recovery::None => {
                {
                    let mut g = util::lock(&self.inner);
                    // online() above can take seconds; if the user skipped
                    // meanwhile, the new song must not inherit this error.
                    if g.generation == generation {
                        g.recovering = false;
                        g.buffering = false;
                        g.playing = false;
                        g.error = message.or_else(|| Some("Playback failed".to_string()));
                    }
                }
                self.emit_state().await;
            }
        }
    }

    async fn on_track_finished(self: &Arc<Self>) {
        enum Act {
            Load,
            AfterQueue,
        }
        let act = {
            let mut g = util::lock(&self.inner);
            if let Some(i) = next_index(g.index, g.queue.len(), self.settings.repeat_mode(), true) {
                g.index = i as i32;
                Act::Load
            } else {
                Act::AfterQueue
            }
        };
        match act {
            Act::Load => {
                self.persist_and_emit_quick().await;
                self.load(0.0, true, true).await;
            }
            Act::AfterQueue => self.continue_after_queue().await,
        }
    }

    async fn continue_after_queue(self: &Arc<Self>) {
        let (generation, version, last) = {
            let g = util::lock(&self.inner);
            (g.generation, g.queue_version, g.current())
        };
        // The music goes on with songs related to the last one.
        if let Some(last) = last.filter(|t| k4_core::youtube::is_valid_youtube_id(&t.id)) {
            let mut radio = Radio::new(RadioSeed { video_id: Some(last.id), ..RadioSeed::default() });
            let mut more = radio.next(&self.innertube).await;
            if more.is_empty() {
                // One failed lookup (a network blip) must not end the music.
                tokio::time::sleep(std::time::Duration::from_millis(RADIO_RETRY_MS)).await;
                more = radio.next(&self.innertube).await;
            }
            let shuffle = self.settings.snapshot().shuffle_enabled;
            let continued = {
                let mut g = util::lock(&self.inner);
                if g.closed || g.generation != generation || g.queue_version != version {
                    return; // the user picked something else meanwhile
                }
                let added = append_radio(&mut g, more, shuffle);
                if added {
                    g.index += 1;
                    g.radio = Some(radio);
                    g.radio_version = g.radio_version.wrapping_add(1);
                    g.radio_filling = false;
                }
                added
            };
            if continued {
                self.changed().await;
                self.load(0.0, true, true).await;
                return;
            }
        }
        // Nothing to add: rewind to the first song and pause (Android behaviour).
        {
            let mut g = util::lock(&self.inner);
            // Check generation and mutate index in the same critical section:
            // the old order mutated index unconditionally, then checked — a
            // load landing in between left index=0 pointing at the wrong song.
            if g.closed || g.generation != generation || g.queue_version != version || g.queue.is_empty() {
                return;
            }
            g.index = 0;
        }
        self.load(0.0, false, true).await;
    }

    async fn persist_and_emit_quick(self: &Arc<Self>) {
        let persistent_queue = self.settings.snapshot().persistent_queue;
        {
            let g = util::lock(&self.inner);
            self.persist_queue(&g, persistent_queue);
        }
        self.emit_state().await;
    }

    // ---- mpv event handling (serial consumer task) ----

    /// Generation guard: events for a song that is no longer current are dropped.
    fn event_current(self: &Arc<Self>, generation_at_dispatch: u64) -> bool {
        let g = util::lock(&self.inner);
        !g.closed && g.current_stream.is_some() && g.generation == generation_at_dispatch
    }

    async fn on_tick(self: &Arc<Self>, seconds: f64) {
        // A NaN/inf time-pos (unloaded mpv) would poison position/listened
        // accounting and emit invalid JSON numbers to the UI.
        if !seconds.is_finite() {
            return;
        }
        enum Act {
            Skip,
            Seek(f64),
            Normal,
        }
        let act = {
            let mut g = util::lock(&self.inner);
            if g.closed || g.current_stream.is_none() || g.seeking {
                Act::Skip
            } else if let Some((_, end)) = g
                .skip_segments
                .iter()
                .find(|(start, end)| seconds >= *start && seconds < end - 0.5)
                .cloned()
            {
                g.last_position = end;
                g.position_seconds = end;
                Act::Seek(end)
            } else {
                Act::Normal
            }
        };
        match act {
            Act::Skip => return,
            Act::Seek(end) => {
                let mpv = self.mpv.clone();
                let _ = tokio::task::spawn_blocking(move || mpv.seek(end)).await;
                return;
            }
            Act::Normal => {}
        }
        let mut save_pos: Option<(i32, f64, bool)> = None;
        let emit;
        {
            let mut g = util::lock(&self.inner);
            let step = seconds - g.last_position;
            if step > 0.0 && step < 1.5 && g.playing {
                let ms = (step * 1000.0) as i64;
                g.listened_ms += ms;
                g.stable_ms += ms;
                if g.stable_ms >= RETRIES_BACK_AFTER_MS {
                    g.retries.reset();
                    g.fallbacks.reset();
                    g.audio_retries = 0;
                    g.stable_ms = 0;
                }
            }
            g.last_position = seconds;
            g.position_seconds = seconds;
            // Four updates a second are plenty for the clock, seek bar and lyrics; mpv sends ~50
            // and each one wakes both pages.
            let quarter = (seconds * 4.0) as i64;
            emit = quarter != g.emitted_quarter;
            g.emitted_quarter = quarter;
            if (seconds - g.last_saved_position).abs() >= 5.0 {
                g.last_saved_position = seconds;
                save_pos = Some((g.index, seconds, g.want_playing));
            }
        }
        if let Some((idx, pos, playing)) = save_pos {
            self.queue_saver.save_position(idx, pos, playing);
        }
        if !emit {
            return;
        }
        self.emit(
            "player://position",
            serde_json::json!({
                "positionSeconds": seconds,
                "durationSeconds": util::lock(&self.inner).duration_seconds,
            }),
        );
    }

    async fn on_loaded(self: &Arc<Self>) {
        let track = {
            let mut g = util::lock(&self.inner);
            if g.closed || g.current_stream.is_none() {
                return;
            }
            g.file_ready = true;
            g.buffering = false;
            g.error = None;
            let pending = g.pending_seek.take();
            let track = g.current();
            (pending, track)
        };
        let (pending, track) = track;
        if let Some(t) = track {
            self.library.record_start(&t);
        }
        if let Some(pos) = pending {
            self.seek_now(pos).await;
        }
        self.emit_state().await;
        self.prefetch_next().await;
        let owner = self.clone();
        tauri::async_runtime::spawn(async move { owner.fill_radio().await });
    }

    async fn on_audio_output_failed(self: &Arc<Self>) {
        let now = util::now_ms();
        let should_recover = {
            let mut g = util::lock(&self.inner);
            if now - g.last_audio_recovery_ms < 5_000 {
                false
            } else {
                g.last_audio_recovery_ms = now;
                true
            }
        };
        if !should_recover {
            return;
        }
        let device = self.settings.snapshot().audio_device;
        if device != "auto" {
            log::warn("Player", &format!("Audio output {device} failed; using the Windows default"));
            self.settings.put_one("audioDevice", serde_json::json!("auto"));
            let mpv = self.mpv.clone();
            let _ = tokio::task::spawn_blocking(move || mpv.set_audio_device("auto")).await;
            crate::notice("The chosen speaker is gone. Playing on the Windows default now.");
        } else {
            log::warn("Player", "Default audio output failed; reopening it");
            let mpv = self.mpv.clone();
            let _ = tokio::task::spawn_blocking(move || mpv.reload_audio()).await;
        }
    }

    async fn on_ended(self: &Arc<Self>, error: Option<String>, generation: u64) {
        if !self.event_current(generation) {
            return;
        }
        if let Some(err) = error {
            if err.to_lowercase().contains("audio output") {
                let retry = {
                    let mut g = util::lock(&self.inner);
                    g.audio_retries += 1;
                    g.audio_retries
                };
                if retry > MAX_AUDIO_RETRIES {
                    {
                        let mut g = util::lock(&self.inner);
                        g.buffering = false;
                        g.playing = false;
                        g.error = Some(err);
                    }
                    self.emit_state().await;
                    return;
                }
                let mpv = self.mpv.clone();
                let _ = tokio::task::spawn_blocking(move || mpv.reload_audio()).await;
                tokio::time::sleep(std::time::Duration::from_millis(
                    RECOVERY_DELAY_MS * (retry as u64) * (retry as u64),
                ))
                .await;
                if self.event_current(generation) {
                    let (pos, want) = {
                        let g = util::lock(&self.inner);
                        (g.last_position, g.want_playing)
                    };
                    self.load(pos, want, false).await;
                }
                return;
            }
            self.on_failure(FailureKind::Source, Some(err), true).await;
            return;
        }
        // A stream the server cut off reads as a normal end: resume instead of moving on.
        let (duration, last_position) = {
            let g = util::lock(&self.inner);
            (g.duration_seconds, g.last_position)
        };
        if duration > 0.0 && last_position < duration - EARLY_END_SECONDS {
            log::warn(
                "Player",
                &format!(
                    "Stream ended early at {}s of {}s; resuming",
                    last_position as i64, duration as i64
                ),
            );
            self.on_failure(FailureKind::Network, Some("Stream ended early".to_string()), true)
                .await;
            return;
        }
        if self.event_current(generation) {
            self.on_track_finished().await;
        }
    }

    // No clone_player helper: every Player method that spawns takes
    // `self: &Arc<Self>`, so `self.clone()` is a plain safe Arc clone.
}

enum NextAction {
    Load,
    AfterQueue,
}

/// Adds a radio's songs that are not queued yet and forgets long-played ones. True when any were new.
fn append_radio(g: &mut Inner, more: Vec<Track>, shuffle: bool) -> bool {
    let mut known: std::collections::HashSet<String> = g.queue.iter().map(|t| t.id.clone()).collect();
    let mut fresh: Vec<Track> = more.into_iter().filter(|t| known.insert(t.id.clone())).collect();
    if fresh.is_empty() {
        return false;
    }
    if shuffle {
        shuffle_tracks(&mut fresh);
    }
    let index = g.index.max(0) as usize;
    if g.queue.len() + fresh.len() > MAX_QUEUE && index > KEEP_PLAYED {
        let dropped: Vec<Track> = g.queue.drain(..index - KEEP_PLAYED).collect();
        g.index = KEEP_PLAYED as i32;
        if let Some(u) = g.unshuffled.as_mut() {
            u.retain(|t| !dropped.contains(t));
        }
    }
    if let Some(u) = g.unshuffled.as_mut() {
        u.extend(fresh.clone());
    }
    g.queue.extend(fresh);
    true
}

fn shuffle_tracks(tracks: &mut [Track]) {
    // Fisher–Yates with a time+counter-seeded xorshift (no rand dep for one shuffle).
    // The counter keeps same-millisecond shuffles distinct; the nonzero guard
    // keeps a pre-epoch clock (now_ms == 0, seed mixing to 0) from freezing
    // the xorshift at 0 (every swap index 0 — a rotation, not a shuffle).
    static SHUFFLE_COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = SHUFFLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut state = ((util::now_ms() as u64).wrapping_mul(0x2545F4914F6CDD1D))
        ^ n.wrapping_mul(0x9E3779B97F4A7C15)
        ^ 0x2545F4914F6CDD1D;
    if state == 0 {
        state = 0x2545F4914F6CDD1D;
    }
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let n = tracks.len();
    if n < 2 {
        return;
    }
    for i in (1..n).rev() {
        let j = (next() % ((i + 1) as u64)) as usize;
        tracks.swap(i, j);
    }
}

/// Port of Kotlin `AudioEffects.chain()`: the mpv `af` value for the settings in
/// `extra` (Kotlin's settings keys, preserved verbatim by `SettingsStore`; `""` = no
/// processing). Absent `volumeNormalization` is true (the Kotlin default) — every other
/// key defaults off/neutral, exactly as in Kotlin. Float math is f32 like Kotlin's.
fn audio_filter_chain(extra: &serde_json::Map<String, serde_json::Value>) -> String {
    const BANDS: [i32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    let get_bool = |key: &str, default: bool| extra.get(key).and_then(|v| v.as_bool()).unwrap_or(default);
    let get_int = |key: &str| {
        extra
            .get(key)
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
            .unwrap_or(0)
    };
    let fmt = |v: f32| format!("{v:.2}");
    let mut lavfi: Vec<String> = Vec::new();
    let eq_enabled = get_bool("equalizerEnabled", false);
    if eq_enabled {
        let gains_text = extra.get("equalizerGains").and_then(|v| v.as_str()).unwrap_or("0,0,0,0,0,0,0,0,0,0");
        // Kotlin mapNotNull(toFloatOrNull): unparseable tokens are dropped; a size
        // other than the band count falls back to Flat (all zeros).
        let mut gains: Vec<f32> = gains_text
            .split(',')
            .filter_map(|t| t.trim().parse::<f32>().ok().filter(|g| g.is_finite()).map(|g| g.clamp(-12.0, 12.0)))
            .collect();
        if gains.len() != BANDS.len() {
            gains = vec![0.0; BANDS.len()];
        }
        for (i, g) in gains.iter().enumerate() {
            if *g != 0.0 {
                lavfi.push(format!("equalizer=f={}:width_type=o:width=1:g={}", BANDS[i], fmt(*g)));
            }
        }
    }
    let bass = get_int("bassBoost");
    if bass > 0 {
        lavfi.push(format!("bass=g={}:f=100:width_type=s:width=0.6", fmt(bass as f32 * 0.12)));
    }
    let wide = get_int("wideStage");
    if wide > 0 {
        lavfi.push(format!("extrastereo=m={}", fmt(1.0 + wide as f32 / 100.0 * 1.5)));
    }
    match extra.get("reverb").and_then(|v| v.as_str()) {
        Some("SmallRoom") => lavfi.push("aecho=0.8:0.7:40:0.25".to_string()),
        Some("LargeHall") => lavfi.push("aecho=0.8:0.85:70|130:0.3|0.2".to_string()),
        _ => {}
    }
    if get_bool("volumeNormalization", true) {
        lavfi.push("dynaudnorm=f=150:g=15:m=10:p=0.95:r=0.9".to_string());
    }
    if get_bool("skipSilence", false) {
        lavfi.push("silenceremove=start_periods=1:start_threshold=-50dB:stop_periods=-1:stop_duration=1.5:stop_threshold=-50dB".to_string());
    }
    // Boosted bands and bass add up above full scale and would crackle: a limiter at the very end keeps them clean.
    if eq_enabled || bass > 0 || wide > 0 {
        lavfi.push("alimiter=limit=0.95:level=0".to_string());
    }
    let mut filters: Vec<String> = lavfi.iter().map(|f| format!("lavfi=[{f}]")).collect();
    let pitch = extra.get("pitch").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
    if pitch != 1.0 {
        filters.push(format!("rubberband=pitch-scale={}", fmt(pitch)));
    }
    filters.join(",")
}

/// A start/seek position that is safe to store and emit: finite, >= 0.
fn sanitize_position(seconds: f64) -> f64 {
    if seconds.is_finite() { seconds.max(0.0) } else { 0.0 }
}

/// Seek target, or None for non-finite input (ignored outright — seeking to
/// 0 on garbage input would restart the song unexpectedly).
fn seek_target(seconds: f64) -> Option<f64> {
    seconds.is_finite().then(|| seconds.max(0.0))
}

/// Sleep-timer deadline with saturating math (minutes is clamped by the
/// command layer, but this fn must not overflow-panic on any i64 input).
fn sleep_deadline(now_ms: i64, minutes: i64) -> i64 {
    now_ms.saturating_add(minutes.saturating_mul(60_000))
}

async fn online() -> bool {
    // Any of several hosts: one blocked service must not look like no internet (Kotlin).
    for host in ["music.youtube.com", "www.jiosaavn.com", "one.one.one.one"] {
        let fut = tokio::net::TcpStream::connect((host, 443));
        if let Ok(Ok(_)) = tokio::time::timeout(std::time::Duration::from_secs(3), fut).await {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_next_uses_the_same_wrap_and_repeat_rules_as_playback() {
        assert_eq!(next_index(0, 3, RepeatMode::Off, true), Some(1));
        assert_eq!(next_index(2, 3, RepeatMode::Off, true), None);
        assert_eq!(next_index(2, 3, RepeatMode::All, true), Some(0));
        assert_eq!(next_index(1, 3, RepeatMode::One, true), Some(1));
        assert_eq!(next_index(1, 3, RepeatMode::One, false), Some(2));
        assert_eq!(next_index(-1, 0, RepeatMode::All, true), None);
    }

    #[test]
    fn recovery_budgets_match_kotlin() {
        // Network failure: retry first.
        let mut r = PlaybackRetryBudget::new(2);
        let mut f = PlaybackRetryBudget::new(1);
        assert_eq!(choose_recovery(FailureKind::Network, "a", true, &mut r, &mut f), Recovery::Retry);
        // Source failure with attempts==0 also retries once (fresh URL), then fallback, then retry, then none.
        let mut r = PlaybackRetryBudget::new(2);
        let mut f = PlaybackRetryBudget::new(1);
        assert_eq!(choose_recovery(FailureKind::Source, "a", true, &mut r, &mut f), Recovery::Retry);
        assert_eq!(choose_recovery(FailureKind::Source, "a", true, &mut r, &mut f), Recovery::Fallback);
        assert_eq!(choose_recovery(FailureKind::Source, "a", true, &mut r, &mut f), Recovery::Retry);
        assert_eq!(choose_recovery(FailureKind::Source, "a", true, &mut r, &mut f), Recovery::None);
        // No fallback allowed: retries only.
        let mut r = PlaybackRetryBudget::new(2);
        let mut f = PlaybackRetryBudget::new(1);
        assert_eq!(choose_recovery(FailureKind::Source, "a", false, &mut r, &mut f), Recovery::Retry);
        assert_eq!(choose_recovery(FailureKind::Source, "a", false, &mut r, &mut f), Recovery::Retry);
        assert_eq!(choose_recovery(FailureKind::Source, "a", false, &mut r, &mut f), Recovery::None);
        // Media transition resets the budget.
        let mut r = PlaybackRetryBudget::new(2);
        assert!(r.try_acquire("a"));
        assert!(r.try_acquire("a"));
        assert!(!r.try_acquire("a"));
        assert!(r.try_acquire("b"));
    }

    #[test]
    fn queue_saver_offer_take_never_strands_a_pending_save() {
        let saved = |index: i32| SavedQueue {
            queue: Vec::new(),
            index,
            position: 0.0,
            playing: false,
        };
        let mut st = QueueSaverState::default();
        // First offer spawns the loop; while it runs, later offers just replace the value.
        assert!(st.offer(saved(1)));
        assert!(!st.offer(saved(2)));
        // Loop takes the newest value and stays scheduled.
        assert_eq!(st.take().map(|s| s.index), Some(2));
        assert!(st.scheduled);
        assert!(!st.offer(saved(3)));
        assert_eq!(st.take().map(|s| s.index), Some(3));
        // Empty take clears `scheduled` under the same lock…
        assert!(st.take().is_none());
        assert!(!st.scheduled);
        // …so the next offer spawns again instead of depending on a dying loop.
        assert!(st.offer(saved(4)));
        assert_eq!(st.take().map(|s| s.index), Some(4));
    }

    #[test]
    fn position_sanitizers_reject_non_finite() {
        assert_eq!(sanitize_position(12.5), 12.5);
        assert_eq!(sanitize_position(-2.0), 0.0);
        assert_eq!(sanitize_position(f64::NAN), 0.0);
        assert_eq!(sanitize_position(f64::INFINITY), 0.0);
        assert_eq!(seek_target(3.0), Some(3.0));
        assert_eq!(seek_target(-1.0), Some(0.0));
        assert_eq!(seek_target(f64::NAN), None);
        assert_eq!(seek_target(f64::NEG_INFINITY), None);
    }

    #[test]
    fn sleep_deadline_saturates_instead_of_overflowing() {
        assert_eq!(sleep_deadline(1_000, 5), 301_000);
        assert_eq!(sleep_deadline(i64::MAX, 5), i64::MAX);
        assert_eq!(sleep_deadline(0, i64::MAX), i64::MAX);
        assert_eq!(sleep_deadline(i64::MIN, i64::MAX), -1, "saturating mul then saturating add, no panic");
    }

    #[test]
    fn audio_filter_chain_matches_kotlin() {
        use serde_json::json;
        // Table-driven against Kotlin AudioEffects.chain() (Settings.kt defaults:
        // volumeNormalization true, everything else off/neutral).
        let chain = |v: serde_json::Value| {
            let obj = v.as_object().expect("object").clone();
            audio_filter_chain(&obj)
        };
        let norm = "lavfi=[dynaudnorm=f=150:g=15:m=10:p=0.95:r=0.9]";
        let cases: Vec<(serde_json::Value, &str)> = vec![
            // Absent volumeNormalization defaults true (Kotlin Settings.kt:167).
            (json!({}), norm),
            (json!({"volumeNormalization": false}), ""),
            (json!({"volumeNormalization": true}), norm),
            // EQ enabled but Flat gains: no bands, still the limiter.
            (
                json!({"equalizerEnabled": true, "volumeNormalization": false}),
                "lavfi=[alimiter=limit=0.95:level=0]",
            ),
            // "Bass" preset gains from AudioEffects.presets.
            (
                json!({"equalizerEnabled": true, "equalizerGains": "5,4,3,1,0,0,0,0,0,0", "volumeNormalization": false}),
                "lavfi=[equalizer=f=31:width_type=o:width=1:g=5.00],lavfi=[equalizer=f=62:width_type=o:width=1:g=4.00],lavfi=[equalizer=f=125:width_type=o:width=1:g=3.00],lavfi=[equalizer=f=250:width_type=o:width=1:g=1.00],lavfi=[alimiter=limit=0.95:level=0]",
            ),
            // Wrong band count falls back to Flat (spaces are trimmed on parse).
            (
                json!({"equalizerEnabled": true, "equalizerGains": "1,2,3", "volumeNormalization": false}),
                "lavfi=[alimiter=limit=0.95:level=0]",
            ),
            (
                json!({"equalizerEnabled": true, "equalizerGains": " 5 , 4 ,3,1,0,0,0,0,0,0", "volumeNormalization": false}),
                "lavfi=[equalizer=f=31:width_type=o:width=1:g=5.00],lavfi=[equalizer=f=62:width_type=o:width=1:g=4.00],lavfi=[equalizer=f=125:width_type=o:width=1:g=3.00],lavfi=[equalizer=f=250:width_type=o:width=1:g=1.00],lavfi=[alimiter=limit=0.95:level=0]",
            ),
            // EQ off ignores gains entirely (and adds no limiter).
            (
                json!({"equalizerGains": "5,4,3,1,0,0,0,0,0,0", "volumeNormalization": false}),
                "",
            ),
            (
                json!({"bassBoost": 50, "volumeNormalization": false}),
                "lavfi=[bass=g=6.00:f=100:width_type=s:width=0.6],lavfi=[alimiter=limit=0.95:level=0]",
            ),
            (json!({"bassBoost": -10, "volumeNormalization": false}), ""),
            (
                json!({"wideStage": 50, "volumeNormalization": false}),
                "lavfi=[extrastereo=m=1.75],lavfi=[alimiter=limit=0.95:level=0]",
            ),
            (
                json!({"reverb": "SmallRoom", "volumeNormalization": false}),
                "lavfi=[aecho=0.8:0.7:40:0.25]",
            ),
            (
                json!({"reverb": "LargeHall", "volumeNormalization": false}),
                "lavfi=[aecho=0.8:0.85:70|130:0.3|0.2]",
            ),
            (json!({"reverb": "None", "volumeNormalization": false}), ""),
            (json!({"reverb": "Bathroom", "volumeNormalization": false}), ""),
            (
                json!({"skipSilence": true, "volumeNormalization": false}),
                "lavfi=[silenceremove=start_periods=1:start_threshold=-50dB:stop_periods=-1:stop_duration=1.5:stop_threshold=-50dB]",
            ),
            // Pitch alone: no lavfi wrapper, no limiter.
            (json!({"pitch": 1.05, "volumeNormalization": false}), "rubberband=pitch-scale=1.05"),
            (json!({"pitch": 1.0, "volumeNormalization": false}), ""),
            (
                json!({"pitch": 0.5, "volumeNormalization": false}),
                "rubberband=pitch-scale=0.50",
            ),
            // Full chain, in Kotlin's order.
            (
                json!({
                    "equalizerEnabled": true, "equalizerGains": "5,0,0,0,0,0,0,0,0,-1.5",
                    "bassBoost": 25, "wideStage": 20, "reverb": "LargeHall",
                    "volumeNormalization": true, "skipSilence": true, "pitch": 0.95
                }),
                "lavfi=[equalizer=f=31:width_type=o:width=1:g=5.00],lavfi=[equalizer=f=16000:width_type=o:width=1:g=-1.50],lavfi=[bass=g=3.00:f=100:width_type=s:width=0.6],lavfi=[extrastereo=m=1.30],lavfi=[aecho=0.8:0.85:70|130:0.3|0.2],lavfi=[dynaudnorm=f=150:g=15:m=10:p=0.95:r=0.9],lavfi=[silenceremove=start_periods=1:start_threshold=-50dB:stop_periods=-1:stop_duration=1.5:stop_threshold=-50dB],lavfi=[alimiter=limit=0.95:level=0],rubberband=pitch-scale=0.95",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(chain(input.clone()), expected, "input: {input}");
        }
    }

    #[test]
    fn shuffle_preserves_every_track_exactly_once() {
        let mut tracks: Vec<Track> = (0..50).map(|i| Track::new(format!("vid_{i}"), "T")).collect();
        let before: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        shuffle_tracks(&mut tracks);
        let mut after: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        assert_eq!(after.len(), before.len());
        after.sort();
        let mut sorted_before = before;
        sorted_before.sort();
        assert_eq!(after, sorted_before);
        // Degenerate sizes are no-ops, not panics.
        shuffle_tracks(&mut []);
        shuffle_tracks(&mut [Track::new("only", "One")]);
    }
}
