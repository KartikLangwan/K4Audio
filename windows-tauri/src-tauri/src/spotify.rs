//! Spotify catalogue without an account (port of `app/.../k4/SpotifyApi.kt`):
//! link parsing (track/album/playlist, https + `spotify:` URIs), embed-page parsing,
//! and the ~30 s preview URL (`*.scdn.co` only). No regex crate — hand parsers, same rules.

use crate::models::Track;
use crate::util;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotifyKind {
    Track,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyLink {
    pub kind: SpotifyKind,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpotifyCollection {
    pub name: String,
    pub thumbnail: Option<String>,
    pub songs: Vec<Track>,
}

impl Serialize for SpotifyCollection {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut st = serializer.serialize_struct("SpotifyCollection", 3)?;
        st.serialize_field("name", &self.name)?;
        st.serialize_field("thumbnailUrl", &self.thumbnail)?;
        st.serialize_field("tracks", &self.songs)?;
        st.end()
    }
}

pub fn is_valid_id(id: &str) -> bool {
    k4_core::spotify::is_valid_id(id)
}

fn to_core_kind(kind: SpotifyKind) -> k4_core::spotify::SpotifyKind {
    match kind {
        SpotifyKind::Track => k4_core::spotify::SpotifyKind::Track,
        SpotifyKind::Album => k4_core::spotify::SpotifyKind::Album,
        SpotifyKind::Playlist => k4_core::spotify::SpotifyKind::Playlist,
    }
}

fn from_core_kind(kind: k4_core::spotify::SpotifyKind) -> SpotifyKind {
    match kind {
        k4_core::spotify::SpotifyKind::Track => SpotifyKind::Track,
        k4_core::spotify::SpotifyKind::Album => SpotifyKind::Album,
        k4_core::spotify::SpotifyKind::Playlist => SpotifyKind::Playlist,
    }
}

/// Parses a Spotify link or URI anywhere in `text` (Kotlin regex semantics, anchored for URIs), via k4-core.
pub fn parse_link(text: &str) -> Option<SpotifyLink> {
    let link = k4_core::spotify::parse_link(text).ok()?;
    Some(SpotifyLink {
        kind: from_core_kind(link.kind),
        id: link.id,
    })
}

// Embed-page parsing (incl. __NEXT_DATA__ extraction) delegates to k4-core::spotify.

/// Reads a track/album/playlist embed page; None for error pages or pages with no tracks.
/// Parsing delegates to k4-core; rows are converted to Tauri `Track`s (empty artist/album
/// strings become None, as before).
pub fn parse_embed(html: &str) -> Option<SpotifyCollection> {
    let coll = k4_core::spotify::parse_embed(html).ok()?;
    let songs = coll
        .songs
        .into_iter()
        .map(|s| {
            let mut track = Track::new(s.id, s.title);
            track.artists = if s.artist.trim().is_empty() { None } else { Some(s.artist) };
            track.album = if s.album.is_empty() { None } else { Some(s.album) };
            track.thumbnail_url = s.thumbnail_url;
            track.explicit = s.explicit;
            if s.duration_ms > 0 {
                track = track.with_duration_ms(s.duration_ms);
            }
            track
        })
        .collect();
    Some(SpotifyCollection {
        name: coll.name,
        thumbnail: coll.thumbnail,
        songs,
    })
}

// `is_scdn_url` lives in k4_core::spotify (stricter: default port only).

/// The embed entity's preview URL, only from Spotify's own audio CDN, via k4-core.
pub fn parse_preview_url(html: &str) -> Option<String> {
    k4_core::spotify::parse_preview_url(html).ok()
}

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

async fn fetch_embed(http: &reqwest::Client, kind: SpotifyKind, id: &str) -> Option<String> {
    let link = k4_core::spotify::SpotifyLink {
        kind: to_core_kind(kind),
        id: id.to_string(),
    };
    let url = k4_core::spotify::embed_url(&link).ok()?;
    let resp = http
        .get(&url)
        .header(reqwest::header::USER_AGENT, UA)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = util::body_bytes_capped(resp, util::MAX_HTTP_BODY).await?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The collection at `link` (track = one song), or None when the link/page is unusable.
pub async fn fetch_collection(http: &reqwest::Client, link: &str) -> Option<SpotifyCollection> {
    let parsed = parse_link(link)?;
    let html = fetch_embed(http, parsed.kind, &parsed.id).await?;
    parse_embed(&html)
}

/// The collection for an already-parsed link (the UI sends `{kind, id}`).
pub async fn fetch_collection_link(http: &reqwest::Client, link: &SpotifyLink) -> Option<SpotifyCollection> {
    if !is_valid_id(&link.id) {
        return None;
    }
    let html = fetch_embed(http, link.kind, &link.id).await?;
    parse_embed(&html)
}

/// Spotify's own ~30 s preview for a bare track id (no `spotify:` prefix). Last resort only.
pub async fn preview_url(http: &reqwest::Client, track_id: &str) -> Option<String> {
    if !is_valid_id(track_id) {
        return None;
    }
    let html = fetch_embed(http, SpotifyKind::Track, track_id).await?;
    parse_preview_url(&html)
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
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/track/{TRACK_ID}?si=xyz")),
            Some(SpotifyLink {
                kind: SpotifyKind::Track,
                id: TRACK_ID.into()
            })
        );
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/intl-de/album/{ALBUM_ID}")),
            Some(SpotifyLink {
                kind: SpotifyKind::Album,
                id: ALBUM_ID.into()
            })
        );
        assert_eq!(
            parse_link(&format!("https://open.spotify.com/embed/playlist/{ALBUM_ID}")),
            Some(SpotifyLink {
                kind: SpotifyKind::Playlist,
                id: ALBUM_ID.into()
            })
        );
        assert_eq!(parse_link(&format!("spotify:track:{TRACK_ID}")).unwrap().kind, SpotifyKind::Track);
        assert_eq!(
            parse_link(&format!("https://play.spotify.com/track/{TRACK_ID}")),
            Some(SpotifyLink {
                kind: SpotifyKind::Track,
                id: TRACK_ID.into()
            })
        );
        assert_eq!(parse_link(&format!("https://www.youtube.com/watch?v={TRACK_ID}")), None);
        assert_eq!(parse_link("https://open.spotify.com/search/Kesariya"), None);
        assert_eq!(parse_link("https://open.spotify.com/track/short"), None);
        assert_eq!(parse_link(&format!("spotify:episode:{TRACK_ID}")), None);
        assert_eq!(parse_link(""), None);
    }

    #[test]
    fn playlist_embed_parses_tracks() {
        let html = embed(&format!(
            "{{\"type\":\"playlist\",\"name\":\"Test Mix\",\"id\":\"x\",\"uri\":\"spotify:playlist:{ALBUM_ID}\",\
             \"coverArt\":{{\"sources\":[{{\"url\":\"https://i.scdn.co/small\",\"width\":300,\"height\":300}},{{\"url\":\"https://i.scdn.co/big\",\"width\":640,\"height\":640}}]}},\
             \"trackList\":[{{\"uri\":\"spotify:track:{TRACK_ID}\",\"title\":\"Blinding Lights\",\"subtitle\":\"The Weeknd\",\"duration\":200040,\"isExplicit\":false}},{{\"title\":\"No uri, skipped\",\"subtitle\":\"Nobody\",\"duration\":1000}}]}}"
        ));
        let collection = match parse_embed(&html) {
            Some(c) => c,
            None => panic!("no collection"),
        };
        assert_eq!(collection.name, "Test Mix");
        assert_eq!(collection.thumbnail.as_deref(), Some("https://i.scdn.co/big"));
        assert_eq!(collection.songs.len(), 1);
        let song = &collection.songs[0];
        assert_eq!(song.id, format!("spotify:{TRACK_ID}"));
        assert_eq!(song.title, "Blinding Lights");
        assert_eq!(song.artists.as_deref(), Some("The Weeknd"));
        assert_eq!(song.album, None);
        assert_eq!(song.thumbnail_url, None);
        assert_eq!(song.duration_ms_value(), Some(200_040));
        assert!(song.is_spotify());
        assert!(!song.explicit);
    }

    #[test]
    fn track_embed_parses_single_song() {
        let html = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"Blinding Lights\",\"title\":\"Blinding Lights\",\"id\":\"{TRACK_ID}\",\
             \"uri\":\"spotify:track:{TRACK_ID}\",\"artists\":[{{\"name\":\"The Weeknd\",\"uri\":\"spotify:artist:1Xyo4u8uXC1ZmMpatF05PJ\"}}],\
             \"duration\":200040,\"isExplicit\":false,\"album\":{{\"name\":\"After Hours\"}},\
             \"coverArt\":{{\"sources\":[{{\"url\":\"https://i.scdn.co/cover\",\"width\":640,\"height\":640}}]}}}}"
        ));
        let collection = match parse_embed(&html) {
            Some(c) => c,
            None => panic!("no collection"),
        };
        let song = &collection.songs[0];
        assert_eq!(song.title, "Blinding Lights");
        assert_eq!(song.artists.as_deref(), Some("The Weeknd"));
        assert_eq!(song.album.as_deref(), Some("After Hours"));
        assert_eq!(song.thumbnail_url.as_deref(), Some("https://i.scdn.co/cover"));
    }

    #[test]
    fn preview_url_only_scdn() {
        let good = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"Blinding Lights\",\"uri\":\"spotify:track:{TRACK_ID}\",\"audioPreview\":{{\"format\":\"MP3_96\",\"url\":\"https://p.scdn.co/mp3-preview/abc123\"}}}}"
        ));
        assert_eq!(parse_preview_url(&good).as_deref(), Some("https://p.scdn.co/mp3-preview/abc123"));
        let evil = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"Blinding Lights\",\"uri\":\"spotify:track:{TRACK_ID}\",\"audioPreview\":{{\"format\":\"MP3_96\",\"url\":\"https://evil.example.com/preview.mp3\"}}}}"
        ));
        assert_eq!(parse_preview_url(&evil), None);
        assert!(!k4_core::spotify::is_scdn_url("https://user@p.scdn.co/x.mp3"));
        assert!(!k4_core::spotify::is_scdn_url("http://p.scdn.co/x.mp3"));
        // Stricter via k4-core (regression): non-default port rejected, explicit :443 ok.
        assert!(!k4_core::spotify::is_scdn_url("https://p.scdn.co:8443/x.mp3"));
        assert!(k4_core::spotify::is_scdn_url("https://p.scdn.co:443/mp3-preview/abc123"));
        let none = embed(&format!(
            "{{\"type\":\"track\",\"name\":\"No Preview\",\"uri\":\"spotify:track:{TRACK_ID}\"}}"
        ));
        assert_eq!(parse_preview_url(&none), None);
    }

    #[test]
    fn error_pages_parse_to_none() {
        assert_eq!(parse_embed("<html>no next data</html>"), None);
        assert_eq!(
            parse_embed(&embed("{\"type\":\"playlist\",\"name\":\"Empty\",\"trackList\":[]}")),
            None
        );
    }
}
