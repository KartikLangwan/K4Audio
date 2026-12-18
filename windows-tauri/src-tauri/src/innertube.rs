//! YouTube Music via the Innertube API (port of `providers/innertube`):
//! song search (WEB_REMIX), the whole-song player client (VISIONOS + a fresh visitor id —
//! its links serve the whole song without a PO token), search suggestions, single-song lookup.
//! Response parsing walks the JSON tree generically, so no field-mask plumbing is needed.

use crate::models::Track;
use crate::util;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MUSIC_API_KEY: &str = "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";
const VISIONOS_API_KEY: &str = "AIzaSyB-63vPrdThhKuerbB2N_l7Kwwcxj6yUAc";
const DEFAULT_VISITOR_DATA: &str = "CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D";
const UA_DESKTOP: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/74.0.3729.157 Safari/537.36";
const UA_VISIONOS: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// `Innertube.SearchFilter` values.
pub const SEARCH_FILTER_SONG: &str = "EgWKAQIIAWoOEAMQBBAJEAoQBRAQEBU%3D";
pub const SEARCH_FILTER_VIDEO: &str = "EgWKAQIQAWoOEAMQBBAJEAoQBRAQEBU%3D";

/// The connection did not answer at all: the song is not at fault (Kotlin `NoAnswerException`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoAnswer;

pub struct Innertube {
    http: reqwest::Client,
    visitor: Mutex<Option<(String, Instant)>>,
}

static NONCE_COUNTER: Mutex<u64> = Mutex::new(0x9E3779B97F4A7C15);

fn nonce(len: usize) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut state = util::lock(&NONCE_COUNTER);
    let mut x = *state ^ (util::now_ms() as u64).wrapping_mul(0x2545F4914F6CDD1D);
    let mut out = String::with_capacity(len);
    for _ in 0..len {
        // xorshift64*
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let v = x.wrapping_mul(0x2545F4914F6CDD1D);
        out.push(ALPHABET[(v % ALPHABET.len() as u64) as usize] as char);
    }
    *state = x.wrapping_add(1);
    out
}

pub(crate) fn web_context() -> Value {
    json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20220606.03.00",
            "platform": "DESKTOP",
            "hl": "en",
            "gl": "US",
            "visitorData": DEFAULT_VISITOR_DATA,
            "userAgent": UA_DESKTOP,
            "referer": "https://music.youtube.com/",
            "timeZone": "UTC",
            "utcOffsetMinutes": 0
        },
        "user": { "lockedSafetyMode": false }
    })
}

fn visionos_context(visitor: &str) -> Value {
    json!({
        "client": {
            "clientName": "VISIONOS",
            "clientVersion": "1.02",
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "hl": "en",
            "gl": "US",
            "visitorData": visitor,
            "userAgent": UA_VISIONOS,
            "timeZone": "UTC",
            "utcOffsetMinutes": 0
        },
        "user": { "lockedSafetyMode": false }
    })
}

impl Innertube {
    pub fn new(http: reqwest::Client) -> Innertube {
        Innertube {
            http,
            visitor: Mutex::new(None),
        }
    }

    /// Recent visitor id (6 h reuse), fetched from `sw.js_data` like Kotlin. None when unfetchable.
    pub async fn visitor_id(&self) -> Option<String> {
        {
            let g = util::lock(&self.visitor);
            if let Some((id, at)) = g.as_ref() {
                if at.elapsed() < Duration::from_secs(6 * 3600) {
                    return Some(id.clone());
                }
            }
        }
        let resp = self
            .http
            .get("https://www.youtube.com/sw.js_data")
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = util::body_bytes_capped(resp, util::MAX_HTTP_BODY).await?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let id = extract_visitor(&text)?;
        util::lock(&self.visitor).replace((id.clone(), Instant::now()));
        Some(id)
    }

    fn clear_visitor(&self) {
        *util::lock(&self.visitor) = None;
    }

    /// Fetches the visitor id ahead of time, so the first song does not have to wait (Kotlin warmUp).
    pub async fn warm_up(&self) {
        let _ = self.visitor_id().await;
    }

    pub(crate) async fn post_music(&self, path: &str, body: &Value, timeout: Duration) -> Option<Value> {
        let url = format!(
            "https://music.youtube.com/youtubei/v1/{path}?prettyPrint=false&key={MUSIC_API_KEY}"
        );
        let resp = self
            .http
            .post(&url)
            .header(reqwest::header::USER_AGENT, UA_DESKTOP)
            .header("X-Goog-Api-Key", MUSIC_API_KEY)
            .header("X-Youtube-Client-Name", "67")
            .header("X-Youtube-Client-Version", "1.20220606.03.00")
            .header("X-Goog-Visitor-Id", DEFAULT_VISITOR_DATA)
            .header("Origin", "https://music.youtube.com")
            .header("x-origin", "https://music.youtube.com")
            .timeout(timeout)
            .json(body)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = util::body_bytes_capped(resp, util::MAX_HTTP_BODY).await?;
        serde_json::from_slice::<Value>(&bytes).ok()
    }

    /// YouTube Music song/video search -> tracks (empty on any failure; callers race/fallback).
    pub async fn search(&self, query: &str, filter: &str) -> Vec<Track> {
        let body = json!({
            "context": web_context(),
            "query": query,
            "params": filter,
        });
        match self.post_music("search", &body, Duration::from_secs(10)).await {
            Some(v) => parse_search_response(&v),
            None => Vec::new(),
        }
    }

    pub async fn search_songs(&self, query: &str) -> Vec<Track> {
        self.search(query, SEARCH_FILTER_SONG).await
    }

    pub async fn suggestions(&self, query: &str) -> Vec<String> {
        let body = json!({
            "context": web_context(),
            "input": query,
        });
        let v = match self
            .post_music("music/get_search_suggestions", &body, Duration::from_secs(8))
            .await
        {
            Some(v) => v,
            None => return Vec::new(),
        };
        let mut out = Vec::new();
        walk(&v, &mut |node| {
            if let Some(arr) = node.get("searchSuggestions").and_then(|s| s.as_array()) {
                for item in arr {
                    if let Some(s) = item.get("suggestion").and_then(|s| s.as_str()) {
                        if !s.is_empty() {
                            out.push(s.to_string());
                        }
                    }
                }
            }
        });
        out
    }

    /// Whole-song player response (VISIONOS client). `Err(NoAnswer)` = nobody answered:
    /// the connection's fault. `Ok(None)` = answered but unplayable / wrong playability.
    pub async fn whole_song_response(&self, video_id: &str) -> Result<Option<Value>, NoAnswer> {
        // Trust boundary: ids come from UI-supplied tracks/links. Anything that
        // is not exactly an 11-char video id never reaches the API URL or yt-dlp.
        if !is_valid_video_id(video_id) {
            return Ok(None);
        }
        let visitor = match self.visitor_id().await {
            Some(v) => v,
            None => return Err(NoAnswer),
        };
        let cpn = nonce(16);
        let body = json!({
            "context": visionos_context(&visitor),
            "videoId": video_id,
            "cpn": cpn,
            "contentCheckOk": "true",
            "racyCheckOn": "true",
        });
        let url = format!(
            "https://youtubei.googleapis.com/youtubei/v1/player?id={video_id}&t={}",
            nonce(12)
        );
        let resp = self
            .http
            .post(&url)
            .header(reqwest::header::USER_AGENT, UA_VISIONOS)
            .header("X-Goog-Api-Key", VISIONOS_API_KEY)
            .header("X-Youtube-Client-Name", "101")
            .header("X-Youtube-Client-Version", "1.02")
            .header("X-Goog-Visitor-Id", &visitor)
            .header("X-Goog-Api-Format-Version", "2")
            // No `x-origin` here: youtubei.googleapis.com answers 400 to it, and then every song
            // silently took the slow yt-dlp way (3 s instead of 0.4 s).
            .header("Origin", "https://www.youtube.com")
            .timeout(Duration::from_secs(5))
            .json(&body)
            .send()
            .await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) => {
                // Connect/timeout failure: no answer at all (Kotlin IOException path).
                let _ = e;
                return Err(NoAnswer);
            }
        };
        if !resp.status().is_success() {
            return Ok(None);
        }
        let bytes = match util::body_bytes_capped(resp, util::MAX_HTTP_BODY).await {
            Some(b) => b,
            None => return Ok(None),
        };
        let value: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let status = value
            .get("playabilityStatus")
            .and_then(|p| p.get("status"))
            .and_then(|s| s.as_str())
            .unwrap_or("");
        if status == "LOGIN_REQUIRED" {
            // A refused visitor id must not stay cached for hours (Kotlin).
            self.clear_visitor();
            return Ok(None);
        }
        if status != "OK" {
            return Ok(None);
        }
        if !has_audio_format(&value) {
            return Ok(None);
        }
        Ok(Some(value))
    }

    /// Whole-song audio URL for `video_id` at the preferred itags, or None when unplayable.
    pub async fn whole_song_link(&self, video_id: &str, itags: &[i64]) -> Result<Option<String>, NoAnswer> {
        match self.whole_song_response(video_id).await? {
            Some(v) => Ok(pick_audio_url(&v, itags)),
            None => Ok(None),
        }
    }

    /// Metadata for one watch id (title/author/duration/thumbnail), for pasted YouTube links.
    pub async fn youtube_song(&self, video_id: &str) -> Option<Track> {
        let v = self.whole_song_response(video_id).await.ok()??;
        let details = v.get("videoDetails")?;
        let title = details.get("title").and_then(|t| t.as_str()).unwrap_or("");
        if title.is_empty() {
            return None;
        }
        let author = details.get("author").and_then(|a| a.as_str()).filter(|s| !s.is_empty());
        let length_ms = details
            .get("lengthSeconds")
            .and_then(|l| l.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(|s| s.checked_mul(1000));
        let thumb = details
            .get("thumbnail")
            .and_then(|t| t.get("thumbnails"))
            .and_then(|a| a.as_array())
            .and_then(|arr| arr.last())
            .and_then(|t| t.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string());
        let mut track = Track::new(video_id.to_string(), title.to_string());
        track.artists = author.map(|s| s.to_string());
        if let Some(ms) = length_ms {
            track = track.with_duration_ms(ms);
        }
        track.thumbnail_url = thumb.or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")));
        Some(track)
    }
}

pub fn has_audio_format(response: &Value) -> bool {
    response
        .get("streamingData")
        .and_then(|s| s.get("adaptiveFormats"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter().any(|f| {
                f.get("mimeType")
                    .and_then(|m| m.as_str())
                    .map(|m| m.starts_with("audio/"))
                    .unwrap_or(false)
                    && f.get("url").and_then(|u| u.as_str()).map(|u| !u.is_empty()).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// First preferred itag that has a plain URL, else the highest-bitrate audio format
/// (Kotlin `StreamingData.audioFormat`; ciphered-only formats are useless here).
pub fn pick_audio_url(response: &Value, itags: &[i64]) -> Option<String> {
    let formats = response
        .get("streamingData")?
        .get("adaptiveFormats")?
        .as_array()?;
    let audio: Vec<&Value> = formats
        .iter()
        .filter(|f| {
            f.get("mimeType")
                .and_then(|m| m.as_str())
                .map(|m| m.starts_with("audio/"))
                .unwrap_or(false)
                && f.get("url").and_then(|u| u.as_str()).map(|u| !u.is_empty()).unwrap_or(false)
        })
        .collect();
    for itag in itags {
        if let Some(f) = audio.iter().find(|f| f.get("itag").and_then(|i| i.as_i64()) == Some(*itag)) {
            return f.get("url").and_then(|u| u.as_str()).map(|s| s.to_string());
        }
    }
    let highest_bitrate = audio
        .iter()
        .map(|f| f.get("bitrate").and_then(|b| b.as_i64()).unwrap_or(0))
        .max()?;
    audio
        .iter()
        .find(|f| f.get("bitrate").and_then(|b| b.as_i64()).unwrap_or(0) == highest_bitrate)
        .and_then(|f| f.get("url").and_then(|u| u.as_str()).map(|s| s.to_string()))
}

/// First `"Cg…"` quoted token of ≥22 allowed chars (Kotlin visitor regex), via k4-core.
pub fn extract_visitor(text: &str) -> Option<String> {
    k4_core::youtube::extract_visitor(text)
}

/// Depth-first JSON walk (objects and arrays).
pub fn walk<'a>(value: &'a Value, f: &mut dyn FnMut(&'a Value)) {
    f(value);
    match value {
        Value::Array(arr) => {
            for item in arr {
                walk(item, f);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                walk(item, f);
            }
        }
        _ => {}
    }
}

/// Parses search JSON into song tracks (Kotlin `SongItem.from` + `toTrack`).
pub fn parse_search_response(root: &Value) -> Vec<Track> {
    let mut renderers: Vec<Value> = Vec::new();
    walk(root, &mut |node| {
        if let Some(r) = node.get("musicResponsiveListItemRenderer") {
            renderers.push(r.clone());
        }
    });
    let mut out = Vec::new();
    for renderer in &renderers {
        if let Some(track) = parse_song_renderer(renderer) {
            out.push(track);
        }
    }
    out
}

pub fn parse_song_renderer(renderer: &Value) -> Option<Track> {
    crate::browse::row_track(renderer)
}

/// YouTube ids are exactly 11 chars of `[A-Za-z0-9_-]`; anything else (decoded separators,
/// smuggled params, wrong length) is not an id and must never reach the APIs/yt-dlp.
pub(crate) fn is_valid_video_id(id: &str) -> bool {
    k4_core::youtube::is_valid_youtube_id(id)
}

/// YouTube watch id from a pasted link (`watch?v=`, `youtu.be/`, `/shorts/`), strict host rules
/// mirroring Kotlin `Links.youtubeUri`.
pub fn youtube_video_id(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let parts = util::parse_url(trimmed)?;
    if parts.scheme != "https" || parts.has_userinfo {
        return None;
    }
    if let Some(port) = parts.port {
        if port != 443 {
            return None;
        }
    }
    let host = parts.host.as_str();
    if !(host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be") {
        return None;
    }
    let path = parts.rest.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if host == "youtu.be" {
        return segments
            .first()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .filter(|id| is_valid_video_id(id));
    }
    match segments.first() {
        Some(&"watch") => {
            // The fragment is not part of the query (Kotlin URI.rawQuery):
            // `watch?v=<id>#t=10` must yield the id, `watch#frag?v=` none.
            let query = parts.rest.split('#').next().unwrap_or("").split('?').nth(1).unwrap_or("");
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    if k == "v" && !v.is_empty() {
                        return Some(util::percent_decode(v)).filter(|id| is_valid_video_id(id));
                    }
                }
            }
            None
        }
        Some(&"shorts") => segments
            .get(1)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .filter(|id| is_valid_video_id(id)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check, run by hand: `cargo test live_direct -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_direct_links_answer_fast() {
        let yt = Innertube::new(reqwest::Client::new());
        for id in ["NJAv_7lHUIU", "dQw4w9WgXcQ", "BDS87tD4jv4"] {
            let at = Instant::now();
            let link = yt.whole_song_link(id, &[251, 140]).await;
            println!("{id}: {:?} in {:?}", link.as_ref().map(|l| l.is_some()), at.elapsed());
            assert!(matches!(link, Ok(Some(_))));
        }
    }

    #[test]
    fn visitor_extraction() {
        let text = r#"junk "CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D" tail "Cgshort""#;
        assert_eq!(extract_visitor(text).as_deref(), Some("CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D"));
        assert_eq!(extract_visitor("nothing here"), None);
    }

    #[test]
    fn pick_format_prefers_itag_then_bitrate() {
        let v = json!({
            "streamingData": {"adaptiveFormats": [
                {"itag": 251, "mimeType": "audio/webm", "bitrate": 128000, "url": "https://x/251"},
                {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128000, "url": "https://x/140"},
                {"itag": 774, "mimeType": "audio/webm", "bitrate": 256000, "signatureCipher": "s=abc"},
                {"itag": 18, "mimeType": "video/mp4", "bitrate": 999000, "url": "https://x/18"}
            ]}
        });
        assert_eq!(pick_audio_url(&v, &[774, 251, 140]).as_deref(), Some("https://x/251"));
        assert_eq!(pick_audio_url(&v, &[140]).as_deref(), Some("https://x/140"));
        assert_eq!(pick_audio_url(&v, &[774]).as_deref(), Some("https://x/251")); // 774 ciphered → skipped, next itag/bitrate
        assert!(has_audio_format(&v));
    }

    #[test]
    fn parse_song_renderer_fixture() {
        let renderer = json!({
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Kesariya", "navigationEndpoint": {"watchEndpoint": {"videoId": "dQw4w9WgXcQ"}}}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Arijit Singh", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC123"}}},
                    {"text": " & "},
                    {"text": "Pritam", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC456"}}}
                ]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Brahmastra", "navigationEndpoint": {"browseEndpoint": {"browseId": "MPRE123"}}}]}}}
            ],
            "fixedColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "3:34"}]}}}
            ],
            "badges": [{"musicInlineBadgeRenderer": {"icon": {"iconType": "MUSIC_EXPLICIT_BADGE"}}}],
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [
                {"url": "https://i.ytimg.com/small.jpg", "width": 60, "height": 60},
                {"url": "https://i.ytimg.com/big.jpg", "width": 544, "height": 544}
            ]}}}
        });
        let track = match parse_song_renderer(&renderer) {
            Some(t) => t,
            None => panic!("track"),
        };
        assert_eq!(track.id, "dQw4w9WgXcQ");
        assert_eq!(track.title, "Kesariya");
        assert_eq!(track.artists.as_deref(), Some("Arijit Singh & Pritam"));
        assert_eq!(track.album.as_deref(), Some("Brahmastra"));
        assert_eq!(track.album_id.as_deref(), Some("MPRE123"));
        assert_eq!(track.duration_text.as_deref(), Some("3:34"));
        assert_eq!(track.duration_ms_value(), Some(214_000));
        assert!(track.explicit);
        assert_eq!(track.artist_ids, vec!["UC123", "UC456"]);
        assert_eq!(track.artist_names, vec!["Arijit Singh", "Pritam"]);
        assert_eq!(track.thumbnail_url.as_deref(), Some("https://i.ytimg.com/big.jpg"));
    }

    #[test]
    fn song_renderer_rejects_malformed_video_ids() {
        // Regression: search responses minting non-11-char ids would later reach
        // player-API URLs and yt-dlp argv unsanitised.
        let renderer = json!({
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Song", "navigationEndpoint": {"watchEndpoint": {"videoId": "x&list=evil"}}}]}}}
            ]
        });
        assert!(parse_song_renderer(&renderer).is_none());
        let short = json!({
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Song", "navigationEndpoint": {"watchEndpoint": {"videoId": "short"}}}]}}}
            ]
        });
        assert!(parse_song_renderer(&short).is_none());
    }

    #[tokio::test]
    async fn whole_song_rejects_invalid_ids_without_network() {
        let client = Innertube::new(reqwest::Client::new());
        for bad in ["", "short", "dQw4w9WgXcQ&list=RD", "bad id with spaces"] {
            assert_eq!(client.whole_song_response(bad).await, Ok(None), "must reject {bad:?}");
        }
    }

    #[test]
    fn youtube_link_ids() {
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RD").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ#t=10").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://www.youtube.com/watch#frag?v=dQw4w9WgXcQ"), None);
        assert_eq!(youtube_video_id("https://youtu.be/dQw4w9WgXcQ?si=x").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("http://www.youtube.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(youtube_video_id("https://www.youtube.com/playlist?list=PLx"), None);
        assert_eq!(youtube_video_id("https://evil-youtube.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(youtube_video_id("https://user@www.youtube.com/watch?v=dQw4w9WgXcQ"), None);
        // Not exactly ^[A-Za-z0-9_-]{11}$ after decoding: smuggled params and bad lengths reject.
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=x%26list=1"), None);
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ%26list%3DRD"), None);
        assert_eq!(youtube_video_id("https://youtu.be/dQw4w9WgXc"), None);
        assert_eq!(youtube_video_id("https://youtu.be/dQw4w9WgXcQQ"), None);
        assert_eq!(youtube_video_id("https://www.youtube.com/shorts/bad!chars!"), None);
        assert_eq!(youtube_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://youtu.be/a-b_cdefghi").as_deref(), Some("a-b_cdefghi"));
    }
}
