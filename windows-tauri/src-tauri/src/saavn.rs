//! JioSaavn catalogue (port of `app/.../k4/JioSaavnApi.kt` + `SaavnKeys.kt`):
//! catalogue search, `saavn:id:` media-key resolution via `song.getDetails`
//! (DES-ECB decrypt of `encrypted_media_url`, key "38346591"), and the verified
//! quality ladder (`_320/_160/_96` CDN variants, Range-probed, preview files rejected).

use crate::cache::BoundedCache;
use crate::models::{rank_online_results, Candidate, Track, SAAVN_KEY_PREFIX};
use crate::util;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

pub const SAAVN_CATALOG_PREFIX: &str = "saavn:id:";
pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

pub struct SaavnClient {
    http: reqwest::Client,
    known_streams: BoundedCache<String, String>,
}

impl SaavnClient {
    pub fn new(http: reqwest::Client) -> SaavnClient {
        SaavnClient {
            http,
            known_streams: BoundedCache::new(128),
        }
    }

    async fn get_text(&self, url: &str, timeout_secs: u64) -> Option<String> {
        let resp = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, UA)
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = util::body_bytes_capped(resp, util::MAX_HTTP_BODY).await?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn remember_stream(&self, id: &str, url: &str) {
        if !url.is_empty() {
            self.known_streams.set(id.to_string(), url.to_string());
        }
    }

    /// Catalogue search. Never fails outward: network/parse problems yield an empty list
    /// (Kotlin behaviour — search is best-effort everywhere it is used).
    pub async fn search_songs(&self, query: &str, limit: i64, page: i64, legacy_ids: &[String]) -> Vec<Track> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let url = format!(
            "https://www.jiosaavn.com/api.php?__call=search.getResults&_format=json&n={limit}&p={page}&_marker=0&ctx=android&q={}",
            util::percent_encode(q)
        );
        let json_str = match self.get_text(&url, 8).await {
            Some(s) => s,
            None => return Vec::new(),
        };
        let root: Value = match serde_json::from_str(&json_str) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let results = match root.get("results").and_then(|r| r.as_array()) {
            Some(r) => r.clone(),
            None => return Vec::new(),
        };
        let aliases = legacy_aliases(legacy_ids);
        let mut out: Vec<Track> = Vec::with_capacity(results.len());
        for r in &results {
            let id = json_str_field(r, "id");
            if id.is_empty() {
                continue;
            }
            let title = util::html_unescape(&first_nonempty(r, &["song", "title"]));
            let artist_raw = util::html_unescape(&first_nonempty(r, &["primary_artists", "singers"]));
            let artist = if artist_raw.trim().is_empty() {
                "Unknown Artist".to_string()
            } else {
                artist_raw
            };
            let album = util::html_unescape(&json_str_field(r, "album"));
            let dur_sec = k4_core::saavn::json_i64(r, "duration");
            let image = json_str_field(r, "image").replace("150x150", "500x500");
            let enc_url = {
                let a = json_str_field(r, "encrypted_media_url");
                if a.is_empty() {
                    json_str_field(r, "encrypted_drm_media_url")
                } else {
                    a
                }
            };
            let stream = if enc_url.is_empty() {
                String::new()
            } else {
                match decrypt_saavn(&enc_url) {
                    Some(s) if s.is_empty() || is_trusted_stream(&s) => s,
                    Some(_) => String::new(),
                    None => String::new(),
                }
            };
            self.remember_stream(&id, &stream);
            let media = media_key_for(&id, &stream, &aliases);
            let mut track = Track::new(media, title);
            track.artists = Some(artist);
            track.album = if album.is_empty() { None } else { Some(album) };
            if let Some(ms) = dur_sec.checked_mul(1000).filter(|ms| *ms > 0) {
                track = track.with_duration_ms(ms);
            }
            track.thumbnail_url = if image.is_empty() { None } else { Some(image) };
            out.push(track);
        }
        rank_online_results(q, out)
    }

    /// Resolves a Saavn media key (`saavn:id:…` or legacy `saavn:<cdn url>`) to a verified
    /// CDN stream URL, or None. Overall cap 20 s (Kotlin). Never panics on network/IO.
    pub async fn resolve_media_key(&self, key: &str, quality: &str) -> Option<String> {
        let this = self;
        let fut = async move {
            if !key.starts_with(SAAVN_KEY_PREFIX) {
                return None;
            }
            if let Some(id) = catalogue_id(key) {
                if let Some(cached) = this.known_streams.get(&id) {
                    if let Some(u) = this.best_variant(&cached, &[], quality).await {
                        return Some(u);
                    }
                }
                let url = format!(
                    "https://www.jiosaavn.com/api.php?__call=song.getDetails&_format=json&pids={}",
                    util::percent_encode(&id)
                );
                let json = this.get_text(&url, 8).await?;
                // Pure getDetails parsing (id verification + DES decrypt) lives in k4-core.
                let stream = k4_core::saavn::parse_song_details_stream(&json, &id).ok()?;
                this.remember_stream(&id, &stream);
                return this.best_variant(&stream, &[], quality).await;
            }
            // Legacy key: the CDN URL itself.
            let raw = key.strip_prefix(SAAVN_KEY_PREFIX)?;
            this.best_variant(raw, &[], quality).await
        };
        tokio::time::timeout(Duration::from_secs(20), fut).await.unwrap_or_default()
    }

    /// Best verified CDN file for a Saavn stream URL, or None when none serve.
    /// Candidate order/selection is the pure k4-core decision; probing stays here.
    pub async fn best_variant(&self, url: &str, excluded: &[String], quality: &str) -> Option<String> {
        for cand in k4_core::saavn::variant_candidates(url, quality, excluded) {
            if self.reachable(&cand).await {
                return Some(cand);
            }
        }
        None
    }

    async fn reachable(&self, url: &str) -> bool {
        let resp = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, UA)
            .header(reqwest::header::RANGE, "bytes=0-1")
            .timeout(Duration::from_secs(3))
            .send()
            .await;
        match resp {
            Ok(r) => r.status().is_success() || r.status() == reqwest::StatusCode::PARTIAL_CONTENT,
            Err(_) => false,
        }
    }

    /// The same song on JioSaavn as a verified CDN URL, or None
    /// (title + artist-or-duration must match via `pickBestMatch`).
    pub async fn find_saavn_stream(
        &self,
        title: &str,
        artist: &str,
        duration_ms: Option<i64>,
        quality: &str,
        legacy_ids: &[String],
    ) -> Option<String> {
        if title.trim().is_empty() {
            return None;
        }
        let mut queries: Vec<String> = vec![format!("{title} {artist}").trim().to_string()];
        let t = title.trim().to_string();
        if t != queries[0] {
            queries.push(t);
        }
        for query in queries {
            let songs = self.search_songs(&query, 40, 1, legacy_ids).await;
            let candidates: Vec<Candidate> = songs
                .iter()
                .map(|s| Candidate {
                    title: s.title.clone(),
                    artist: s.artists.clone().unwrap_or_default(),
                    duration_ms: s.duration_ms_value(),
                    payload: s.id.clone(),
                })
                .collect();
            if let Some(m) = crate::models::pick_best_match(title, artist, duration_ms, &candidates) {
                // Candidate payload is the media key; resolve it to a CDN URL.
                if m.payload.starts_with(SAAVN_CATALOG_PREFIX) {
                    return self.resolve_media_key(&m.payload, quality).await;
                }
                if let Some(raw) = m.payload.strip_prefix(SAAVN_KEY_PREFIX) {
                    return self.best_variant(raw, &[], quality).await;
                }
                return None;
            }
        }
        None
    }
}

fn json_str_field(obj: &Value, key: &str) -> String {
    obj.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn first_nonempty(obj: &Value, keys: &[&str]) -> String {
    for k in keys {
        let v = json_str_field(obj, k);
        if !v.is_empty() {
            return v;
        }
    }
    String::new()
}

// Pure Saavn fns below delegate to k4-core (`k4_core::saavn`); signatures kept.
pub fn catalogue_id(key: &str) -> Option<String> {
    k4_core::saavn::catalogue_id(key)
}

// `stream_identity` lives in k4_core::saavn.

/// Legacy-id alias map for `preserveLegacySaavnKeys`.
pub fn legacy_aliases(legacy_ids: &[String]) -> HashMap<String, String> {
    k4_core::saavn::legacy_aliases(legacy_ids)
}

/// New catalogue key for a search result, preferring a proven legacy alias (Kotlin `saavnMediaKey`).
pub fn media_key_for(catalogue_id: &str, stream_url: &str, aliases: &HashMap<String, String>) -> String {
    k4_core::saavn::media_key_for(catalogue_id, stream_url, aliases)
}

pub fn is_trusted_stream(url: &str) -> bool {
    k4_core::saavn::is_trusted_stream(url)
}

// `is_preview_url` lives in k4_core::saavn.

// `saavn_base`/`variant_order` live in k4_core::saavn.

/// DES/ECB decrypt of a JioSaavn `encrypted_media_url` (key "38346591", PKCS5 padding), via k4-core.
pub fn decrypt_saavn(encrypted: &str) -> Option<String> {
    k4_core::saavn::decrypt_saavn(encrypted).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    use des::cipher::KeyInit;
    use des::Des;

    #[test]
    fn catalogue_ids_validate() {
        assert_eq!(catalogue_id("saavn:id:abc-123_X").as_deref(), Some("abc-123_X"));
        assert_eq!(catalogue_id("saavn:id:bad id"), None);
        assert_eq!(catalogue_id("saavn:https://saavncdn.com/x_320.mp4"), None);
        assert_eq!(catalogue_id("saavn:id:"), None);
    }

    #[test]
    fn stream_identity_strips_quality_and_guards_host() {
        assert_eq!(
            k4_core::saavn::stream_identity("https://h.saavncdn.com/a/b_320.mp4?x=1").as_deref(),
            Some("h.saavncdn.com/a/b")
        );
        assert_eq!(
            k4_core::saavn::stream_identity("https://h.saavncdn.com/a/b_160_p.mp4").as_deref(),
            Some("h.saavncdn.com/a/b_160_p".split('_').next().map(|_| "h.saavncdn.com/a/b").unwrap_or("")),
        );
        assert_eq!(k4_core::saavn::stream_identity("https://evil.com/a/b_320.mp4"), None);
        assert_eq!(k4_core::saavn::stream_identity("https://h.saavncdn.com:8443/a/b.mp4"), None);
        assert_eq!(k4_core::saavn::stream_identity("https://user@h.saavncdn.com/a/b.mp4"), None);
        assert_eq!(k4_core::saavn::stream_identity("ftp://h.saavncdn.com/a/b.mp4"), None);
    }

    #[test]
    fn trusted_and_preview_rules() {
        assert!(is_trusted_stream("https://h.saavncdn.com/x_320.mp4"));
        assert!(!is_trusted_stream("http://h.saavncdn.com/x_320.mp4"));
        assert!(!is_trusted_stream("https://saavncdn.com.evil.com/x.mp4"));
        assert!(k4_core::saavn::is_preview_url("https://h.saavncdn.com/preview/x.mp4"));
        assert!(k4_core::saavn::is_preview_url("https://h.saavncdn.com/x_p.mp4"));
    }

    #[test]
    fn base_and_ladder() {
        assert_eq!(k4_core::saavn::saavn_base("https://h.saavncdn.com/a/b_320.mp4").as_deref(), Some("https://h.saavncdn.com/a/b"));
        assert_eq!(k4_core::saavn::saavn_base("https://h.saavncdn.com/a/b_96_p.m4a").as_deref(), Some("https://h.saavncdn.com/a/b"));
        assert_eq!(k4_core::saavn::saavn_base("https://h.saavncdn.com/a/b.mp4"), None);
        assert_eq!(k4_core::saavn::variant_order("320"), vec!["320", "160", "96"]);
        assert_eq!(k4_core::saavn::variant_order("160"), vec!["160", "320", "96"]);
        assert_eq!(k4_core::saavn::variant_order("bogus"), vec!["320", "160", "96"]);
    }

    #[test]
    fn legacy_alias_wins_over_catalogue_key() {
        let legacy = vec!["saavn:https://h.saavncdn.com/a/b_160.mp4".to_string()];
        let aliases = legacy_aliases(&legacy);
        let key = media_key_for("xyz123", "https://h.saavncdn.com/a/b_320.mp4", &aliases);
        assert_eq!(key, "saavn:https://h.saavncdn.com/a/b_160.mp4");
        let key2 = media_key_for("xyz123", "https://h.saavncdn.com/other_320.mp4", &aliases);
        assert_eq!(key2, "saavn:id:xyz123");
    }

    #[test]
    fn des_round_trip_and_garbage() {
        // Encrypt a known plaintext with the same key/padding, then decrypt via the port.
        let plain = b"https://h.saavncdn.com/a/b_320.mp4";
        let pad = 8 - (plain.len() % 8);
        let mut padded = plain.to_vec();
        padded.extend(std::iter::repeat_n(pad as u8, pad));
        let cipher = Des::new_from_slice(b"38346591").expect("key");
        let mut enc: Vec<u8> = Vec::new();
        for chunk in padded.chunks(8) {
            let mut block = des::cipher::Block::<Des>::clone_from_slice(chunk);
            des::cipher::BlockEncrypt::encrypt_block(&cipher, &mut block);
            enc.extend_from_slice(&block);
        }
        let b64 = BASE64.encode(&enc);
        assert_eq!(decrypt_saavn(&b64).as_deref(), Some("https://h.saavncdn.com/a/b_320.mp4"));
        assert_eq!(decrypt_saavn("!!!not base64!!!"), None);
        assert_eq!(decrypt_saavn(""), None);
    }


}
