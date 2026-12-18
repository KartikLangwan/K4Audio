//! YouTube Music pages (port of the Kotlin `innertube` page requests): radio, related songs
//! (Home), explore (Discover), album / artist / playlist / mood pages, plain lyrics and filtered
//! card search. One generic parser reads every page: a page is a header plus shelves, and a shelf
//! holds songs and/or cards, so a layout change on one page type cannot break the others.

use crate::innertube::{is_valid_video_id, walk, web_context, Innertube};
use crate::models::Track;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(12);
const FILTER_ALBUM: &str = "EgWKAQIYAWoOEAMQBBAJEAoQBRAQEBU%3D";
const FILTER_ARTIST: &str = "EgWKAQIgAWoOEAMQBBAJEAoQBRAQEBU%3D";
const FILTER_PLAYLIST: &str = "EgeKAQQoAEABag4QAxAEEAkQChAFEBAQFQ%3D%3D";
/// A playlist page answers 100 songs at a time; 50 pages = the app-wide 10 000-track cap / 2.
const MAX_PAGES: usize = 50;

/// An album, artist, playlist or mood that opens its own page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kind: &'static str,
    pub id: String,
    pub params: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub thumbnail_url: Option<String>,
    /// Mood tiles only: the stripe colour, `#rrggbb`.
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
    pub tracks: Vec<Track>,
}

/// Where a radio starts: a song, or an artist's Shuffle / Radio button.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RadioSeed {
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub params: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
    pub shuffle: Option<RadioSeed>,
    pub radio: Option<RadioSeed>,
}

fn s<'a>(v: &'a Value, pointer: &str) -> Option<&'a str> {
    v.pointer(pointer).and_then(Value::as_str).filter(|t| !t.is_empty())
}

/// `{"runs":[{"text":…},…]}` joined.
fn text(v: Option<&Value>) -> Option<String> {
    let joined: String = v?.get("runs")?.as_array()?.iter().filter_map(|r| r.get("text")?.as_str()).collect();
    let joined = joined.trim().to_string();
    (!joined.is_empty()).then_some(joined)
}

fn largest_thumb(v: &Value) -> Option<String> {
    let mut found = None;
    walk(v, &mut |n| {
        if found.is_none() {
            if let Some(list) = n.get("thumbnails").and_then(Value::as_array) {
                found = list.last().and_then(|t| s(t, "/url")).map(|u| match u.strip_prefix("//") {
                    Some(rest) => format!("https://{rest}"),
                    None => u.to_string(),
                });
            }
        }
    });
    found.map(sharp)
}

/// Google serves any size asked for in the address; lists only carry 120 px versions.
fn sharp(url: String) -> String {
    match url.rfind("=w") {
        Some(i) if url.contains("googleusercontent.com/") => format!("{}=w544-h544-l90-rj", &url[..i]),
        _ => url,
    }
}

/// Page type of a browse id; None for pages this app does not open (podcasts, channels…).
pub fn kind_of(id: &str) -> Option<&'static str> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || id.len() > 128 {
        None
    } else if id.starts_with("MPREb_") {
        Some("album")
    } else if id.starts_with("UC") || id.starts_with("MPLAUC") {
        Some("artist")
    } else if id.starts_with("VL") {
        Some("playlist")
    } else if id.starts_with("FEmusic_") {
        Some("mood")
    } else {
        None
    }
}

/// "3:45" / "1:02:03"
fn is_clock(t: &str) -> bool {
    let parts: Vec<&str> = t.split(':').collect();
    (2..=3).contains(&parts.len()) && parts.iter().all(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Song fields from a list of text runs: artists and album by their links, duration by shape.
fn apply_runs(track: &mut Track, runs: &[Value]) {
    for run in runs {
        let Some(t) = run.get("text").and_then(Value::as_str) else { continue };
        match s(run, "/navigationEndpoint/browseEndpoint/browseId") {
            Some(id) if id.starts_with("UC") => {
                track.artist_ids.push(id.to_string());
                track.artist_names.push(t.to_string());
            }
            Some(id) if id.starts_with("MPRE") => {
                track.album = Some(t.to_string());
                track.album_id = Some(id.to_string());
            }
            _ if is_clock(t.trim()) && track.duration_text.is_none() => track.duration_text = Some(t.trim().to_string()),
            _ => {}
        }
    }
}

/// The artist line up to the first " • " (views, album and year come after it).
fn first_field(runs: &[Value]) -> Option<String> {
    let joined: String = runs.iter().map_while(|r| r.get("text")?.as_str().filter(|t| t.trim() != "•")).collect();
    let joined = joined.trim().to_string();
    (!joined.is_empty()).then_some(joined)
}

fn finish(mut track: Track, artists: Option<String>) -> Track {
    track.artists = artists.or_else(|| (!track.artist_names.is_empty()).then(|| track.artist_names.join(", ")));
    if let Some(ms) = track.duration_ms_value() {
        track = track.with_duration_ms(ms);
    }
    track
}

fn column_runs(col: &Value, name: &str) -> Vec<Value> {
    col.get(name).and_then(|c| c.pointer("/text/runs")).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// A list row that plays (song or video).
pub(crate) fn row_track(r: &Value) -> Option<Track> {
    let cols: Vec<Vec<Value>> = r.get("flexColumns")?.as_array()?.iter()
        .map(|c| column_runs(c, "musicResponsiveListItemFlexColumnRenderer")).collect();
    let title_run = cols.first()?.first()?;
    let id = s(r, "/playlistItemData/videoId").or_else(|| s(title_run, "/navigationEndpoint/watchEndpoint/videoId"))?;
    if !is_valid_video_id(id) {
        return None;
    }
    let mut track = Track::new(id, title_run.get("text")?.as_str()?);
    for runs in &cols[1..] {
        apply_runs(&mut track, runs);
    }
    if let Some(fixed) = r.pointer("/fixedColumns/0") {
        for name in ["musicResponsiveListItemFixedColumnRenderer", "musicResponsiveListItemFlexColumnRenderer"] {
            apply_runs(&mut track, &column_runs(fixed, name));
        }
    }
    track.thumbnail_url = r.get("thumbnail").and_then(largest_thumb);
    track.explicit = r.get("badges").is_some_and(|b| b.to_string().contains("MUSIC_EXPLICIT_BADGE"));
    let artists = cols.get(1).and_then(|runs| first_field(runs));
    Some(finish(track, artists))
}

/// A queue entry of a radio.
fn queue_track(r: &Value) -> Option<Track> {
    let id = s(r, "/videoId").filter(|v| is_valid_video_id(v))?;
    let mut track = Track::new(id, text(r.get("title"))?);
    let runs = r.pointer("/longBylineText/runs").or_else(|| r.pointer("/shortBylineText/runs"))
        .and_then(Value::as_array).cloned().unwrap_or_default();
    apply_runs(&mut track, &runs);
    track.duration_text = text(r.get("lengthText")).or(track.duration_text);
    track.thumbnail_url = r.get("thumbnail").and_then(largest_thumb);
    track.explicit = r.get("badges").is_some_and(|b| b.to_string().contains("MUSIC_EXPLICIT_BADGE"));
    Some(finish(track, first_field(&runs)))
}

fn card(endpoint: &Value, title: String, subtitle: Option<String>, thumbnail_url: Option<String>) -> Option<Card> {
    let id = s(endpoint, "/browseEndpoint/browseId")?;
    Some(Card {
        kind: kind_of(id)?,
        id: id.to_string(),
        params: s(endpoint, "/browseEndpoint/params").map(str::to_string),
        title,
        subtitle,
        thumbnail_url,
        color: None,
    })
}

/// Reads one shelf entry of any kind into `shelf`.
fn add_item(shelf: &mut Shelf, item: &Value) {
    if let Some(r) = item.get("musicResponsiveListItemRenderer") {
        if let Some(t) = row_track(r) {
            shelf.tracks.push(t);
        } else if let Some(endpoint) = r.get("navigationEndpoint") {
            let cols = r.get("flexColumns").and_then(Value::as_array);
            let col = |i: usize| cols.and_then(|c| c.get(i)).and_then(|c| text(c.pointer("/musicResponsiveListItemFlexColumnRenderer/text")));
            if let Some(title) = col(0) {
                shelf.cards.extend(card(endpoint, title, col(1), r.get("thumbnail").and_then(largest_thumb)));
            }
        }
    } else if let Some(r) = item.get("musicTwoRowItemRenderer") {
        let Some(title) = text(r.get("title")) else { return };
        let thumb = r.get("thumbnailRenderer").and_then(largest_thumb);
        if let Some(id) = s(r, "/navigationEndpoint/watchEndpoint/videoId").filter(|v| is_valid_video_id(v)) {
            let runs = r.pointer("/subtitle/runs").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut track = Track::new(id, title);
            apply_runs(&mut track, &runs);
            track.thumbnail_url = thumb;
            shelf.tracks.push(finish(track, first_field(&runs)));
        } else if let Some(endpoint) = r.get("navigationEndpoint") {
            shelf.cards.extend(card(endpoint, title, text(r.get("subtitle")), thumb));
        }
    } else if let Some(r) = item.get("musicNavigationButtonRenderer") {
        let (Some(title), Some(endpoint)) = (text(r.get("buttonText")), r.get("clickCommand")) else { return };
        if let Some(mut c) = card(endpoint, title, None, None) {
            // Only real mood categories: the explore page also has "New releases" style buttons.
            if c.params.is_some() {
                let argb = r.pointer("/solid/leftStripeColor").and_then(Value::as_u64).unwrap_or(0);
                c.color = Some(format!("#{:06x}", argb & 0xff_ffff));
                shelf.cards.push(c);
            }
        }
    } else if let Some(r) = item.get("playlistPanelVideoRenderer") {
        shelf.tracks.extend(queue_track(r));
    }
}

/// Every shelf of a page, in page order.
fn shelves(root: &Value) -> Vec<Shelf> {
    const KINDS: [&str; 4] = ["musicCarouselShelfRenderer", "musicShelfRenderer", "musicPlaylistShelfRenderer", "gridRenderer"];
    let mut out = Vec::new();
    walk(root, &mut |node| {
        for kind in KINDS {
            let Some(r) = node.get(kind) else { continue };
            let mut title = text(r.get("title"));
            if title.is_none() {
                if let Some(h) = r.get("header") {
                    walk(h, &mut |n| {
                        if title.is_none() {
                            title = text(n.get("title"));
                        }
                    });
                }
            }
            let mut shelf = Shelf { title: title.unwrap_or_default(), ..Shelf::default() };
            let items = r.get("contents").or_else(|| r.get("items")).and_then(Value::as_array);
            for item in items.into_iter().flatten() {
                add_item(&mut shelf, item);
            }
            if !shelf.tracks.is_empty() || !shelf.cards.is_empty() {
                out.push(shelf);
            }
        }
    });
    out
}

/// The next-page token of a song list, in both forms YouTube Music uses.
fn continuation(root: &Value) -> Option<String> {
    let mut token = None;
    walk(root, &mut |n| {
        if token.is_none() {
            token = s(n, "/nextContinuationData/continuation")
                .or_else(|| s(n, "/nextRadioContinuationData/continuation"))
                .or_else(|| s(n, "/continuationItemRenderer/continuationEndpoint/continuationCommand/token"))
                .map(str::to_string);
        }
    });
    token
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub tracks: Vec<Track>,
    pub cards: Vec<Card>,
    pub next: Option<String>,
}

fn parse_search_page(root: &Value, kind: &str, previous: Option<&str>) -> SearchPage {
    let shelf = root.pointer("/continuationContents/musicShelfContinuation")
        .or_else(|| root.pointer("/onResponseReceivedCommands/0/appendContinuationItemsAction"))
        .or_else(|| root.pointer("/onResponseReceivedActions/0/appendContinuationItemsAction"))
        .or_else(|| root.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
            .and_then(Value::as_array)
            .and_then(|sections| sections.iter().rev().find_map(|s| s.get("musicShelfRenderer"))))
        .unwrap_or(root);
    let mut results = Shelf::default();
    if let Some(items) = shelf.get("contents").or_else(|| shelf.get("continuationItems")).and_then(Value::as_array) {
        for item in items {
            add_item(&mut results, item);
        }
    } else if previous.is_none() {
        // Preserve the existing parser for other first-page layouts.
        results.tracks = crate::innertube::parse_search_response(root);
        results.cards = shelves(root).into_iter().flat_map(|s| s.cards).collect();
    }
    let next = continuation(shelf).filter(|token| valid_cursor(token) && Some(token.as_str()) != previous);
    if matches!(kind, "song" | "video") {
        SearchPage { tracks: results.tracks.into_iter().take(100).collect(), next, ..SearchPage::default() }
    } else {
        SearchPage { cards: results.cards.into_iter().filter(|c| c.kind == kind).take(100).collect(), next, ..SearchPage::default() }
    }
}

fn valid_cursor(token: &str) -> bool {
    !token.is_empty() && token.len() <= 8192 && !token.chars().any(char::is_control)
}

fn watch_seed(v: Option<&Value>) -> Option<RadioSeed> {
    let w = v?.pointer("/buttonRenderer/navigationEndpoint")?;
    let w = w.get("watchEndpoint").or_else(|| w.get("watchPlaylistEndpoint"))?;
    let field = |k: &str| w.get(k).and_then(Value::as_str).map(str::to_string);
    Some(RadioSeed { video_id: field("videoId"), playlist_id: field("playlistId"), params: field("params") })
}

pub fn parse_page(id: &str, kind: &'static str, root: &Value) -> Option<Page> {
    const HEADERS: [&str; 5] = [
        "musicResponsiveHeaderRenderer", "musicImmersiveHeaderRenderer", "musicDetailHeaderRenderer",
        "musicVisualHeaderRenderer", "musicHeaderRenderer",
    ];
    let mut header = None;
    walk(root, &mut |n| {
        if header.is_none() {
            header = HEADERS.iter().find_map(|h| n.get(*h));
        }
    });
    let header = header.unwrap_or(&Value::Null);
    let mut description = None;
    for holder in [header, root] {
        walk(holder, &mut |n| {
            if description.is_none() {
                description = text(n.pointer("/musicDescriptionShelfRenderer/description")).or_else(|| text(n.get("description")));
            }
        });
    }
    let by = text(header.get("straplineTextOne"));
    let line = text(header.get("subtitle"))
        .or_else(|| text(header.get("monthlyListenerCount")))
        .or_else(|| text(header.pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText")));
    let mut page = Page {
        id: id.to_string(),
        kind,
        title: text(header.get("title")).unwrap_or_default(),
        subtitle: match (&by, line) {
            (Some(a), Some(b)) => Some(format!("{a} • {b}")),
            (a, b) => a.clone().or(b),
        },
        description,
        thumbnail_url: largest_thumb(header.get("foregroundThumbnail").or_else(|| header.get("thumbnail")).unwrap_or(&Value::Null)),
        shuffle: watch_seed(header.get("playButton")),
        radio: watch_seed(header.get("startRadioButton")),
        ..Page::default()
    };
    page.shelves = shelves(root);
    if matches!(kind, "album" | "playlist") {
        if let Some(i) = page.shelves.iter().position(|sh| !sh.tracks.is_empty()) {
            page.tracks = page.shelves.remove(i).tracks;
        }
    }
    if kind == "album" {
        let artist = header.pointer("/straplineTextOne/runs").and_then(Value::as_array).cloned().unwrap_or_default();
        for t in &mut page.tracks {
            // Album rows leave out what the header already says.
            t.album = Some(page.title.clone());
            t.album_id = Some(id.to_string());
            t.thumbnail_url = t.thumbnail_url.take().or_else(|| page.thumbnail_url.clone());
            if t.artists.is_none() {
                apply_runs(t, &artist);
                t.artists = by.clone();
            }
        }
    }
    (!page.title.is_empty() || !page.shelves.is_empty() || !page.tracks.is_empty()).then_some(page)
}

impl Innertube {
    async fn music(&self, path: &str, mut body: Value) -> Option<Value> {
        body["context"] = web_context();
        self.post_music(path, &body, TIMEOUT).await
    }

    /// An album, artist, playlist or mood page. Long playlists are read to the end.
    pub async fn page(&self, id: &str, params: Option<&str>) -> Option<Page> {
        let kind = kind_of(id)?;
        let mut body = json!({ "browseId": id });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        let root = self.music("browse", body).await?;
        let mut page = parse_page(id, kind, &root)?;
        if kind == "playlist" {
            let mut next = continuation(&root);
            for _ in 0..MAX_PAGES {
                let Some(token) = next.take() else { break };
                let Some(more) = self.music("browse", json!({ "continuation": token })).await else { break };
                let mut shelf = Shelf::default();
                walk(&more, &mut |n| add_item(&mut shelf, n));
                if shelf.tracks.is_empty() {
                    break; // the token led to suggestions, not to more of this playlist
                }
                page.tracks.append(&mut shelf.tracks);
                next = continuation(&more).filter(|t| *t != token);
            }
        }
        Some(page)
    }

    /// One song's details from its queue entry: works for every song YouTube Music knows, also ones
    /// whose direct stream is refused. Falls back to the plain video details.
    pub async fn song(&self, video_id: &str) -> Option<Track> {
        if !is_valid_video_id(video_id) {
            return None;
        }
        let root = self.music("next", json!({ "videoId": video_id, "isAudioOnly": true })).await;
        let mut found = None;
        if let Some(root) = &root {
            walk(root, &mut |n| {
                if found.is_none() {
                    found = n.get("playlistPanelVideoRenderer").and_then(queue_track).filter(|t| t.id == video_id);
                }
            });
        }
        match found {
            Some(t) => Some(t),
            None => self.youtube_song(video_id).await,
        }
    }

    /// New releases, moods and trending songs (Kotlin `discoverPage`).
    pub async fn explore(&self) -> Option<Vec<Shelf>> {
        let root = self.music("browse", json!({ "browseId": "FEmusic_explore" })).await?;
        // The first grid holds untitled shortcuts (charts) that are no shelf of their own.
        Some(shelves(&root).into_iter().filter(|s| !s.title.is_empty()).collect::<Vec<_>>()).filter(|s| !s.is_empty())
    }

    /// Browse id of one tab ("MPTR" related, "MPLY" lyrics) of a song's player page.
    async fn song_tab(&self, video_id: &str, prefix: &str) -> Option<String> {
        if !is_valid_video_id(video_id) {
            return None;
        }
        let root = self.music("next", json!({ "videoId": video_id, "isAudioOnly": true })).await?;
        let mut id = None;
        walk(&root, &mut |n| {
            if id.is_none() {
                id = s(n, "/tabRenderer/endpoint/browseEndpoint/browseId").filter(|b| b.starts_with(prefix)).map(str::to_string);
            }
        });
        id
    }

    /// Songs, artists and playlists related to a song (Kotlin `relatedPage`; feeds Home).
    pub async fn related(&self, video_id: &str) -> Option<Vec<Shelf>> {
        let id = self.song_tab(video_id, "MPTR").await?;
        let root = self.music("browse", json!({ "browseId": id })).await?;
        Some(shelves(&root)).filter(|s| !s.is_empty())
    }

    /// Plain lyrics from YouTube Music.
    pub async fn plain_lyrics(&self, video_id: &str) -> Option<String> {
        let id = self.song_tab(video_id, "MPLY").await?;
        let root = self.music("browse", json!({ "browseId": id })).await?;
        let mut found = None;
        walk(&root, &mut |n| {
            if found.is_none() {
                found = text(n.pointer("/musicDescriptionShelfRenderer/description"));
            }
        });
        found
    }

    /// Album / artist / playlist search results.
    pub async fn search_cards(&self, query: &str, kind: &str) -> Vec<Card> {
        let params = match kind {
            "album" => FILTER_ALBUM,
            "artist" => FILTER_ARTIST,
            _ => FILTER_PLAYLIST,
        };
        let Some(root) = self.music("search", json!({ "query": query, "params": params })).await else { return Vec::new() };
        shelves(&root).into_iter().flat_map(|s| s.cards).filter(|c| c.kind == kind).collect()
    }

    pub async fn search_page(&self, query: &str, kind: &str, cursor: Option<&str>) -> Result<SearchPage, String> {
        let params = match kind {
            "song" => crate::innertube::SEARCH_FILTER_SONG,
            "video" => crate::innertube::SEARCH_FILTER_VIDEO,
            "album" => FILTER_ALBUM,
            "artist" => FILTER_ARTIST,
            "playlist" => FILTER_PLAYLIST,
            _ => return Err("Unknown search category.".into()),
        };
        let body = match cursor {
            Some(token) if valid_cursor(token) => json!({ "continuation": token }),
            Some(_) => return Err("Invalid search continuation.".into()),
            None => json!({ "query": query, "params": params }),
        };
        let root = self.music("search", body).await.ok_or("Could not reach YouTube Music. Try again.")?;
        Ok(parse_search_page(&root, kind, cursor))
    }
}

/// YouTube Music's endless radio for a seed (Kotlin `LibraryHooks.Radio`): the first page is
/// ~50 songs, later calls follow its continuation.
#[derive(Debug, Clone)]
pub struct Radio {
    seed: RadioSeed,
    started: bool,
    continuation: Option<String>,
}

impl Radio {
    pub fn new(seed: RadioSeed) -> Radio {
        Radio { seed, started: false, continuation: None }
    }

    /// The next songs; empty when the radio is over or the network failed (a later call retries).
    pub async fn next(&mut self, yt: &Innertube) -> Vec<Track> {
        let root = if self.started {
            let Some(token) = self.continuation.clone() else { return Vec::new() };
            yt.music("next", json!({ "continuation": token })).await
        } else {
            let mut body = json!({ "isAudioOnly": true });
            // A bare song starts its own mix (what Kotlin reads from the automix preview entry).
            let mix = self.seed.video_id.as_ref().map(|v| format!("RDAMVM{v}"));
            let params = self.seed.params.clone().or_else(|| self.seed.playlist_id.is_none().then(|| "wAEB".to_string()));
            for (key, value) in [("videoId", self.seed.video_id.clone()), ("playlistId", self.seed.playlist_id.clone().or(mix)), ("params", params)] {
                if let Some(v) = value {
                    body[key] = json!(v);
                }
            }
            yt.music("next", body).await
        };
        let Some(root) = root else { return Vec::new() };
        let mut shelf = Shelf::default();
        walk(&root, &mut |n| {
            if n.get("playlistPanelVideoRenderer").is_some() {
                add_item(&mut shelf, n);
            }
        });
        if shelf.tracks.is_empty() {
            return Vec::new();
        }
        let next = continuation(&root);
        self.continuation = next.filter(|t| Some(t) != self.continuation.as_ref());
        self.started = true;
        shelf.tracks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, id: &str) -> Value {
        json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": id } } })
    }
    fn col(runs: Value) -> Value {
        json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } })
    }

    #[test]
    fn paged_search_parses_shelf_and_append_responses() {
        let entry = json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": "Album" }] },
            "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_album" } }
        } });
        let page = json!({ "continuationContents": { "musicShelfContinuation": {
            "contents": [entry.clone()],
            "continuations": [{ "nextContinuationData": { "continuation": "page-3" } }]
        } } });
        let parsed = parse_search_page(&page, "album", Some("page-2"));
        assert_eq!(parsed.cards[0].id, "MPREb_album");
        assert_eq!(parsed.next.as_deref(), Some("page-3"));

        let append = json!({ "onResponseReceivedActions": [{ "appendContinuationItemsAction": {
            "continuationItems": [entry, { "continuationItemRenderer": {
                "continuationEndpoint": { "continuationCommand": { "token": "repeat" } }
            } }]
        } }] });
        let parsed = parse_search_page(&append, "album", Some("repeat"));
        assert_eq!(parsed.cards.len(), 1);
        assert_eq!(parsed.next, None);
        assert!(!valid_cursor("broken\nvalue"));
    }

    #[test]
    fn album_page_fills_rows_from_the_header() {
        let root = json!({ "contents": [
            { "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Brahmastra" }] },
                "subtitle": { "runs": [{ "text": "Album" }, { "text": " • " }, { "text": "2022" }] },
                "straplineTextOne": { "runs": [run("Pritam", "UCpritam")] },
                "thumbnail": { "thumbnails": [{ "url": "https://lh3.googleusercontent.com/s" }, { "url": "https://lh3.googleusercontent.com/l" }] } } },
            { "musicShelfRenderer": { "contents": [{ "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "YA3Jptfoosw" },
                "flexColumns": [col(json!([{ "text": "Kesariya" }])), { "musicResponsiveListItemFlexColumnRenderer": { "text": {} } }],
                "fixedColumns": [{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "4:28" }] } } }]
            } }] } }
        ] });
        let p = parse_page("MPREb_x", "album", &root).expect("page");
        assert_eq!(p.title, "Brahmastra");
        assert_eq!(p.subtitle.as_deref(), Some("Pritam • Album • 2022"));
        assert!(p.shelves.is_empty());
        let t = &p.tracks[0];
        assert_eq!((t.id.as_str(), t.title.as_str()), ("YA3Jptfoosw", "Kesariya"));
        assert_eq!(t.duration_ms_value(), Some(268_000));
        assert_eq!(t.artists.as_deref(), Some("Pritam"));
        assert_eq!(t.artist_ids, vec!["UCpritam"]);
        assert_eq!(t.album.as_deref(), Some("Brahmastra"));
        assert_eq!(t.thumbnail_url.as_deref(), Some("https://lh3.googleusercontent.com/l"));
    }

    #[test]
    fn search_rows_do_not_mix_artist_album_length_and_play_count() {
        // The live shape: everything in the second column, the play count in the third.
        let t = row_track(&json!({ "flexColumns": [
            col(json!([{ "text": "Kesariya (From \"Brahmastra\")", "navigationEndpoint": { "watchEndpoint": { "videoId": "NJAv_7lHUIU" } } }])),
            col(json!([run("Shankar Ehsaan Loy", "UCs"), { "text": " & " }, run("Arijit Singh", "UCa"), { "text": " • " }, run("Brahmastra", "MPREb_b"), { "text": " • " }, { "text": "4:29" }])),
            col(json!([{ "text": "997M plays" }]))
        ] })).expect("track");
        assert_eq!(t.artists.as_deref(), Some("Shankar Ehsaan Loy & Arijit Singh"));
        assert_eq!(t.artist_names, ["Shankar Ehsaan Loy", "Arijit Singh"]);
        assert_eq!((t.album.as_deref(), t.album_id.as_deref()), (Some("Brahmastra"), Some("MPREb_b")));
        assert_eq!(t.duration_ms_value(), Some(269_000));
    }

    #[test]
    fn queue_rows_split_artist_album_and_year() {
        let t = queue_track(&json!({
            "videoId": "BDS87tD4jv4", "title": { "runs": [{ "text": "Kashish" }] }, "lengthText": { "runs": [{ "text": "3:14" }] },
            "longBylineText": { "runs": [run("Omkar Singh", "UCo"), { "text": " • " }, run("Zara Zara", "MPREb_z"), { "text": " • " }, { "text": "2023" }] }
        })).expect("track");
        assert_eq!(t.artists.as_deref(), Some("Omkar Singh"));
        assert_eq!((t.album.as_deref(), t.album_id.as_deref()), (Some("Zara Zara"), Some("MPREb_z")));
        assert_eq!(t.duration_ms_value(), Some(194_000));
    }

    #[test]
    fn shelves_separate_songs_cards_and_moods() {
        let root = json!({ "contents": [
            { "musicCarouselShelfRenderer": { "header": { "h": { "title": { "runs": [{ "text": "Moods & genres" }] } } }, "contents": [
                { "musicNavigationButtonRenderer": { "buttonText": { "runs": [{ "text": "Chill" }] }, "solid": { "leftStripeColor": 4278244607u64 },
                  "clickCommand": { "browseEndpoint": { "browseId": "FEmusic_moods_and_genres_category", "params": "abc" } } } }] } },
            { "musicCarouselShelfRenderer": { "header": { "h": { "title": { "runs": [{ "text": "Albums" }] } } }, "contents": [
                { "musicTwoRowItemRenderer": { "title": { "runs": [{ "text": "A" }] }, "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_a" } } } },
                { "musicTwoRowItemRenderer": { "title": { "runs": [{ "text": "Podcast" }] }, "navigationEndpoint": { "browseEndpoint": { "browseId": "MPSPx" } } } }] } }
        ] });
        let sh = shelves(&root);
        assert_eq!(sh.len(), 2);
        assert_eq!((sh[0].cards[0].kind, sh[0].cards[0].color.as_deref()), ("mood", Some("#00d4ff")));
        assert_eq!(sh[1].cards.len(), 1, "unsupported page types are dropped");
        assert_eq!(sh[1].cards[0].kind, "album");
    }

    #[test]
    fn browse_ids_are_checked_before_any_request() {
        assert_eq!(kind_of("VLPL123"), Some("playlist"));
        assert_eq!(kind_of("UCabc"), Some("artist"));
        assert_eq!(kind_of("../../etc"), None);
        assert_eq!(kind_of("VL\"x"), None);
        assert_eq!(sharp("https://lh3.googleusercontent.com/a=w120-h120-l90-rj".into()), "https://lh3.googleusercontent.com/a=w544-h544-l90-rj");
        assert!(is_clock("3:45") && is_clock("1:02:03") && !is_clock("2023") && !is_clock("a:b"));
    }
}
