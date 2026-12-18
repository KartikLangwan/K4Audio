//! Lyrics (port of `LyricsRepository.kt` + the LrcLib / KuGou providers) and SponsorBlock segments.
//! Plain: YouTube Music, then LrcLib. Synced: LrcLib, LrcLib without the title's "(…)" tail, KuGou.
//! Found and hand-edited lyrics are kept in `lyrics.json`; an empty answer is never stored.

use crate::innertube::Innertube;
use crate::models::Track;
use crate::util::{self, body_bytes_capped, percent_encode, MAX_HTTP_BODY};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const AGENT: &str = concat!("K4Audio/", env!("CARGO_PKG_VERSION"));
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// A slow provider ends as "no lyrics", not an endless spinner.
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    pub plain: String,
    /// LRC text (`[mm:ss.xx]line`), empty when only plain lyrics exist.
    pub synced: String,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.plain.trim().is_empty() && self.synced.trim().is_empty()
    }
}

struct SavedLyrics {
    file: PathBuf,
    entries: HashMap<String, Lyrics>,
    generation: u64,
}

pub struct LyricsStore {
    http: reqwest::Client,
    innertube: Arc<Innertube>,
    saved: Mutex<SavedLyrics>,
}

impl LyricsStore {
    pub fn new(file: PathBuf, http: reqwest::Client, innertube: Arc<Innertube>) -> LyricsStore {
        let saved = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                crate::log::warn("Lyrics", &format!("Unreadable lyrics file, starting empty: {e}"));
                crate::paths::preserve_corrupt(&file);
                HashMap::new()
            }),
            Err(_) => HashMap::new(),
        };
        LyricsStore { http, innertube, saved: Mutex::new(SavedLyrics { file, entries: saved, generation: 0 }) }
    }

    fn save(g: &SavedLyrics) {
        let result = serde_json::to_vec(&g.entries).map_err(|e| e.to_string())
            .and_then(|b| crate::paths::atomic_write(&g.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = result {
            crate::log::warn("Lyrics", &format!("Could not save lyrics: {e}"));
        }
    }

    pub(crate) fn snapshot(&self) -> HashMap<String, Lyrics> {
        util::lock(&self.saved).entries.clone()
    }

    /// Publish the new lyrics only after the library points at the replacement file.
    pub(crate) fn restore_with_library<T>(
        &self,
        file: PathBuf,
        entries: HashMap<String, Lyrics>,
        commit_library: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let mut g = util::lock(&self.saved);
        let bytes = serde_json::to_vec(&entries).map_err(|e| format!("Could not encode restored lyrics: {e}"))?;
        crate::paths::atomic_write(&file, &bytes).map_err(|e| format!("Could not stage restored lyrics: {e}"))?;
        let result = commit_library().inspect_err(|_| { let _ = std::fs::remove_file(&file); })?;
        g.file = file;
        g.entries = entries;
        g.generation = g.generation.wrapping_add(1);
        Ok(result)
    }

    /// Adds lyrics from an old library; never replaces what is already here.
    pub fn import(&self, all: HashMap<String, Lyrics>) {
        let mut g = util::lock(&self.saved);
        for (id, l) in all {
            if !l.is_empty() {
                g.entries.entry(id).or_insert(l);
            }
        }
        Self::save(&g);
    }

    /// Replaces a song's lyrics (hand edit). Empty text forgets them.
    pub fn put(&self, id: &str, lyrics: Lyrics) {
        let mut g = util::lock(&self.saved);
        if lyrics.is_empty() {
            g.entries.remove(id);
        } else {
            g.entries.insert(id.to_string(), lyrics);
        }
        Self::save(&g);
    }

    /// Saved lyrics, else fetched. `refresh` asks the providers again but keeps the saved text
    /// wherever they come back empty.
    pub async fn get(&self, track: &Track, refresh: bool) -> Lyrics {
        let (generation, old) = {
            let g = util::lock(&self.saved);
            (g.generation, g.entries.get(&track.id).cloned())
        };
        if let (Some(l), false) = (&old, refresh) {
            return l.clone();
        }
        let mut fresh = tokio::time::timeout(FETCH_TIMEOUT, self.fetch(track)).await.unwrap_or_default();
        let mut g = util::lock(&self.saved);
        let current = g.entries.get(&track.id);
        if g.generation != generation || current != old.as_ref() || fresh.is_empty() {
            return current.cloned().unwrap_or_default();
        }
        let old = old.unwrap_or_default();
        if fresh.plain.trim().is_empty() { fresh.plain = old.plain; }
        if fresh.synced.trim().is_empty() { fresh.synced = old.synced; }
        g.entries.insert(track.id.clone(), fresh.clone());
        Self::save(&g);
        fresh
    }

    async fn fetch(&self, track: &Track) -> Lyrics {
        let artist = track.artists.as_deref().unwrap_or("");
        let title = track.title.as_str();
        let seconds = track.duration_ms_value().map(|ms| ms as f64 / 1000.0);
        let from_youtube = async {
            if track.is_local() || track.is_saavn() || track.is_spotify() { None } else { self.innertube.plain_lyrics(&track.id).await }
        };
        let (plain, found) = tokio::join!(from_youtube, self.lrclib(artist, title));
        let mut synced = best(&found, title, seconds, true);
        let short = title.split('(').next().unwrap_or("").trim();
        if synced.is_none() && !short.is_empty() && short != title {
            synced = best(&self.lrclib(artist, short).await, short, seconds, true);
        }
        if synced.is_none() {
            synced = self.kugou(artist, title, seconds).await;
        }
        Lyrics {
            plain: plain.or_else(|| best(&found, title, seconds, false)).unwrap_or_default(),
            synced: synced.unwrap_or_default(),
        }
    }

    async fn json(&self, url: &str) -> Option<Value> {
        let resp = self.http.get(url).header(reqwest::header::USER_AGENT, AGENT).timeout(REQUEST_TIMEOUT).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        serde_json::from_slice(&body_bytes_capped(resp, MAX_HTTP_BODY).await?).ok()
    }

    async fn lrclib(&self, artist: &str, title: &str) -> Vec<Value> {
        let url = format!("https://lrclib.net/api/search?track_name={}&artist_name={}", percent_encode(title), percent_encode(artist));
        match self.json(&url).await {
            Some(Value::Array(list)) => list,
            _ => Vec::new(),
        }
    }

    async fn kugou(&self, artist: &str, title: &str, seconds: Option<f64>) -> Option<String> {
        let seconds = seconds?.round() as i64; // without a length any same-named song would match
        let keyword = percent_encode(&format!("{} - {title}", artist.replace(", ", "、").replace(" & ", "、").replace('.', "")));
        let found = self.json(&format!("https://mobileservice.kugou.com/api/v3/search/song?version=9108&plat=0&pagesize=8&showtype=0&keyword={keyword}")).await?;
        let hash = found.pointer("/data/info")?.as_array()?.iter()
            .filter_map(|i| Some((i.get("duration")?.as_i64()?.saturating_sub(seconds).checked_abs()?, i.get("hash")?.as_str()?)))
            .filter(|(off, h)| *off <= 5 && h.bytes().all(|b| b.is_ascii_alphanumeric()))
            .min_by_key(|(off, _)| *off)?.1.to_string();
        let found = self.json(&format!("https://krcs.kugou.com/search?ver=1&man=yes&client=mobi&hash={hash}")).await?;
        let c = found.pointer("/candidates/0")?;
        let id = c.get("id").map(|i| i.to_string().trim_matches('"').to_string())?;
        let key = c.get("accesskey")?.as_str()?;
        let file = self.json(&format!("https://krcs.kugou.com/download?ver=1&man=yes&client=pc&fmt=lrc&id={}&accesskey={}", percent_encode(&id), percent_encode(key))).await?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(file.get("content")?.as_str()?).ok()?;
        clean_lrc(&String::from_utf8_lossy(&bytes))
    }
}

/// Same length within 2 s, else the closest title (Kotlin `bestMatchingFor`). With a known length,
/// synced text of another length would run out of step, so it is not used.
fn best(list: &[Value], title: &str, seconds: Option<f64>, synced: bool) -> Option<String> {
    let field = if synced { "syncedLyrics" } else { "plainLyrics" };
    let have: Vec<(&Value, &str)> = list.iter()
        .filter_map(|v| Some((v, v.get(field)?.as_str().filter(|t| !t.trim().is_empty())?))).collect();
    let off = |v: &Value| Some((v.get("duration")?.as_f64()? - seconds?).abs());
    let near = have.iter().filter_map(|(v, t)| Some((off(v)?, *t))).filter(|(d, _)| *d <= 2.0)
        .min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, t)| t);
    let by_title = || have.iter()
        .filter(|(v, _)| !synced || off(v).is_none())
        .min_by_key(|(v, _)| v.get("trackName").and_then(Value::as_str).map_or(usize::MAX, |n| n.chars().count().abs_diff(title.chars().count())))
        .map(|(_, t)| *t);
    near.or_else(by_title).map(str::to_string)
}

/// Keeps only the timed lines, without KuGou's credit lines at the top.
fn clean_lrc(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().map(str::trim)
        .filter(|l| l.starts_with('[') && l[1..].starts_with(|c: char| c.is_ascii_digit()))
        .filter(|l| !["]Written by：", "]Lyrics by：", "]Composed by：", "]Producer：", "]作曲", "]作词"].iter().any(|c| l.contains(c)))
        .collect();
    (lines.len() > 1).then(|| lines.join("\n").replace("&apos;", "'"))
}

/// Non-music parts of a YouTube video, in seconds (Kotlin `SponsorBlock.segments`).
/// The server only sees the first 4 hex digits of the video's hash, never which song is playing.
pub async fn sponsor_segments(http: &reqwest::Client, video_id: &str, categories: &str) -> Vec<(f64, f64)> {
    use sha2::{Digest, Sha256};
    let wanted: Vec<&str> = categories.split(',').map(str::trim)
        .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')).collect();
    if wanted.is_empty() || !k4_core::youtube::is_valid_youtube_id(video_id) {
        return Vec::new();
    }
    let hash = Sha256::digest(video_id.as_bytes());
    let mut url = format!("https://sponsor.ajay.app/api/skipSegments/{:02x}{:02x}?service=YouTube&action=skip", hash[0], hash[1]);
    for c in wanted {
        url.push_str("&category=");
        url.push_str(c);
    }
    let Ok(resp) = http.get(url).header(reqwest::header::USER_AGENT, AGENT).timeout(REQUEST_TIMEOUT).send().await else { return Vec::new() };
    if !resp.status().is_success() {
        return Vec::new(); // 404 = nothing known for these videos
    }
    let Some(bytes) = body_bytes_capped(resp, MAX_HTTP_BODY).await else { return Vec::new() };
    parse_segments(&serde_json::from_slice(&bytes).unwrap_or(Value::Null), video_id)
}

fn parse_segments(root: &Value, video_id: &str) -> Vec<(f64, f64)> {
    let video = root.as_array().into_iter().flatten().find(|v| v.get("videoID").and_then(Value::as_str) == Some(video_id));
    let segments = video.and_then(|v| v.get("segments")).and_then(Value::as_array);
    segments.into_iter().flatten()
        .filter_map(|s| Some((s.pointer("/segment/0")?.as_f64()?, s.pointer("/segment/1")?.as_f64()?)))
        .filter(|(a, b)| a.is_finite() && b.is_finite() && *a >= 0.0 && b > a)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn best_prefers_the_same_length_and_never_syncs_to_another_one() {
        let list = vec![
            json!({"trackName": "Song", "duration": 300.0, "plainLyrics": "long", "syncedLyrics": "[00:01.00]long"}),
            json!({"trackName": "Song (Live)", "duration": 201.0, "plainLyrics": "right", "syncedLyrics": "[00:01.00]right"}),
            json!({"trackName": "Song", "duration": null, "plainLyrics": null, "syncedLyrics": null}),
        ];
        assert_eq!(best(&list, "Song", Some(200.0), true).as_deref(), Some("[00:01.00]right"));
        assert_eq!(best(&list, "Song", Some(100.0), true), None);
        assert_eq!(best(&list, "Song", Some(100.0), false).as_deref(), Some("long"));
        assert_eq!(best(&list, "Song", None, true).as_deref(), Some("[00:01.00]long"));
    }

    #[test]
    fn kugou_credits_are_dropped() {
        let lrc = "[ti:x]\r\n[00:00.10]作曲 : A\r\n[00:01.00]one\r\n[00:02.00]it&apos;s\r\n";
        assert_eq!(clean_lrc(lrc).as_deref(), Some("[00:01.00]one\n[00:02.00]it's"));
        assert_eq!(clean_lrc("no lyrics"), None);
    }

    #[test]
    fn segments_of_other_videos_with_the_same_hash_prefix_are_ignored() {
        let v = json!([{ "videoID": "aaaaaaaaaaa", "segments": [{"segment": [0, 9]}] },
                       { "videoID": "bbbbbbbbbbb", "segments": [{"segment": [1.5, 4.0]}, {"segment": [9, 3]}] }]);
        assert_eq!(parse_segments(&v, "bbbbbbbbbbb"), vec![(1.5, 4.0)]);
        assert!(parse_segments(&Value::Null, "bbbbbbbbbbb").is_empty());
    }

    #[test]
    fn edits_survive_a_restart_and_imports_do_not_overwrite_them() {
        let dir = std::env::temp_dir().join(format!("k4-lyrics-test-{}", std::process::id()));
        let file = dir.join("lyrics.json");
        let open = || {
            let http = reqwest::Client::new();
            LyricsStore::new(file.clone(), http.clone(), Arc::new(Innertube::new(http)))
        };
        open().put("a", Lyrics { plain: "mine".into(), synced: String::new() });
        open().import(HashMap::from([("a".into(), Lyrics { plain: "old".into(), ..Lyrics::default() }), ("b".into(), Lyrics { plain: "b".into(), ..Lyrics::default() })]));
        let s = open();
        assert_eq!(s.snapshot()["a"].plain, "mine");
        assert_eq!(s.snapshot()["b"].plain, "b");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
