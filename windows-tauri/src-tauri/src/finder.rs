//! Finds a song by name when there is no playable id: Spotify songs that YouTube Music does not list
//! (uploaded videos, SoundCloud) and the lines of an imported song list.

use crate::innertube::{Innertube, SEARCH_FILTER_VIDEO};
use crate::models::Track;
use crate::paths::AppPaths;
use crate::saavn::SaavnClient;
use k4_core::track::normalize_for_match;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

/// Words that make another recording of a song. They must be in both names or in neither.
const VERSIONS: [&str; 16] = [
    "live", "remix", "cover", "karaoke", "instrumental", "acoustic", "slowed", "reverb", "nightcore", "sped",
    "lofi", "mashup", "reaction", "8d", "unplugged", "tutorial",
];

/// The title without "(feat. …)", "[Official Video]" and " - Remastered 2011" tails.
fn core(title: &str) -> String {
    let cut = title.find(['(', '[']).filter(|i| *i > 0).map_or(title, |i| &title[..i]);
    let cut = cut.find(" - ").filter(|i| *i > 0).map_or(cut, |i| &cut[..i]);
    normalize_for_match(cut)
}

/// Is `found` a full recording of the wanted song? Uploads write the artist into the title or the
/// channel name, so words are compared, not whole names. A known length has to agree.
fn same_song(title: &str, artist: &str, duration_ms: Option<i64>, found: &Track) -> bool {
    let all = format!(" {} {} ", normalize_for_match(&found.title), normalize_for_match(found.artists.as_deref().unwrap_or("")));
    let has = |w: &str| all.contains(&format!(" {w} "));
    let wanted = format!(" {} ", normalize_for_match(title));
    if VERSIONS.iter().any(|v| has(v) != wanted.contains(&format!(" {v} "))) {
        return false;
    }
    let name = core(title);
    if name.is_empty() || !name.split(' ').all(has) {
        return false;
    }
    let mut artists = artist.split([',', '&', ';']).map(normalize_for_match).filter(|a| !a.is_empty()).peekable();
    let artist_known = artists.peek().is_some();
    if artist_known && !artists.any(|a| a.split(' ').all(has)) {
        return false;
    }
    match (duration_ms, found.duration_ms_value()) {
        (Some(want), Some(got)) => want.saturating_sub(got).saturating_abs() <= 6_000,
        // Unknown length: only the artist can tell two songs of one name apart.
        _ => artist_known,
    }
}

/// The best of `found`, in search order, closest length first when the length is known.
fn best<'a>(title: &str, artist: &str, duration_ms: Option<i64>, found: &'a [Track]) -> Option<&'a Track> {
    found.iter().filter(|t| same_song(title, artist, duration_ms, t)).min_by_key(|t| match (duration_ms, t.duration_ms_value()) {
        (Some(a), Some(b)) => a.saturating_sub(b).saturating_abs() / 1000,
        _ => 0,
    })
}

/// A full YouTube upload of the song, among songs and videos.
pub async fn on_youtube(yt: &Innertube, track: &Track) -> Option<Track> {
    let artist = track.artists.as_deref().unwrap_or("");
    let main = artist.split([',', '&', ';']).next().unwrap_or("").trim();
    let query = format!("{} {main}", core(&track.title));
    let (mut found, videos) = tokio::join!(yt.search_songs(&query), yt.search(&query, SEARCH_FILTER_VIDEO));
    found.extend(videos);
    found.retain(|t| t.id != track.id);
    best(&track.title, artist, track.duration_ms_value(), &found).cloned()
}

/// SoundCloud through the bundled yt-dlp: (audio address, plays as one plain file). Official entries
/// that only play 30 s there fail the length check.
pub async fn on_soundcloud(paths: &AppPaths, track: &Track) -> Option<(String, bool)> {
    track.duration_ms_value()?; // without a length a preview could pass as the song
    let artist = track.artists.as_deref().unwrap_or("");
    let main = artist.split([',', '&', ';']).next().unwrap_or("").trim();
    let query = format!("scsearch6:{} {main}", core(&track.title));
    let lines = crate::resolver::yt_dlp_lines(paths, &["--flat-playlist", "--print", "%(url)s\t%(title)s\t%(uploader)s\t%(duration)s", "--", &query]).await?;
    let found: Vec<Track> = lines.iter().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let [url, title, uploader, seconds] = f[..] else { return None };
        let host_ok = crate::util::parse_url(url).is_some_and(|u| u.scheme == "https" && (u.host == "soundcloud.com" || u.host.ends_with(".soundcloud.com")));
        if !host_ok {
            return None;
        }
        let mut t = Track::new(url, title);
        t.artists = Some(uploader.to_string());
        Some(t.with_duration_ms((seconds.trim().parse::<f64>().ok()? * 1000.0) as i64))
    }).collect();
    let page = &best(&track.title, artist, track.duration_ms_value(), &found)?.id;
    let lines = crate::resolver::yt_dlp_lines(paths, &["-f", "http_mp3_128/bestaudio[protocol^=http]/bestaudio", "--print", "%(protocol)s\t%(url)s", "--", page]).await?;
    let (protocol, url) = lines.first()?.split_once('\t')?;
    url.starts_with("https://").then(|| (url.to_string(), protocol.starts_with("http")))
}

/// One line of an imported list. `artist` is empty when the list only has free text.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wanted {
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub duration_ms: Option<i64>,
}

async fn find(yt: &Innertube, saavn: &SaavnClient, w: &Wanted) -> Option<Track> {
    let query = format!("{} {}", w.title, w.artist);
    let query = query.trim();
    if query.is_empty() || query.len() > 500 {
        return None;
    }
    let songs = yt.search_songs(query).await;
    if w.artist.trim().is_empty() {
        // Free text ("Artist - Title" or the other way round): the top song, if it shares the words.
        let words: Vec<String> = normalize_for_match(query).split(' ').filter(|x| x.len() > 1).map(str::to_string).collect();
        let hit = |t: &Track| {
            let all = format!("{} {}", normalize_for_match(&t.title), normalize_for_match(t.artists.as_deref().unwrap_or("")));
            words.iter().filter(|x| all.contains(x.as_str())).count() * 3 >= words.len() * 2
        };
        return match songs.into_iter().find(hit) {
            Some(t) => Some(t),
            None => saavn.search_songs(query, 10, 1, &[]).await.into_iter().find(hit),
        };
    }
    if let Some(t) = best(&w.title, &w.artist, w.duration_ms, &songs) {
        return Some(t.clone());
    }
    let other = saavn.search_songs(query, 20, 1, &[]).await;
    if let Some(t) = best(&w.title, &w.artist, w.duration_ms, &other) {
        return Some(t.clone());
    }
    let videos = yt.search(query, SEARCH_FILTER_VIDEO).await;
    best(&w.title, &w.artist, w.duration_ms, &videos).cloned()
}

/// Looks up a batch, five at a time, keeping the order; None = not found.
pub async fn find_all(yt: &Arc<Innertube>, saavn: &Arc<SaavnClient>, wanted: Vec<Wanted>) -> Vec<Option<Track>> {
    let slots = Arc::new(tokio::sync::Semaphore::new(5));
    let jobs: Vec<_> = wanted.into_iter().map(|w| {
        let (yt, saavn, slots) = (yt.clone(), saavn.clone(), slots.clone());
        tokio::spawn(async move {
            let _slot = slots.acquire().await.ok()?;
            tokio::time::timeout(Duration::from_secs(30), find(&yt, &saavn, &w)).await.ok().flatten()
        })
    }).collect();
    let mut out = Vec::with_capacity(jobs.len());
    for job in jobs {
        out.push(job.await.ok().flatten());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str, ms: i64) -> Track {
        let mut t = Track::new("x", title);
        t.artists = Some(artist.into());
        t.with_duration_ms(ms)
    }

    #[test]
    fn uploads_match_by_words_but_other_versions_and_previews_do_not() {
        let ok = |found: &Track| same_song("Nanchaku (feat. MC Stan)", "Seedhe Maut, MC STAN", Some(193_000), found);
        assert!(ok(&t("Seedhe Maut | 'Nanchaku' ft MC Stan", "Azadi Records", 193_162)));
        assert!(ok(&t("Nanchaku", "Seedhe Maut", 192_000)));
        assert!(!ok(&t("Nanchaku", "Seedhe Maut", 30_000)), "a 30 s preview is not the song");
        assert!(!ok(&t("Nanchaku (Slowed + Reverb)", "Seedhe Maut", 193_000)));
        assert!(!ok(&t("Nanchaku", "Someone Else", 193_000)));
        assert!(!ok(&t("Nunchaku", "Seedhe Maut", 193_000)));
        assert!(same_song("Song - Live", "A B", Some(60_000), &t("Song (Live at X)", "A B", 61_000)));
    }

    #[test]
    fn a_known_length_picks_the_closest_upload() {
        let list = [t("Song", "Band", 205_000), t("Song", "Band", 200_400)];
        assert_eq!(best("Song", "Band", Some(200_000), &list).unwrap().duration_ms_value(), Some(200_400));
        assert!(best("Song", "", None, &list).is_none(), "a bare title proves nothing");
    }
}
