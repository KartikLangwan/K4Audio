//! Stream-resolver policy as pure decision functions (Tauri `resolver.rs`,
//! itself a port of Kotlin `player/StreamResolver.kt`).
//!
//! The async machinery (flights, spawned races, yt-dlp subprocess, caches
//! with clocks) stays in Tauri/Android; what is shared is every *decision*:
//! the Spotify race ordering/budget, cache freshness, the YouTube-block
//! window, and the yt-dlp failure classification. Time is always an input
//! (`elapsed_ms`, `now_ms`), never read here, so both platforms' tests —
//! and the state machine below — are deterministic.
//!
//! Spotify race rule (the Kotlin/Tauri contract): YouTube Music gets a
//! 1.5 s head start, then JioSaavn may win, but a YouTube answer inside the
//! 6.5 s total budget still outranks Saavn. The ~30 s Spotify preview is
//! prefetched from t=0 for non-patient plays and is the last resort only;
//! it is marked `temporary` so it is never cached and never downloaded as
//! a complete song.

/// Tunables copied verbatim from Tauri `resolver.rs` / Kotlin StreamResolver.
pub const CACHE_TTL_MS: i64 = 3 * 60 * 60 * 1000;
pub const PRECACHE_DELAY_MS: u64 = 3_000;
pub const DIRECT_TIMEOUT_MS: u64 = 8_000;
pub const SLOW_YOUTUBE_MS: u64 = 1_500;
pub const SPOTIFY_RACE_GRACE_MS: u64 = 1_500;
pub const SPOTIFY_RACE_BUDGET_MS: u64 = 6_500;
/// How long past the race a non-patient play may still wait for the
/// prefetched Spotify preview (Tauri: `tokio::time::timeout(3s, preview)`).
pub const SPOTIFY_PREVIEW_AWAIT_MS: u64 = 3_000;
pub const YT_DLP_TIMEOUT_S: u64 = 30;
pub const BLOCK_PAUSE_MS: i64 = 10 * 60 * 1000;

/// Default policy = the copied tunnel constants. Exists as a struct so a
/// caller (or a test) can pin/inspect the whole budget in one place; the
/// decision functions take it explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolverPolicy {
    pub cache_ttl_ms: i64,
    pub direct_timeout_ms: u64,
    pub slow_youtube_ms: u64,
    pub spotify_grace_ms: u64,
    pub spotify_budget_ms: u64,
    pub spotify_preview_await_ms: u64,
    pub yt_dlp_timeout_s: u64,
    pub block_pause_ms: i64,
}

impl Default for ResolverPolicy {
    fn default() -> Self {
        ResolverPolicy {
            cache_ttl_ms: CACHE_TTL_MS,
            direct_timeout_ms: DIRECT_TIMEOUT_MS,
            slow_youtube_ms: SLOW_YOUTUBE_MS,
            spotify_grace_ms: SPOTIFY_RACE_GRACE_MS,
            spotify_budget_ms: SPOTIFY_RACE_BUDGET_MS,
            spotify_preview_await_ms: SPOTIFY_PREVIEW_AWAIT_MS,
            yt_dlp_timeout_s: YT_DLP_TIMEOUT_S,
            block_pause_ms: BLOCK_PAUSE_MS,
        }
    }
}

/// Where a stream came from (the resolver's `StreamSource`, minus Local —
/// local files never go through the race).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    YouTubeMusic,
    JioSaavn,
    SpotifyPreview,
}

/// A resolved choice plus its caching/download permissions. `temporary`
/// streams are stand-ins: never cached, never downloaded, never precached.
/// The Spotify preview is always temporary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamChoice {
    pub source: SourceKind,
    pub temporary: bool,
}

impl StreamChoice {
    pub fn new(source: SourceKind, temporary: bool) -> Self {
        StreamChoice { source, temporary }
    }
    /// The preview invariant, in one place: previews are never cacheable
    /// or downloadable, whatever a caller asks for.
    pub fn is_cacheable(&self) -> bool {
        !self.temporary && self.source != SourceKind::SpotifyPreview
    }
    pub fn is_downloadable(&self) -> bool {
        self.is_cacheable()
    }
}

/// State of one raced source at snapshot time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Pending,
    Ready,
    /// Answered, but with nothing playable (Kotlin/Tauri `null` answer).
    Empty,
    /// Failed to answer (dead connection degraded to no-answer upstream).
    Failed,
}

impl SourceState {
    fn is_done(&self) -> bool {
        matches!(self, SourceState::Empty | SourceState::Failed)
    }
    fn is_ready(&self) -> bool {
        matches!(self, SourceState::Ready)
    }
}

/// Everything the Spotify-race decision needs, as one owned snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotifyRaceState {
    pub youtube: SourceState,
    pub saavn: SourceState,
    /// Prefetched from t=0 for non-patient plays; `Pending` forever for
    /// patient plays (the prefetcher is never started).
    pub preview: SourceState,
    /// Milliseconds since the race started.
    pub elapsed_ms: u64,
    /// Patient = precache/download-ahead: full song or nothing, no preview.
    pub patient: bool,
    /// Absolute elapsed-ms deadline for waiting on the preview, if the
    /// caller already knows when its race ended (both sources done early).
    /// `None` = budget + preview-await window.
    pub preview_deadline_ms: Option<u64>,
}

impl SpotifyRaceState {
    pub fn new(youtube: SourceState, saavn: SourceState, preview: SourceState, elapsed_ms: u64, patient: bool) -> Self {
        SpotifyRaceState {
            youtube,
            saavn,
            preview,
            elapsed_ms,
            patient,
            preview_deadline_ms: None,
        }
    }

    fn preview_deadline(&self, policy: &ResolverPolicy) -> u64 {
        match self.preview_deadline_ms {
            Some(d) => d,
            // saturating: a caller-built policy near u64::MAX must not overflow-panic.
            None => policy.spotify_budget_ms.saturating_add(policy.spotify_preview_await_ms),
        }
    }
}

/// The race verdict at one snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceDecision {
    /// Keep waiting; see `next_deadline_ms` for when to re-decide.
    Wait,
    AcceptYouTube,
    AcceptSaavn,
    /// Accept the Spotify preview (temporary by construction).
    AcceptPreview,
    /// Budget/deadlines exhausted with nothing acceptable.
    Fail,
}

impl RaceDecision {
    pub fn choice(&self) -> Option<StreamChoice> {
        match self {
            RaceDecision::AcceptYouTube => Some(StreamChoice::new(SourceKind::YouTubeMusic, false)),
            RaceDecision::AcceptSaavn => Some(StreamChoice::new(SourceKind::JioSaavn, false)),
            RaceDecision::AcceptPreview => Some(StreamChoice::new(SourceKind::SpotifyPreview, true)),
            RaceDecision::Wait | RaceDecision::Fail => None,
        }
    }
    pub fn code(&self) -> i32 {
        match self {
            RaceDecision::Wait => 0,
            RaceDecision::AcceptYouTube => 1,
            RaceDecision::AcceptSaavn => 2,
            RaceDecision::AcceptPreview => 3,
            RaceDecision::Fail => 4,
        }
    }
}

/// The Spotify race decision (Tauri `race_spotify_sources` +
/// `choose_spotify_preview`, as one pure function of a snapshot):
///
/// * YouTube `Ready` inside the budget wins outright (grace or not).
/// * Saavn `Ready` wins once the grace has passed, or immediately if
///   YouTube is already done (empty/failed) — during the grace with
///   YouTube still pending, Saavn waits: it may be ready, but YouTube
///   gets its head start first (the async race only polls Saavn after
///   the grace timeout, and then biased-selects YouTube first).
/// * Both full sources done: the preview (if any) decides immediately.
/// * Past the budget, full sources are discarded even if ready — the
///   tasks have been aborted by then. Non-patient plays may still take
///   the preview until its deadline; patient plays fail.
pub fn decide_spotify_race(policy: &ResolverPolicy, state: &SpotifyRaceState) -> RaceDecision {
    let elapsed = state.elapsed_ms;
    if elapsed <= policy.spotify_budget_ms {
        if state.youtube.is_ready() {
            return RaceDecision::AcceptYouTube;
        }
        if state.saavn.is_ready() && (elapsed >= policy.spotify_grace_ms || state.youtube.is_done()) {
            return RaceDecision::AcceptSaavn;
        }
        if state.youtube.is_done() && state.saavn.is_done() {
            if state.patient {
                return RaceDecision::Fail;
            }
            return match state.preview {
                SourceState::Ready => RaceDecision::AcceptPreview,
                SourceState::Pending => {
                    if elapsed >= state.preview_deadline(policy) {
                        RaceDecision::Fail
                    } else {
                        RaceDecision::Wait
                    }
                }
                SourceState::Empty | SourceState::Failed => RaceDecision::Fail,
            };
        }
        return RaceDecision::Wait;
    }
    // Budget exhausted: full sources no longer count.
    if state.patient {
        return RaceDecision::Fail;
    }
    match state.preview {
        SourceState::Ready => RaceDecision::AcceptPreview,
        SourceState::Pending => {
            if elapsed < state.preview_deadline(policy) {
                RaceDecision::Wait
            } else {
                RaceDecision::Fail
            }
        }
        SourceState::Empty | SourceState::Failed => RaceDecision::Fail,
    }
}

/// When the race should next be re-decided (absolute elapsed-ms), or `None`
/// when the decision is already terminal. Mirrors the async loop's sleeps:
/// wake at the grace boundary to reconsider a ready Saavn, at the budget
/// to stop accepting full sources, at the preview deadline to give up.
pub fn next_deadline_ms(policy: &ResolverPolicy, state: &SpotifyRaceState) -> Option<u64> {
    if decide_spotify_race(policy, state) != RaceDecision::Wait {
        return None;
    }
    let elapsed = state.elapsed_ms;
    if elapsed < policy.spotify_grace_ms && state.youtube == SourceState::Pending && !state.saavn.is_ready() {
        return Some(policy.spotify_grace_ms);
    }
    if state.youtube.is_done() && state.saavn.is_done() {
        return Some(state.preview_deadline(policy));
    }
    if elapsed < policy.spotify_budget_ms {
        // Includes the grace-expired-with-Saavn-ready case via grace check
        // above being false (Saavn ready) — wake at budget if nothing lands.
        if elapsed < policy.spotify_grace_ms {
            return Some(policy.spotify_grace_ms);
        }
        return Some(policy.spotify_budget_ms);
    }
    Some(state.preview_deadline(policy))
}

/// Full recordings outrank the short Spotify preview; between full sources
/// YouTube wins whenever both are in hand (Tauri `prefer_full_source`).
pub fn prefer_full_source(youtube: Option<SourceKind>, saavn: Option<SourceKind>) -> Option<SourceKind> {
    youtube.or(saavn)
}

/// Cache freshness: `now - cached_at < TTL` (Tauri `resolve_now`). A
/// future `cached_at` (clock moved backwards) counts as fresh, as before.
pub fn cache_is_fresh(cached_at_ms: i64, now_ms: i64, policy: &ResolverPolicy) -> bool {
    now_ms.saturating_sub(cached_at_ms) < policy.cache_ttl_ms
}

/// Is YouTube currently blocked on this network (Tauri `youtube_blocked`,
/// with the clock as an explicit input).
pub fn youtube_blocked(now_ms: u64, blocked_until_ms: u64) -> bool {
    now_ms < blocked_until_ms
}

/// The block window after a bot-block answer (10 minutes, Tauri
/// `on_youtube_blocked`).
pub fn blocked_until_ms(now_ms: i64, policy: &ResolverPolicy) -> i64 {
    now_ms.saturating_add(policy.block_pause_ms)
}

const BLOCKED_SIGNS: &[&str] = &["not a bot", "HTTP Error 429", "LOGIN_REQUIRED", "page needs to be reloaded"];
const GONE_SIGNS: &[&str] = &[
    "Video unavailable",
    "This video is unavailable",
    "Private video",
    "has been removed",
    "copyright",
    "not available in your country",
];

/// How a yt-dlp failure should be read (Tauri `yt_dlp_once` tail): known
/// bot-block signs retry with the alt client and pause YouTube; known
/// gone-video signs do not; anything else is `Odd`: worth trying another client,
/// but no proof that the network is blocked (Kotlin `ytDlpNow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YtDlpFailure {
    Blocked,
    Gone,
    Odd,
}

pub fn classify_yt_dlp_error(last_error_line: &str) -> YtDlpFailure {
    if BLOCKED_SIGNS.iter().any(|s| last_error_line.contains(s)) {
        YtDlpFailure::Blocked
    } else if GONE_SIGNS.iter().any(|s| last_error_line.contains(s)) {
        YtDlpFailure::Gone
    } else {
        YtDlpFailure::Odd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SourceState::{Empty, Failed, Pending, Ready};

    fn policy() -> ResolverPolicy {
        ResolverPolicy::default()
    }

    fn race(youtube: SourceState, saavn: SourceState, preview: SourceState, elapsed_ms: u64, patient: bool) -> SpotifyRaceState {
        SpotifyRaceState::new(youtube, saavn, preview, elapsed_ms, patient)
    }

    #[test]
    fn constants_match_tauri_tunables() {
        // Tauri resolver test pins the first two; the rest are copied from
        // the same const block.
        assert_eq!(SPOTIFY_RACE_GRACE_MS, 1_500);
        assert_eq!(SPOTIFY_RACE_BUDGET_MS, 6_500);
        assert_eq!(SPOTIFY_PREVIEW_AWAIT_MS, 3_000);
        assert_eq!(CACHE_TTL_MS, 3 * 60 * 60 * 1000);
        assert_eq!(DIRECT_TIMEOUT_MS, 8_000);
        assert_eq!(SLOW_YOUTUBE_MS, 1_500);
        assert_eq!(YT_DLP_TIMEOUT_S, 30);
        assert_eq!(BLOCK_PAUSE_MS, 10 * 60 * 1000);
        assert_eq!(PRECACHE_DELAY_MS, 3_000);
    }

    #[test]
    fn youtube_ready_within_grace_wins_immediately() {
        let s = race(Pending, Pending, Pending, 0, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Wait);
        let s = race(Ready, Pending, Pending, 100, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptYouTube);
        // Even with Saavn also ready, YouTube outranks it (prefer_full_source).
        let s = race(Ready, Ready, Ready, 2_000, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptYouTube);
        assert_eq!(
            prefer_full_source(Some(SourceKind::YouTubeMusic), Some(SourceKind::JioSaavn)),
            Some(SourceKind::YouTubeMusic)
        );
        assert_eq!(
            prefer_full_source(None, Some(SourceKind::JioSaavn)),
            Some(SourceKind::JioSaavn)
        );
    }

    #[test]
    fn saavn_waits_for_grace_while_youtube_pending() {
        let s = race(Pending, Ready, Pending, 1_000, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Wait);
        assert_eq!(next_deadline_ms(&policy(), &s), Some(SPOTIFY_RACE_GRACE_MS));
        let s = race(Pending, Ready, Pending, SPOTIFY_RACE_GRACE_MS, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptSaavn);
    }

    #[test]
    fn saavn_wins_immediately_when_youtube_done() {
        let s = race(Empty, Ready, Pending, 100, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptSaavn);
        let s = race(Failed, Ready, Pending, 100, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptSaavn);
    }

    #[test]
    fn late_youtube_inside_budget_still_wins() {
        // The async race keeps YouTube alive past the grace until the budget.
        let s = race(Ready, Pending, Pending, 6_000, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptYouTube);
        let s = race(Ready, Pending, Pending, SPOTIFY_RACE_BUDGET_MS, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptYouTube);
    }

    #[test]
    fn full_sources_discarded_after_budget_preview_takes_over() {
        let s = race(Ready, Ready, Ready, SPOTIFY_RACE_BUDGET_MS + 1, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptPreview);
        let choice = decide_spotify_race(&policy(), &s).choice().expect("preview choice");
        assert_eq!(choice.source, SourceKind::SpotifyPreview);
        assert!(choice.temporary);
        assert!(!choice.is_cacheable(), "preview is never cached");
        assert!(!choice.is_downloadable(), "preview is never downloaded");
    }

    #[test]
    fn patient_plays_never_get_preview() {
        let s = race(Empty, Empty, Ready, 100, true);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
        let s = race(Pending, Pending, Ready, SPOTIFY_RACE_BUDGET_MS + 1, true);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
    }

    #[test]
    fn both_full_done_preview_decides_immediately() {
        let s = race(Empty, Failed, Ready, 200, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::AcceptPreview);
        let s = race(Empty, Empty, Empty, 200, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
        let s = race(Empty, Empty, Pending, 200, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Wait);
        assert_eq!(
            next_deadline_ms(&policy(), &s),
            Some(SPOTIFY_RACE_BUDGET_MS + SPOTIFY_PREVIEW_AWAIT_MS)
        );
    }

    #[test]
    fn preview_wait_window_expires() {
        let s = race(Pending, Pending, Pending, SPOTIFY_RACE_BUDGET_MS + 1, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Wait);
        assert_eq!(
            next_deadline_ms(&policy(), &s),
            Some(SPOTIFY_RACE_BUDGET_MS + SPOTIFY_PREVIEW_AWAIT_MS)
        );
        let s = race(Pending, Pending, Pending, SPOTIFY_RACE_BUDGET_MS + SPOTIFY_PREVIEW_AWAIT_MS, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
        assert_eq!(next_deadline_ms(&policy(), &s), None);
    }

    #[test]
    fn custom_preview_deadline_after_early_race_end() {
        // Both full sources done at 800 ms; caller set preview deadline 800+3000.
        let mut s = race(Empty, Empty, Pending, 3_799, false);
        s.preview_deadline_ms = Some(3_800);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Wait);
        s.elapsed_ms = 3_800;
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
    }

    #[test]
    fn deadlines_are_terminal_when_not_waiting() {
        for (s, want) in [
            (race(Ready, Pending, Pending, 10, false), RaceDecision::AcceptYouTube),
            (race(Empty, Empty, Empty, 10, false), RaceDecision::Fail),
            (race(Pending, Ready, Pending, 2_000, false), RaceDecision::AcceptSaavn),
        ] {
            assert_eq!(decide_spotify_race(&policy(), &s), want);
            assert_eq!(next_deadline_ms(&policy(), &s), None);
        }
        let s = race(Pending, Pending, Pending, 100, false);
        assert_eq!(next_deadline_ms(&policy(), &s), Some(SPOTIFY_RACE_GRACE_MS));
        let s = race(Pending, Pending, Pending, 2_000, false);
        assert_eq!(next_deadline_ms(&policy(), &s), Some(SPOTIFY_RACE_BUDGET_MS));
    }

    #[test]
    fn choices_mark_only_preview_temporary() {
        assert_eq!(
            RaceDecision::AcceptYouTube.choice(),
            Some(StreamChoice::new(SourceKind::YouTubeMusic, false))
        );
        assert_eq!(
            RaceDecision::AcceptSaavn.choice(),
            Some(StreamChoice::new(SourceKind::JioSaavn, false))
        );
        assert_eq!(RaceDecision::Wait.choice(), None);
        assert_eq!(RaceDecision::Fail.choice(), None);
        assert!(StreamChoice::new(SourceKind::JioSaavn, false).is_cacheable());
        assert!(!StreamChoice::new(SourceKind::JioSaavn, true).is_cacheable());
        assert!(!StreamChoice::new(SourceKind::SpotifyPreview, false).is_cacheable());
    }

    #[test]
    fn extreme_policy_and_elapsed_do_not_overflow() {
        let mut p = policy();
        p.spotify_budget_ms = u64::MAX;
        p.spotify_preview_await_ms = u64::MAX;
        for elapsed in [0_u64, u64::MAX] {
            for states in [
                (Pending, Pending, Pending),
                (Empty, Empty, Pending),
                (Ready, Ready, Ready),
            ] {
                let s = race(states.0, states.1, states.2, elapsed, false);
                let _ = decide_spotify_race(&p, &s);
                let _ = next_deadline_ms(&p, &s);
            }
        }
        // default policy, max elapsed: terminal, no panic
        let s = race(Pending, Pending, Pending, u64::MAX, false);
        assert_eq!(decide_spotify_race(&policy(), &s), RaceDecision::Fail);
    }

    #[test]
    fn cache_freshness_and_block_window() {
        let p = policy();
        assert!(cache_is_fresh(1_000, 1_000 + CACHE_TTL_MS - 1, &p));
        assert!(!cache_is_fresh(1_000, 1_000 + CACHE_TTL_MS, &p));
        assert!(cache_is_fresh(5_000, 4_000, &p), "clock skew backwards stays fresh");
        assert!(!youtube_blocked(100, 100));
        assert!(youtube_blocked(99, 100));
        assert_eq!(blocked_until_ms(1_000, &p), 1_000 + BLOCK_PAUSE_MS);
    }

    #[test]
    fn yt_dlp_error_classification() {
        assert_eq!(classify_yt_dlp_error("ERROR: Sign in to confirm you're not a bot"), YtDlpFailure::Blocked);
        assert_eq!(classify_yt_dlp_error("HTTP Error 429: Too Many Requests"), YtDlpFailure::Blocked);
        assert_eq!(classify_yt_dlp_error("Video unavailable"), YtDlpFailure::Gone);
        assert_eq!(classify_yt_dlp_error("This video has been removed by the uploader"), YtDlpFailure::Gone);
        assert_eq!(classify_yt_dlp_error("some odd failure"), YtDlpFailure::Odd);
        // Blocked signs win when both somehow appear (Tauri order).
        assert_eq!(classify_yt_dlp_error("HTTP Error 429; Video unavailable"), YtDlpFailure::Blocked);
    }
}
