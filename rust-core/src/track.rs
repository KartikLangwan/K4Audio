//! The owned track row and search ranking (Tauri `models.rs`, ported from
//! Kotlin `k4/K4Models.kt`: `normalizeForMatch`, `rankOnlineResults`,
//! `mergeOnlineResults`, plus the `Track` duration helpers).
//!
//! Deliberate trim vs both originals: no `album_id`/`artist_ids` counters —
//! those only serve the Tauri Innertube renderer parser and the Room schema,
//! neither of which is pure-core logic (see DESIGN.md "deliberately left").

use crate::clock;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

pub const LOCAL_KEY_PREFIX: &str = "local:";
pub const SAAVN_KEY_PREFIX: &str = "saavn:";
pub const SPOTIFY_KEY_PREFIX: &str = "spotify:";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Option<String>,
    pub album: Option<String>,
    pub duration_text: Option<String>,
    pub duration_ms: Option<i64>,
    pub thumbnail_url: Option<String>,
    pub explicit: bool,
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
    /// Duration from the explicit field, else parsed from `duration_text`
    /// (Kotlin `durationMs` coercion: non-positive counts as unknown).
    pub fn duration_ms_value(&self) -> Option<i64> {
        if let Some(v) = self.duration_ms {
            if v > 0 {
                return Some(v);
            }
        }
        self.duration_text
            .as_deref()
            .map(clock::parse_clock_to_ms)
            .filter(|&v| v > 0)
    }
    pub fn with_duration_ms(mut self, ms: i64) -> Track {
        if ms > 0 {
            self.duration_ms = Some(ms);
            if self.duration_text.is_none() {
                self.duration_text = Some(clock::format_duration(ms));
            }
        }
        self
    }
}

/// Lowercase, NFD-decompose, drop combining marks, collapse every run of
/// non-alphanumerics to a single space, trim the ends (Kotlin
/// `normalizeForMatch`).
pub fn normalize_for_match(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.to_lowercase().nfd() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Closest match first, duplicate title+artist rows removed (Kotlin
/// `rankOnlineResults`). An empty normalized query returns the input as-is.
pub fn rank_online_results(query: &str, songs: Vec<Track>) -> Vec<Track> {
    let q = normalize_for_match(query);
    if q.is_empty() {
        return songs;
    }
    let tokens: Vec<String> = q.split(' ').filter(|t| !t.is_empty()).map(|t| t.to_string()).collect();
    let q_len = q.chars().count() as i64;
    let mut scored: Vec<(i64, usize, String, Track)> = songs
        .into_iter()
        .enumerate()
        .map(|(index, song)| {
            let title = normalize_for_match(&song.title);
            let artist = normalize_for_match(song.artists.as_deref().unwrap_or(""));
            let mut score: i64 = 0;
            if title == q {
                score += 300;
            } else if title.starts_with(&q) {
                score += 180;
            } else if title.contains(&format!(" {q}")) {
                score += 140;
            } else if title.contains(&q) {
                score += 90;
            }
            if artist == q {
                score += 120;
            } else if artist.starts_with(&q) {
                score += 70;
            } else if artist.contains(&format!(" {q}")) {
                score += 50;
            } else if artist.contains(&q) {
                score += 35;
            }
            for t in &tokens {
                if title.starts_with(t.as_str()) {
                    score += 18;
                } else if title.contains(&format!(" {t}")) {
                    score += 12;
                }
                if artist.contains(t.as_str()) {
                    score += 8;
                }
            }
            // Every searched word found ("kesariya arijit singh"): better than a song that only
            // has the artist. Not in the Kotlin original, which put "Arijit Singh Live" first.
            if tokens.iter().all(|t| title.contains(t.as_str()) || artist.contains(t.as_str())) {
                score += 60;
            }
            score -= ((title.chars().count() as i64 - q_len).max(0)) / 8;
            let key = format!("{title}|{artist}");
            (score, index, key, song)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (_, _, key, song) in scored {
        if seen.insert(key) {
            out.push(song);
        }
    }
    out
}

/// YouTube FIRST, JioSaavn second; dedup before ranking so a track on both
/// survives once, as the YouTube copy (Kotlin `mergeOnlineResults`).
pub fn merge_online_results(query: &str, youtube: Vec<Track>, jiosaavn: Vec<Track>, limit: usize) -> Vec<Track> {
    if jiosaavn.is_empty() {
        return rank_online_results(query, youtube).into_iter().take(limit).collect();
    }
    if youtube.is_empty() {
        return rank_online_results(query, jiosaavn).into_iter().take(limit).collect();
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut merged = Vec::with_capacity(youtube.len() + jiosaavn.len());
    for song in youtube.into_iter().chain(jiosaavn) {
        let key = format!(
            "{}|{}",
            normalize_for_match(&song.title),
            normalize_for_match(song.artists.as_deref().unwrap_or(""))
        );
        if seen.insert(key) {
            merged.push(song);
        }
    }
    rank_online_results(query, merged).into_iter().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(id: &str, title: &str, artist: &str) -> Track {
        let mut t = Track::new(id, title).with_duration_ms(200_000);
        t.artists = Some(artist.into());
        t
    }

    #[test]
    fn a_song_with_every_searched_word_comes_first() {
        let song = |id: &str, title: &str, artist: &str| {
            let mut t = Track::new(id, title);
            t.artists = Some(artist.into());
            t
        };
        let ranked = rank_online_results("kesariya arijit singh", vec![
            song("live", "Arijit Singh Live", "Arijit Singh"), song("hit", "Kesariya (From \"Brahmastra\")", "Arijit Singh"),
        ]);
        assert_eq!(ranked[0].id, "hit");
    }

    #[test]
    fn normalize_strips_accents_and_punct() {
        // Tauri models test.
        assert_eq!(normalize_for_match("  Café   del Mar! "), "cafe del mar");
        assert_eq!(normalize_for_match("Arijit Singh"), "arijit singh");
    }

    #[test]
    fn normalize_kotlin_cases() {
        // K4OnlineSearchTest.normalizeIgnoresCaseAccentsAndPunctuation.
        assert_eq!(normalize_for_match("Beyoncé!"), "beyonce");
        assert_eq!(normalize_for_match("  Rolling—in the   Deep  "), "rolling in the deep");
        assert_eq!(normalize_for_match("   "), "");
    }

    #[test]
    fn exact_title_ranks_first() {
        // K4OnlineSearchTest.exactTitleRanksFirst.
        let results = vec![
            online("a", "Believer (Live)", "Imagine Dragons"),
            online("b", "Believer", "Imagine Dragons"),
            online("c", "Believer", "Some Cover Band"),
        ];
        let ranked = rank_online_results("believer", results);
        assert_eq!(ranked.first().expect("ranked").id, "b");
    }

    #[test]
    fn duplicates_collapsed() {
        // K4OnlineSearchTest.duplicatesAreCollapsed.
        let ranked = rank_online_results(
            "kesariya",
            vec![
                online("a", "Kesariya", "Arijit Singh"),
                online("b", "Kesariya", "Arijit Singh"),
                online("c", "Kesariya", "Pritam"),
            ],
        );
        assert_eq!(ranked.len(), 2);
    }

    #[test]
    fn artist_query_finds_artist_tracks() {
        // K4OnlineSearchTest.artistQueryFindsArtistTracks.
        let ranked = rank_online_results(
            "arijit singh",
            vec![
                online("a", "Tum Hi Ho", "Arijit Singh"),
                online("b", "Shape of You", "Ed Sheeran"),
                online("c", "Kesariya", "Arijit Singh"),
            ],
        );
        let ids: Vec<&str> = ranked.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c", "b"]);
    }

    #[test]
    fn blank_query_keeps_input_order() {
        // K4OnlineSearchTest.blankQueryKeepsInputOrder.
        let input = vec![online("a", "One", "X"), online("b", "Two", "Y")];
        assert_eq!(rank_online_results("", input.clone()), input);
        assert_eq!(rank_online_results("   ", input.clone()), input);
    }

    #[test]
    fn ties_keep_catalogue_order() {
        // K4OnlineSearchTest.tiesKeepCatalogueOrder.
        let ranked = rank_online_results(
            "artist",
            vec![online("a", "Zed", "Artist"), online("b", "Abe", "Artist")],
        );
        let ids: Vec<&str> = ranked.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"]);
    }

    #[test]
    fn merge_prefers_youtube_and_ranks() {
        // Tauri models test + K4OnlineSearchTest.mergeLetsYoutubeWinADuplicate.
        let merged = merge_online_results(
            "Kesariya",
            vec![online("vid1", "Kesariya", "Arijit Singh")],
            vec![online("saavn:id:1", "Kesariya", "Arijit Singh")],
            40,
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "vid1");
    }

    #[test]
    fn merge_adds_results_missing_from_youtube() {
        // K4OnlineSearchTest.mergeAddsResultsMissingFromYoutube.
        let merged = merge_online_results(
            "kesariya",
            vec![online("yt:b", "Kesariya (Live)", "Arijit Singh")],
            vec![online("saavn:a", "Kesariya", "Arijit Singh")],
            usize::MAX,
        );
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn merge_keeps_best_matches_when_capped() {
        // K4OnlineSearchTest.mergeKeepsTheBestMatchesWhenCapped.
        let youtube: Vec<Track> = (1..=30)
            .map(|i| online(&format!("yt_y{i}"), &format!("Track {i}"), "Artist"))
            .collect();
        let merged = merge_online_results(
            "believer",
            youtube,
            vec![online("saavn_exact1", "believer", "Imagine Dragons")],
            10,
        );
        assert_eq!(merged.len(), 10);
        assert_eq!(merged[0].id, "saavn_exact1");
    }

    #[test]
    fn merge_with_no_jiosaavn_is_just_youtube() {
        // K4OnlineSearchTest.mergeWithNoJioSaavnIsJustYoutube.
        let merged = merge_online_results(
            "kesariya",
            vec![online("yt_b", "Kesariya", "Arijit Singh")],
            vec![],
            usize::MAX,
        );
        assert_eq!(merged.len(), 1);
    }

    #[test]
    fn duration_value_falls_back_to_text() {
        let mut t = Track::new("x", "T");
        assert_eq!(t.duration_ms_value(), None);
        t.duration_text = Some("3:34".into());
        assert_eq!(t.duration_ms_value(), Some(214_000));
        t.duration_ms = Some(0);
        assert_eq!(t.duration_ms_value(), Some(214_000), "non-positive field falls back");
        t.duration_ms = Some(100_000);
        assert_eq!(t.duration_ms_value(), Some(100_000));
        let w = Track::new("y", "T").with_duration_ms(65_000);
        assert_eq!(w.duration_text.as_deref(), Some("1:05"));
    }

    #[test]
    fn key_prefixes() {
        assert!(Track::new("local:/music/a.mp3", "T").is_local());
        assert_eq!(Track::new("local:/music/a.mp3", "T").local_path(), "/music/a.mp3");
        assert!(Track::new("saavn:id:x", "T").is_saavn());
        assert!(Track::new("spotify:abc", "T").is_spotify());
        assert!(!Track::new("dQw4w9WgXcQ", "T").is_spotify());
    }
}
