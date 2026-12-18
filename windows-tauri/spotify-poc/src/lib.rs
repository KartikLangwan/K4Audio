//! K4 Audio Spotify POC: play FULL tracks with the user's own Premium
//! account through librespot, authenticated by an interactive OAuth PKCE
//! login. This is ordinary authenticated streaming playback (the same code
//! path as the upstream librespot client): no DRM bypass, no ripping or
//! saving of audio, no preview/download handling.
//!
//! Runtime state: **NOT VERIFIED**. Login/playback cannot be exercised
//! without the user's interactive browser OAuth and their account; see
//! `RUN.md` for the exact manual try-it steps and `AUDIO-KEY-STATUS.md`
//! for why some accounts will get `audio key error 0 1` on every track.
//!
//! Privacy: access/refresh tokens are never logged or printed (the cached
//! token type has a redacting `Debug`), and there is no telemetry. Tokens
//! are cached only in the user's app-data dir (see [`PocConfig`]). On
//! Windows the token file inherits that per-user directory's ACL — std has
//! no ACL API to tighten it further, so never point `K4_SPOTIFY_POC_DIR`
//! at a shared folder (on Unix the file is mode 0600).
//!
//! OAuth loopback: the listener is librespot-oauth 0.8.0's, bound to
//! `127.0.0.1:<port>` because our redirect URI is hard-coded that way; it
//! serves the first connection only. PKCE is real (the verifier is sent
//! on code exchange), but upstream generates a `state` CSRF token and
//! then discards it without verifying the callback's `state`, and its
//! listener has no timeout. This crate therefore wraps the interactive
//! login in a 300 s timeout (and refreshes in 30 s); note the blocking
//! listener thread cannot be cancelled, so on timeout it may keep the
//! port bound until a callback arrives or the process exits.
//!
//! Audio output: no rodio/cpal backend is linked. Decoded PCM (S16,
//! 44 100 Hz, stereo, interleaved) is forwarded to a caller-provided
//! `std::sync::mpsc` channel ([`PcmChunk`]) so a future Tauri integration
//! can feed libmpv or its own sink. The demo binary counts/discards it.

use std::{
    env,
    fs,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, mpsc::SyncSender},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use librespot_core::{Session, SessionConfig, SpotifyUri, authentication::Credentials};
use librespot_metadata::{Metadata, Track as MetaTrack};
use librespot_oauth::{OAuthClientBuilder, OAuthToken};
use librespot_playback::{
    audio_backend::{Sink, SinkResult},
    config::{Bitrate, PlayerConfig},
    convert::Converter,
    decoder::AudioPacket,
    mixer::{Mixer, MixerConfig},
    player::{Player, PlayerEvent},
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::broadcast;

/// Scopes requested for the session OAuth login (subset of upstream
/// librespot's list: playback + read-only library/catalogue access).
pub const DEFAULT_OAUTH_SCOPES: &[&str] = &[
    "streaming",
    "app-remote-control",
    "user-read-playback-state",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-read-recently-played",
    "user-read-playback-position",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-read",
    "user-library-read",
    "user-library-modify",
    "user-follow-read",
    "user-top-read",
    "user-read-email",
    "user-read-private",
];

/// Default OAuth loopback port (upstream librespot uses 5588).
pub const DEFAULT_OAUTH_PORT: u16 = 5588;

/// Upper bound on awaiting the interactive browser login. Upstream's
/// listener blocks forever; this bounds our await (the blocking thread
/// itself cannot be cancelled — see the module docs).
const OAUTH_LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
/// Upper bound on a blocking token-refresh round trip (upstream's
/// reqwest blocking client sets no timeout of its own).
const OAUTH_REFRESH_TIMEOUT: Duration = Duration::from_secs(30);

/// Lock with poison recovery: a panicked holder must not cascade into
/// every later caller (this replaces `.expect(".. mutex poisoned")`).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// Errors returned by this POC. Messages deliberately never include tokens.
#[derive(Debug, Error)]
pub enum PocError {
    /// The input is not a usable Spotify track id/URI/URL.
    #[error("invalid Spotify track: {0}")]
    InvalidTrack(String),
    /// OAuth login/refresh failed (interactive browser step included).
    #[error("OAuth failed: {0}")]
    OAuth(String),
    /// Reading/writing the cached token file failed.
    #[error("token cache: {0}")]
    TokenCache(String),
    /// librespot session connect failed.
    #[error("librespot session: {0}")]
    Session(String),
    /// Metadata resolve via librespot-metadata failed.
    #[error("metadata: {0}")]
    Metadata(String),
    /// Spotify Web API search failed.
    #[error("search: {0}")]
    Search(String),
}

/// POC configuration. All fields have sane defaults via `PocConfig::default()`.
#[derive(Clone, Debug)]
pub struct PocConfig {
    /// Directory holding `tokens.json`. Defaults to
    /// `%APPDATA%\K4 Audio\spotify-poc` (or `$K4_SPOTIFY_POC_DIR`). The
    /// file inherits the directory's ACL (per-user on a normal Windows
    /// profile; std offers no ACL tightening) — do not point this at a
    /// shared folder.
    pub data_dir: Option<PathBuf>,
    /// OAuth client id for the interactive login. Defaults to the librespot
    /// session client id (Spotify's keymaster). Note upstream/spotify-player
    /// mint separate tokens for the session and the Web API; this POC uses
    /// one token for both and search is therefore unverified (see RUN.md).
    pub oauth_client_id: Option<String>,
    /// Loopback port for the OAuth redirect server.
    pub oauth_port: u16,
    /// OAuth scopes to request.
    pub scopes: Vec<String>,
    /// Request 320 kbps files instead of the 160 kbps default.
    pub bitrate_320: bool,
    /// Enable librespot player volume normalisation.
    pub normalisation: bool,
    /// Optional bounded PCM sink channel (e.g. `mpsc::sync_channel(n)`).
    /// When `None`, decoded audio is discarded (playback still runs and
    /// events fire). When `Some`, a full channel drops chunks instead of
    /// blocking the player thread or growing memory without bound.
    pub pcm_sender: Option<SyncSender<PcmChunk>>,
}

impl Default for PocConfig {
    fn default() -> Self {
        Self {
            data_dir: None,
            oauth_client_id: None,
            oauth_port: DEFAULT_OAUTH_PORT,
            scopes: DEFAULT_OAUTH_SCOPES.iter().map(|s| s.to_string()).collect(),
            bitrate_320: false,
            normalisation: false,
            pcm_sender: None,
        }
    }
}

/// One decoded PCM block from the librespot player (S16 interleaved).
#[derive(Clone, Debug, PartialEq)]
pub struct PcmChunk {
    /// Sample rate in Hz (librespot outputs 44 100 Hz).
    pub sample_rate: u32,
    /// Number of channels (2 = stereo).
    pub channels: u16,
    /// Interleaved signed-16-bit samples.
    pub samples: Vec<i16>,
}

/// Events surfaced to the caller, mapped from librespot `PlayerEvent`.
#[derive(Clone, Debug, PartialEq)]
pub enum PocEvent {
    /// A track load started.
    Started {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
        /// Start position in milliseconds.
        position_ms: u32,
    },
    /// Playback (re)started/resumed at a position.
    Playing {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
        /// Position in milliseconds.
        position_ms: u32,
    },
    /// Playback paused at a position.
    Paused {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
        /// Position in milliseconds.
        position_ms: u32,
    },
    /// Periodic position tick (250 ms cadence, see [`login_oauth`]).
    Position {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
        /// Position in milliseconds.
        position_ms: u32,
    },
    /// Seek completed.
    Seeked {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
        /// Position in milliseconds after the seek.
        position_ms: u32,
    },
    /// Track reached its end.
    Ended {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
    },
    /// Track could not be loaded/played. On accounts Spotifyside-refused for
    /// audio keys this is where `audio key error 0 1` surfaces (the player
    /// falls back to undecryptable bytes, decoding fails, track skipped) -
    /// see `AUDIO-KEY-STATUS.md`. There is no workaround.
    Unavailable {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
    },
    /// Playback stopped by the caller.
    Stopped {
        /// Canonical `spotify:track:<id>` URI.
        track_id: String,
    },
}

/// Pure mapping from librespot player events to [`PocEvent`].
/// Returns `None` for events this POC does not surface (volume, shuffle,
/// session/connect bookkeeping, `TrackChanged` metadata, preload hints).
pub fn map_player_event(event: &PlayerEvent) -> Option<PocEvent> {
    fn uri(u: &SpotifyUri) -> String {
        u.to_uri().unwrap_or_default()
    }
    Some(match event {
        PlayerEvent::Loading {
            track_id,
            position_ms,
            ..
        } => PocEvent::Started {
            track_id: uri(track_id),
            position_ms: *position_ms,
        },
        PlayerEvent::Playing {
            track_id,
            position_ms,
            ..
        } => PocEvent::Playing {
            track_id: uri(track_id),
            position_ms: *position_ms,
        },
        PlayerEvent::Paused {
            track_id,
            position_ms,
            ..
        } => PocEvent::Paused {
            track_id: uri(track_id),
            position_ms: *position_ms,
        },
        PlayerEvent::PositionChanged {
            track_id,
            position_ms,
            ..
        } => PocEvent::Position {
            track_id: uri(track_id),
            position_ms: *position_ms,
        },
        PlayerEvent::Seeked {
            track_id,
            position_ms,
            ..
        } => PocEvent::Seeked {
            track_id: uri(track_id),
            position_ms: *position_ms,
        },
        PlayerEvent::EndOfTrack { track_id, .. } => PocEvent::Ended {
            track_id: uri(track_id),
        },
        PlayerEvent::Unavailable { track_id, .. } => PocEvent::Unavailable {
            track_id: uri(track_id),
        },
        PlayerEvent::Stopped { track_id, .. } => PocEvent::Stopped {
            track_id: uri(track_id),
        },
        _ => return None,
    })
}

/// Metadata for one track, resolved through the authenticated librespot
/// session (`librespot-metadata`). Not the Web API.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackMetadata {
    /// Canonical `spotify:track:<id>` URI.
    pub id: String,
    /// Track title.
    pub name: String,
    /// Comma-joined artist display string.
    pub artists: String,
    /// Album title.
    pub album: String,
    /// Duration in milliseconds as reported by librespot-metadata.
    pub duration_ms: u32,
    /// Spotify popularity (0-100).
    pub popularity: i32,
    /// Whether the track is marked explicit.
    pub is_explicit: bool,
    /// Whether Spotify reports lyrics available for this track.
    pub has_lyrics: bool,
}

/// One Web API search hit. `id` is the bare 22-character Spotify id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// Bare 22-character Spotify track id.
    pub id: String,
    /// Canonical `spotify:track:<id>` URI.
    pub uri: String,
    /// Track title.
    pub name: String,
    /// Comma-joined artist display string.
    pub artists: String,
    /// Album title.
    pub album: String,
    /// Duration in milliseconds (Web API `duration_ms`).
    pub duration_ms: u32,
}

/// Parse a bare id, `spotify:track:` URI, or open.spotify.com track URL
/// (incl. `intl-xx` prefixes and `?si=` query strings) into a track URI.
/// Album/playlist/artist URIs are rejected: the bare librespot `Player`
/// only loads single playable items.
pub fn parse_track_uri(input: &str) -> Result<SpotifyUri, PocError> {
    // Truncated echo: errors must stay log-sized on hostile huge input.
    let shown: String = input.chars().take(80).collect();
    let shown = if input.chars().count() > 80 {
        format!("{shown}…")
    } else {
        shown
    };
    let invalid = |why: &str| PocError::InvalidTrack(format!("`{shown}`: {why}"));
    if input.len() > 1024 {
        return Err(invalid("input too long"));
    }
    let cleaned = input.trim().split(['?', '#']).next().unwrap_or("").trim();
    if cleaned.is_empty() {
        return Err(invalid("empty input"));
    }
    let uri = if cleaned.starts_with("spotify:") {
        SpotifyUri::from_uri(cleaned).map_err(|e| invalid(&e.to_string()))?
    } else if cleaned.contains("://") {
        let host = cleaned
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("");
        // No userinfo tricks ("evil@open.spotify.com"); a ":port" suffix
        // already fails the host comparison below.
        if host.contains('@') {
            return Err(invalid("not a spotify track URL"));
        }
        let host = host.to_ascii_lowercase();
        if !(host == "spotify.com" || host.ends_with(".spotify.com")) {
            return Err(invalid("not a spotify track URL"));
        }
        let id = cleaned
            .split("/track/")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| invalid("not a spotify track URL"))?;
        SpotifyUri::from_uri(&format!("spotify:track:{id}"))
            .map_err(|e| invalid(&e.to_string()))?
    } else {
        // Bare base62 id (SpotifyId::from_base62 rejects bad length/chars).
        SpotifyUri::from_uri(&format!("spotify:track:{cleaned}"))
            .map_err(|e| invalid(&e.to_string()))?
    };
    match uri {
        SpotifyUri::Track { .. } => Ok(uri),
        other => Err(invalid(&format!(
            "expected a track, got a {} URI",
            other.item_type()
        ))),
    }
}

/// Pure: parse a Spotify Web API `/v1/search?type=track` JSON body.
fn parse_search_response(value: &serde_json::Value) -> Vec<SearchHit> {
    let Some(items) = value
        .get("tracks")
        .and_then(|t| t.get("items"))
        .and_then(|i| i.as_array())
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?;
            let text = |key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let artists = item
                .get("artists")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            Some(SearchHit {
                uri: item
                    .get("uri")
                    .and_then(|u| u.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("spotify:track:{id}")),
                id: id.to_string(),
                name: text("name"),
                artists,
                album: item
                    .get("album")
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string(),
                duration_ms: item
                    .get("duration_ms")
                    .and_then(|d| d.as_u64())
                    .map(|d| u32::try_from(d).unwrap_or(u32::MAX))
                    .unwrap_or(0),
            })
        })
        .collect()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Cached OAuth token as persisted to `tokens.json`. The manual `Debug`
/// implementation is redacted so tokens can never leak via `{:?}` logging.
#[derive(Clone, Serialize, Deserialize)]
struct CachedToken {
    access_token: String,
    refresh_token: String,
    expires_at_unix: u64,
    scopes: Vec<String>,
}

impl std::fmt::Debug for CachedToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedToken")
            .field("access_token", &"<redacted>")
            .field("refresh_token", &"<redacted>")
            .field("expires_at_unix", &self.expires_at_unix)
            .field("scopes", &self.scopes)
            .finish()
    }
}

impl CachedToken {
    fn from_oauth(token: &OAuthToken) -> Self {
        let remaining = token.expires_at.saturating_duration_since(Instant::now());
        Self {
            access_token: token.access_token.clone(),
            refresh_token: token.refresh_token.clone(),
            expires_at_unix: unix_now().saturating_add(remaining.as_secs()),
            scopes: token.scopes.clone(),
        }
    }

    /// Usable when present and not expiring within the next minute.
    fn usable(&self, now_unix: u64) -> bool {
        !self.access_token.is_empty() && self.expires_at_unix > now_unix.saturating_add(60)
    }
}

fn default_data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("K4_SPOTIFY_POC_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(appdata) = env::var_os("APPDATA").filter(|d| !d.is_empty()) {
        return PathBuf::from(appdata).join("K4 Audio").join("spotify-poc");
    }
    env::temp_dir().join("k4-spotify-poc")
}

fn load_token(path: &Path) -> Result<Option<CachedToken>, PocError> {
    match fs::read_to_string(path) {
        Ok(contents) => serde_json::from_str(&contents)
            .map(Some)
            .map_err(|e| PocError::TokenCache(format!("corrupt `{}`: {e}", path.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(PocError::TokenCache(format!(
            "cannot read `{}`: {e}",
            path.display()
        ))),
    }
}

fn save_token(path: &Path, token: &CachedToken) -> Result<(), PocError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| PocError::TokenCache(format!("cannot create `{}`: {e}", parent.display())))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string(token)
        .map_err(|e| PocError::TokenCache(format!("cannot serialize token: {e}")))?;
    {
        let mut file = fs::File::create(&tmp)
            .map_err(|e| PocError::TokenCache(format!("cannot write `{}`: {e}", tmp.display())))?;
        // Unix: owner-only, set *before* writing the secret so the tmp
        // file is never briefly world-readable under a permissive umask.
        // Windows: the file lives under the per-user %APPDATA% profile,
        // which is already ACL'd to the signed-in user; std has no ACL
        // API, so nothing more to do here (see module docs).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
        }
        use std::io::Write;
        file.write_all(data.as_bytes()).map_err(|e| {
            PocError::TokenCache(format!("cannot write `{}`: {e}", tmp.display()))
        })?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        PocError::TokenCache(format!(
            "cannot store `{}`: {e}",
            path.display()
        ))
    })
}

fn build_oauth_client(
    client_id: &str,
    redirect_uri: &str,
    scopes: &[String],
) -> Result<librespot_oauth::OAuthClient, PocError> {
    let scope_refs: Vec<&str> = scopes.iter().map(String::as_str).collect();
    OAuthClientBuilder::new(client_id, redirect_uri, scope_refs)
        .open_in_browser()
        .build()
        .map_err(|e| PocError::OAuth(e.to_string()))
}

/// `Sink` implementation forwarding decoded PCM to a bounded channel
/// instead of a sound device. Backpressure policy: `try_send` — a full
/// channel (slow/absent consumer) or a dropped receiver discards the
/// chunk rather than blocking the player thread or growing memory
/// without bound (the old unbounded `mpsc` channel did the latter).
struct ChannelSink {
    sender: Option<SyncSender<PcmChunk>>,
}

impl Sink for ChannelSink {
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let Some(sender) = &self.sender {
            let samples = match &packet {
                AudioPacket::Samples(s) => converter.f64_to_s16(s),
                AudioPacket::Raw(bytes) => bytes
                    .chunks_exact(2)
                    .map(|c| i16::from_le_bytes([c[0], c[1]]))
                    .collect(),
            };
            let _ = sender.try_send(PcmChunk {
                sample_rate: librespot_playback::SAMPLE_RATE,
                channels: librespot_playback::NUM_CHANNELS as u16,
                samples,
            });
        }
        Ok(())
    }
}

#[derive(Clone)]
struct PositionState {
    track_uri: String,
    position_ms: u32,
}

/// Pure position-state transition, unit-tested below.
fn apply_event_to_position(state: &mut Option<PositionState>, event: &PocEvent) {
    match event {
        PocEvent::Started {
            track_id,
            position_ms,
        }
        | PocEvent::Playing {
            track_id,
            position_ms,
        }
        | PocEvent::Paused {
            track_id,
            position_ms,
        }
        | PocEvent::Position {
            track_id,
            position_ms,
        }
        | PocEvent::Seeked {
            track_id,
            position_ms,
        } => {
            *state = Some(PositionState {
                track_uri: track_id.clone(),
                position_ms: *position_ms,
            });
        }
        PocEvent::Ended { .. } | PocEvent::Unavailable { .. } | PocEvent::Stopped { .. } => {
            *state = None;
        }
    }
}

/// A logged-in Spotify client: librespot session + player + event stream.
///
/// Must be created via [`login_oauth`] inside a Tokio runtime (librespot's
/// `Session::new` captures the current runtime handle).
pub struct SpotifyClient {
    session: Session,
    player: Arc<Player>,
    // Kept alive for the soft-volume getter the player owns a handle to.
    _mixer: Arc<dyn Mixer>,
    events: broadcast::Sender<PocEvent>,
    position: Arc<Mutex<Option<PositionState>>>,
    token: Arc<Mutex<CachedToken>>,
    token_path: PathBuf,
    oauth_client_id: String,
    oauth_redirect_uri: String,
    oauth_scopes: Vec<String>,
    http: reqwest::Client,
}

/// Log in (cached token, refresh, or interactive browser OAuth PKCE - in
/// that order), connect a librespot session, and start the player with a
/// PCM channel sink. The interactive step opens the user's browser and
/// waits on a loopback listener; call this only from user-triggered flows.
pub async fn login_oauth(config: PocConfig) -> Result<SpotifyClient, PocError> {
    let data_dir = config.data_dir.clone().unwrap_or_else(default_data_dir);
    let token_path = data_dir.join("tokens.json");

    // Session identity: upstream default client id (keymaster on Windows).
    // ponytail: one token serves session + Web API search in this POC;
    // spotify-player mints two (distinct client ids). Split that out only
    // if search with a custom client id turns out to need it.
    let session_config = SessionConfig {
        device_id: "k4-spotify-poc".to_string(),
        ..SessionConfig::default()
    };
    let oauth_client_id = config
        .oauth_client_id
        .clone()
        .unwrap_or_else(|| session_config.client_id.clone());
    let oauth_redirect_uri = format!("http://127.0.0.1:{}/login", config.oauth_port);

    // Single read: the refresh token is taken from the same load as the
    // usable-check (the old code loaded the file twice).
    let stored = load_token(&token_path)?;
    let refresh_token = match &stored {
        Some(t) if !t.refresh_token.is_empty() => Some(t.refresh_token.clone()),
        _ => None,
    };
    let token = match stored.filter(|t| t.usable(unix_now())) {
        Some(token) => token,
        None => {
            let (client_id, redirect_uri, scopes) = (
                oauth_client_id.clone(),
                oauth_redirect_uri.clone(),
                config.scopes.clone(),
            );
            // Blocking: the OAuth callback listener and the blocking
            // reqwest exchange must not run on a Tokio worker.
            let task = tokio::task::spawn_blocking(move || -> Result<CachedToken, PocError> {
                let client = build_oauth_client(&client_id, &redirect_uri, &scopes)?;
                if let Some(refresh) = &refresh_token {
                    if let Ok(refreshed) = client.refresh_token(refresh) {
                        return Ok(CachedToken::from_oauth(&refreshed));
                    }
                    // Refresh rejected: fall through to interactive login.
                }
                let fresh = client
                    .get_access_token()
                    .map_err(|e| PocError::OAuth(e.to_string()))?;
                Ok(CachedToken::from_oauth(&fresh))
            });
            // Upstream's listener has no timeout of its own. On timeout
            // the blocking thread keeps running (and may hold the
            // loopback port until a callback arrives or the process
            // exits) — callers must not retry login in-process blindly.
            let joined = tokio::time::timeout(OAUTH_LOGIN_TIMEOUT, task)
                .await
                .map_err(|_| {
                    PocError::OAuth(format!(
                        "login timed out after {}s (browser step not completed)",
                        OAUTH_LOGIN_TIMEOUT.as_secs()
                    ))
                })?;
            let fetched = joined
                .map_err(|e| PocError::OAuth(format!("login task failed: {e}")))??;
            save_token(&token_path, &fetched)?;
            fetched
        }
    };

    let session = Session::new(session_config, None);
    session
        .connect(Credentials::with_access_token(token.access_token.clone()), false)
        .await
        .map_err(|e| PocError::Session(e.to_string()))?;

    let mixer_fn = librespot_playback::mixer::find(None)
        .ok_or_else(|| PocError::Session("no mixer available".to_string()))?;
    let mixer = mixer_fn(MixerConfig::default())
        .map_err(|e| PocError::Session(format!("mixer: {e}")))?;
    let soft_volume = mixer.get_soft_volume();

    let player_config = PlayerConfig {
        bitrate: if config.bitrate_320 {
            Bitrate::Bitrate320
        } else {
            Bitrate::Bitrate160
        },
        gapless: true,
        normalisation: config.normalisation,
        position_update_interval: Some(Duration::from_millis(250)),
        ..PlayerConfig::default()
    };

    let pcm_sender = config.pcm_sender.clone();
    let player = Player::new(player_config, session.clone(), soft_volume, move || {
        Box::new(ChannelSink {
            sender: pcm_sender.clone(),
        }) as Box<dyn Sink>
    });

    let (events, _initial_receiver) = broadcast::channel(256);
    let position: Arc<Mutex<Option<PositionState>>> = Arc::new(Mutex::new(None));
    {
        let mut player_events = player.get_player_event_channel();
        let forward_events = events.clone();
        let forward_position = Arc::clone(&position);
        tokio::spawn(async move {
            while let Some(event) = player_events.recv().await {
                if let Some(mapped) = map_player_event(&event) {
                    apply_event_to_position(&mut lock(&forward_position), &mapped);
                    // No subscribers yet is fine (broadcast send errors).
                    let _ = forward_events.send(mapped);
                }
            }
        });
    }

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| PocError::Search(format!("http client: {e}")))?;

    Ok(SpotifyClient {
        session,
        player,
        _mixer: mixer,
        events,
        position,
        token: Arc::new(Mutex::new(token)),
        token_path,
        oauth_client_id,
        oauth_redirect_uri,
        oauth_scopes: config.scopes,
        http,
    })
}

impl SpotifyClient {
    /// Play a track now, from `input` = bare id, `spotify:track:` URI, or
    /// open.spotify.com track URL. Returns the canonical track URI.
    pub fn play_track(&self, input: &str) -> Result<String, PocError> {
        let uri = parse_track_uri(input)?;
        let canonical = uri.to_uri().unwrap_or_default();
        self.player.load(uri, true, 0);
        Ok(canonical)
    }

    /// Pause playback.
    pub fn pause(&self) {
        self.player.pause();
    }

    /// Resume playback.
    pub fn resume(&self) {
        self.player.play();
    }

    /// Seek to an absolute position (clamped to u32 milliseconds).
    pub fn seek(&self, position: Duration) {
        let ms = u32::try_from(position.as_millis()).unwrap_or(u32::MAX);
        self.player.seek(ms);
    }

    /// Stop playback (the player stays usable for the next load).
    pub fn stop(&self) {
        self.player.stop();
    }

    /// Current playback position, if a track is loaded/playing/paused.
    pub fn position(&self) -> Option<Duration> {
        lock(&self.position)
            .as_ref()
            .map(|s| Duration::from_millis(u64::from(s.position_ms)))
    }

    /// Canonical URI of the track at the current position, if any.
    pub fn current_track(&self) -> Option<String> {
        lock(&self.position).as_ref().map(|s| s.track_uri.clone())
    }

    /// Subscribe to the mapped player event stream. Events broadcast while
    /// no receiver exists are dropped; a lagging receiver gets
    /// `RecvError::Lagged` and should resync via [`Self::position`].
    pub fn subscribe_events(&self) -> broadcast::Receiver<PocEvent> {
        self.events.subscribe()
    }

    /// Resolve track metadata through the authenticated librespot session.
    pub async fn resolve_metadata(&self, input: &str) -> Result<TrackMetadata, PocError> {
        let uri = parse_track_uri(input)?;
        let track = MetaTrack::get(&self.session, &uri)
            .await
            .map_err(|e| PocError::Metadata(e.to_string()))?;
        Ok(TrackMetadata {
            id: track.id.to_uri().unwrap_or_else(|_| uri.to_string()),
            name: track.name,
            artists: track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            album: track.album.name,
            duration_ms: u32::try_from(track.duration).unwrap_or(0),
            popularity: track.popularity,
            is_explicit: track.is_explicit,
            has_lyrics: track.has_lyrics,
        })
    }

    /// Search tracks via the Spotify Web API using the OAuth access token.
    /// UNVERIFIED: whether the session (keymaster) token is accepted by
    /// `/v1/search` depends on the client id used at login; a 401 triggers
    /// one token-refresh-and-retry, then an error. See RUN.md.
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<SearchHit>, PocError> {
        if query.trim().is_empty() {
            return Err(PocError::Search("empty query".to_string()));
        }
        let limit = limit.clamp(1, 50).to_string();
        let mut access_token = lock(&self.token).access_token.clone();
        for attempt in 0..2 {
            let response = self
                .http
                .get("https://api.spotify.com/v1/search")
                .bearer_auth(&access_token)
                .query(&[("q", query), ("type", "track"), ("limit", &limit)])
                .send()
                .await
                .map_err(|e| PocError::Search(e.to_string()))?;
            if response.status() == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                access_token = self.refresh_access_token().await?;
                continue;
            }
            if !response.status().is_success() {
                return Err(PocError::Search(format!(
                    "Spotify Web API search failed with HTTP {}",
                    response.status()
                )));
            }
            let value: serde_json::Value = response
                .json()
                .await
                .map_err(|e| PocError::Search(format!("invalid search response: {e}")))?;
            return Ok(parse_search_response(&value));
        }
        Err(PocError::Search("search failed after token refresh".to_string()))
    }

    async fn refresh_access_token(&self) -> Result<String, PocError> {
        let (client_id, redirect_uri, scopes, refresh_token) = {
            let current = lock(&self.token);
            (
                self.oauth_client_id.clone(),
                self.oauth_redirect_uri.clone(),
                self.oauth_scopes.clone(),
                current.refresh_token.clone(),
            )
        };
        let task = tokio::task::spawn_blocking(move || -> Result<CachedToken, PocError> {
            let client = build_oauth_client(&client_id, &redirect_uri, &scopes)?;
            let token = client
                .refresh_token(&refresh_token)
                .map_err(|e| PocError::OAuth(e.to_string()))?;
            Ok(CachedToken::from_oauth(&token))
        });
        let joined = tokio::time::timeout(OAUTH_REFRESH_TIMEOUT, task)
            .await
            .map_err(|_| {
                PocError::OAuth(format!(
                    "token refresh timed out after {}s",
                    OAUTH_REFRESH_TIMEOUT.as_secs()
                ))
            })?;
        let refreshed = joined
            .map_err(|e| PocError::OAuth(format!("refresh task failed: {e}")))??;
        save_token(&self.token_path, &refreshed)?;
        let access_token = refreshed.access_token.clone();
        *lock(&self.token) = refreshed;
        Ok(access_token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    const TRACK_URI: &str = "spotify:track:5sWHDYs0csV6RS48xBl0tH";
    const TRACK_ID: &str = "5sWHDYs0csV6RS48xBl0tH";

    #[test]
    fn parse_bare_id_uri_and_url() {
        for input in [
            TRACK_ID,
            TRACK_URI,
            "https://open.spotify.com/track/5sWHDYs0csV6RS48xBl0tH?si=abc123",
            "https://open.spotify.com/intl-de/track/5sWHDYs0csV6RS48xBl0tH",
            "  spotify:track:5sWHDYs0csV6RS48xBl0tH?si=x  ",
        ] {
            let uri = parse_track_uri(input).unwrap_or_else(|e| panic!("{input}: {e}"));
            assert_eq!(uri.to_id().unwrap(), TRACK_ID, "input: {input}");
            assert_eq!(uri.item_type(), "track");
        }
    }

    #[test]
    fn parse_rejects_non_tracks_and_garbage() {
        for input in [
            "",
            "not-a-spotify-id",
            "5sWHDYs0csV6RS48xBl0t",   // 21 chars
            "5sWHDYs0csV6RS48xBl0tHH", // 23 chars
            "spotify:album:5sWHDYs0csV6RS48xBl0tH",
            "spotify:playlist:37i9dQZF1DWSw8liJZcPOI",
            "https://open.spotify.com/album/5sWHDYs0csV6RS48xBl0tH",
            "https://example.com/track/5sWHDYs0csV6RS48xBl0tH",
        ] {
            assert!(parse_track_uri(input).is_err(), "should reject: {input}");
        }
    }

    #[test]
    fn token_cache_roundtrip_and_redacted_debug() {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = env::temp_dir().join(format!(
            "k4-spotify-poc-test-{}-{unique}",
            std::process::id()
        ));
        let path = dir.join("tokens.json");
        let token = CachedToken {
            access_token: "secret-access".to_string(),
            refresh_token: "secret-refresh".to_string(),
            expires_at_unix: unix_now() + 3600,
            scopes: vec!["streaming".to_string()],
        };
        assert!(token.usable(unix_now()));
        assert!(!CachedToken {
            expires_at_unix: unix_now(),
            ..token.clone()
        }
        .usable(unix_now()));

        assert!(load_token(&path).unwrap().is_none());
        save_token(&path, &token).unwrap();
        let loaded = load_token(&path).unwrap().expect("saved token loads");
        assert_eq!(loaded.access_token, "secret-access");
        assert_eq!(loaded.refresh_token, "secret-refresh");

        let debug = format!("{loaded:?}");
        assert!(!debug.contains("secret-access"), "debug leaks access token");
        assert!(!debug.contains("secret-refresh"), "debug leaks refresh token");
        assert!(debug.contains("redacted"));

        // Corrupt cache is an explicit error, not a silent login loop.
        fs::write(&path, "{not json").unwrap();
        assert!(matches!(load_token(&path), Err(PocError::TokenCache(_))));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn event_mapping_and_position_state() {
        let uri = SpotifyUri::from_uri(TRACK_URI).unwrap();
        let playing = PlayerEvent::Playing {
            play_request_id: 7,
            track_id: uri.clone(),
            position_ms: 1234,
        };
        assert_eq!(
            map_player_event(&playing),
            Some(PocEvent::Playing {
                track_id: TRACK_URI.to_string(),
                position_ms: 1234,
            })
        );
        assert_eq!(
            map_player_event(&PlayerEvent::EndOfTrack {
                play_request_id: 7,
                track_id: uri.clone(),
            }),
            Some(PocEvent::Ended {
                track_id: TRACK_URI.to_string(),
            })
        );
        assert_eq!(
            map_player_event(&PlayerEvent::Unavailable {
                play_request_id: 7,
                track_id: uri,
            }),
            Some(PocEvent::Unavailable {
                track_id: TRACK_URI.to_string(),
            })
        );
        assert_eq!(
            map_player_event(&PlayerEvent::VolumeChanged { volume: 42 }),
            None
        );

        let mut state = None;
        apply_event_to_position(
            &mut state,
            &PocEvent::Playing {
                track_id: TRACK_URI.to_string(),
                position_ms: 2000,
            },
        );
        assert_eq!(state.as_ref().map(|s| s.position_ms), Some(2000));
        apply_event_to_position(
            &mut state,
            &PocEvent::Ended {
                track_id: TRACK_URI.to_string(),
            },
        );
        assert!(state.is_none());
    }

    #[test]
    fn parse_rejects_userinfo_and_huge_input() {
        for input in [
            "https://evil.com@open.spotify.com/track/5sWHDYs0csV6RS48xBl0tH",
            "https://open.spotify.com@evil.com/track/5sWHDYs0csV6RS48xBl0tH",
            "https://open.spotify.com:8443/track/5sWHDYs0csV6RS48xBl0tH",
        ] {
            assert!(parse_track_uri(input).is_err(), "should reject: {input}");
        }
        // Case-insensitive host is fine.
        assert!(parse_track_uri("https://OPEN.SPOTIFY.COM/track/5sWHDYs0csV6RS48xBl0tH").is_ok());
        // Huge input: rejected, and the error echoes at most a truncated preview.
        let huge = "a".repeat(100_000);
        let err = parse_track_uri(&huge).expect_err("huge rejected");
        assert!(err.to_string().len() < 200, "error must stay log-sized: {}", err.to_string().len());
        let _ = parse_track_uri(&"🎵".repeat(5_000));
    }

    #[test]
    fn lock_recovers_from_poison() {
        let m = Arc::new(Mutex::new(1_u32));
        let m2 = Arc::clone(&m);
        let joined = std::thread::spawn(move || {
            let _g = lock(&m2);
            panic!("holder panics");
        })
        .join();
        assert!(joined.is_err());
        // Old code: .expect("mutex poisoned") panicked here forever after.
        assert_eq!(*lock(&m), 1);
    }

    #[test]
    fn search_response_parsing() {
        let value = serde_json::json!({
            "tracks": { "items": [{
                "id": TRACK_ID,
                "uri": TRACK_URI,
                "name": "Some Song",
                "artists": [{"name": "A"}, {"name": "B"}],
                "album": {"name": "Some Album"},
                "duration_ms": 213000
            }, {
                "name": "missing id is skipped"
            }] }
        });
        let hits = parse_search_response(&value);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, TRACK_ID);
        assert_eq!(hits[0].artists, "A, B");
        assert_eq!(hits[0].duration_ms, 213_000);
        assert!(parse_search_response(&serde_json::json!({})).is_empty());
    }
}
