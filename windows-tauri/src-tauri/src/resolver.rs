//! The stream resolver (port of `player/StreamResolver.kt` — see API.md "Stream resolver"
//! for the exact order). Key tunables are copied: 3 h cache TTL (128 entries), 8 s whole-song
//! cap, 1.5 s slow-YouTube threshold (rust-core `SLOW_YOUTUBE_MS`), Spotify race 1.5 s grace / 6.5 s budget / 3 s preview await,
//! yt-dlp 30 s cap, 10 min network-block pause.

use crate::cache::BoundedCache;
use crate::innertube::{Innertube, NoAnswer};
use crate::library::LibraryStore;
use crate::models::{Candidate, Stream, StreamSource, Track};
use crate::paths::AppPaths;
use crate::saavn::SaavnClient;
use crate::settings::SettingsStore;
use crate::spotify;
use crate::stream_cache::StreamCache;
use crate::{log, util};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const NO_ANSWER_MSG: &str = "No connection to YouTube";
// Tunables and yt-dlp failure classification migrated to k4_core::resolver.
const PRECACHE_DELAY_MS: u64 = k4_core::resolver::PRECACHE_DELAY_MS;
const DIRECT_TIMEOUT_MS: u64 = k4_core::resolver::DIRECT_TIMEOUT_MS;
const SLOW_YOUTUBE_MS: u64 = k4_core::resolver::SLOW_YOUTUBE_MS;
const SPOTIFY_RACE_GRACE_MS: u64 = k4_core::resolver::SPOTIFY_RACE_GRACE_MS;
const SPOTIFY_RACE_BUDGET_MS: u64 = k4_core::resolver::SPOTIFY_RACE_BUDGET_MS;
const YT_DLP_TIMEOUT_S: u64 = k4_core::resolver::YT_DLP_TIMEOUT_S;
const BLOCK_PAUSE_MS: i64 = k4_core::resolver::BLOCK_PAUSE_MS;
const ALT_CLIENT: &str = "youtube:player_client=android_sdkless,web_embedded";

#[derive(Clone)]
struct CachedStream {
    stream: Stream,
    at_ms: i64,
}

pub struct StreamResolver {
    http: reqwest::Client,
    innertube: Arc<Innertube>,
    saavn: Arc<SaavnClient>,
    paths: Arc<AppPaths>,
    settings: Arc<SettingsStore>,
    library: Arc<LibraryStore>,
    stream_cache: Arc<StreamCache>,
    cache: BoundedCache<String, CachedStream>,
    flights: FlightMap,
    // Kotlin: BoundedCache(512) for both — LRU eviction, never a wholesale clear.
    direct_refused: BoundedCache<String, ()>,
    bad_files: BoundedCache<String, ()>,
    // Bounded LRU sets (were unbounded HashSets: one entry per distinct failed
    // song leaked for the whole session when its fallback never ran).
    forced: BoundedCache<String, ()>,
    stand_ins: BoundedCache<String, ()>,
    blocked_until_ms: AtomicU64,
    use_alt_client: AtomicBool,
    precache_state: Mutex<PrecacheState>,
}

struct PrecacheState {
    ids: Vec<String>,
    handle: Option<tauri::async_runtime::JoinHandle<()>>,
}

/// One shared in-flight resolution (Kotlin `Flight`): spawned once, its result is
/// broadcast over `watch` to every waiter; `waiters` counts those still interested.
struct Flight {
    handle: Option<tokio::task::JoinHandle<()>>,
    waiters: usize,
    result: tokio::sync::watch::Receiver<Option<Result<Stream, String>>>,
}

type FlightMap = Arc<Mutex<HashMap<String, Arc<Mutex<Flight>>>>>;

/// Per-caller guard: dropping it (incl. a cancelled caller future) decrements the
/// waiter count; the last waiter to leave removes the flight and aborts the task,
/// so an abandoned resolve stops (its yt-dlp child has kill_on_drop set).
struct FlightWaiter {
    flights: FlightMap,
    key: String,
    flight: Arc<Mutex<Flight>>,
}

impl Drop for FlightWaiter {
    fn drop(&mut self) {
        // Lock order (flights -> flight) matches resolve()'s join path.
        let mut flights = util::lock(&self.flights);
        let mut flight = util::lock(&self.flight);
        flight.waiters = flight.waiters.saturating_sub(1);
        if flight.waiters == 0 {
            if flights.get(&self.key).map(|f| Arc::ptr_eq(f, &self.flight)).unwrap_or(false) {
                flights.remove(&self.key);
            }
            if let Some(handle) = flight.handle.take() {
                if !handle.is_finished() {
                    handle.abort();
                }
            }
        }
    }
}

impl StreamResolver {
    pub fn new(
        http: reqwest::Client,
        innertube: Arc<Innertube>,
        saavn: Arc<SaavnClient>,
        paths: Arc<AppPaths>,
        settings: Arc<SettingsStore>,
        library: Arc<LibraryStore>,
        stream_cache: Arc<StreamCache>,
    ) -> StreamResolver {
        StreamResolver {
            http,
            innertube,
            saavn,
            paths,
            settings,
            library,
            stream_cache,
            cache: BoundedCache::new(128),
            flights: Arc::new(Mutex::new(HashMap::new())),
            direct_refused: BoundedCache::new(512),
            bad_files: BoundedCache::new(512),
            forced: BoundedCache::new(512),
            stand_ins: BoundedCache::new(512),
            blocked_until_ms: AtomicU64::new(0),
            use_alt_client: AtomicBool::new(false),
            precache_state: Mutex::new(PrecacheState {
                ids: Vec::new(),
                handle: None,
            }),
        }
    }

    pub fn close(&self) {
        let mut g = util::lock(&self.precache_state);
        if let Some(h) = g.handle.take() {
            h.abort();
        }
    }

    pub fn forget(&self, id: &str) {
        self.cache.remove(&id.to_string());
    }

    /// The current stream of `track` was refused; the next resolve picks the next source.
    pub fn reject(&self, track: &Track, stream: &Stream) {
        self.forget(&track.id);
        if stream.source == StreamSource::YtDlp {
            self.direct_refused.set(track.id.clone(), ());
        }
        if !track.is_local() && Path::new(&stream.url).is_file() {
            self.bad_files.set(stream.url.clone(), ());
            self.stream_cache.remove_cached(&track.id, Path::new(&stream.url));
        }
        if stream.source == StreamSource::Saavn && !track.is_saavn() {
            self.library.pin_drop(&track.id);
        }
    }

    /// Next resolve of `id` skips YouTube and goes to JioSaavn afresh.
    /// `pin=true`: the refusal said something about the song (remembered). `false`: only for now
    /// (the connection failed) — must not stick to the song.
    pub fn force_fallback(&self, id: &str, pin: bool) {
        self.library.pin_drop(id);
        if pin {
            let _ = self.stand_ins.remove(&id.to_string());
        } else {
            self.stand_ins.set(id.to_string(), ());
        }
        self.forced.set(id.to_string(), ());
    }

    fn youtube_blocked(&self) -> bool {
        k4_core::resolver::youtube_blocked(
            util::now_ms().max(0) as u64,
            self.blocked_until_ms.load(Ordering::Relaxed),
        )
    }

    fn on_youtube_blocked(&self) {
        let was = self.youtube_blocked();
        self.blocked_until_ms.store(
            k4_core::resolver::blocked_until_ms(util::now_ms(), &k4_core::resolver::ResolverPolicy::default()).max(0) as u64,
            Ordering::Relaxed,
        );
        if !was {
            log::warn(
                "StreamResolver",
                &format!("YouTube is blocking this network; JioSaavn for the next {} minutes", BLOCK_PAUSE_MS / 60_000),
            );
            crate::notice("YouTube is limiting this network right now. Songs play from JioSaavn for a while.");
        }
    }

    /// Looks up the links of songs that will probably play soon (the next ones, the one under the
    /// pointer), so a click starts them at once. Only the cheap direct request; failures are silent.
    pub fn warm(self: &Arc<Self>, tracks: Vec<Track>) {
        for track in tracks {
            let known = track.is_local() || self.library.is_downloaded(&track.id) || self.stream_cache.find(&track.id).is_some()
                || self.cache.get(&track.id).is_some() || self.youtube_blocked() || self.library.pin_get(&track.id).is_some();
            if known || !k4_core::youtube::is_valid_youtube_id(&track.id) {
                continue;
            }
            let owner = self.clone();
            tauri::async_runtime::spawn(async move {
                let settings = owner.settings.snapshot();
                if let Ok(Some(stream)) = owner.whole_song_link(&track, &settings).await {
                    owner.cache.set(track.id.clone(), CachedStream { stream, at_ms: util::now_ms() });
                }
            });
        }
    }

    /// Saves `tracks` to the disk cache one after the other, replacing any earlier request.
    pub fn precache(self: &Arc<Self>, tracks: Vec<Track>) {
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let mut g = util::lock(&self.precache_state);
        if g.ids == ids && g.handle.as_ref().is_some_and(|h| !h.inner().is_finished()) {
            return; // every play asks again; starting over would throw away progress
        }
        if let Some(h) = g.handle.take() {
            h.abort();
        }
        g.ids = ids;
        let resolver = self.clone();
        g.handle = Some(tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(PRECACHE_DELAY_MS)).await;
            for track in tracks {
                if track.is_local()
                    || resolver.library.is_downloaded(&track.id)
                    || resolver.stream_cache.find(&track.id).is_some()
                {
                    continue;
                }
                match resolver.resolve(&track, true).await {
                    Ok(stream) => {
                        if !Path::new(&stream.url).is_file() && !stream.temporary {
                            if let Err(e) = resolver.stream_cache.store(&track.id, &stream).await {
                                log::warn("StreamResolver", &format!("Could not cache {} ahead: {e}", track.id));
                                if e.starts_with("HTTP ") {
                                    resolver.forget(&track.id);
                                }
                            }
                        }
                    }
                    Err(e) => log::warn("StreamResolver", &format!("Could not cache {} ahead: {e}", track.id)),
                }
            }
        }));
    }

    /// Resolves a stream for `track`, sharing one flight per (id, patient) between waiters:
    /// concurrent callers wait for the same resolve instead of each starting their own yt-dlp.
    /// The resolve runs in its own task; when the last waiter leaves (e.g. the song was
    /// skipped past) the task is aborted instead of running to completion (Kotlin parity).
    pub async fn resolve(self: &Arc<Self>, track: &Track, patient: bool) -> Result<Stream, String> {
        let key = if patient {
            format!("{}#patient", track.id)
        } else {
            track.id.clone()
        };
        let (flight, mut rx) = {
            let mut flights = util::lock(&self.flights);
            match flights.get(&key) {
                Some(existing) => {
                    let flight = existing.clone();
                    let rx = {
                        let mut f = util::lock(&flight);
                        f.waiters += 1;
                        f.result.clone()
                    };
                    (flight, rx)
                }
                None => {
                    let (tx, rx) = tokio::sync::watch::channel(None);
                    let owner = self.clone();
                    let spawned_track = track.clone();
                    let handle = tokio::spawn(async move {
                        let result = owner.resolve_now(&spawned_track, patient).await;
                        let _ = tx.send(Some(result));
                    });
                    let flight = Arc::new(Mutex::new(Flight {
                        handle: Some(handle),
                        waiters: 1,
                        result: rx.clone(),
                    }));
                    flights.insert(key.clone(), flight.clone());
                    (flight, rx)
                }
            }
        };
        let _waiter = FlightWaiter {
            flights: self.flights.clone(),
            key,
            flight,
        };
        let result = match rx.wait_for(|v| v.is_some()).await {
            Ok(v) => match &*v {
                Some(result) => result.clone(),
                None => Err("Stream resolution cancelled".to_string()),
            },
            // Sender dropped without a result: the task was aborted or panicked.
            Err(_) => Err("Stream resolution cancelled".to_string()),
        };
        result
    }

    async fn resolve_now(self: &Arc<Self>, track: &Track, patient: bool) -> Result<Stream, String> {
        // A downloaded song always plays from disk: offline-safe and instant.
        let settings = self.settings.snapshot();
        if let Some(file) = self.library.download_path(&track.id) {
            let p = file.display().to_string();
            if self.bad_files.get(&p).is_none() {
                return Ok(Stream::new(p, StreamSource::Local));
            }
        }
        if track.is_local() {
            let file = Path::new(track.local_path());
            if !file.is_file() {
                return Err(format!("File not found: {}", file.display()));
            }
            if !self.library.local_path_approved(file) {
                return Err("Local file is not in an approved library folder".to_string());
            }
            return Ok(Stream::new(file.display().to_string(), StreamSource::Local));
        }
        let fallback_on = settings.smart_fallback;
        if !fallback_on && self.library.pin_get(&track.id).is_some() {
            self.library.pin_drop(&track.id); // fallback turned off: back to YouTube
            self.forget(&track.id);
        }
        if fallback_on && self.forced.get(&track.id).is_some() {
            return match self.saavn_fallback(track, settings.audio_quality, true).await {
                Some(s) => Ok(s),
                None => Err("No JioSaavn match".to_string()),
            };
        }
        if let Some((file, source)) = self.stream_cache.find(&track.id) {
            let p = file.display().to_string();
            if self.bad_files.get(&p).is_none() {
                StreamCache::touch(&file);
                return Ok(Stream::new(p, source));
            }
        }
        // Cache hits are instant — checked before any network work.
        if let Some(cached) = self.cache.get(&track.id) {
            if k4_core::resolver::cache_is_fresh(cached.at_ms, util::now_ms(), &k4_core::resolver::ResolverPolicy::default()) {
                return Ok(cached.stream);
            }
            self.cache.remove(&track.id);
        }

        let pinned = if fallback_on { self.library.pin_get(&track.id) } else { None };
        let stream: Stream = if track.is_saavn() {
            match self.saavn.resolve_media_key(&track.id, settings.audio_quality.saavn()).await {
                Some(url) => Stream::new(url, StreamSource::Saavn),
                None => return Err("JioSaavn stream unavailable".to_string()),
            }
        } else if track.is_spotify() {
            self.resolve_spotify(track, patient, &settings).await?
        } else if let Some(url) = pinned {
            Stream::new(url, StreamSource::Saavn)
        } else {
            match self.direct_or_quick_fallback(track, &settings, fallback_on && !patient).await {
                Ok(Some(stand_in)) if stand_in.temporary => return Ok(stand_in),
                Err(NoAnswer) => {
                    // No yt-dlp (it would fail the same way) and nothing pinned. A song starting
                    // now may use JioSaavn for the moment; keeping a file waits for YouTube.
                    if fallback_on && !patient {
                        match self.saavn_fallback(track, settings.audio_quality, false).await {
                            Some(s) => return Ok(s.temporary()),
                            None => return Err(NO_ANSWER_MSG.to_string()),
                        }
                    }
                    return Err(NO_ANSWER_MSG.to_string());
                }
                Ok(Some(direct)) => direct,
                Ok(None) => {
                    let blocked = self.youtube_blocked();
                    let youtube = if blocked {
                        None // don't keep knocking while YouTube blocks this network
                    } else if fallback_on && !patient {
                        self.youtube_or_quick_fallback(track, &settings).await
                    } else {
                        self.yt_dlp(&track.id, &settings).await
                    };
                    if let Some(s) = youtube {
                        s
                    } else {
                        let blocked_now = self.youtube_blocked();
                        let fb = if fallback_on {
                            self.saavn_fallback(track, settings.audio_quality, !blocked_now)
                                .await
                                .map(|s| if blocked_now { s.temporary() } else { s })
                        } else {
                            None
                        };
                        let fb = match fb {
                            None if fallback_on => self.other_upload(track, &settings, patient).await,
                            found => found,
                        };
                        match fb {
                            Some(s) => s,
                            None => {
                                return Err(if blocked_now {
                                    "YouTube is blocking this network for now".to_string()
                                } else {
                                    "No playable stream".to_string()
                                })
                            }
                        }
                    }
                }
            }
        };
        if !stream.temporary {
            self.cache.set(
                track.id.clone(),
                CachedStream {
                    stream: stream.clone(),
                    at_ms: util::now_ms(),
                },
            );
        }
        Ok(stream)
    }

    /// Spotify key: a catalogue id only — play the same (full) recording, YouTube Music first,
    /// JioSaavn second, searched in parallel. YouTube gets a 1.5 s grace; total budget 6.5 s.
    /// Spotify's ~30 s preview (prefetched from the start) is the last resort, `!patient` only,
    /// and is marked temporary so it is never cached or downloaded as a complete song.
    async fn resolve_spotify(
        self: &Arc<Self>,
        track: &Track,
        patient: bool,
        settings: &crate::settings::SettingsData,
    ) -> Result<Stream, String> {
        let preview_handle = if patient {
            None
        } else {
            let http = self.http.clone();
            let track_id = track.id.strip_prefix(crate::models::SPOTIFY_KEY_PREFIX).unwrap_or("").to_string();
            Some(tokio::spawn(async move { spotify::preview_url(&http, &track_id).await }))
        };

        let yt_track = track.clone();
        let yt_settings_itags = settings.audio_quality.youtube_itags().to_vec();
        let innertube = self.innertube.clone();
        let resolver_yt = self.clone();
        let youtube = tokio::spawn(async move {
            // A dead YouTube connection must not abort the race (Kotlin guard): degrade to None.
            let matched = match resolver_yt.spotify_match(&yt_track).await {
                Some(m) => m,
                None => return None,
            };
            match resolver_yt.whole_song_link_track(&matched, &innertube, &yt_settings_itags).await {
                Ok(Some(s)) => Some(s),
                Ok(None) => resolver_yt
                    .yt_dlp(&matched.id, &resolver_yt.settings.snapshot())
                    .await,
                Err(_) => None,
            }
        });

        let saavn_client = self.saavn.clone();
        let legacy = self.library.legacy_saavn_song_ids();
        let s_title = track.title.clone();
        let s_artist = track.artists.clone().unwrap_or_default();
        let s_duration = track.duration_ms_value();
        let s_quality = settings.audio_quality.saavn().to_string();
        let saavn = tokio::spawn(async move {
            saavn_client
                .find_saavn_stream(&s_title, &s_artist, s_duration, &s_quality, &legacy)
                .await
                .map(|url| Stream::new(url, StreamSource::Saavn))
        });

        let raced = race_spotify_sources(
            youtube,
            saavn,
            Duration::from_millis(SPOTIFY_RACE_GRACE_MS),
            Duration::from_millis(SPOTIFY_RACE_BUDGET_MS),
        )
        .await;

        let mut preview_handle = preview_handle;
        if let Some(s) = raced {
            if let Some(h) = preview_handle.take() {
                h.abort();
            }
            return choose_spotify_preview(Some(s), None, patient)
                .ok_or_else(|| "No playable match for this Spotify song".to_string());
        }
        // Preview before the finder (Kotlin order): an already-fetched preview
        // must not wait behind other_upload's search + yt-dlp + SoundCloud.
        if !patient {
            if let Some(h) = preview_handle.take() {
                if let Ok(Ok(Some(url))) = tokio::time::timeout(Duration::from_secs(3), h).await {
                    return Ok(Stream::new(url, StreamSource::Spotify).temporary());
                }
            }
        }
        match self.other_upload(track, settings, patient).await {
            Some(s) => Ok(s),
            None => Err("No playable match for this Spotify song".to_string()),
        }
    }

    /// The YouTube Music Track for the same recording as a Spotify track, or None.
    async fn spotify_match(&self, track: &Track) -> Option<Track> {
        let query = format!("{} {}", track.title, track.artists.as_deref().unwrap_or(""))
            .trim()
            .to_string();
        let items = self.innertube.search_songs(&query).await;
        let candidates: Vec<Candidate> = items
            .iter()
            .map(|t| Candidate {
                title: t.title.clone(),
                artist: t.artists.clone().unwrap_or_default(),
                duration_ms: t.duration_ms_value(),
                payload: t.id.clone(),
            })
            .collect();
        let matched_id = crate::models::pick_best_match(&track.title, track.artists.as_deref().unwrap_or(""), track.duration_ms_value(), &candidates)
            .map(|c| c.payload)?;
        items.into_iter().find(|t| t.id == matched_id)
    }

    async fn whole_song_link(
        &self,
        track: &Track,
        settings: &crate::settings::SettingsData,
    ) -> Result<Option<Stream>, NoAnswer> {
        self.whole_song_link_track(track, &self.innertube.clone(), settings.audio_quality.youtube_itags())
            .await
    }

    async fn whole_song_link_track(
        &self,
        track: &Track,
        innertube: &Arc<Innertube>,
        itags: &[i64],
    ) -> Result<Option<Stream>, NoAnswer> {
        if self.direct_refused.get(&track.id).is_some() {
            return Ok(None);
        }
        let fut = innertube.whole_song_link(&track.id, itags);
        match tokio::time::timeout(Duration::from_millis(DIRECT_TIMEOUT_MS), fut).await {
            Err(_) => Err(NoAnswer), // timed out: no answer within the cap
            Ok(Err(e)) => Err(e),
            Ok(Ok(Some(url))) => Ok(Some(Stream::new(url, StreamSource::YtDlp))),
            Ok(Ok(None)) => Ok(None),
        }
    }

    /// The direct link normally takes under half a second. When it does not come within
    /// `SLOW_YOUTUBE_MS`, the same song plays from JioSaavn for now; the real link is kept for the
    /// next play.
    async fn direct_or_quick_fallback(self: &Arc<Self>, track: &Track, settings: &crate::settings::SettingsData, quick: bool) -> Result<Option<Stream>, NoAnswer> {
        if !quick {
            return self.whole_song_link(track, settings).await;
        }
        let (owner, song, snap) = (self.clone(), track.clone(), settings.clone());
        let mut direct = tokio::spawn(async move {
            let link = owner.whole_song_link(&song, &snap).await;
            if let Ok(Some(stream)) = &link {
                owner.cache.set(song.id.clone(), CachedStream { stream: stream.clone(), at_ms: util::now_ms() });
            }
            link
        });
        if let Ok(done) = tokio::time::timeout(Duration::from_millis(SLOW_YOUTUBE_MS), &mut direct).await {
            return done.unwrap_or(Ok(None));
        }
        log::warn("StreamResolver", &format!("YouTube is slow for {}; trying JioSaavn meanwhile", track.id));
        let saavn = self.saavn_fallback(track, settings.audio_quality, false);
        tokio::pin!(saavn);
        tokio::select! {
            biased;
            done = &mut direct => done.unwrap_or(Ok(None)),
            found = &mut saavn => match found {
                Some(s) => Ok(Some(s.temporary())),
                None => direct.await.unwrap_or(Ok(None)),
            },
        }
    }

    /// A cold yt-dlp lookup takes 2–3 s; after `SLOW_YOUTUBE_MS` the same song is looked up on
    /// JioSaavn meanwhile and whichever is ready first plays (stand-in marked temporary;
    /// YouTube's late answer is cached for the next play).
    async fn youtube_or_quick_fallback(
        self: &Arc<Self>,
        track: &Track,
        settings: &crate::settings::SettingsData,
    ) -> Option<Stream> {
        let video_id = track.id.clone();
        let owner = self.clone();
        let snap = self.settings.snapshot();
        let mut yt = tokio::spawn(async move { owner.yt_dlp(&video_id, &snap).await });
        match tokio::time::timeout(Duration::from_millis(SLOW_YOUTUBE_MS), &mut yt).await {
            Ok(Ok(v)) => v,
            Ok(Err(_)) => None,
            Err(_) => {
                log::warn("StreamResolver", &format!("YouTube is slow for {}; trying JioSaavn meanwhile", track.id));
                let saavn = self.saavn_fallback(track, settings.audio_quality, false).await;
                if let Some(s) = &saavn {
                    if !yt.is_finished() {
                        let owner = self.clone();
                        let id = track.id.clone();
                        tokio::spawn(async move {
                            if let Ok(Some(stream)) = yt.await {
                                owner.cache.set(
                                    id.clone(),
                                    CachedStream {
                                        stream,
                                        at_ms: util::now_ms(),
                                    },
                                );
                            }
                        });
                        return Some(s.clone().temporary());
                    }
                }
                let yt_result: Option<Stream> = yt.await.unwrap_or_default();
                yt_result.or_else(|| saavn.map(|s| s.temporary()))
            }
        }
    }

    /// No catalogue has the song: another full upload of it on YouTube, then on SoundCloud.
    async fn other_upload(&self, track: &Track, settings: &crate::settings::SettingsData, patient: bool) -> Option<Stream> {
        if !self.youtube_blocked() {
            if let Some(found) = crate::finder::on_youtube(&self.innertube, track).await {
                log::info("StreamResolver", &format!("Playing {} from the upload {}", track.id, found.id));
                let direct = self.whole_song_link(&found, settings).await;
                if let Ok(Some(s)) = direct {
                    return Some(s);
                }
                if let Some(s) = self.yt_dlp(&found.id, settings).await {
                    return Some(s);
                }
            }
        }
        let (url, plain_file) = crate::finder::on_soundcloud(&self.paths, track).await?;
        log::info("StreamResolver", &format!("Playing {} from SoundCloud", track.id));
        let stream = Stream::new(url, StreamSource::YtDlp);
        // A list of pieces plays fine but cannot be saved as one file.
        if plain_file { Some(stream) } else if patient { None } else { Some(stream.temporary()) }
    }

    async fn yt_dlp(&self, video_id: &str, settings: &crate::settings::SettingsData) -> Option<Stream> {
        // The bundled-tools runner with the blocked-client dance lives in a free function so
        // spawned tasks can own just the pieces they need.
        run_youtube_yt_dlp_with_block(video_id, settings, &self.paths, Some(self)).await
    }

    /// Last resort: the same song on JioSaavn, as a verified CDN stream.
    /// `remember`: save the match so later plays go straight to JioSaavn (YouTube refused the song).
    async fn saavn_fallback(
        &self,
        track: &Track,
        quality: crate::settings::AudioQuality,
        remember: bool,
    ) -> Option<Stream> {
        let legacy = self.library.legacy_saavn_song_ids();
        let url = self
            .saavn
            .find_saavn_stream(
                &track.title,
                track.artists.as_deref().unwrap_or(""),
                track.duration_ms_value(),
                quality.saavn(),
                &legacy,
            )
            .await;
        let _ = self.forced.remove(&track.id);
        let was_standin = self.stand_ins.remove(&track.id).is_some();
        if remember && !was_standin {
            match &url {
                Some(u) => self.library.pin_set(&track.id, u),
                None => self.library.pin_drop(&track.id),
            }
        }
        match url {
            Some(u) => {
                log::info("StreamResolver", &format!("Playing {} from the JioSaavn fallback", track.id));
                Some(Stream::new(u, StreamSource::Saavn))
            }
            None => {
                log::warn(
                    "StreamResolver",
                    &format!("No JioSaavn fallback for {} ({})", track.id, track.title),
                );
                None
            }
        }
    }
}

/// Full recordings outrank the short Spotify preview; YouTube wins whenever it answers in
/// the grace window, while a later Saavn result is the full-song fallback.
fn prefer_full_source(youtube: Option<Stream>, saavn: Option<Stream>) -> Option<Stream> {
    youtube.or(saavn)
}

async fn race_spotify_sources(
    mut youtube: tokio::task::JoinHandle<Option<Stream>>,
    mut saavn: tokio::task::JoinHandle<Option<Stream>>,
    grace: Duration,
    budget: Duration,
) -> Option<Stream> {
    let deadline = tokio::time::Instant::now() + budget;
    let first = tokio::time::timeout(grace, &mut youtube).await;
    let mut youtube_done = false;
    let mut saavn_done = false;
    let mut raced = match first {
        Ok(Ok(Some(stream))) => Some(stream),
        Ok(_) => {
            youtube_done = true;
            None
        }
        Err(_) => None,
    };

    // After YouTube's grace, either full source may win. Keep YouTube alive through
    // the total budget instead of discarding a late-but-in-budget answer.
    while raced.is_none() && (!youtube_done || !saavn_done) {
        tokio::select! {
            biased;
            result = &mut youtube, if !youtube_done => {
                youtube_done = true;
                if let Ok(Some(stream)) = result {
                    raced = prefer_full_source(Some(stream), None);
                }
            }
            result = &mut saavn, if !saavn_done => {
                saavn_done = true;
                if let Ok(Some(stream)) = result {
                    raced = prefer_full_source(None, Some(stream));
                }
            }
            _ = tokio::time::sleep_until(deadline) => break,
        }
    }
    youtube.abort();
    saavn.abort();
    raced
}

fn choose_spotify_preview(full: Option<Stream>, preview: Option<Stream>, patient: bool) -> Option<Stream> {
    if full.is_some() { full } else if patient { None } else { preview.map(Stream::temporary) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yt_dlp_version_parsing_and_outdated_compare() {
        assert_eq!(parse_version_output("2024.10.07\n").as_deref(), Some("2024.10.07"));
        assert_eq!(parse_version_output("  2025.01.01 extra\n").as_deref(), Some("2025.01.01"));
        assert!(parse_version_output("").is_none());
        assert!(parse_version_output("no digits here").is_none(), "first token must look like a version");
        assert!(parse_version_output("2024.10.07;rm").is_none(), "unsafe chars refused");
        assert_eq!(parse_latest_tag("2024.10.07").as_deref(), Some("2024.10.07"));
        assert_eq!(parse_latest_tag("v2024.10.07").as_deref(), Some("2024.10.07"));
        assert!(parse_latest_tag("").is_none());

        assert!(version_outdated("2024.9.1", "2024.10.1"), "numeric, not lexical, compare");
        assert!(version_outdated("2024.10.07", "2025.01.01"));
        assert!(!version_outdated("2025.01.01", "2024.10.07"), "installed newer is not outdated");
        assert!(!version_outdated("2024.10.07", "2024.10.7"), "leading zeros are equal");
        assert!(!version_outdated("2024.10.07", "2024.10.07"));
        assert!(version_outdated("2024.10", "2024.10.1"), "missing segment counts as 0");
    }

    #[test]
    fn spotify_resolver_order_is_youtube_then_saavn_then_preview() {
        let yt = Stream::new("https://youtube.test/audio", StreamSource::YtDlp);
        let saavn = Stream::new("https://saavncdn.com/audio", StreamSource::Saavn);
        let preview = Stream::new("https://p.scdn.co/preview.mp3", StreamSource::Spotify);

        assert_eq!(prefer_full_source(Some(yt.clone()), Some(saavn.clone())), Some(yt.clone()));
        assert_eq!(prefer_full_source(None, Some(saavn.clone())), Some(saavn.clone()));
        assert_eq!(choose_spotify_preview(None, Some(preview.clone()), false), Some(preview.clone().temporary()));
        assert_eq!(choose_spotify_preview(None, Some(preview), true), None);
        assert_eq!(choose_spotify_preview(Some(saavn.clone()), None, false), Some(saavn));
        assert_eq!(SPOTIFY_RACE_GRACE_MS, 1_500);
        assert_eq!(SPOTIFY_RACE_BUDGET_MS, 6_500);
    }

    #[tokio::test]
    async fn spotify_race_keeps_youtube_alive_after_grace() {
        let youtube = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(40)).await;
            Some(Stream::new("https://youtube.test/audio", StreamSource::YtDlp))
        });
        let saavn = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(80)).await;
            Some(Stream::new("https://saavncdn.com/audio", StreamSource::Saavn))
        });
        let result = race_spotify_sources(
            youtube,
            saavn,
            Duration::from_millis(10),
            Duration::from_millis(500),
        )
        .await;
        assert_eq!(result.map(|s| s.source), Some(StreamSource::YtDlp));
    }

    #[tokio::test]
    async fn spotify_race_accepts_saavn_after_youtube_grace() {
        let youtube = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(250)).await;
            None
        });
        let saavn = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Some(Stream::new("https://saavncdn.com/audio", StreamSource::Saavn))
        });
        let result = race_spotify_sources(
            youtube,
            saavn,
            Duration::from_millis(10),
            Duration::from_millis(500),
        )
        .await;
        assert_eq!(result.map(|s| s.source), Some(StreamSource::Saavn));
    }

    #[test]
    fn refusal_caches_evict_lru_at_512_instead_of_wholesale_clear() {
        // The shape used for `direct_refused`/`bad_files` (Kotlin BoundedCache(512)).
        let cache: BoundedCache<String, ()> = BoundedCache::new(512);
        for i in 0..600 {
            cache.set(format!("id{i}"), ());
        }
        assert!(cache.get(&"id0".to_string()).is_none(), "oldest evicted");
        assert!(cache.get(&"id100".to_string()).is_some(), "no wholesale clear: mid entries survive");
        assert!(cache.get(&"id599".to_string()).is_some(), "newest survives");
    }

    /// Local only: needs the pinned `native/yt-dlp` folder (absent in CI) and Windows' tar.
    #[tokio::test]
    async fn yt_dlp_zip_replaces_the_folder_and_keeps_the_unpacked_form() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../native/yt-dlp");
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\tar.exe");
        if !source.join("yt-dlp.exe").is_file() || !tar.is_file() {
            return;
        }
        let root = std::env::temp_dir().join(format!("k4-ytdlp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("yt-dlp");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("yt-dlp.exe"), b"old one-file build").unwrap();
        let zip = root.join("yt-dlp_win.zip");
        let packed = std::process::Command::new(&tar).arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&source)
            .args(["yt-dlp.exe", "_internal"]).status().unwrap();
        assert!(packed.success());
        let version = install_yt_dlp_zip(&zip, &dir).await.expect("installs");
        assert!(valid_version_token(&version), "{version}");
        assert!(dir.join("_internal").is_dir());
        assert_eq!(std::fs::metadata(dir.join("yt-dlp.exe")).unwrap().len(), std::fs::metadata(source.join("yt-dlp.exe")).unwrap().len());
        assert!(!root.join("yt-dlp.old").exists() && !root.join("yt-dlp.new").exists());
        std::fs::write(&zip, b"not a zip").unwrap();
        assert!(install_yt_dlp_zip(&zip, &dir).await.is_err());
        assert!(dir.join("_internal").is_dir(), "a bad download leaves the working folder alone");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zip_sha256_picks_the_unpacked_windows_build() {
        let h = "838224680e56894d2873fad6441c29a6f52641d96f7ecfd03dd3c799be53a9d7";
        let sums = format!("{}  yt-dlp.exe\n{h}  yt-dlp_win.zip\n{}  yt-dlp_win_x86.zip\n", "a".repeat(64), "b".repeat(64));
        assert_eq!(zip_sha256(&sums).as_deref(), Some(h));
        assert_eq!(zip_sha256(&format!("{}  *yt-dlp_win.zip", h.to_uppercase())).as_deref(), Some(h));
        assert_eq!(zip_sha256("abc  yt-dlp_win.zip\n"), None);
        assert_eq!(zip_sha256(&format!("{h}  yt-dlp_win.zip.sig")), None);
    }

    #[tokio::test]
    async fn read_capped_retains_prefix_and_drains_the_rest() {
        // Regression: `take(cap).read_to_end` stopped reading at the cap and
        // left the writer blocked on a full pipe until timeout.
        let big = std::io::Cursor::new(vec![7u8; 100_000]);
        let out = read_capped(big, 1024).await;
        assert_eq!(out.len(), 1024);
        assert!(out.iter().all(|b| *b == 7));
        let small = std::io::Cursor::new(vec![1u8, 2, 3]);
        assert_eq!(read_capped(small, 1024).await, vec![1, 2, 3]);
    }

    #[test]
    fn forced_and_stand_in_sets_are_bounded() {
        // Regression: forced/stand_ins were unbounded HashSets — one leaked
        // entry per distinct failed song whose fallback never ran.
        let dir = std::env::temp_dir().join(format!("k4-resolver-bounded-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let http = reqwest::Client::new();
        let resolver = StreamResolver::new(
            http.clone(),
            Arc::new(Innertube::new(http.clone())),
            Arc::new(SaavnClient::new(http.clone())),
            Arc::new(AppPaths::new()),
            Arc::new(SettingsStore::new(dir.join("settings.json"))),
            Arc::new(LibraryStore::new(dir.join("library.json"), dir.join("downloads"))),
            Arc::new(StreamCache::new(dir.join("cache"), http)),
        );
        for i in 0..600 {
            resolver.force_fallback(&format!("vid{i}"), false);
        }
        assert_eq!(resolver.forced.len(), 512);
        assert_eq!(resolver.stand_ins.len(), 512);
        // pin=true clears the stand-in mark for that song only.
        resolver.force_fallback("vid599", true);
        assert!(resolver.stand_ins.get(&"vid599".to_string()).is_none());
        assert!(resolver.forced.get(&"vid599".to_string()).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn last_waiter_abandons_flight_aborts_the_task() {
        struct CancelledFlag(Arc<AtomicBool>);
        impl Drop for CancelledFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let completed = Arc::new(AtomicBool::new(false));
        let (tx, rx) = tokio::sync::watch::channel(None);
        let flag = CancelledFlag(cancelled.clone());
        let done = completed.clone();
        let handle = tokio::spawn(async move {
            let _flag = flag;
            tokio::time::sleep(Duration::from_secs(60)).await;
            done.store(true, Ordering::Relaxed);
            let _ = tx.send(Some(Ok(Stream::new("https://x/y", StreamSource::YtDlp))));
        });
        let flight = Arc::new(Mutex::new(Flight {
            handle: Some(handle),
            waiters: 2,
            result: rx,
        }));
        let flights: FlightMap =
            Arc::new(Mutex::new(HashMap::from([("vid".to_string(), flight.clone())])));
        let waiter = |flights: &FlightMap| FlightWaiter {
            flights: flights.clone(),
            key: "vid".to_string(),
            flight: flight.clone(),
        };
        let first = waiter(&flights);
        let second = waiter(&flights);
        drop(first);
        // One waiter remains: flight stays registered and the task keeps running.
        assert!(util::lock(&flights).contains_key("vid"));
        assert!(!cancelled.load(Ordering::Relaxed));
        drop(second);
        // Last waiter gone: flight removed and task aborted (its future is dropped).
        assert!(!util::lock(&flights).contains_key("vid"));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(cancelled.load(Ordering::Relaxed), "aborted task must be dropped");
        assert!(!completed.load(Ordering::Relaxed));
    }
}

#[derive(Deserialize)]
struct YtDlpInfo {
    id: String,
    #[serde(default)]
    format_id: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    formats: Option<Vec<YtDlpFormat>>,
    #[serde(default)]
    http_headers: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct YtDlpFormat {
    #[serde(default)]
    format_id: String,
    #[serde(default)]
    url: Option<String>,
}

/// The bundled yt-dlp's `--version` output, first token (`2024.10.07` style),
/// or None when the tool is missing/fails/times out. Same spawn pattern as
/// `yt_dlp_once`: kill_on_drop, drained pipes, hard 10 s cap. Read-only —
/// never runs an update.
pub(crate) async fn yt_dlp_version(paths: &AppPaths) -> Option<String> {
    yt_dlp_version_at(&paths.find_tool("yt-dlp/yt-dlp.exe")?).await
}

async fn yt_dlp_version_at(exe: &Path) -> Option<String> {
    let mut cmd = crate::util::hidden_command(exe);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_task = tokio::spawn(async move {
        match stdout.take() {
            Some(s) => read_capped(s, 64 * 1024).await,
            None => Vec::new(),
        }
    });
    let err_task = tokio::spawn(async move {
        match stderr.take() {
            Some(s) => read_capped(s, 64 * 1024).await,
            None => Vec::new(),
        }
    });
    let waited = tokio::time::timeout(Duration::from_secs(10), child.wait()).await;
    match waited {
        Err(_) => {
            log::warn("StreamResolver", "yt-dlp --version timed out");
            return None;
        }
        Ok(Err(_)) => return None,
        Ok(Ok(status)) => {
            if !status.success() {
                return None;
            }
        }
    }
    let out_bytes = match tokio::time::timeout(Duration::from_secs(2), out_task).await {
        Ok(Ok(b)) => b,
        _ => return None,
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), err_task).await;
    parse_version_output(&String::from_utf8_lossy(&out_bytes))
}

/// Lookups share this lock; `yt-dlp -U` takes it alone (Windows refuses to replace files in use).
static YT_DLP_FILES: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// Runs the bundled yt-dlp with `args` and returns its output lines; None when it fails.
pub(crate) async fn yt_dlp_lines(paths: &AppPaths, args: &[&str]) -> Option<Vec<String>> {
    const MAX_OUTPUT: usize = 256 * 1024;
    let exe = paths.find_tool("yt-dlp/yt-dlp.exe")?;
    let _in_use = tokio::time::timeout(Duration::from_secs(5), YT_DLP_FILES.read()).await.ok()?;
    let mut cmd = crate::util::hidden_command(&exe);
    cmd.args(["--no-warnings", "--encoding", "utf-8", "--socket-timeout", "10", "--cache-dir"])
        .arg(paths.local.join("yt-dlp-cache")).args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (status, out) = tokio::time::timeout(Duration::from_secs(20), async {
        tokio::join!(child.wait(), read_capped(stdout, MAX_OUTPUT + 1))
    }).await.ok()?;
    (status.ok()?.success() && out.len() <= MAX_OUTPUT)
        .then(|| String::from_utf8_lossy(&out).lines().map(str::to_owned).collect())
}

const YT_DLP_RELEASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const YT_DLP_ZIP: &str = "yt-dlp_win.zip";

/// The SHA-256 the release's `SHA2-256SUMS` lists for the unpacked Windows build.
fn zip_sha256(sums: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == YT_DLP_ZIP && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Brings the bundled yt-dlp folder up to date from the official unpacked Windows build
/// (`yt-dlp.exe` + `_internal\`), checked against the release's SHA-256 list. Not `yt-dlp -U`:
/// that swaps in the one-file exe, which then unpacks itself (~1.7 s) before every lookup.
pub(crate) async fn yt_dlp_update(paths: &AppPaths, http: &reqwest::Client) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncWriteExt;
    let exe = paths.find_tool("yt-dlp/yt-dlp.exe").ok_or("yt-dlp is not installed with this app")?;
    let dir = exe.parent().ok_or("yt-dlp has no folder")?.to_path_buf();
    let net = |e: reqwest::Error| format!("Could not reach GitHub: {}", e.without_url());
    let disk = |e: std::io::Error| format!("Could not update yt-dlp: {e}");
    let sums = http.get(format!("{YT_DLP_RELEASE}SHA2-256SUMS")).send().await.map_err(net)?
        .error_for_status().map_err(net)?.text().await.map_err(net)?;
    let want = zip_sha256(&sums).ok_or("The yt-dlp release lists no Windows build")?;
    // The installer puts its own yt-dlp.exe back without removing this note, hence the size.
    let stamp = |exe: &Path| format!("{want} {}", std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0));
    let note = dir.join(".k4-release");
    if std::fs::read_to_string(&note).is_ok_and(|s| s.trim() == stamp(&exe)) {
        return Ok("yt-dlp is up to date".into());
    }
    let zip = paths.local.join("yt-dlp-update.zip");
    let cleanup = || { let _ = std::fs::remove_file(&zip); };
    cleanup();
    let result = async {
        let mut reply = http.get(format!("{YT_DLP_RELEASE}{YT_DLP_ZIP}")).timeout(Duration::from_secs(15 * 60))
            .send().await.map_err(net)?.error_for_status().map_err(net)?;
        let mut file = tokio::fs::File::create(&zip).await.map_err(disk)?;
        let (mut hash, mut got) = (Sha256::new(), 0usize);
        while let Some(chunk) = reply.chunk().await.map_err(net)? {
            got += chunk.len();
            if got > 128 << 20 {
                return Err("The yt-dlp download is too large".to_string());
            }
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(disk)?;
        }
        file.flush().await.map_err(disk)?;
        drop(file);
        if format!("{:x}", hash.finalize()) != want {
            return Err("The yt-dlp download is damaged".to_string());
        }
        let version = install_yt_dlp_zip(&zip, &dir).await?;
        let _ = std::fs::write(&note, stamp(&exe));
        Ok(format!("yt-dlp {version}"))
    }.await;
    cleanup();
    log::info("Maintenance", &format!("yt-dlp update: {}", result.as_ref().unwrap_or_else(|e| e)));
    result
}

/// Unpacks a verified `yt-dlp_win.zip` beside [dir], checks that it starts, then swaps the folders
/// while no lookup is running. Returns the new version.
async fn install_yt_dlp_zip(zip: &Path, dir: &Path) -> Result<String, String> {
    let disk = |e: std::io::Error| format!("Could not update yt-dlp: {e}");
    let staging = dir.with_file_name("yt-dlp.new");
    let _ = std::fs::remove_dir_all(&staging);
    let result = async {
        std::fs::create_dir_all(&staging).map_err(disk)?;
        // Windows' own tar reads zip files and refuses absolute and ".." paths.
        let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        let mut tar = crate::util::hidden_command(&root.join("System32\\tar.exe"));
        tar.arg("-xf").arg(zip).arg("-C").arg(&staging).stdin(std::process::Stdio::null());
        let unpacked = tokio::time::timeout(Duration::from_secs(300), tar.status()).await
            .map_err(|_| "Unpacking yt-dlp took too long".to_string())?.map_err(disk)?;
        let new_exe = staging.join("yt-dlp.exe");
        if !unpacked.success() || !staging.join("_internal").is_dir() {
            return Err("The yt-dlp download could not be unpacked".to_string());
        }
        let version = yt_dlp_version_at(&new_exe).await.ok_or("The new yt-dlp does not start")?;
        let _alone = YT_DLP_FILES.write().await;
        let old = dir.with_file_name("yt-dlp.old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(dir, &old).map_err(disk)?;
        if let Err(e) = std::fs::rename(&staging, dir) {
            let _ = std::fs::rename(&old, dir);
            return Err(disk(e));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(version)
    }.await;
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn valid_version_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().any(|c| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// First whitespace token of `yt-dlp --version` output, validated.
pub(crate) fn parse_version_output(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?;
    valid_version_token(token).then(|| token.to_string())
}

/// A GitHub release `tag_name` (`2024.10.07` or `v2024.10.07`), normalised.
pub(crate) fn parse_latest_tag(tag: &str) -> Option<String> {
    let trimmed = tag.trim();
    let token = trimmed.strip_prefix('v').unwrap_or(trimmed);
    valid_version_token(token).then(|| token.to_string())
}

fn version_segment(seg: &str) -> u64 {
    let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

/// True when `latest` is a strictly newer yt-dlp version than `installed`.
/// Dotted segments compare numerically (`2024.9.1 < 2024.10.1`), missing
/// segments count as 0, and a segment's leading number is what counts
/// (`07` == `7`). Equal versions are not outdated.
pub(crate) fn version_outdated(installed: &str, latest: &str) -> bool {
    let a: Vec<u64> = installed.split('.').map(version_segment).collect();
    let b: Vec<u64> = latest.split('.').map(version_segment).collect();
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if y != x {
            return y > x;
        }
    }
    false
}

/// Runs yt-dlp once (optionally with extractor client args). Returns (stream, blocked_seen).
async fn yt_dlp_once(
    video_id: &str,
    settings: &crate::settings::SettingsData,
    paths: &AppPaths,
    extractor_args: Option<&str>,
    mark_blocked_on_fail: bool,
    resolver: Option<&StreamResolver>,
) -> (Option<Stream>, bool) {
    // UI-supplied track ids must never reach yt-dlp argv / watch URLs unsanitised.
    if !k4_core::youtube::is_valid_youtube_id(video_id) {
        return (None, false);
    }
    let exe = match paths.find_tool("yt-dlp/yt-dlp.exe") {
        Some(p) => p,
        None => return (None, false),
    };
    let qjs = paths
        .find_tool("qjs.exe")
        .unwrap_or_else(|| exe.parent().and_then(|p| p.parent()).map(|p| p.join("qjs.exe")).unwrap_or_default());
    let tmp_dir = paths.local.join("tmp");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let cache_dir = paths.local.join("yt-dlp-cache");
    let _ = std::fs::create_dir_all(&cache_dir);

    let formats = settings
        .audio_quality
        .youtube_itags()
        .iter()
        .map(|i| i.to_string())
        .chain(["bestaudio".to_string(), "best".to_string()])
        .collect::<Vec<_>>()
        .join("/");
    // yt-dlp -U replaces its own files: never start a lookup in the middle of that.
    let _in_use = match tokio::time::timeout(Duration::from_secs(5), YT_DLP_FILES.read()).await {
        Ok(g) => g,
        Err(_) => {
            log::warn("StreamResolver", "yt-dlp is updating; using the fallback");
            return (None, false);
        }
    };
    let mut cmd = crate::util::hidden_command(&exe);
    cmd.arg("-J")
        .arg("--no-warnings")
        .arg("--no-playlist")
        .arg("--cache-dir")
        .arg(&cache_dir)
        .arg("-f")
        .arg(&formats)
        .arg("--socket-timeout")
        .arg("12")
        .arg("--retries")
        .arg("2")
        .arg("--js-runtimes")
        .arg(format!("quickjs:{}", qjs.display()));
    if let Some(browser) = settings.yt_cookies.browser() {
        cmd.arg("--cookies-from-browser").arg(browser);
    }
    if let Some(a) = extractor_args {
        cmd.arg("--extractor-args").arg(a);
    }
    cmd.arg(format!("https://www.youtube.com/watch?v={video_id}"))
        .env("TEMP", &tmp_dir)
        .env("TMP", &tmp_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            log::warn("StreamResolver", &format!("yt-dlp unavailable: {e}"));
            return (None, false);
        }
    };
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    // Retained output is capped, but the pipes are drained to EOF: stopping at
    // the cap (the old `take(..)`) closed the pipe and left yt-dlp blocked on
    // write until the 30 s timeout killed it.
    let out_task = tokio::spawn(async move {
        match stdout.take() {
            Some(s) => read_capped(s, 8 * 1024 * 1024).await,
            None => Vec::new(),
        }
    });
    let err_task = tokio::spawn(async move {
        match stderr.take() {
            Some(s) => read_capped(s, 64 * 1024).await,
            None => Vec::new(),
        }
    });

    let waited = tokio::time::timeout(Duration::from_secs(YT_DLP_TIMEOUT_S), child.wait()).await;
    match waited {
        Err(_) => {
            log::warn("StreamResolver", &format!("yt-dlp timed out for {video_id}"));
            return (None, false);
        }
        Ok(Err(e)) => {
            log::warn("StreamResolver", &format!("yt-dlp failed to run for {video_id}: {e}"));
            return (None, false);
        }
        Ok(Ok(_status)) => {}
    }
    let out_bytes = match tokio::time::timeout(Duration::from_secs(2), out_task).await {
        Ok(Ok(b)) => b,
        _ => return (None, false), // answer still arriving: never parse half of it
    };
    let err_bytes = match tokio::time::timeout(Duration::from_secs(1), err_task).await {
        Ok(Ok(b)) => b,
        _ => Vec::new(),
    };
    let out_text = String::from_utf8_lossy(&out_bytes).into_owned();
    match serde_json::from_str::<YtDlpInfo>(&out_text) {
        Ok(info) => {
            if info.id != video_id {
                return (None, false);
            }
            let url = info
                .url
                .filter(|u| !u.trim().is_empty())
                .or_else(|| {
                    info.formats.as_ref().and_then(|fs| {
                        let fid = info.format_id.as_deref().unwrap_or("");
                        fs.iter()
                            .find(|f| f.format_id == fid)
                            .and_then(|f| f.url.clone())
                            .filter(|u| !u.trim().is_empty())
                    })
                });
            match url {
                Some(u) => {
                    let mut s = Stream::new(u, StreamSource::YtDlp);
                    s.headers = info.http_headers;
                    (Some(s), false)
                }
                None => (None, false),
            }
        }
        Err(_) => {
            let err_text = String::from_utf8_lossy(&err_bytes).into_owned();
            let last_err = err_text
                .lines()
                .rev()
                .find(|l| l.starts_with("ERROR"))
                .unwrap_or("")
                .chars()
                .take(200)
                .collect::<String>();
            log::warn(
                "StreamResolver",
                &format!("yt-dlp gave no usable answer for {video_id}: {last_err}"),
            );
            use k4_core::resolver::YtDlpFailure;
            let failure = k4_core::resolver::classify_yt_dlp_error(&last_err);
            // An odd failure is worth another client, but only YouTube's own "not a bot" / 429 answer
            // says the network is blocked: one dead video must not send every song to JioSaavn.
            let blocked = failure != YtDlpFailure::Gone;
            if failure == YtDlpFailure::Blocked && mark_blocked_on_fail {
                if let Some(r) = resolver {
                    r.on_youtube_blocked();
                }
            }
            (None, blocked)
        }
    }
}

/// Reads to EOF retaining at most `cap` bytes (the rest is drained and discarded,
/// so the writer never blocks on a full pipe we stopped reading).
async fn read_capped<R: tokio::io::AsyncRead + Unpin>(mut reader: R, cap: usize) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < cap {
                    let take = (cap - buf.len()).min(n);
                    buf.extend_from_slice(&chunk[..take]);
                }
            }
            Err(_) => break,
        }
    }
    buf
}

/// yt-dlp with the alt-client retry on bot-block (Kotlin `StreamResolver.ytDlp`).
async fn run_youtube_yt_dlp_with_block(
    video_id: &str,
    settings: &crate::settings::SettingsData,
    paths: &AppPaths,
    resolver: Option<&StreamResolver>,
) -> Option<Stream> {
    let use_alt = resolver.map(|r| r.use_alt_client.load(Ordering::Relaxed)).unwrap_or(false);
    let first = if use_alt { Some(ALT_CLIENT) } else { None };
    let second = if use_alt { None } else { Some(ALT_CLIENT) };
    let (s, blocked) = yt_dlp_once(video_id, settings, paths, first, false, resolver).await;
    if s.is_some() {
        return s;
    }
    if blocked {
        let (s2, _) = yt_dlp_once(video_id, settings, paths, second, true, resolver).await;
        if s2.is_some() {
            if let Some(r) = resolver {
                r.use_alt_client.store(second.is_some(), Ordering::Relaxed);
            }
            return s2;
        }
    }
    None
}
