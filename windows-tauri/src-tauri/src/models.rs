//! Shared types and pure matching logic ported from Kotlin:
//! `Track` (`player/Track.kt`), `normalizeForMatch`/`rankOnlineResults` (`k4/K4Models.kt`),
//! `pickBestMatch` (`playlistimport/PlaylistImport.kt`), clock helpers.
//! Pure logic migrated to `k4_core` (`clock`/`track`/`matching`); this module keeps the
//! Tauri `Track` shape (serde + `albumId`/`artistIds`/`artistNames`, which k4-core's
//! `Track` deliberately lacks) and adapts to/from the core types.
//! Stricter than the old local copies: clock parsing uses checked arithmetic (an
//! overflowing "99999999999:00" is unknown/0 instead of wrapping to a plausible
//! duration), and duration-gap math in `pick_best_match` cannot overflow-panic on
//! extreme `durationMs` values sent by the UI.

use serde::{Deserialize, Serialize};

pub const LOCAL_KEY_PREFIX: &str = "local:";
pub const SAAVN_KEY_PREFIX: &str = "saavn:";
pub const SPOTIFY_KEY_PREFIX: &str = "spotify:";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artists: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_text: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub artist_ids: Vec<String>,
    #[serde(default)]
    pub artist_names: Vec<String>,
}

impl Track {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artists: None,
            album: None,
            duration_text: None,
            duration_ms: None,
            thumbnail_url: None,
            explicit: false,
            album_id: None,
            artist_ids: Vec::new(),
            artist_names: Vec::new(),
        }
    }

    pub fn is_local(&self) -> bool {
        self.id.starts_with(LOCAL_KEY_PREFIX)
    }
    pub fn is_saavn(&self) -> bool {
        self.id.starts_with(SAAVN_KEY_PREFIX)
    }
    pub fn is_spotify(&self) -> bool {
        self.id.starts_with(SPOTIFY_KEY_PREFIX)
    }
    pub fn local_path(&self) -> &str {
        self.id.strip_prefix(LOCAL_KEY_PREFIX).unwrap_or(&self.id)
    }
    /// Duration from the explicit field, else parsed from `durationText` (Kotlin `durationMs`).
    pub fn duration_ms_value(&self) -> Option<i64> {
        if let Some(v) = self.duration_ms {
            if v > 0 {
                return Some(v);
            }
        }
        self.duration_text
            .as_deref()
            .map(parse_clock_to_ms)
            .filter(|&v| v > 0)
    }
    pub fn with_duration_ms(mut self, ms: i64) -> Track {
        if ms > 0 {
            self.duration_ms = Some(ms);
            if self.duration_text.is_none() {
                self.duration_text = Some(format_duration(ms));
            }
        }
        self
    }
}

/// Library row: a Track plus the counters the Kotlin `Song` table carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SongRow {
    #[serde(flatten)]
    pub track: Track,
    #[serde(default)]
    pub liked_at_ms: Option<i64>,
    #[serde(default)]
    pub total_play_time_ms: i64,
    #[serde(default)]
    pub added_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamSource {
    Local,
    #[serde(rename = "ytDlp")]
    YtDlp,
    Saavn,
    Spotify,
}

impl StreamSource {
    /// Kotlin enum name — used as the stream-cache file extension, keep identical.
    pub fn name(&self) -> &'static str {
        match self {
            StreamSource::Local => "Local",
            StreamSource::YtDlp => "YtDlp",
            StreamSource::Saavn => "Saavn",
            StreamSource::Spotify => "Spotify",
        }
    }
}

/// A resolved playable stream (Kotlin `Stream`). `temporary` streams are stand-ins:
/// never cached by the resolver, never downloaded, never precached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub url: String,
    pub source: StreamSource,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub temporary: bool,
}

impl Stream {
    pub fn new(url: impl Into<String>, source: StreamSource) -> Stream {
        Stream {
            url: url.into(),
            source,
            headers: Default::default(),
            temporary: false,
        }
    }
    pub fn temporary(mut self) -> Stream {
        self.temporary = true;
        self
    }
}

/// "3:45" -> 225000. Unparsable or overflowing -> 0, via k4-core checked arithmetic
/// (the old local copy wrapped: "99999999999:00" became a small plausible duration).
pub fn parse_clock_to_ms(value: &str) -> i64 {
    k4_core::clock::parse_clock_to_ms(value)
}

/// 65_000 -> "1:05", 3_723_000 -> "1:02:03" (Kotlin `formatDuration`), via k4-core.
pub fn format_duration(ms: i64) -> String {
    k4_core::clock::format_duration(ms)
}

// `normalize_for_match` lives in k4_core::track.

/// Converts Tauri tracks to core tracks carrying their global index in `id`, so the
/// core ranking/dedup ordering can be mapped back onto the original Track objects
/// (which carry extra fields the core type lacks).
fn to_core_indexed(tracks: &[Track], base: usize) -> Vec<k4_core::track::Track> {
    tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut ct = k4_core::track::Track::new((base + i).to_string(), t.title.clone());
            ct.artists = t.artists.clone();
            ct.album = t.album.clone();
            ct.duration_text = t.duration_text.clone();
            ct.duration_ms = t.duration_ms;
            ct.thumbnail_url = t.thumbnail_url.clone();
            ct.explicit = t.explicit;
            ct
        })
        .collect()
}

fn from_core_indexed(ranked: Vec<k4_core::track::Track>, originals: &[Track]) -> Vec<Track> {
    ranked
        .iter()
        .filter_map(|ct| ct.id.parse::<usize>().ok().and_then(|i| originals.get(i)).cloned())
        .collect()
}

/// Closest match first, duplicate title+artist rows removed (Kotlin `rankOnlineResults`), via k4-core.
pub fn rank_online_results(query: &str, songs: Vec<Track>) -> Vec<Track> {
    let core = to_core_indexed(&songs, 0);
    from_core_indexed(k4_core::track::rank_online_results(query, core), &songs)
}

/// YouTube FIRST, JioSaavn second; dedup before ranking so a track on both survives once,
/// as the YouTube copy (Kotlin `mergeOnlineResults`), via k4-core.
pub fn merge_online_results(query: &str, youtube: Vec<Track>, jiosaavn: Vec<Track>, limit: usize) -> Vec<Track> {
    let yt_len = youtube.len();
    let mut combined = youtube;
    combined.extend(jiosaavn);
    let core_yt = to_core_indexed(&combined[..yt_len], 0);
    let core_sa = to_core_indexed(&combined[yt_len..], yt_len);
    from_core_indexed(
        k4_core::track::merge_online_results(query, core_yt, core_sa, limit),
        &combined,
    )
}

/// One catalogue candidate for a wanted track. Payload is the candidate's id
/// (k4-core `Candidate`); callers look the full Track back up by that id.
pub use k4_core::matching::Candidate;

// `core_title` lives in k4_core::matching.

/// Lowercase with length-changing mappings pre-expanded (e.g. 'İ' -> "i̇").
/// k4-core's artist splitter byte-indexes the *original* string with offsets taken
/// from its lowercased copy, which diverges (and can panic on a non-char-boundary
/// slice) exactly for those chars; feeding it an already-lowercased string makes
/// the offsets align. Normalized pieces are unchanged: `normalize_for_match`
/// lowercases anyway.
fn stable_lower(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Picks the candidate that really is the wanted song, or None. Port of Kotlin
/// `pickBestMatch` via k4-core: core title must match, recording editions must agree,
/// artist phrase must match when both known (a missing artist can be corroborated by
/// duration <=6 s), >10 s drift rejects. Ties: score, then closest duration, then
/// search order. Duration gaps use checked subtraction (no overflow panic).
pub fn pick_best_match(
    title: &str,
    artist: &str,
    duration_ms: Option<i64>,
    candidates: &[Candidate],
) -> Option<Candidate> {
    let lowered: Vec<Candidate> = candidates
        .iter()
        .map(|c| Candidate {
            title: stable_lower(&c.title),
            artist: stable_lower(&c.artist),
            duration_ms: c.duration_ms,
            payload: c.payload.clone(),
        })
        .collect();
    k4_core::matching::pick_best_match(&stable_lower(title), &stable_lower(artist), duration_ms, &lowered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(title: &str, artist: &str, ms: Option<i64>, payload: &str) -> Candidate {
        Candidate {
            title: title.into(),
            artist: artist.into(),
            duration_ms: ms,
            payload: payload.into(),
        }
    }

    #[test]
    fn clock_round_trip() {
        assert_eq!(parse_clock_to_ms("1:05"), 65_000);
        assert_eq!(parse_clock_to_ms("1:02:03"), 3_723_000);
        assert_eq!(parse_clock_to_ms("junk"), 0);
        assert_eq!(format_duration(65_000), "1:05");
        assert_eq!(format_duration(3_723_000), "1:02:03");
        assert_eq!(format_duration(0), "0:00");
    }

    #[test]
    fn clock_overflow_is_unknown_not_wrapped() {
        // Regression: the old local copy wrapped ("99999999999:00" -> small plausible ms).
        assert_eq!(parse_clock_to_ms("9999999999999999:00"), 0);
    }

    #[test]
    fn normalize_strips_accents_and_punct() {
        assert_eq!(k4_core::track::normalize_for_match("  Café   del Mar! "), "cafe del mar");
        assert_eq!(k4_core::track::normalize_for_match("Arijit Singh"), "arijit singh");
    }

    #[test]
    fn duration_tiebreak_beats_search_order() {
        // Equal scores: exact duration wins over a 5 s-off earlier candidate (PickBestMatchTest).
        let want = Some(200_000);
        let list = vec![
            cand("Song", "Artist", Some(205_000), "early"),
            cand("Song", "Artist", Some(200_000), "exact"),
        ];
        assert_eq!(pick_best_match("Song", "Artist", want, &list).unwrap().payload, "exact");
    }

    #[test]
    fn known_duration_beats_unknown() {
        let list = vec![
            cand("Song", "Artist", None, "unknown"),
            cand("Song", "Artist", Some(199_000), "known"),
        ];
        assert_eq!(pick_best_match("Song (Official Audio)", "Artist", Some(200_000), &list).unwrap().payload, "known");
    }

    #[test]
    fn rejects_wrong_edition_and_big_drift() {
        let live = vec![cand("Song (Live)", "Artist", Some(200_000), "live")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &live).is_none());
        let drift = vec![cand("Song", "Artist", Some(215_000), "drift")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &drift).is_none());
        let other = vec![cand("Different", "Artist", Some(200_000), "other")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &other).is_none());
    }

    #[test]
    fn edition_tails_and_featured_artists_match() {
        let list = vec![cand("Song (feat. Guest) [Official Music Video]", "Artist, Guest", Some(200_040), "hit")];
        let m = pick_best_match("Song", "Artist", Some(200_000), &list);
        assert_eq!(m.unwrap().payload, "hit");
        let remaster = vec![cand("Song - Remastered 2011", "Artist", Some(200_000), "r")];
        assert_eq!(pick_best_match("Song", "Artist", Some(200_000), &remaster).unwrap().payload, "r");
    }

    #[test]
    fn missing_artist_needs_duration_corrobation() {
        let list = vec![cand("Song", "", Some(200_000), "hit")];
        assert_eq!(pick_best_match("Song", "Artist", Some(200_000), &list).unwrap().payload, "hit");
        let list2 = vec![cand("Song", "", None, "hit")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &list2).is_none());
    }

    #[test]
    fn merge_prefers_youtube_and_ranks() {
        let mut youtube = Track::new("vid1", "Kesariya").with_duration_ms(200_000);
        youtube.artists = Some("Arijit Singh".into());
        let yt = vec![youtube];
        let mut sa = Track::new("saavn:id:1", "Kesariya");
        sa.artists = Some("Arijit Singh".into());
        let merged = merge_online_results("Kesariya", yt, vec![sa], 40);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "vid1");
    }

    #[test]
    fn core_title_keeps_part_numbers() {
        assert_eq!(k4_core::matching::core_title("Song (Part 2)"), "song part 2");
        assert_eq!(k4_core::matching::core_title("Song (From Movie)"), "song");
    }

    #[test]
    fn pick_extreme_durations_do_not_panic() {
        // Regression: (w - h).abs() overflowed on i64 extremes from UI-supplied tracks.
        let list = vec![cand("Song", "Artist", Some(i64::MIN), "min")];
        assert!(pick_best_match("Song", "Artist", Some(i64::MAX), &list).is_none());
        let exact = vec![cand("Song", "Artist", Some(i64::MAX), "max")];
        assert_eq!(
            pick_best_match("Song", "Artist", Some(i64::MAX), &exact).unwrap().payload,
            "max"
        );
    }

    #[test]
    fn pick_artist_with_length_changing_lowercase_does_not_panic() {
        // Regression: 'İ' lowercases to 2 chars; offsets taken from the lowercased
        // artist must not slice the original on a non-boundary ("İ,é" panicked).
        let list = vec![cand("Song", "İ,é", Some(200_000), "hit")];
        assert_eq!(
            pick_best_match("Song", "İ,é", Some(200_000), &list).unwrap().payload,
            "hit"
        );
    }
}
