//! JioSaavn pure logic (Tauri `saavn.rs` minus reqwest; Kotlin
//! `JioSaavnApi.kt` + `SaavnKeys.kt`): catalogue-id validation, media-key
//! minting and legacy aliases, trusted-CDN/preview rules, the quality
//! ladder, DES-ECB decrypt of `encrypted_media_url` (key "38346591"), and
//! the search/`song.getDetails` response parsing.
//!
//! Network (search fetch, Range probing of variants, `song.getDetails`
//! fetch) stays with the callers; `variant_candidates` is the pure decision
//! part of `best_variant`, `parse_search_response`/`parse_song_details_stream`
//! are the pure parts of the two API calls.

use crate::track::{rank_online_results, Track, SAAVN_KEY_PREFIX};
use crate::url;
use crate::CoreError;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use des::cipher::{BlockDecrypt, KeyInit};
use des::Des;
use serde_json::Value;
use std::collections::HashMap;

pub const SAAVN_CATALOG_PREFIX: &str = "saavn:id:";

const QUALITY_LADDER: [&str; 3] = ["320", "160", "96"];

pub fn catalogue_id_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn catalogue_id(key: &str) -> Option<String> {
    let id = key.strip_prefix(SAAVN_CATALOG_PREFIX)?;
    catalogue_id_valid(id).then(|| id.to_string())
}

/// Kotlin `K4Song.saavnMediaKey()` without the preserved-playbackKey branch:
/// a `saavn_<catalogue id>` song id mints `saavn:id:<id>`; anything else
/// keeps its content URI under the legacy `saavn:` prefix.
pub fn saavn_media_key(song_id: &str, content_uri: &str) -> String {
    if let Some(rest) = song_id.strip_prefix("saavn_") {
        if catalogue_id_valid(rest) {
            return format!("{SAAVN_CATALOG_PREFIX}{rest}");
        }
    }
    format!("{SAAVN_KEY_PREFIX}{content_uri}")
}

/// `host + path` with any quality suffix stripped — a CDN file's stable
/// identity (Kotlin `SaavnKeys.streamIdentity`).
pub fn stream_identity(url: &str) -> Option<String> {
    let p = url::parse_url(url)?;
    if !(p.host == "saavncdn.com" || p.host.ends_with(".saavncdn.com")) {
        return None;
    }
    if p.has_userinfo {
        return None;
    }
    let default_port = match p.scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return None,
    };
    if let Some(port) = p.port {
        if port != default_port {
            return None;
        }
    }
    let path = p.rest.split(['?', '#']).next().unwrap_or("");
    Some(format!("{}{}", p.host, strip_quality_suffix(path)))
}

fn strip_quality_suffix(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    for ext in [".mp4", ".m4a"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            for q in ["_320", "_160", "_96"] {
                if let Some(base) = stem.strip_suffix(q) {
                    return path[..base.len()].to_string();
                }
            }
            if let Some(base) = stem.strip_suffix("_p") {
                for q in ["_320", "_160", "_96"] {
                    if let Some(b2) = base.strip_suffix(q) {
                        return path[..b2.len()].to_string();
                    }
                }
            }
            return path.to_string();
        }
    }
    path.to_string()
}

/// Legacy-id alias map for `preserveLegacySaavnKeys` (stream identity ->
/// the legacy `saavn:<url>` key, first proven alias wins).
pub fn legacy_aliases(legacy_ids: &[String]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for id in legacy_ids {
        if let Some(url) = id.strip_prefix(SAAVN_KEY_PREFIX) {
            if let Some(identity) = stream_identity(url) {
                map.entry(identity).or_insert_with(|| id.clone());
            }
        }
    }
    map
}

/// New catalogue key for a search result, preferring a proven legacy alias
/// (Kotlin `saavnMediaKey`/`preserveLegacySaavnKeys` at search time).
pub fn media_key_for(catalogue_id_str: &str, stream_url: &str, aliases: &HashMap<String, String>) -> String {
    if !stream_url.is_empty() {
        if let Some(identity) = stream_identity(stream_url) {
            if let Some(alias) = aliases.get(&identity) {
                return alias.clone();
            }
        }
    }
    if catalogue_id_valid(catalogue_id_str) {
        return format!("{SAAVN_CATALOG_PREFIX}{catalogue_id_str}");
    }
    format!("{SAAVN_KEY_PREFIX}{stream_url}")
}

pub fn is_trusted_stream(url: &str) -> bool {
    // Same guards as `stream_identity`/`is_scdn_url`: https, trusted host,
    // no userinfo, default port only (parse_url now rejects bad ports).
    match url::parse_url(url) {
        Some(p) => {
            p.scheme == "https"
                && (p.host == "saavncdn.com" || p.host.ends_with(".saavncdn.com"))
                && !p.has_userinfo
                && matches!(p.port, None | Some(443))
        }
        None => false,
    }
}

pub fn is_preview_url(url: &str) -> bool {
    url.contains("preview") || url.contains("_p.mp4") || url.contains("jiotunepreview")
}

/// URL with the `_(320|160|96)(_p)?.(mp4|m4a)` tail removed (case-insensitive).
pub fn saavn_base(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    for ext in [".mp4", ".m4a"] {
        if let Some(stem_end) = lower.rfind(ext) {
            if stem_end + ext.len() != lower.len() {
                continue;
            }
            let mut end = stem_end;
            if lower[..end].ends_with("_p") {
                end -= 2;
            }
            for q in ["_320", "_160", "_96"] {
                if lower[..end].ends_with(q) {
                    return Some(url[..end - q.len()].to_string());
                }
            }
            return None;
        }
    }
    None
}

/// Ladder order from a preferred quality (Kotlin `bestVariant` order).
pub fn variant_order(quality: &str) -> Vec<&'static str> {
    match quality {
        "160" => vec![QUALITY_LADDER[1], QUALITY_LADDER[0], QUALITY_LADDER[2]],
        "96" => vec![QUALITY_LADDER[2], QUALITY_LADDER[1], QUALITY_LADDER[0]],
        _ => QUALITY_LADDER.to_vec(),
    }
}

/// The candidate CDN files to probe, in order, for a Saavn stream URL —
/// the pure decision part of Tauri `best_variant`. The caller probes each
/// candidate (Range request) and takes the first that answers; preview
/// files and untrusted hosts never produce candidates.
pub fn variant_candidates(url: &str, quality: &str, excluded: &[String]) -> Vec<String> {
    if is_preview_url(url) || !is_trusted_stream(url) {
        return Vec::new();
    }
    match saavn_base(url) {
        Some(base) => variant_order(quality)
            .into_iter()
            .map(|q| format!("{base}_{q}.mp4"))
            .filter(|cand| !excluded.iter().any(|e| e == cand))
            .collect(),
        None => {
            if url.starts_with("http") && !excluded.iter().any(|e| e == url) {
                vec![url.to_string()]
            } else {
                Vec::new()
            }
        }
    }
}

/// DES/ECB decrypt of a JioSaavn `encrypted_media_url` (key "38346591",
/// PKCS5 padding). `Err` on bad base64 / bad lengths / bad padding /
/// non-UTF-8 plaintext. Inputs over 16 KiB of base64 are rejected before
/// decoding (a real encrypted media URL is a few hundred bytes; the cap
/// bounds allocation on hostile payloads).
pub fn decrypt_saavn(encrypted: &str) -> Result<String, CoreError> {
    let trimmed = encrypted.trim();
    if trimmed.len() > 16_384 {
        return Err(CoreError::parse("encrypted media URL too long"));
    }
    let data = BASE64
        .decode(trimmed)
        .map_err(|e| CoreError::parse(format!("base64: {e}")))?;
    decrypt_des_ecb_pkcs5(&data).ok_or_else(|| CoreError::parse("DES decrypt failed"))
}

fn decrypt_des_ecb_pkcs5(data: &[u8]) -> Option<String> {
    if data.is_empty() || !data.len().is_multiple_of(8) {
        return None;
    }
    let cipher = Des::new_from_slice(b"38346591").ok()?;
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    for chunk in data.chunks(8) {
        let mut block = des::cipher::Block::<Des>::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        out.extend_from_slice(&block);
    }
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 8 || pad > out.len() {
        return None;
    }
    if out[out.len() - pad..].iter().any(|&b| b as usize != pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    String::from_utf8(out).ok()
}

/// JioSaavn sends numbers as strings (`"duration":"268"`); accepts both, 0 when absent.
pub fn json_i64(obj: &Value, key: &str) -> i64 {
    match obj.get(key) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(v) => v.as_i64().unwrap_or(0),
        None => 0,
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

fn encrypted_url(obj: &Value) -> String {
    let a = json_str_field(obj, "encrypted_media_url");
    if a.is_empty() {
        json_str_field(obj, "encrypted_drm_media_url")
    } else {
        a
    }
}

/// Result of parsing one `search.getResults` page: the ranked tracks plus
/// the (catalogue id, decrypted stream) pairs the caller should remember
/// in its known-streams cache (Tauri `remember_stream`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaavnSearchPage {
    pub tracks: Vec<Track>,
    pub known_streams: Vec<(String, String)>,
}

/// Pure part of Tauri `SaavnClient::search_songs`: parse one search JSON
/// body into ranked tracks. Malformed JSON / missing `results` yields an
/// empty page, exactly like the network version (search is best-effort).
pub fn parse_search_response(json: &str, query: &str, legacy_ids: &[String]) -> SaavnSearchPage {
    let root: Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(_) => return SaavnSearchPage::default(),
    };
    let results = match root.get("results").and_then(|r| r.as_array()) {
        Some(r) => r.clone(),
        None => return SaavnSearchPage::default(),
    };
    let aliases = legacy_aliases(legacy_ids);
    let mut out: Vec<Track> = Vec::with_capacity(results.len());
    let mut known_streams = Vec::new();
    for r in &results {
        let id = json_str_field(r, "id");
        if id.is_empty() {
            continue;
        }
        let title = url::html_unescape(&first_nonempty(r, &["song", "title"]));
        let artist_raw = url::html_unescape(&first_nonempty(r, &["primary_artists", "singers"]));
        let artist = if artist_raw.trim().is_empty() {
            "Unknown Artist".to_string()
        } else {
            artist_raw
        };
        let album = url::html_unescape(&json_str_field(r, "album"));
        let dur_sec = json_i64(r, "duration");
        let image = json_str_field(r, "image").replace("150x150", "500x500");
        let enc_url = encrypted_url(r);
        let stream = if enc_url.is_empty() {
            String::new()
        } else {
            match decrypt_saavn(&enc_url) {
                Ok(s) if s.is_empty() || is_trusted_stream(&s) => s,
                _ => String::new(),
            }
        };
        if !stream.is_empty() {
            known_streams.push((id.clone(), stream.clone()));
        }
        let media = media_key_for(&id, &stream, &aliases);
        let mut track = Track::new(media, title);
        track.artists = Some(artist);
        track.album = if album.is_empty() { None } else { Some(album) };
        // checked: a hostile duration near i64::MAX panicked on overflow.
        if dur_sec > 0 {
            if let Some(ms) = dur_sec.checked_mul(1000) {
                track = track.with_duration_ms(ms);
            }
        }
        track.thumbnail_url = if image.is_empty() { None } else { Some(image) };
        out.push(track);
    }
    SaavnSearchPage {
        tracks: rank_online_results(query, out),
        known_streams,
    }
}

/// Pure part of Tauri `resolve_media_key`'s `song.getDetails` handling:
/// the decrypted stream for catalogue `id`, verifying the response really
/// is about that id. Caller still runs `variant_candidates` + probing.
pub fn parse_song_details_stream(json: &str, id: &str) -> Result<String, CoreError> {
    let root: Value =
        serde_json::from_str(json).map_err(|e| CoreError::parse(format!("getDetails JSON: {e}")))?;
    let song = root
        .get(id)
        .ok_or_else(|| CoreError::not_found("getDetails has no such song"))?;
    if json_str_field(song, "id") != id {
        return Err(CoreError::not_found("getDetails id mismatch"));
    }
    let encrypted = encrypted_url(song);
    if encrypted.is_empty() {
        return Err(CoreError::not_found("no encrypted media URL"));
    }
    let stream = decrypt_saavn(&encrypted)?;
    if stream.is_empty() {
        return Err(CoreError::not_found("empty media URL"));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use des::cipher::{BlockEncrypt, KeyInit};

    #[test]
    fn catalogue_ids_validate() {
        // Tauri saavn test.
        assert_eq!(catalogue_id("saavn:id:abc-123_X").as_deref(), Some("abc-123_X"));
        assert_eq!(catalogue_id("saavn:id:bad id"), None);
        assert_eq!(catalogue_id("saavn:https://saavncdn.com/x_320.mp4"), None);
        assert_eq!(catalogue_id("saavn:id:"), None);
    }

    #[test]
    fn catalogue_id_length_bound() {
        assert!(catalogue_id_valid(&"a".repeat(128)));
        assert!(!catalogue_id_valid(&"a".repeat(129)));
        assert!(catalogue_id_valid("x"));
    }

    #[test]
    fn stream_identity_strips_quality_and_guards_host() {
        // Tauri saavn test.
        assert_eq!(
            stream_identity("https://h.saavncdn.com/a/b_320.mp4?x=1").as_deref(),
            Some("h.saavncdn.com/a/b")
        );
        assert_eq!(stream_identity("https://evil.com/a/b_320.mp4"), None);
        assert_eq!(stream_identity("https://h.saavncdn.com:8443/a/b.mp4"), None);
        assert_eq!(stream_identity("https://user@h.saavncdn.com/a/b.mp4"), None);
        assert_eq!(stream_identity("ftp://h.saavncdn.com/a/b.mp4"), None);
    }

    #[test]
    fn stream_identity_kotlin_cases() {
        // SaavnKeysTest.stableIdDoesNotDependOnStreamHostQualityOrToken:
        // identity is host+path — different token/quality, same identity
        // only when host+path match (the Kotlin test's two URLs differ in
        // host+path too, so its stability comes from the catalogue id in
        // saavn_media_key; identity itself is asserted here on purpose).
        let a = stream_identity("https://aac.saavncdn.com/1/song_96.mp4?token=old");
        let b = stream_identity("https://aac.saavncdn.com/1/song_320.mp4?token=new");
        assert_eq!(a, b);
        assert_eq!(saavn_media_key("saavn_provider123", "https://aac.saavncdn.com/1/song_96.mp4?token=old"), "saavn:id:provider123");
        assert_eq!(saavn_media_key("saavn_provider123", "https://new.saavncdn.com/2/new_320.mp4?token=new"), "saavn:id:provider123");
        assert_eq!(saavn_media_key("other", "https://aac.saavncdn.com/1/song_96.mp4"), "saavn:https://aac.saavncdn.com/1/song_96.mp4");
    }

    #[test]
    fn trusted_and_preview_rules() {
        // Tauri saavn test.
        assert!(is_trusted_stream("https://h.saavncdn.com/x_320.mp4"));
        assert!(!is_trusted_stream("http://h.saavncdn.com/x_320.mp4"));
        assert!(!is_trusted_stream("https://saavncdn.com.evil.com/x.mp4"));
        assert!(is_preview_url("https://h.saavncdn.com/preview/x.mp4"));
        assert!(is_preview_url("https://h.saavncdn.com/x_p.mp4"));
        // Final sweep: userinfo / non-default / invalid ports are not trusted.
        assert!(!is_trusted_stream("https://user@h.saavncdn.com/x_320.mp4"));
        assert!(!is_trusted_stream("https://h.saavncdn.com:8443/x_320.mp4"));
        assert!(!is_trusted_stream("https://h.saavncdn.com:notaport/x_320.mp4"));
        assert!(!is_trusted_stream("https://[h.saavncdn.com/x_320.mp4"));
        assert!(is_trusted_stream("https://h.saavncdn.com:443/x_320.mp4"));
    }

    #[test]
    fn des_bad_lengths_padding_and_huge_input() {
        // Every length 0..=17 of zero bytes / 'A's: Err or Ok, never panic.
        for n in 0..=17_usize {
            let _ = decrypt_saavn(&BASE64.encode(vec![0u8; n]));
            let _ = decrypt_saavn(&BASE64.encode(vec![b'A'; n]));
        }
        // Bad padding bytes after a valid-length decrypt: flip last cipher byte.
        let mut raw = BASE64.decode(encrypt_for_test("https://h.saavncdn.com/a/b_320.mp4")).expect("b64");
        let last = raw.len() - 1;
        raw[last] ^= 0xff;
        let _ = decrypt_saavn(&BASE64.encode(&raw));
        // Whitespace-padded valid input still works; huge input is capped.
        let good = encrypt_for_test("https://h.saavncdn.com/a/b_320.mp4");
        assert_eq!(decrypt_saavn(&format!("  {good}  ")).expect("trimmed"), "https://h.saavncdn.com/a/b_320.mp4");
        assert!(decrypt_saavn(&"A".repeat(20_000)).is_err(), "over-cap input rejected");
        // Hostile search durations (overflow used to panic at dur_sec * 1000).
        for dur in ["9223372036854775807", "-9223372036854775808", "9223372036854775806", "0", "-5"] {
            let j = format!(r#"{{"results":[{{"id":"a","song":"S","duration":{dur}}}]}}"#);
            let page = parse_search_response(&j, "s", &[]);
            assert_eq!(page.tracks.len(), 1, "duration {dur}");
        }
        // The live API sends the duration as a string.
        let j = r#"{"results":[{"id":"a","song":"S","duration":"268"}]}"#;
        assert_eq!(parse_search_response(j, "s", &[]).tracks[0].duration_ms_value(), Some(268_000));
        let j = r#"{"results":[{"id":"a","song":"S","duration":9223372036854775807}]}"#;
        assert_eq!(parse_search_response(j, "s", &[]).tracks[0].duration_ms_value(), None);
        // Deeply nested / mutated JSON never panics (serde depth limit -> Err).
        let deep = "[".repeat(10_000);
        let _ = parse_search_response(&deep, "s", &[]);
        assert!(parse_song_details_stream(&deep, "a").is_err());
    }

    #[test]
    fn base_and_ladder() {
        // Tauri saavn test.
        assert_eq!(saavn_base("https://h.saavncdn.com/a/b_320.mp4").as_deref(), Some("https://h.saavncdn.com/a/b"));
        assert_eq!(saavn_base("https://h.saavncdn.com/a/b_96_p.m4a").as_deref(), Some("https://h.saavncdn.com/a/b"));
        assert_eq!(saavn_base("https://h.saavncdn.com/a/b.mp4"), None);
        assert_eq!(variant_order("320"), vec!["320", "160", "96"]);
        assert_eq!(variant_order("160"), vec!["160", "320", "96"]);
        assert_eq!(variant_order("bogus"), vec!["320", "160", "96"]);
    }

    #[test]
    fn variant_candidates_decision() {
        assert_eq!(
            variant_candidates("https://h.saavncdn.com/a/b_160.mp4", "160", &[]),
            vec![
                "https://h.saavncdn.com/a/b_160.mp4",
                "https://h.saavncdn.com/a/b_320.mp4",
                "https://h.saavncdn.com/a/b_96.mp4",
            ]
        );
        assert_eq!(
            variant_candidates("https://h.saavncdn.com/a/b_160.mp4", "320", &["https://h.saavncdn.com/a/b_320.mp4".into()]),
            vec![
                "https://h.saavncdn.com/a/b_160.mp4",
                "https://h.saavncdn.com/a/b_96.mp4",
            ]
        );
        // Preview files and untrusted hosts produce no candidates.
        assert!(variant_candidates("https://h.saavncdn.com/preview/b_320.mp4", "320", &[]).is_empty());
        assert!(variant_candidates("https://evil.example/b_320.mp4", "320", &[]).is_empty());
        // No quality suffix: the URL itself is the only candidate.
        assert_eq!(
            variant_candidates("https://h.saavncdn.com/a/b.mp4", "320", &[]),
            vec!["https://h.saavncdn.com/a/b.mp4"]
        );
    }

    #[test]
    fn legacy_alias_wins_over_catalogue_key() {
        // Tauri saavn test + SaavnKeysTest.qualityVariantsReuseExistingLibraryAndDownloadKeys.
        let legacy = vec!["saavn:https://h.saavncdn.com/a/b_160.mp4".to_string()];
        let aliases = legacy_aliases(&legacy);
        let key = media_key_for("xyz123", "https://h.saavncdn.com/a/b_320.mp4", &aliases);
        assert_eq!(key, "saavn:https://h.saavncdn.com/a/b_160.mp4");
        let key2 = media_key_for("xyz123", "https://h.saavncdn.com/other_320.mp4", &aliases);
        assert_eq!(key2, "saavn:id:xyz123");
    }

    #[test]
    fn unproven_legacy_keys_do_not_merge() {
        // SaavnKeysTest.similarMetadataOrUntrustedHostsDoNotMergeUnprovenRecordings.
        let fresh_url = "https://aac.saavncdn.com/1/song_96.mp4";
        for old in [
            "saavn:https://evil.example/1/song_320.mp4",
            "saavn:https://aac.saavncdn.com/1/other_320.mp4",
            "saavn:https://aac.saavncdn.com:1234/1/song_320.mp4",
        ] {
            let aliases = legacy_aliases(&[old.to_string()]);
            assert_eq!(
                media_key_for("provider123", fresh_url, &aliases),
                "saavn:id:provider123",
                "unproven legacy key must not merge: {old}"
            );
        }
        assert_eq!(catalogue_id("saavn:id:../../escape"), None);
        assert_eq!(catalogue_id("saavn:https://aac.saavncdn.com/1/song_320.mp4"), None);
    }

    fn encrypt_for_test(plain: &str) -> String {
        let pad = 8 - (plain.len() % 8);
        let mut padded = plain.as_bytes().to_vec();
        padded.extend(std::iter::repeat_n(pad as u8, pad));
        let cipher = Des::new_from_slice(b"38346591").expect("key");
        let mut enc: Vec<u8> = Vec::new();
        for chunk in padded.chunks(8) {
            let mut block = des::cipher::Block::<Des>::clone_from_slice(chunk);
            cipher.encrypt_block(&mut block);
            enc.extend_from_slice(&block);
        }
        BASE64.encode(&enc)
    }

    #[test]
    fn des_round_trip_and_garbage() {
        // Tauri saavn test.
        let b64 = encrypt_for_test("https://h.saavncdn.com/a/b_320.mp4");
        assert_eq!(decrypt_saavn(&b64).expect("decrypt"), "https://h.saavncdn.com/a/b_320.mp4");
        assert!(decrypt_saavn("!!!not base64!!!").is_err());
        assert!(decrypt_saavn("").is_err());
        assert!(decrypt_saavn("aGVsbG8=").is_err(), "5 bytes: not a DES block multiple");
    }

    #[test]
    fn search_response_parses_and_ranks() {
        let enc = encrypt_for_test("https://h.saavncdn.com/a/kesariya_320.mp4");
        let json = format!(
            r#"{{"results":[
              {{"id":"abc123","song":"Kesariya","primary_artists":"Arijit Singh","album":"Brahmastra","duration":268,"image":"https://img/150x150.jpg","encrypted_media_url":"{enc}"}},
              {{"id":"","song":"No id, skipped"}},
              {{"song":"Missing id field, skipped"}},
              {{"id":"def456","title":"Other &amp; Song","singers":"","duration":0,"encrypted_media_url":""}}
            ]}}"#
        );
        let page = parse_search_response(&json, "kesariya", &[]);
        assert_eq!(page.tracks.len(), 2);
        let first = &page.tracks[0];
        assert_eq!(first.id, "saavn:id:abc123");
        assert_eq!(first.title, "Kesariya");
        assert_eq!(first.artists.as_deref(), Some("Arijit Singh"));
        assert_eq!(first.duration_ms_value(), Some(268_000));
        assert_eq!(first.thumbnail_url.as_deref(), Some("https://img/500x500.jpg"));
        assert_eq!(page.known_streams, vec![("abc123".to_string(), "https://h.saavncdn.com/a/kesariya_320.mp4".to_string())]);
        let other = page.tracks.iter().find(|t| t.id == "saavn:id:def456").expect("other");
        assert_eq!(other.title, "Other & Song");
        assert_eq!(other.artists.as_deref(), Some("Unknown Artist"));
        assert_eq!(other.duration_ms_value(), None);
    }

    #[test]
    fn search_response_garbage_is_empty_page() {
        assert_eq!(parse_search_response("{broken", "x", &[]).tracks.len(), 0);
        assert_eq!(parse_search_response("{}", "x", &[]).tracks.len(), 0);
        assert_eq!(parse_search_response(r#"{"results":null}"#, "x", &[]).tracks.len(), 0);
    }

    #[test]
    fn search_response_legacy_alias_applies() {
        let enc = encrypt_for_test("https://h.saavncdn.com/a/k_320.mp4");
        let json = format!(r#"{{"results":[{{"id":"abc123","song":"K","encrypted_media_url":"{enc}"}}]}}"#);
        let legacy = vec!["saavn:https://h.saavncdn.com/a/k_160.mp4".to_string()];
        let page = parse_search_response(&json, "k", &legacy);
        assert_eq!(page.tracks[0].id, "saavn:https://h.saavncdn.com/a/k_160.mp4");
    }

    #[test]
    fn song_details_stream_parses_and_verifies() {
        let enc = encrypt_for_test("https://h.saavncdn.com/a/k_320.mp4");
        let json = format!(r#"{{"abc123":{{"id":"abc123","encrypted_media_url":"{enc}"}}}}"#);
        assert_eq!(parse_song_details_stream(&json, "abc123").expect("details"), "https://h.saavncdn.com/a/k_320.mp4");
        assert!(parse_song_details_stream(&json, "other").is_err());
        let wrong = format!(r#"{{"abc123":{{"id":"zzz","encrypted_media_url":"{enc}"}}}}"#);
        assert!(parse_song_details_stream(&wrong, "abc123").is_err(), "id mismatch rejected");
        assert!(parse_song_details_stream("{broken", "abc123").is_err());
        assert!(parse_song_details_stream(r#"{"abc123":{"id":"abc123"}}"#, "abc123").is_err());
    }
}
