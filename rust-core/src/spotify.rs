//! Spotify catalogue without an account (port of Tauri `spotify.rs`, itself a
//! port of Kotlin `SpotifyApi.kt`): link parsing (track/album/playlist,
//! https + `spotify:` URIs), embed-page parsing, and the ~30 s preview URL
//! (`*.scdn.co` only). Plus the second Kotlin embed parser from
//! `playlistimport/SpotifySource.kt`, whose rows need no track URI.
//!
//! Network fetching (`fetch_embed`, reqwest/OkHttp) stays with the callers;
//! only the pure page/link parsing lives here. `embed_url` is the pure URL
//! builder both fetch paths share.

use crate::track::SPOTIFY_KEY_PREFIX;
use crate::url;
use crate::CoreError;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotifyKind {
    Track,
    Album,
    Playlist,
}

impl SpotifyKind {
    pub fn segment(&self) -> &'static str {
        match self {
            SpotifyKind::Track => "track",
            SpotifyKind::Album => "album",
            SpotifyKind::Playlist => "playlist",
        }
    }
    fn from_segment(s: &str) -> Option<SpotifyKind> {
        match s {
            "track" => Some(SpotifyKind::Track),
            "album" => Some(SpotifyKind::Album),
            "playlist" => Some(SpotifyKind::Playlist),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyLink {
    pub kind: SpotifyKind,
    pub id: String,
}

/// One Spotify track as a playable row. `id` is the media key (`spotify:<id>`,
/// the Tauri `Track.id` shape — Kotlin's K4Song uses `spotify_<id>` for its
/// Room id and `spotify:<id>` for `contentUri`; see `spotify_media_key`).
/// `artist`/`album` are empty strings when unknown (Kotlin shape).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyTrack {
    pub track_id: String,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub thumbnail_url: Option<String>,
    pub explicit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyCollection {
    pub name: String,
    pub thumbnail: Option<String>,
    pub songs: Vec<SpotifyTrack>,
}

/// A wanted playlist row (Kotlin `playlistimport.WantedTrack`): no URI needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedTrack {
    pub title: String,
    pub artist: String,
    pub duration_ms: Option<i64>,
}

/// The playlist-import view of an embed page (Kotlin `SpotifyEmbed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEmbed {
    pub name: String,
    pub thumbnail: Option<String>,
    pub tracks: Vec<WantedTrack>,
}

pub fn is_valid_id(id: &str) -> bool {
    id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Parses a Spotify link or URI anywhere in `text` (Kotlin regex semantics:
/// the URI form is anchored, the https form is found anywhere in the text).
pub fn parse_link(text: &str) -> Result<SpotifyLink, CoreError> {
    let clean = text.trim();
    if let Some(rest) = clean.strip_prefix("spotify:") {
        // ^spotify:(track|album|playlist):([A-Za-z0-9]{22})$
        let mut parts = rest.splitn(2, ':');
        let kind_s = parts.next().unwrap_or("");
        let id = parts.next().unwrap_or("");
        if parts.next().is_some() || kind_s.is_empty() || id.is_empty() {
            return Err(CoreError::not_found("not a Spotify link"));
        }
        let kind = SpotifyKind::from_segment(kind_s)
            .ok_or_else(|| CoreError::not_found("not a Spotify link"))?;
        if !is_valid_id(id) {
            return Err(CoreError::not_found("not a Spotify link"));
        }
        return Ok(SpotifyLink {
            kind,
            id: id.to_string(),
        });
    }
    // (open|play).spotify.com/(intl-xx/)?(embed/)?(track|album|playlist)/<22>
    let host_at = ["open.spotify.com/", "play.spotify.com/"]
        .iter()
        .filter_map(|h| clean.find(h).map(|i| i + h.len()))
        .min()
        .ok_or_else(|| CoreError::not_found("not a Spotify link"))?;
    let after = &clean[host_at..];
    let path = after.split(['?', '#']).next().unwrap_or(after);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut i = 0;
    if segments.get(i).map(|s| s.starts_with("intl-")).unwrap_or(false) {
        i += 1;
    }
    if segments.get(i) == Some(&"embed") {
        i += 1;
    }
    let kind = SpotifyKind::from_segment(segments.get(i).copied().unwrap_or(""))
        .ok_or_else(|| CoreError::not_found("not a Spotify link"))?;
    let id_seg = segments
        .get(i + 1)
        .copied()
        .ok_or_else(|| CoreError::not_found("not a Spotify link"))?;
    // Kotlin captures the first 22 alphanumerics; a longer run still parses.
    let run: String = id_seg.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    if run.len() < 22 {
        return Err(CoreError::not_found("not a Spotify link"));
    }
    let id: String = run.chars().take(22).collect();
    if !is_valid_id(&id) {
        return Err(CoreError::not_found("not a Spotify link"));
    }
    Ok(SpotifyLink { kind, id })
}

/// The playlist id in a Spotify playlist link/URI, or `None`
/// (Kotlin `SpotifySource.playlistIdOf`: `open.spotify.com` only, no `play.`).
pub fn playlist_id_of(text: &str) -> Option<String> {
    let clean = text.trim();
    if let Some(rest) = clean.strip_prefix("spotify:playlist:") {
        return is_valid_id(rest).then(|| rest.to_string());
    }
    let host_at = clean.find("open.spotify.com/")? + "open.spotify.com/".len();
    let after = &clean[host_at..];
    let path = after.split(['?', '#']).next().unwrap_or(after);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut i = 0;
    if segments.get(i).map(|s| s.starts_with("intl-")).unwrap_or(false) {
        i += 1;
    }
    if segments.get(i) == Some(&"embed") {
        i += 1;
    }
    if segments.get(i) != Some(&"playlist") {
        return None;
    }
    let id_seg = segments.get(i + 1)?;
    let run: String = id_seg.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    if run.len() < 22 {
        return None;
    }
    let id: String = run.chars().take(22).collect();
    is_valid_id(&id).then_some(id)
}

/// The embed-page URL a caller fetches for this link (pure builder; the
/// fetch itself — UA, timeouts, cancellation — stays in Tauri/OkHttp).
pub fn embed_url(link: &SpotifyLink) -> Result<String, CoreError> {
    if !is_valid_id(&link.id) {
        return Err(CoreError::invalid("invalid Spotify id"));
    }
    Ok(format!(
        "https://open.spotify.com/embed/{}/{}",
        link.kind.segment(),
        link.id
    ))
}

/// Kotlin `K4Song.spotifyMediaKey()`: a preserved playback key wins, then a
/// `spotify:` content URI, then `spotify:` + the id minus its `spotify_`
/// prefix. `None` inputs are treated as absent.
pub fn spotify_media_key(playback_key: Option<&str>, content_uri: Option<&str>, id: &str) -> String {
    if let Some(k) = playback_key {
        return k.to_string();
    }
    if let Some(u) = content_uri {
        if u.starts_with(SPOTIFY_KEY_PREFIX) {
            return u.to_string();
        }
    }
    format!("{SPOTIFY_KEY_PREFIX}{}", id.strip_prefix("spotify_").unwrap_or(id))
}

pub fn is_spotify_key(key: &str) -> bool {
    key.starts_with(SPOTIFY_KEY_PREFIX)
}

fn next_data_json(html: &str) -> Option<&str> {
    let marker = "<script id=\"__NEXT_DATA__\"";
    let start = html.find(marker)? + marker.len();
    let tag_end = html[start..].find('>')? + start + 1;
    let end = html[tag_end..].find("</script>")? + tag_end;
    Some(&html[tag_end..end])
}

fn entity(html: &str) -> Result<Value, CoreError> {
    let json_text =
        next_data_json(html).ok_or_else(|| CoreError::not_found("no __NEXT_DATA__ embed"))?;
    let root: Value = serde_json::from_str(json_text)
        .map_err(|e| CoreError::parse(format!("embed JSON: {e}")))?;
    root.get("props")
        .and_then(|v| v.get("pageProps"))
        .and_then(|v| v.get("state"))
        .and_then(|v| v.get("data"))
        .and_then(|v| v.get("entity"))
        .and_then(|v| v.as_object())
        .cloned()
        .map(Value::Object)
        .ok_or_else(|| CoreError::not_found("embed has no entity"))
}

fn str_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)?
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn cover_url(entity: &Value) -> Option<String> {
    entity
        .get("coverArt")
        .and_then(|c| c.get("sources"))
        .and_then(|s| s.as_array())
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|s| s.get("width").and_then(|w| w.as_i64()).unwrap_or(0))
        })
        .and_then(|s| str_field(s, "url"))
}

fn track_cover(entry: &Value) -> Option<String> {
    cover_url(entry)
        .or_else(|| str_field(entry, "imageUrl"))
        .or_else(|| str_field(entry, "image"))
        .or_else(|| entry.get("album").and_then(cover_url))
        .or_else(|| entry.get("albumOfTrack").and_then(cover_url))
}

/// Reads a track/album/playlist embed page; `NotFound` for error pages or
/// pages with no usable tracks (Kotlin `SpotifyApi.parseEmbed`).
pub fn parse_embed(html: &str) -> Result<SpotifyCollection, CoreError> {
    let entity = entity(html)?;
    let name = str_field(&entity, "name")
        .or_else(|| str_field(&entity, "title"))
        .unwrap_or_else(|| "Spotify".to_string());
    let cover = cover_url(&entity);
    let is_album = entity.get("type").and_then(Value::as_str) == Some("album")
        || entity.get("uri").and_then(Value::as_str).is_some_and(|uri| uri.starts_with("spotify:album:"));

    let (entries, is_collection): (Vec<Value>, bool) =
        match entity.get("trackList").and_then(|t| t.as_array()) {
            Some(arr) => (
                arr.iter().filter(|e| e.is_object()).cloned().collect(),
                true,
            ),
            None => (vec![entity.clone()], false),
        };
    let mut songs = Vec::new();
    for entry in &entries {
        let uri = match str_field(entry, "uri") {
            Some(u) => u,
            None => continue,
        };
        let track_id = match uri.strip_prefix("spotify:track:") {
            Some(id) if is_valid_id(id) => id.to_string(),
            _ => continue,
        };
        let title = match str_field(entry, "title").or_else(|| str_field(entry, "name")) {
            Some(t) if !t.is_empty() => t,
            _ => continue,
        };
        let mut artist = str_field(entry, "subtitle").unwrap_or_default();
        if artist.is_empty() {
            if let Some(artists) = entry.get("artists").and_then(|a| a.as_array()) {
                let names: Vec<String> = artists.iter().filter_map(|a| str_field(a, "name")).collect();
                artist = names.join(", ");
            }
        }
        let album = entry
            .get("album")
            .and_then(|a| str_field(a, "name"))
            .filter(|s| !s.is_empty())
            .or(if is_collection && is_album {
                if name.is_empty() {
                    None
                } else {
                    Some(name.clone())
                }
            } else {
                None
            })
            .unwrap_or_default();
        let duration_ms = entry.get("duration").and_then(|d| d.as_i64()).unwrap_or(0);
        let explicit = entry
            .get("isExplicit")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        songs.push(SpotifyTrack {
            id: format!("{SPOTIFY_KEY_PREFIX}{track_id}"),
            track_id,
            title,
            artist: artist.replace('\u{00a0}', " "),
            album,
            duration_ms: duration_ms.max(0),
            thumbnail_url: track_cover(entry).or_else(|| is_album.then(|| cover.clone()).flatten()),
            explicit,
        });
    }
    if songs.is_empty() {
        return Err(CoreError::not_found("embed has no tracks"));
    }
    Ok(SpotifyCollection {
        name,
        thumbnail: cover,
        songs,
    })
}

/// Kotlin `SpotifySource.parseEmbed`: the playlist-import view. Rows need
/// only a non-blank title (no URI), `trackList` is required, and the name
/// falls back to "Spotify playlist".
pub fn parse_playlist_embed(html: &str) -> Result<PlaylistEmbed, CoreError> {
    let entity = entity(html)?;
    let list = entity
        .get("trackList")
        .and_then(|t| t.as_array())
        .ok_or_else(|| CoreError::not_found("embed has no trackList"))?;
    let tracks: Vec<WantedTrack> = list
        .iter()
        .filter_map(|element| {
            let track = element.as_object()?;
            let title = track
                .get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .unwrap_or("");
            if title.is_empty() {
                return None;
            }
            let artist = track
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\u{00a0}', " ")
                .trim()
                .to_string();
            Some(WantedTrack {
                title: title.to_string(),
                artist,
                duration_ms: track.get("duration").and_then(|d| d.as_i64()),
            })
        })
        .collect();
    let name = str_field(&entity, "name")
        .or_else(|| str_field(&entity, "title"))
        .unwrap_or_else(|| "Spotify playlist".to_string());
    Ok(PlaylistEmbed {
        name,
        thumbnail: cover_url(&entity),
        tracks,
    })
}

/// The `music:song_count` declared on the public playlist page
/// (Kotlin `SpotifySource.songCountOf`); the page fetch itself is caller's.
pub fn song_count_of(html: &str) -> Option<i64> {
    let marker = "music:song_count\"";
    let at = html.find(marker)? + marker.len();
    let rest = &html[at..];
    let content_at = rest.find("content=\"")? + "content=\"".len();
    let num: String = rest[content_at..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num.parse::<i64>().ok()
}

/// True only for HTTPS audio hosted by Spotify's preview CDN, with no
/// userinfo and only the default port. This is the Kotlin rule
/// (`SpotifyApi.isSpotifyPreviewUrl`); the Tauri port omitted the port
/// check, so `https://p.scdn.co:8443/x.mp3` was accepted there and is
/// rejected here (see DESIGN.md).
pub fn is_scdn_url(url: &str) -> bool {
    match url::parse_url(url) {
        Some(p) => {
            p.scheme == "https"
                && p.host.ends_with(".scdn.co")
                && !p.has_userinfo
                && matches!(p.port, None | Some(443))
        }
        None => false,
    }
}

/// The embed entity's preview URL, only from Spotify's own audio CDN.
pub fn parse_preview_url(html: &str) -> Result<String, CoreError> {
    let entity = entity(html)?;
    let url = entity
        .get("audioPreview")
        .and_then(|a| str_field(a, "url"))
        .ok_or_else(|| CoreError::not_found("no audio preview"))?;
    if is_scdn_url(&url) {
        Ok(url)
    } else {
        Err(CoreError::not_found("preview URL is not on Spotify's CDN"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK_ID: &str = "0VjIjW4GlUZAMYd2vXMi3b";
    const ALBUM_ID: &str = "abcdefghijklmnopqrstuv";

    fn embed(entity_json: &str) -> String {
        let template = r#"{"props":{"pageProps":{"state":{"data":{"entity":ENTITY}}}}}"#;
        let json = template.replace("ENTITY", entity_json);
        format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{json}</script></html>")
    }

    #[test]
    fn links_parse() {
        // Tauri spotify test + SpotifyApiTest.parsesSpotifyUrlsAndUrisAndRejectsUnrelatedLinks.
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/track/{TRACK_ID}?si=xyz")).expect("link"),
            SpotifyLink {
                kind: SpotifyKind::Track,
                id: TRACK_ID.into()
            }
        );
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/intl-de/album/{ALBUM_ID}")).expect("link"),
            SpotifyLink {
                kind: SpotifyKind::Album,
                id: ALBUM_ID.into()
            }
        );
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/embed/playlist/{ALBUM_ID}")).expect("link"),
            SpotifyLink {
                kind: SpotifyKind::Playlist,
                id: ALBUM_ID.into()
            }
        );
        assert_eq!(
            parse_link(&format!("spotify:track:{TRACK_ID}")).expect("uri").kind,
            SpotifyKind::Track
        );
        assert_eq!(
            parse_link(&format!("https://play.spotify.com/track/{TRACK_ID}")).expect("link"),
            SpotifyLink {
                kind: SpotifyKind::Track,
                id: TRACK_ID.into()
            }
        );
        assert!(parse_link(&format!("https://www.youtube.com/watch?v={TRACK_ID}")).is_err());
        assert!(parse_link("https://example.com/track/0VjIjW4GlUZAMYd2vXMi3b").is_err());
        assert!(parse_link("https://open.spotify.com/search/Kesariya").is_err());
        assert!(parse_link("https://open.spotify.com/track/short").is_err());
        assert!(parse_link(&format!("spotify:episode:{TRACK_ID}")).is_err());
        assert!(parse_link("").is_err());
    }

    #[test]
    fn link_edges() {
        // Kotlin regex captures the first 22 of a longer run.
        let long = format!("https://open.spotify.com/track/{TRACK_ID}ZZZ");
        assert_eq!(parse_link(&long).expect("long run").id, TRACK_ID);
        // URI form is anchored: trailing junk or query kills it.
        assert!(parse_link(&format!("spotify:track:{TRACK_ID}?si=x")).is_err());
        assert!(parse_link(&format!("spotify:track:{TRACK_ID}:extra")).is_err());
        assert!(parse_link("spotify:track:").is_err());
        assert!(parse_link("spotify:track").is_err());
        assert!(parse_link(&format!("  spotify:album:{ALBUM_ID}  ")).is_ok());
        // intl + embed combined, fragment tolerated.
        assert!(parse_link(&format!("https://open.spotify.com/intl-en/embed/track/{TRACK_ID}#x")).is_ok());
        assert!(!is_valid_id("0VjIjW4GlUZAMYd2vXMi3"));
        assert!(!is_valid_id("0VjIjW4GlUZAMYd2vXMi3bX"));
        assert!(!is_valid_id("0VjIjW4GlUZAMYd2vXMi3!"));
    }

    #[test]
    fn playlist_id_of_cases() {
        // PlaylistImportTest.spotifyLinks.
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        assert_eq!(playlist_id_of(&format!("https://open.spotify.com/playlist/{id}?si=abc")).as_deref(), Some(id));
        assert_eq!(playlist_id_of(&format!("https://open.spotify.com/intl-de/playlist/{id}")).as_deref(), Some(id));
        assert_eq!(playlist_id_of(&format!("https://open.spotify.com/embed/playlist/{id}")).as_deref(), Some(id));
        assert_eq!(playlist_id_of(&format!("spotify:playlist:{id}")).as_deref(), Some(id));
        assert_eq!(playlist_id_of(&format!("https://open.spotify.com/track/{id}")), None);
        assert_eq!(playlist_id_of("https://open.spotify.com/playlist/short"), None);
        assert_eq!(playlist_id_of("https://music.youtube.com/playlist?list=PLabcdefghijklmnop"), None);
        // SpotifySource.ID_URL is open.spotify.com only (no play. host).
        assert_eq!(playlist_id_of(&format!("https://play.spotify.com/playlist/{id}")), None);
    }

    #[test]
    fn embed_url_builds_and_validates() {
        let link = SpotifyLink {
            kind: SpotifyKind::Track,
            id: TRACK_ID.into(),
        };
        assert_eq!(
            embed_url(&link).expect("url"),
            format!("https://open.spotify.com/embed/track/{TRACK_ID}")
        );
        let bad = SpotifyLink {
            kind: SpotifyKind::Album,
            id: "short".into(),
        };
        assert!(embed_url(&bad).is_err());
    }

    #[test]
    fn playlist_embed_parses_tracks() {
        // Tauri spotify test.
        let html = embed(&format!(
            "{{\"type\":\"playlist\",\"name\":\"Test Mix\",\"coverArt\":{{\"sources\":[{{\"url\":\"https://i.scdn.co/small\",\"width\":300,\"height\":300}},{{\"url\":\"https://i.scdn.co/big\",\"width\":640,\"height\":640}}]}},\"trackList\":[{{\"uri\":\"spotify:track:{TRACK_ID}\",\"title\":\"Blinding Lights\",\"subtitle\":\"The Weeknd\",\"duration\":200040,\"isExplicit\":false}},{{\"title\":\"No uri, skipped\",\"subtitle\":\"Nobody\",\"duration\":1000}}]}}"
        ));
        let collection = parse_embed(&html).expect("collection");
        assert_eq!(collection.name, "Test Mix");
        assert_eq!(collection.thumbnail.as_deref(), Some("https://i.scdn.co/big"));
        assert_eq!(collection.songs.len(), 1);
        let song = &collection.songs[0];
        assert_eq!(song.id, format!("spotify:{TRACK_ID}"));
        assert_eq!(song.track_id, TRACK_ID);
        assert_eq!(song.title, "Blinding Lights");
        assert_eq!(song.artist, "The Weeknd");
        assert!(song.album.is_empty());
        assert_eq!(song.thumbnail_url, None);
        assert_eq!(song.duration_ms, 200_040);
        assert!(is_spotify_key(&song.id));
        assert!(!song.explicit);
    }

    #[test]
    fn playlist_embed_kotlin_rows() {
        // SpotifyApiTest.playlistEmbedKeepsTrackMetadataAndLargestCoverAndSkipsInvalidRows.
        let html = embed(&format!(
            "{{\"type\":\"playlist\",\"name\":\"Test Mix\",\"coverArt\":{{\"sources\":[{{\"url\":\"https://i.scdn.co/small\",\"width\":300}},{{\"url\":\"https://i.scdn.co/large\",\"width\":640}}]}},\"trackList\":[{{\"uri\":\"spotify:track:{TRACK_ID}\",\"title\":\"Blinding Lights\",\"subtitle\":\"The Weeknd\",\"duration\":200040}},{{\"uri\":\"spotify:episode:{ALBUM_ID}\",\"title\":\"Podcast\",\"subtitle\":\"Not a song\",\"duration\":1}},{{\"uri\":\"spotify:track:{ALBUM_ID}\",\"title\":\"   \",\"subtitle\":\"Blank title\"}},{{\"title\":\"Missing URI\",\"subtitle\":\"Nobody\"}}]}}"
        ));
        let collection = parse_embed(&html).expect("collection");
        assert_eq!(collection.songs.len(), 1);
        // Kotlin K4Song.id is spotify_<id>; the media key both agree on:
        assert_eq!(
            spotify_media_key(None, Some(&format!("spotify:{TRACK_ID}")), &format!("spotify_{TRACK_ID}")),
            format!("spotify:{TRACK_ID}")
        );
    }

    #[test]
    fn collection_art_uses_each_tracks_cover_or_the_parent_album() {
        let tracks = format!(r#"[{{"uri":"spotify:track:{TRACK_ID}","title":"One","imageUrl":"https://i.scdn.co/song"}},{{"uri":"spotify:track:{ALBUM_ID}","title":"Two"}}]"#);
        let playlist = format!(r#"{{"type":"playlist","name":"Mix","coverArt":{{"sources":[{{"url":"https://i.scdn.co/mix"}}]}},"trackList":{tracks}}}"#);
        let parsed = parse_embed(&embed(&playlist)).unwrap();
        assert_eq!(parsed.songs[0].thumbnail_url.as_deref(), Some("https://i.scdn.co/song"));
        assert!(parsed.songs[1].thumbnail_url.is_none());
        let album = playlist.replace("playlist", "album");
        let parsed = parse_embed(&embed(&album)).unwrap();
        assert_eq!(parsed.songs[1].thumbnail_url.as_deref(), Some("https://i.scdn.co/mix"));
    }

    #[test]
    fn track_embed_parses_single_song() {
        // Tauri spotify test + SpotifyApiTest.trackEmbedUsesAlbumAndArtistArray.
        let html = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"Blinding Lights\",\"title\":\"Blinding Lights\",\"uri\":\"spotify:track:{TRACK_ID}\",\"artists\":[{{\"name\":\"The Weeknd\",\"uri\":\"spotify:artist:1Xyo4u8uXC1ZmMpatF05PJ\"}}],\"duration\":200040,\"isExplicit\":false,\"album\":{{\"name\":\"After Hours\"}},\"coverArt\":{{\"sources\":[{{\"url\":\"https://i.scdn.co/cover\",\"width\":640,\"height\":640}}]}}}}"
        ));
        let collection = parse_embed(&html).expect("collection");
        let song = &collection.songs[0];
        assert_eq!(song.title, "Blinding Lights");
        assert_eq!(song.artist, "The Weeknd");
        assert_eq!(song.album, "After Hours");
        assert_eq!(song.thumbnail_url.as_deref(), Some("https://i.scdn.co/cover"));
    }

    #[test]
    fn preview_url_only_scdn() {
        // Tauri spotify test + SpotifyApiTest.previewUrlAcceptsOnlyHttpsSpotifyCdnHosts.
        let good = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"Blinding Lights\",\"uri\":\"spotify:track:{TRACK_ID}\",\"audioPreview\":{{\"format\":\"MP3_96\",\"url\":\"https://p.scdn.co/mp3-preview/abc123\"}}}}"
        ));
        assert_eq!(parse_preview_url(&good).expect("good"), "https://p.scdn.co/mp3-preview/abc123");
        for url in [
            "https://evil.example.com/preview.mp3",
            "http://p.scdn.co/preview.mp3",
            "https://scdn.co.evil.example/preview.mp3",
            "https://user@p.scdn.co/preview.mp3",
            "https://p.scdn.co:8443/preview.mp3",
        ] {
            let html = embed(&format!(
                "{{\"type\":\"track\",\"audioPreview\":{{\"url\":\"{url}\"}}}}"
            ));
            assert!(parse_preview_url(&html).is_err(), "rejected: {url}");
        }
        assert!(is_scdn_url("https://p.scdn.co:443/preview.mp3"), "explicit default port ok");
        // Final sweep (url::parse_url root fix): malformed authorities that
        // used to slip past the host/port checks.
        for url in [
            "https://[p.scdn.co/preview.mp3",
            "https://p.scdn.co:notaport/preview.mp3",
            "https://p.scdn.co:99999/preview.mp3",
            "https://.scdn.co/preview.mp3",
            "https://p..scdn.co/preview.mp3",
            "https://%70.scdn.co/preview.mp3",
            "https://p.scdn.co:443:443/preview.mp3",
        ] {
            assert!(!is_scdn_url(url), "rejected: {url}");
        }
        assert!(!is_scdn_url("https://user@p.scdn.co/x.mp3"));
        assert!(!is_scdn_url("http://p.scdn.co/x.mp3"));
        let none = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"No Preview\",\"uri\":\"spotify:track:{TRACK_ID}\"}}"
        ));
        assert!(parse_preview_url(&none).is_err());
    }

    #[test]
    fn error_pages_parse_to_none() {
        // Tauri spotify test + SpotifyApiTest.malformedAndEmptyEmbedPagesReturnNull.
        assert!(parse_embed("<html>no next data</html>").is_err());
        assert!(parse_embed(&embed("{\"type\":\"playlist\",\"name\":\"Empty\",\"trackList\":[]}")).is_err());
        assert!(parse_embed("<script id=\"__NEXT_DATA__\">{broken</script>").is_err());
        assert!(parse_embed("").is_err());
    }

    #[test]
    fn playlist_import_embed_parser() {
        // PlaylistImportTest.spotifyEmbedUsesTitleFallbackAndSkipsRowsWithoutTitles
        // + spotifyErrorPageAndGarbageAreRejected.
        let html = "<script id=\"__NEXT_DATA__\" type=\"application/json\">{\"props\":{\"pageProps\":{\"state\":{\"data\":{\"entity\":{\"title\":\"Fallback Mix\",\"trackList\":[{\"title\":\"  First  \",\"subtitle\":\"Artist\",\"duration\":120000},{\"title\":\"   \",\"subtitle\":\"Blank\"},null,{\"subtitle\":\"Missing title\"},{\"title\":\"Second\"}]}}}}}}</script>";
        let parsed = parse_playlist_embed(html).expect("embed");
        assert_eq!(parsed.name, "Fallback Mix");
        assert_eq!(parsed.thumbnail, None);
        assert_eq!(
            parsed.tracks,
            vec![
                WantedTrack {
                    title: "First".into(),
                    artist: "Artist".into(),
                    duration_ms: Some(120_000),
                },
                WantedTrack {
                    title: "Second".into(),
                    artist: String::new(),
                    duration_ms: None,
                },
            ]
        );
        let error_page = "<script id=\"__NEXT_DATA__\" type=\"application/json\">{\"props\":{\"pageProps\":{\"status\":500,\"title\":\"Page not available\"}}}</script>";
        assert!(parse_playlist_embed(error_page).is_err());
        assert!(parse_playlist_embed("<html>nothing</html>").is_err());
        assert!(parse_playlist_embed("<script id=\"__NEXT_DATA__\">{broken</script>").is_err());
    }

    #[test]
    fn spotify_media_key_precedence() {
        // SpotifyApiTest.spotifyMediaKeyPrefersPreservedPlaybackIdentity.
        assert_eq!(
            spotify_media_key(Some("spotify:legacy-key"), Some("spotify:real"), "spotify_real"),
            "spotify:legacy-key"
        );
        assert_eq!(spotify_media_key(None, Some("spotify:real"), "spotify_real"), "spotify:real");
        assert_eq!(spotify_media_key(None, Some("yt:real"), "spotify_real"), "spotify:real");
        assert_eq!(spotify_media_key(None, None, "spotify_real"), "spotify:real");
        assert!(!is_spotify_key("yt:real"));
    }

    #[test]
    fn hostile_inputs_never_panic() {
        // Mutation sweep: every char-boundary truncation of a valid link and
        // embed page through every public parser.
        let link = format!("https://open.spotify.com/intl-de/embed/track/{TRACK_ID}?si=x#y");
        let page = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"S🎵ng\",\"uri\":\"spotify:track:{TRACK_ID}\",\"duration\":9223372036854775807,\"audioPreview\":{{\"url\":\"https://p.scdn.co/x.mp3\"}}}}"
        ));
        for n in 0..=link.len() {
            if link.is_char_boundary(n) {
                let _ = parse_link(&link[..n]);
                let _ = playlist_id_of(&link[..n]);
            }
        }
        for n in 0..=page.len() {
            if page.is_char_boundary(n) {
                let _ = parse_embed(&page[..n]);
                let _ = parse_preview_url(&page[..n]);
                let _ = song_count_of(&page[..n]);
            }
        }
        for junk in [
            "",
            "🎵".repeat(10_000).as_str(),
            "spotify:track:",
            "spotify::track:",
            "https://open.spotify.com/track/🎵🎵🎵",
            "https://open.spotify.com//track//",
            "https://open.spotify.com/track/%30VjIjW4GlUZAMYd2vXMi3b",
        ] {
            let _ = parse_link(junk);
            let _ = playlist_id_of(junk);
            let _ = is_scdn_url(junk);
            let _ = parse_embed(junk);
        }
        // Huge filler before a valid link: found anywhere, linear scan.
        let big = format!("{} https://open.spotify.com/track/{TRACK_ID}", "a".repeat(200_000));
        assert_eq!(parse_link(&big).expect("big").id, TRACK_ID);
        // Deep JSON inside the embed script hits serde's depth limit -> Err.
        let deep = format!("<script id=\"__NEXT_DATA__\">{}</script>", "[".repeat(10_000));
        assert!(parse_embed(&deep).is_err());
    }

    #[test]
    fn song_count_parsing() {
        // SpotifySource.songCountOf shape from PlaylistImportTest fixtures.
        assert_eq!(song_count_of("<meta name=\"music:song_count\" content=\"250\"/>"), Some(250));
        assert_eq!(song_count_of("<meta property=\"og:x\" content=\"250\"/>"), None);
        assert_eq!(song_count_of(""), None);
    }
}
