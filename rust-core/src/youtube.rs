//! YouTube pure logic from Tauri `innertube.rs`: the trusted-host video-id
//! extraction (`youtube_video_id`), the player-response format pick
//! (`pick_audio_url`/`has_audio_format`), and the visitor-token scrape
//! (`extract_visitor`). Network calls (search/player HTTP, visitor fetch)
//! stay with the callers.
//!
//! JSON-in functions take a JSON string rather than `serde_json::Value` so
//! the public API stays FFI-friendly (no serde types across the boundary).

use crate::url;
use crate::CoreError;
use serde_json::Value;

/// A YouTube video id is exactly 11 chars of `[A-Za-z0-9_-]`.
///
/// Neither original enforced this: Tauri `youtube_video_id` returned any
/// non-empty segment and Kotlin trusted the Innertube payload. The task
/// asks for YouTube id *validation*, so k4-core validates — a pasted link
/// with a 5-char "id" is rejected instead of being sent to the player API.
/// See DESIGN.md.
pub fn is_valid_youtube_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// YouTube watch id from a pasted watch, short, live or embed link,
/// strict trust rules mirroring Tauri `innertube::youtube_video_id`
/// (Kotlin `Links.youtubeUri`): https only, no userinfo, port 443 only,
/// host `youtube.com`/`*.youtube.com`/`youtu.be` — plus the 11-char check.
pub fn youtube_video_id(text: &str) -> Result<String, CoreError> {
    let trimmed = text.trim();
    let parts = url::parse_url(trimmed).ok_or_else(|| CoreError::not_found("not a URL"))?;
    if parts.scheme != "https" || parts.has_userinfo {
        return Err(CoreError::not_found("untrusted YouTube link"));
    }
    if let Some(port) = parts.port {
        if port != 443 {
            return Err(CoreError::not_found("untrusted YouTube link"));
        }
    }
    let host = parts.host.as_str();
    if !(host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be") {
        return Err(CoreError::not_found("not a YouTube link"));
    }
    let path = parts.rest.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let candidate = if host == "youtu.be" {
        segments.first().copied().unwrap_or("")
    } else {
        match segments.first() {
            Some(&"watch") => {
                // Query ends at '#': "watch#frag?v=…" has no query (the id in
                // the fragment must not be trusted), "watch?v=…#frag" keeps it.
                let before_frag = parts.rest.split('#').next().unwrap_or("");
                let query = before_frag.split('?').nth(1).unwrap_or("");
                let mut found = "";
                for pair in query.split('&') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if k == "v" && !v.is_empty() {
                            found = v;
                            break;
                        }
                    }
                }
                // Percent-decoded, then validated before returning.
                let decoded = url::percent_decode(found);
                return is_valid_youtube_id(&decoded)
                    .then_some(decoded)
                    .ok_or_else(|| CoreError::not_found("invalid YouTube id"));
            }
            Some(&"shorts" | &"live" | &"embed") => segments.get(1).copied().unwrap_or(""),
            _ => "",
        }
    };
    is_valid_youtube_id(candidate)
        .then(|| candidate.to_string())
        .ok_or_else(|| CoreError::not_found("invalid YouTube id"))
}

/// The playlist id in a YouTube Music/YouTube playlist link or bare id
/// (Kotlin `YouTubeMusicSource.playlistIdOf`). Note this one accepts
/// `http://` and bare ids — it only *identifies* a playlist for the
/// importer's own fetch, unlike the playback video-id rule above.
pub fn youtube_playlist_id_of(text: &str) -> Option<String> {
    let trimmed = text.trim();
    // BARE_ID: ^(?:VL)?((?:PL|OLAK5uy_|UU|LL|FL)[A-Za-z0-9_-]{8,})$
    let bare = trimmed.strip_prefix("VL").unwrap_or(trimmed);
    let prefixes = ["PL", "OLAK5uy_", "UU", "LL", "FL"];
    if prefixes.iter().any(|p| bare.starts_with(p))
        && bare.len() >= 10
        && bare.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        // The bare-id regex requires >=8 chars after the prefix.
        let tail_ok = prefixes
            .iter()
            .filter(|p| bare.starts_with(**p))
            .map(|p| bare.len() - p.len())
            .max()
            .map(|rest| rest >= 8)
            .unwrap_or(false);
        if tail_ok {
            return Some(bare.to_string());
        }
    }
    // HOSTS: ^(?:https?://)?(?:www\.|m\.|music\.)?(?:youtube\.com|youtu\.be)/
    let lower = trimmed.to_ascii_lowercase();
    let after_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let after_sub = ["www.", "m.", "music."]
        .iter()
        .find_map(|sub| after_scheme.strip_prefix(sub))
        .unwrap_or(after_scheme);
    if !(after_sub.starts_with("youtube.com/") || after_sub.starts_with("youtu.be/")) {
        return None;
    }
    // LIST_PARAM: [?&]list=([A-Za-z0-9_-]+), then drop a VL prefix, len >= 10.
    let q_at = trimmed.find("list=")?;
    let before_ok = trimmed[..q_at].ends_with('?') || trimmed[..q_at].ends_with('&');
    if !before_ok {
        return None;
    }
    let raw: String = trimmed[q_at + "list=".len()..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let stripped = raw.strip_prefix("VL").unwrap_or(&raw);
    (stripped.len() >= 10).then(|| stripped.to_string())
}

fn parse_json(json: &str) -> Result<Value, CoreError> {
    serde_json::from_str(json).map_err(|e| CoreError::parse(format!("player JSON: {e}")))
}

fn audio_formats(response: &Value) -> Vec<&Value> {
    match response
        .get("streamingData")
        .and_then(|s| s.get("adaptiveFormats"))
        .and_then(|a| a.as_array())
    {
        Some(formats) => formats
            .iter()
            .filter(|f| {
                f.get("mimeType")
                    .and_then(|m| m.as_str())
                    .map(|m| m.starts_with("audio/"))
                    .unwrap_or(false)
                    && f.get("url").and_then(|u| u.as_str()).map(|u| !u.is_empty()).unwrap_or(false)
            })
            .collect(),
        None => Vec::new(),
    }
}

/// Does this player response carry any plain-URL audio format?
pub fn has_audio_format_json(json: &str) -> bool {
    match parse_json(json) {
        Ok(v) => !audio_formats(&v).is_empty(),
        Err(_) => false,
    }
}

/// First preferred itag that has a plain URL, else the highest-bitrate
/// audio format (Kotlin `StreamingData.audioFormat`; ciphered-only formats
/// without a `url` are useless here). Tauri `pick_audio_url`, JSON-string in.
pub fn pick_audio_url_json(json: &str, itags: &[i64]) -> Result<String, CoreError> {
    let value = parse_json(json)?;
    let audio = audio_formats(&value);
    for itag in itags {
        if let Some(f) = audio.iter().find(|f| f.get("itag").and_then(|i| i.as_i64()) == Some(*itag)) {
            return f
                .get("url")
                .and_then(|u| u.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| CoreError::not_found("no audio URL"));
        }
    }
    let highest_bitrate = audio
        .iter()
        .map(|f| f.get("bitrate").and_then(|b| b.as_i64()).unwrap_or(0))
        .max()
        .ok_or_else(|| CoreError::not_found("no audio formats"))?;
    audio
        .iter()
        .find(|f| f.get("bitrate").and_then(|b| b.as_i64()).unwrap_or(0) == highest_bitrate)
        .and_then(|f| f.get("url").and_then(|u| u.as_str()))
        .map(|s| s.to_string())
        .ok_or_else(|| CoreError::not_found("no audio URL"))
}

/// First `"Cg…"` quoted token of >=22 allowed chars (Kotlin visitor regex,
/// hand-rolled in Tauri `extract_visitor`).
pub fn extract_visitor(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'"' && bytes[i + 1] == b'C' && i + 2 < bytes.len() && bytes[i + 2] == b'g' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'%' | b'-'))
            {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'"' && end - start >= 22 {
                return Some(text[start..end].to_string());
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_link_ids() {
        // Tauri innertube test (all ids there are 11 chars, so the added
        // validation does not change these outcomes).
        assert_eq!(
            youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RD").expect("watch"),
            "dQw4w9WgXcQ"
        );
        assert_eq!(youtube_video_id("https://youtu.be/dQw4w9WgXcQ?si=x").expect("short"), "dQw4w9WgXcQ");
        assert_eq!(
            youtube_video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ").expect("music"),
            "dQw4w9WgXcQ"
        );
        assert!(youtube_video_id("http://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(youtube_video_id("https://www.youtube.com/playlist?list=PLx").is_err());
        assert!(youtube_video_id("https://evil-youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(youtube_video_id("https://user@www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
    }

    #[test]
    fn youtube_id_validation_edges() {
        assert!(is_valid_youtube_id("dQw4w9WgXcQ"));
        assert!(is_valid_youtube_id("abc-def_123"));
        assert!(!is_valid_youtube_id("dQw4w9WgXc"));
        assert!(!is_valid_youtube_id("dQw4w9WgXcQQ"));
        assert!(!is_valid_youtube_id("dQw4w9WgXc!"));
        assert!(!is_valid_youtube_id(""));
        // Shorts + percent-encoded watch ids parse; junk/host tricks do not.
        assert_eq!(
            youtube_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ").expect("shorts"),
            "dQw4w9WgXcQ"
        );
        assert!(youtube_video_id("https://www.youtube.com/watch?v=short").is_err());
        for segment in ["live", "embed"] {
            assert_eq!(youtube_video_id(&format!("https://www.youtube.com/{segment}/dQw4w9WgXcQ")).unwrap(), "dQw4w9WgXcQ");
        }
        assert!(youtube_video_id("https://www.youtube.com:8443/watch?v=dQw4w9WgXcQ").is_err());
        assert!(youtube_video_id("https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXc%51").is_ok());
        assert!(youtube_video_id("not a url").is_err());
        assert!(youtube_video_id("").is_err());
    }

    #[test]
    fn youtube_playlist_ids() {
        // PlaylistImportTest.youtubeLinks.
        let id = "PLabcdefghijklmnop";
        assert_eq!(
            youtube_playlist_id_of("https://music.youtube.com/playlist?list=PLabcdefghijklmnop").as_deref(),
            Some(id)
        );
        assert_eq!(
            youtube_playlist_id_of("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLabcdefghijklmnop&index=2").as_deref(),
            Some(id)
        );
        assert_eq!(
            youtube_playlist_id_of("  https://youtube.com/playlist?list=PLabcdefghijklmnop&si=xyz  ").as_deref(),
            Some(id)
        );
        assert_eq!(youtube_playlist_id_of(id).as_deref(), Some(id));
        assert_eq!(youtube_playlist_id_of("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(youtube_playlist_id_of("https://example.com/playlist?list=PLabcdefghijklmnop"), None);
        assert_eq!(youtube_playlist_id_of("hello"), None);
        assert_eq!(youtube_playlist_id_of(""), None);
    }

    #[test]
    fn visitor_extraction() {
        // Tauri innertube test.
        let text = r#"junk "CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D" tail "Cgshort""#;
        assert_eq!(extract_visitor(text).as_deref(), Some("CgtsZG1ySnZiQWtSbyiMjuGSBg%3D%3D"));
        assert_eq!(extract_visitor("nothing here"), None);
        assert_eq!(extract_visitor("\"Cg\""), None);
    }

    #[test]
    fn pick_format_prefers_itag_then_bitrate() {
        // Tauri innertube test, JSON-string form.
        let v = r#"{"streamingData":{"adaptiveFormats":[
            {"itag":251,"mimeType":"audio/webm","bitrate":128000,"url":"https://x/251"},
            {"itag":140,"mimeType":"audio/mp4","bitrate":128000,"url":"https://x/140"},
            {"itag":774,"mimeType":"audio/webm","bitrate":256000,"signatureCipher":"s=abc"},
            {"itag":18,"mimeType":"video/mp4","bitrate":999000,"url":"https://x/18"}
        ]}}"#;
        assert_eq!(pick_audio_url_json(v, &[774, 251, 140]).expect("774 ciphered"), "https://x/251");
        assert_eq!(pick_audio_url_json(v, &[140]).expect("140"), "https://x/140");
        assert_eq!(pick_audio_url_json(v, &[774]).expect("bitrate"), "https://x/251");
        assert_eq!(pick_audio_url_json(v, &[]).expect("highest"), "https://x/251");
        assert!(has_audio_format_json(v));
    }

    #[test]
    fn hostile_links_never_panic_and_never_trust() {
        for url in [
            "https://www.youtube.com:notaport/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com:99999/watch?v=dQw4w9WgXcQ",
            "https://[www.youtube.com]/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com@evil.com/watch?v=dQw4w9WgXcQ",
            "https://evil.com@www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://%77ww.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com./watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXc%51%51",
            "https://www.youtube.com/watch?v=%2fdQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXc%51",
            "https://www.youtube.com/shorts/dQw4w9WgXc%51",
            "https://www.youtube.com/watch#frag?v=dQw4w9WgXcQ",
        ] {
            assert!(youtube_video_id(url).is_err(), "rejected: {url}");
        }
        // Fragment after the query is fine (and must not pollute the id).
        assert_eq!(
            youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ#frag").expect("frag ok"),
            "dQw4w9WgXcQ"
        );
        assert_eq!(
            youtube_video_id("https://www.youtube.com:443/watch?v=dQw4w9WgXcQ").expect("443 ok"),
            "dQw4w9WgXcQ"
        );
        // Mutation sweep over truncations + unicode insertions: no panic.
        let base = "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=PLabcdefghijklmnop🎵";
        for n in 0..=base.len() {
            if base.is_char_boundary(n) {
                let _ = youtube_video_id(&base[..n]);
                let _ = youtube_playlist_id_of(&base[..n]);
            }
        }
        for junk in ["", "🎵", "https://", "https://youtube.com@evil.com/?list=PLabcdefghijklmnop", "https://youtube.com.evil.com/?list=PLabcdefghijklmnop"] {
            let _ = youtube_video_id(junk);
            let _ = youtube_playlist_id_of(junk);
        }
        assert_eq!(youtube_playlist_id_of("https://youtube.com@evil.com/?list=PLabcdefghijklmnop"), None);
        // Visitor scrape: huge unterminated run is linear, never panics.
        let huge = format!("\"Cg{}", "a".repeat(200_000));
        assert_eq!(extract_visitor(&huge), None);
        let _ = extract_visitor(&format!("🎵\"Cg{}🎵\"", "a".repeat(1_000)));
        // Player JSON mutations.
        let good = r#"{"streamingData":{"adaptiveFormats":[{"itag":140,"mimeType":"audio/mp4","bitrate":1,"url":"u"}]}}"#;
        for n in 0..=good.len() {
            let _ = pick_audio_url_json(&good[..n], &[140]);
            let _ = has_audio_format_json(&good[..n]);
        }
        let deep = "[".repeat(10_000);
        assert!(!has_audio_format_json(&deep));
        assert!(pick_audio_url_json(&deep, &[140]).is_err());
    }

    #[test]
    fn pick_format_rejects_garbage() {
        assert!(pick_audio_url_json("{broken", &[140]).is_err());
        assert!(pick_audio_url_json("{}", &[140]).is_err());
        assert!(!has_audio_format_json("{broken"));
        assert!(!has_audio_format_json(r#"{"streamingData":{"adaptiveFormats":[{"itag":18,"mimeType":"video/mp4","url":"https://x/18"}]}}"#));
    }
}
