//! Song matching: picking the candidate that really is the wanted recording.
//! Port of Kotlin `pickBestMatch` (`app/.../playlistimport/PlaylistImport.kt`)
//! following the Tauri `models.rs` re-implementation (no regex crate there,
//! none here either — same hand parsers, same rules).
//!
//! The Tauri version is generic over the payload type; k4-core pins the
//! payload to an owned `String` (a media key / track id) because that is the
//! FFI-friendly shape both callers actually need. Returns `None` when no
//! candidate is provably the wanted song — that is a normal outcome, not an
//! error (Kotlin `null`).

use crate::track::normalize_for_match;
use crate::url::contains_word;
use std::collections::HashSet;

/// One catalogue candidate for a wanted track. `payload` is the caller's
/// identity for the candidate (video id, Saavn media key, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub title: String,
    pub artist: String,
    pub duration_ms: Option<i64>,
    pub payload: String,
}

impl Candidate {
    pub fn new(title: impl Into<String>, artist: impl Into<String>, duration_ms: Option<i64>, payload: impl Into<String>) -> Candidate {
        Candidate {
            title: title.into(),
            artist: artist.into(),
            duration_ms,
            payload: payload.into(),
        }
    }
}

const RECORDING_EDITION_WORDS: &[&str] = &[
    "live", "remix", "cover", "karaoke", "instrumental", "acoustic", "slowed", "nightcore", "sped up",
];

fn recording_edition(title: &str) -> HashSet<String> {
    let lower = title.to_lowercase();
    RECORDING_EDITION_WORDS
        .iter()
        .filter(|w| contains_word(&lower, w))
        .map(|w| w.to_string())
        .collect()
}

/// Is this "(...)" / " - ..." tail pure presentation metadata? (Kotlin
/// EDITION_PAREN/EDITION_DASH.)
fn is_edition_phrase(inner_lower_trimmed: &str) -> bool {
    let s = inner_lower_trimmed.trim();
    if s.starts_with("from ") {
        return true;
    }
    if s == "official audio" || s == "official video" || s == "official music video" {
        return true;
    }
    if s == "lyrics" || s == "lyric" || s == "lyrics video" || s == "lyric video" {
        return true;
    }
    // (yyyy )?remaster(ed)?( yyyy)?
    let mut rest = s;
    let bytes = rest.as_bytes();
    if bytes.len() > 5 && bytes[..4].iter().all(|b| b.is_ascii_digit()) && bytes[4] == b' ' {
        rest = rest[5..].trim_start();
    }
    if let Some(r) = rest.strip_prefix("remastered") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("remaster") {
        rest = r;
    } else {
        return false;
    }
    let rest = rest.trim();
    rest.is_empty() || (rest.len() == 4 && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// Title with presentation tails stripped, then normalized (Kotlin `coreTitle`).
/// Part numbers and subtitles are kept: they identify different songs.
pub fn core_title(raw: &str) -> String {
    let v0 = format!(" {raw}").to_lowercase();
    // EDITION_PAREN: " (...)" / " [...]" anywhere whose inner text is an edition phrase.
    // Final sweep: single left-to-right pass, outermost opener first,
    // replacing a cut with one space. The old rescan-from-start loop was
    // O(n^2) with a fresh char Vec per cut (101 KB hostile title with 3000
    // edition tails took 19 s in debug). One behavioural divergence vs the
    // loop: an opener whose inner text becomes an edition phrase only
    // because an inner segment was cut (e.g. "(remastered (official audio))")
    // is no longer re-checked — pathological nesting only.
    let mut v = {
        let chars: Vec<(usize, char)> = v0.char_indices().collect();
        let mut out = String::with_capacity(v0.len());
        let mut prev_space = true;
        let mut paren_close_gone = false;
        let mut bracket_close_gone = false;
        let mut i = 0;
        while i < chars.len() {
            let (byte_idx, c) = chars[i];
            if (c == '(' || c == '[') && prev_space {
                let close = if c == '(' { ')' } else { ']' };
                let gone = if c == '(' { &mut paren_close_gone } else { &mut bracket_close_gone };
                if !*gone {
                    match v0[byte_idx..].find(close) {
                        Some(end_offset) => {
                            let inner = &v0[byte_idx + 1..byte_idx + end_offset];
                            if is_edition_phrase(inner) {
                                out.push(' ');
                                prev_space = true;
                                let cut_end = byte_idx + end_offset + 1;
                                while i < chars.len() && chars[i].0 < cut_end {
                                    i += 1;
                                }
                                continue;
                            }
                        }
                        None => *gone = true,
                    }
                }
            }
            out.push(c);
            prev_space = c == ' ';
            i += 1;
        }
        out
    };
    // EDITION_DASH: trailing " - <edition>".
    loop {
        let trimmed_end = v.trim_end().len();
        let mut found: Option<usize> = None;
        for (idx, c) in v[..trimmed_end].char_indices() {
            if (c == '-' || c == '\u{2013}' || c == '\u{2014}' || c == '|')
                && idx > 0
                && v[..idx].ends_with(' ')
            {
                let tail = &v[idx + c.len_utf8()..trimmed_end];
                if is_edition_phrase(tail.trim()) {
                    found = Some(idx);
                    break;
                }
            }
        }
        match found {
            Some(idx) => {
                v.truncate(idx);
            }
            None => break,
        }
    }
    // EDITION_FEAT: cut at the first feat/ft/featuring word.
    for word in ["featuring", "feat", "ft"] {
        if let Some(idx) = find_word_start(&v, word) {
            v.truncate(idx);
            break;
        }
    }
    normalize_for_match(&v)
}

/// Byte index of the first whole-word occurrence (preceded by space/start), or None.
fn find_word_start(s: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = s[from..].find(word) {
        let idx = from + rel;
        let before_ok = idx == 0 || !s[..idx].chars().next_back().map(|c| c.is_alphanumeric()).unwrap_or(false);
        let after_idx = idx + word.len();
        let mut after = s[after_idx..].chars();
        let after_ok = match after.next() {
            None => true,
            Some(c) => {
                if word == "ft" && c == '.' {
                    // "ft." is allowed; the char after the dot must not be alphanumeric.
                    !s.get(after_idx + 1..)
                        .and_then(|rest| rest.chars().next())
                        .map(|c| c.is_alphanumeric())
                        .unwrap_or(false)
                } else {
                    !c.is_alphanumeric()
                }
            }
        };
        if before_ok && after_ok {
            // Cut from the preceding space when there is one (normalized away anyway).
            return Some(if idx > 0 && s[..idx].ends_with(' ') { idx - 1 } else { idx });
        }
        from = idx + word.len();
    }
    None
}

/// Split an artist string on `, & ; feat featuring ft` (Kotlin splitter).
fn split_artist_pieces(artist: &str) -> Vec<String> {
    let lower = artist.to_lowercase();
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for (idx, c) in lower.char_indices() {
        if c == ',' || c == '&' || c == ';' {
            cuts.push((idx, idx + c.len_utf8()));
        }
    }
    for word in ["featuring", "feat", "ft"] {
        let mut from = 0;
        while let Some(rel) = lower[from..].find(word) {
            let idx = from + rel;
            let before_ok = idx == 0 || !lower[..idx].chars().next_back().map(|c| c.is_alphanumeric()).unwrap_or(false);
            let after_idx = idx + word.len();
            let after_end = if lower[after_idx..].starts_with('.') { after_idx + 1 } else { after_idx };
            let after_ok = after_end >= lower.len()
                || !lower[after_end..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false);
            if before_ok && after_ok {
                cuts.push((idx, after_end));
            }
            from = idx + word.len();
        }
    }
    cuts.sort();
    // Slice `lower`, not `artist`: to_lowercase can change byte lengths
    // (e.g. 'İ' U+0130 -> "i\u{307}"), so lower-derived indices panicked or
    // mis-sliced the original ("İ," artist). Pieces are normalized (hence
    // lowercased) below either way, so results are unchanged.
    let mut pieces = Vec::new();
    let mut last = 0;
    for (s, e) in cuts {
        if s >= last {
            pieces.push(lower[last..s].to_string());
            last = e;
        }
    }
    pieces.push(lower[last..].to_string());
    pieces
        .iter()
        .map(|p| normalize_for_match(p))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Picks the candidate that really is the wanted song, or `None`. Port of
/// Kotlin `pickBestMatch`: core title must match, recording editions must
/// agree, artist phrase must match when both known (a missing artist can be
/// corroborated by duration ≤6 s), >10 s drift rejects outright. Ties:
/// score, then closest duration (unknown last), then search order.
pub fn pick_best_match(
    title: &str,
    artist: &str,
    duration_ms: Option<i64>,
    candidates: &[Candidate],
) -> Option<Candidate> {
    let want_title = core_title(title);
    if want_title.is_empty() {
        return None;
    }
    let want_artists = split_artist_pieces(artist);
    let wanted_edition = recording_edition(title);

    let mut best: Option<(i64, i64, usize, Candidate)> = None;
    for (index, c) in candidates.iter().enumerate() {
        if core_title(&c.title) != want_title {
            continue;
        }
        if recording_edition(&c.title) != wanted_edition {
            continue;
        }
        let have_artist = normalize_for_match(&c.artist);
        let padded = format!(" {have_artist} ");
        let artist_ok = want_artists.iter().any(|a| padded.contains(&format!(" {a} ")));
        let both_durations = match (duration_ms, c.duration_ms) {
            (Some(w), Some(h)) => Some(match w.checked_sub(h) {
                Some(d) if d != i64::MIN => d.abs(),
                _ => i64::MAX,
            }),
            _ => None,
        };
        let duration_ok = both_durations.map(|d| d <= 6_000).unwrap_or(false);
        if let Some(d) = both_durations {
            if d > 10_000 {
                continue;
            }
        }
        if !want_artists.is_empty() && !have_artist.is_empty() && !artist_ok {
            continue;
        }
        if !artist_ok && !duration_ok {
            continue;
        }
        let score = 3 + if artist_ok { 2 } else { 0 } + if duration_ok { 2 } else { 0 };
        let gap = both_durations.unwrap_or(i64::MAX);
        let better = match &best {
            None => true,
            Some((bs, bg, bi, _)) => score > *bs || (score == *bs && (gap < *bg || (gap == *bg && index < *bi))),
        };
        if better {
            best = Some((score, gap, index, c.clone()));
        }
    }
    best.map(|(_, _, _, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(title: &str, artist: &str, ms: Option<i64>, payload: &str) -> Candidate {
        Candidate::new(title, artist, ms, payload)
    }

    fn pick(candidates: Vec<Candidate>) -> Option<String> {
        pick_best_match("Song", "Artist", Some(200_000), &candidates).map(|c| c.payload)
    }

    #[test]
    fn closest_duration_wins_before_search_order() {
        // app PickBestMatchTest.closestDurationWinsBeforeSearchOrder +
        // windows PickBestMatchTest.exactDurationBeatsEarlierFiveSecondsOff.
        assert_eq!(
            pick(vec![
                cand("Song", "Artist", Some(205_000), "off5s"),
                cand("Song", "Artist", Some(200_000), "exact"),
            ]),
            Some("exact".to_string())
        );
    }

    #[test]
    fn known_duration_wins_over_unknown_at_equal_score() {
        // app + windows PickBestMatchTest.knownDurationBeatsUnknownAtEqualScore
        // (9 s off: no 6 s bonus, but a known gap beats an unknown one).
        assert_eq!(
            pick(vec![
                cand("Song", "Artist", None, "unknown"),
                cand("Song", "Artist", Some(209_000), "known"),
            ]),
            Some("known".to_string())
        );
    }

    #[test]
    fn search_order_breaks_otherwise_equal_ties() {
        // app PickBestMatchTest.searchOrderBreaksOtherwiseEqualTies.
        assert_eq!(
            pick(vec![
                cand("Song", "Artist", Some(200_000), "first"),
                cand("Song", "Artist", Some(200_000), "second"),
            ]),
            Some("first".to_string())
        );
    }

    #[test]
    fn wrong_recording_edition_and_far_duration_are_rejected() {
        // app + windows PickBestMatchTest (live recording, 15 s drift).
        assert_eq!(pick(vec![cand("Song (Live)", "Artist", Some(200_000), "live")]), None);
        assert_eq!(pick(vec![cand("Song", "Artist", Some(215_000), "drifted")]), None);
    }

    #[test]
    fn matching_ignores_edition_tails_and_accents() {
        // PlaylistImportTest.matchingIgnoresEditionTailsAndAccents.
        let best = pick_best_match(
            "Kesariya",
            "Arijit Singh",
            Some(268_000),
            &[
                cand("Kesariya (From \"Brahmastra\")", "Arijit Singh", Some(268_000), "from"),
                cand("Kesariya Tera", "Someone Else", Some(100_000), "other"),
            ],
        );
        assert_eq!(best.expect("best").payload, "from");
        assert!(pick_best_match("Beyoncé", "Beyoncé", None, &[cand("Beyonce", "Beyonce", None, "x")]).is_some());
    }

    #[test]
    fn matching_prefers_exact_title_and_rejects_wrong_songs() {
        // PlaylistImportTest.matchingPrefersExactTitleAndRejectsWrongSongs.
        let best = pick_best_match(
            "Believer",
            "Imagine Dragons",
            Some(204_000),
            &[
                cand("Believer (Live)", "Imagine Dragons", Some(250_000), "live"),
                cand("Believer", "Imagine Dragons", Some(204_000), "studio"),
            ],
        );
        assert_eq!(best.expect("best").payload, "studio");
        assert_eq!(
            pick_best_match("Believer", "Imagine Dragons", None, &[cand("Shape of You", "Ed Sheeran", None, "shape")]),
            None
        );
        assert_eq!(
            pick_best_match(
                "Believer",
                "Imagine Dragons",
                Some(204_000),
                &[cand("Believer", "Totally Other Band", Some(400_000), "cover")]
            ),
            None
        );
        assert_eq!(pick_best_match("", "x", None, &[cand("a", "x", None, "a")]), None);
    }

    #[test]
    fn matching_requires_artist_agreement_when_both_known() {
        // PlaylistImportTest.matchingRequiresArtistAgreementWhenBothAreKnown.
        assert_eq!(
            pick_best_match("Tum Hi Ho", "Arijit Singh", Some(262_000), &[cand("Tum Hi Ho", "T-Series", Some(263_000), "t")]),
            None
        );
        assert!(pick_best_match("Tum Hi Ho", "Arijit Singh", Some(262_000), &[cand("Tum Hi Ho", "", Some(263_000), "blank")]).is_some());
        assert_eq!(
            pick_best_match("Song", "Arijit Singh", None, &[cand("Song", "Someone Singh", None, "s")]),
            None
        );
    }

    #[test]
    fn matching_rejects_different_titles_and_editions_despite_equal_duration() {
        // PlaylistImportTest.matchingRejectsDifferentTitlesAndRecordingEditionsDespiteEqualDuration.
        assert_eq!(
            pick_best_match("One", "Metallica", Some(240_000), &[cand("One Thing", "Metallica", Some(240_000), "thing")]),
            None
        );
        assert_eq!(
            pick_best_match("Believer", "Imagine Dragons", Some(204_000), &[cand("Believer (Live)", "Imagine Dragons", Some(204_000), "live")]),
            None
        );
        assert!(pick_best_match(
            "Believer (Live)",
            "Imagine Dragons",
            Some(204_000),
            &[cand("Believer (Live)", "Imagine Dragons", Some(204_000), "live")]
        )
        .is_some());
    }

    #[test]
    fn matching_preserves_parts_subtitles_and_rejects_conflicting_durations() {
        // PlaylistImportTest.matchingPreservesPartsSubtitlesAndRejectsConflictingDurations.
        assert_eq!(
            pick_best_match("Title - Part 1", "Artist", Some(180_000), &[cand("Title - Part 2", "Artist", Some(180_000), "p2")]),
            None
        );
        assert_eq!(
            pick_best_match("Title (Part 1)", "Artist", None, &[cand("Title (Part 2)", "Artist", None, "p2")]),
            None
        );
        assert_eq!(
            pick_best_match("Title", "Artist", Some(180_000), &[cand("Title", "Artist", Some(240_000), "long")]),
            None
        );
        assert!(pick_best_match(
            "Title",
            "Artist",
            Some(180_000),
            &[cand("Title - 2020 Remaster", "Artist", Some(182_000), "remaster")]
        )
        .is_some());
    }

    #[test]
    fn edition_tails_and_featured_artists_match() {
        // Tauri models test.
        let list = vec![cand("Song (feat. Guest) [Official Music Video]", "Artist, Guest", Some(200_040), "hit")];
        let m = pick_best_match("Song", "Artist", Some(200_000), &list);
        assert_eq!(m.expect("hit").payload, "hit");
        let remaster = vec![cand("Song - Remastered 2011", "Artist", Some(200_000), "r")];
        assert_eq!(pick_best_match("Song", "Artist", Some(200_000), &remaster).expect("r").payload, "r");
    }

    #[test]
    fn missing_artist_needs_duration_corroboration() {
        // Tauri models test.
        let list = vec![cand("Song", "", Some(200_000), "hit")];
        assert_eq!(pick_best_match("Song", "Artist", Some(200_000), &list).expect("hit").payload, "hit");
        let list2 = vec![cand("Song", "", None, "hit")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &list2).is_none());
    }

    #[test]
    fn core_title_keeps_part_numbers() {
        // Tauri models test.
        assert_eq!(core_title("Song (Part 2)"), "song part 2");
        assert_eq!(core_title("Song (From Movie)"), "song");
    }

    #[test]
    fn empty_candidates_and_blank_title() {
        assert_eq!(pick_best_match("Song", "Artist", Some(200_000), &[]), None);
        assert_eq!(pick_best_match("   ", "Artist", None, &[cand("Song", "Artist", None, "x")]), None);
        assert_eq!(pick_best_match("Song (Official Audio)", "Artist", None, &[cand("   ", "Artist", None, "blank")]), None);
    }

    #[test]
    fn artist_unicode_lowercase_expansion_does_not_panic() {
        // 'İ' (U+0130) lowercases to 3 bytes from 2; lower-derived cut
        // indices used to slice the original artist string and panic at
        // matching.rs (start byte index out of bounds) for "İ,".
        for artist in ["İ,", "İx, Y", "A İ; B", "İ feat. Z", "ΣΣ, Ω", "K\u{212a}, Y"] {
            let hit = pick_best_match("Song", artist, None, &[cand("Song", artist, None, "p")]);
            assert!(hit.is_some(), "artist should round-trip match itself: {artist:?}");
            let _ = core_title(&format!("Song (Official Audio) {artist}"));
        }
    }

    #[test]
    fn core_title_hostile_repeated_edition_tails() {
        // Old rescan loop: 101 KB / 3000 tails took ~19 s (debug). Single
        // pass must strip all tails and stay fast (no timing assert — the
        // result itself proves every tail was visited once).
        let mut s = "x".repeat(50_000);
        for _ in 0..3_000 {
            s.push_str(" (official audio)");
        }
        assert_eq!(core_title(&s), "x".repeat(50_000));
        // Unclosed openers: no ')' anywhere after the first '('.
        let unclosed = format!("{} ( ( ( (", "y ".repeat(5_000));
        assert!(core_title(&unclosed).starts_with("y y"));
        // Outermost-first single pass: inner cut only, outer not re-checked
        // (documented divergence from the old rescan loop).
        assert_eq!(core_title("Song (Remastered (Official Audio))"), "song remastered");
        // Mutated-input sweep: no panic on any truncation/mutation.
        let base = "Söng (Official Audio) [Live] - Remastered 2011 feat. İx";
        for n in 0..=base.len() {
            if base.is_char_boundary(n) {
                let _ = core_title(&base[..n]);
                let _ = pick_best_match(&base[..n], &base[..n], None, &[cand(&base[..n], &base[..n], None, "p")]);
            }
        }
    }

    #[test]
    fn duration_boundaries() {
        // 6 s corroborates a missing artist; 10 s is the outright reject limit.
        let at6 = vec![cand("Song", "", Some(206_000), "six")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &at6).is_some());
        let at7 = vec![cand("Song", "", Some(207_000), "seven")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &at7).is_none(), "7 s: no artist, no 6 s corroboration");
        let at10 = vec![cand("Song", "Artist", Some(210_000), "ten")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &at10).is_some(), "10 s exactly still survives");
        let at11 = vec![cand("Song", "Artist", Some(211_000), "eleven")];
        assert!(pick_best_match("Song", "Artist", Some(200_000), &at11).is_none());
    }
}
