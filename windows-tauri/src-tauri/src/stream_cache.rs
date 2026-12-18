//! Disk stream cache + the piecewise stream copy shared with downloads
//! (port of `player/StreamCache.kt`): songs saved while listening (current + next),
//! 1 GiB total / 128 MiB per song, LRU by last-played mtime. YouTube streams are fetched
//! in 10 MiB Range pieces — one long request gets throttled to ~40 KB/s (measured in Kotlin).

use crate::models::{Stream, StreamSource};
use crate::paths::safe_name;
use crate::{log, util};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_SONG_BYTES: u64 = 128 * 1024 * 1024;
pub const PIECE_BYTES: u64 = 10 * 1024 * 1024;
const STREAM_REQUEST_TIMEOUT: Duration = Duration::from_secs(10 * 60);

static PART_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct SavedMeta {
    pub total: Option<u64>,
    pub content_type: Option<String>,
}

/// The whole stream's size, whichever part of it this response carries. A 206 without a
/// parsable total reports None (never the piece length), so no caller mistakes a piece
/// for the song (Kotlin `Response.streamLength`, incl. the 206 fix from the audit).
pub fn stream_length_from(code: u16, content_range: Option<&str>, content_length: Option<u64>) -> Option<u64> {
    if code == 206 {
        let range = content_range?;
        let total = range.rsplit('/').next()?;
        if total == "*" {
            return None;
        }
        total.parse::<u64>().ok()
    } else {
        content_length.filter(|&n| n > 0)
    }
}

fn request_with(http: &reqwest::Client, stream: &Stream, range: Option<String>) -> reqwest::RequestBuilder {
    let mut rb = http.get(&stream.url).timeout(STREAM_REQUEST_TIMEOUT);
    for (k, v) in &stream.headers {
        rb = rb.header(k.as_str(), v.as_str());
    }
    if let Some(r) = range {
        rb = rb.header(reqwest::header::RANGE, r);
    }
    rb
}

/// Writes the stream [stream] starts to [dest], asking for the rest piece by piece.
/// A server that ignores Range (200 mid-stream) is refused — never append a duplicate.
pub async fn save_stream(
    http: &reqwest::Client,
    stream: &Stream,
    dest: &Path,
    max_song: Option<u64>,
    on_progress: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
) -> Result<SavedMeta, String> {
    // First piece: on YouTube, ask only for the first 10 MiB (full-speed ranged requests).
    let first_range = if stream.url.contains("googlevideo.com") {
        Some(format!("bytes=0-{}", PIECE_BYTES - 1))
    } else {
        None
    };
    let mut resp = request_with(http, stream, first_range)
        .send()
        .await
        .map_err(|e| format!("io error: {e}"))?;
    let code = resp.status().as_u16();
    if code != 200 && code != 206 {
        return Err(format!("HTTP {code}"));
    }
    let content_range = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let content_length = resp.content_length();
    let total = stream_length_from(code, content_range.as_deref(), content_length);
    if let Some(max) = max_song {
        if let Some(t) = total {
            if t > max {
                return Err(format!("too large: {t} bytes"));
            }
        }
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("io error: {e}"))?;
    let mut written: u64 = 0;
    use tokio::io::AsyncWriteExt;
    let is_partial = code == 206;
    loop {
        let chunk = resp.chunk().await.map_err(|e| format!("io error: {e}"))?;
        match chunk {
            Some(bytes) => {
                if bytes.is_empty() {
                    continue;
                }
                file.write_all(&bytes)
                    .await
                    .map_err(|e| format!("io error: {e}"))?;
                written += bytes.len() as u64;
                // Enforce the cap while writing, not only from Content-Length:
                // a chunked reply has no total, and unbounded writes would
                // fill the disk before any post-hoc length check runs.
                if let Some(max) = max_song {
                    if written > max {
                        return Err(format!("too large: {written} bytes"));
                    }
                }
                if let Some(cb) = on_progress {
                    cb(written, total);
                }
            }
            None => break,
        }
    }
    if !is_partial {
        file.sync_all().await.map_err(|e| format!("io error: {e}"))?;
        return Ok(SavedMeta {
            total,
            content_type,
        });
    }
    let total = match total {
        Some(t) => t,
        None => return Err("Partial reply without a total length".to_string()),
    };
    while written < total {
        let before = written;
        let end = (written + PIECE_BYTES).min(total) - 1;
        let mut next = request_with(http, stream, Some(format!("bytes={written}-{end}")))
            .send()
            .await
            .map_err(|e| format!("io error: {e}"))?;
        let ncode = next.status().as_u16();
        if ncode != 206 {
            return Err(format!("HTTP {ncode}"));
        }
        if let Some(cr) = next
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
        {
            if !cr.starts_with(&format!("bytes {before}-")) {
                return Err(format!("HTTP {ncode}"));
            }
        }
        loop {
            let chunk = next.chunk().await.map_err(|e| format!("io error: {e}"))?;
            match chunk {
                Some(bytes) => {
                    if bytes.is_empty() {
                        continue;
                    }
                    file.write_all(&bytes)
                        .await
                        .map_err(|e| format!("io error: {e}"))?;
                    written += bytes.len() as u64;
                    if let Some(max) = max_song {
                        if written > max {
                            return Err(format!("too large: {written} bytes"));
                        }
                    }
                    if let Some(cb) = on_progress {
                        cb(written, Some(total));
                    }
                }
                None => break,
            }
        }
        if written <= before {
            return Err(format!("Stream ended at {written} of {total} bytes"));
        }
    }
    file.sync_all().await.map_err(|e| format!("io error: {e}"))?;
    Ok(SavedMeta {
        total: Some(total),
        content_type,
    })
}

pub struct StreamCache {
    dir: PathBuf,
    http: reqwest::Client,
}

impl StreamCache {
    pub fn new(dir: PathBuf, http: reqwest::Client) -> StreamCache {
        let _ = std::fs::create_dir_all(&dir);
        StreamCache { dir, http }
    }

    fn file_for(&self, id: &str, source: StreamSource) -> PathBuf {
        self.dir.join(format!("{}.{}", safe_name(id), source.name()))
    }

    pub fn find(&self, id: &str) -> Option<(PathBuf, StreamSource)> {
        for source in [StreamSource::Local, StreamSource::YtDlp, StreamSource::Saavn, StreamSource::Spotify] {
            let p = self.file_for(id, source);
            if p.is_file() {
                return Some((p, source));
            }
        }
        None
    }

    /// A saved copy of `id` that would not play.
    pub fn remove_cached(&self, id: &str, file: &Path) {
        if self.find(id).map(|(p, _)| p) == Some(file.to_path_buf()) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Marks `path` just-played so trim takes others first.
    pub fn touch(path: &Path) {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }

    pub async fn store(&self, id: &str, stream: &Stream) -> Result<(), String> {
        if self.find(id).is_some() {
            return Ok(());
        }
        if stream.temporary || stream.source == StreamSource::Spotify {
            // Never keep a stand-in or a Spotify preview as a "complete" song.
            return Err("refusing to cache a temporary stream".to_string());
        }
        let n = PART_COUNTER.fetch_add(1, Ordering::Relaxed);
        let part = self.dir.join(format!("song-{}-{}.part", std::process::id(), n));
        let result = save_stream(&self.http, stream, &part, Some(MAX_SONG_BYTES), None).await;
        let meta = match result {
            Ok(m) => m,
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
        };
        let len = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if len == 0 || (meta.total.map(|t| t > 0).unwrap_or(false) && Some(len) != meta.total) {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "Cut off at {len} of {} bytes",
                meta.total.map(|t| t.to_string()).unwrap_or_else(|| "?".to_string())
            ));
        }
        let target = self.file_for(id, stream.source);
        if let Err(e) = std::fs::rename(&part, &target) {
            let _ = std::fs::remove_file(&part);
            return Err(format!("io error: {e}"));
        }
        log::info("StreamCache", &format!("Saved {id} ahead ({} KB)", len / 1024));
        self.trim();
        Ok(())
    }

    /// Oldest first until under the limit; `.part` files left by a crash go too.
    pub fn trim(&self) {
        trim_dir(&self.dir, MAX_BYTES);
    }

    pub fn clear(&self) {
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    pub fn stats(&self) -> (u64, u64) {
        let mut bytes = 0u64;
        let mut files = 0u64;
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() && !p.to_string_lossy().ends_with(".part") {
                    if let Ok(m) = e.metadata() {
                        bytes += m.len();
                        files += 1;
                    }
                }
            }
        }
        (bytes, files)
    }
}

pub fn trim_dir(folder: &Path, max_bytes: u64) {
    let entries: Vec<PathBuf> = match std::fs::read_dir(folder) {
        Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
        Err(_) => return,
    };
    let now_ms = util::now_ms();
    let mut sized: Vec<(PathBuf, u64, i64)> = Vec::new();
    for p in &entries {
        let meta = match std::fs::metadata(p) {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let modified_ms = mtime_ms(&meta);
        if p.to_string_lossy().ends_with(".part") {
            if now_ms - modified_ms > 60 * 60 * 1000 {
                let _ = std::fs::remove_file(p);
            }
            continue;
        }
        sized.push((p.clone(), meta.len(), modified_ms));
    }
    let mut size: u64 = sized.iter().map(|s| s.1).sum();
    sized.sort_by_key(|s| s.2);
    for (p, len, _) in sized {
        if size <= max_bytes {
            return;
        }
        // Only count it as freed when the delete worked (the player may hold the file open).
        if std::fs::remove_file(&p).is_ok() {
            size -= len;
        }
    }
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    match meta.modified() {
        Ok(t) => match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_millis() as i64,
            Err(_) => 0,
        },
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_length_rules() {
        assert_eq!(stream_length_from(206, Some("bytes 0-99/12345"), Some(100)), Some(12345));
        assert_eq!(stream_length_from(206, Some("bytes 0-99/*"), Some(100)), None);
        assert_eq!(stream_length_from(206, None, Some(100)), None); // never the piece length
        assert_eq!(stream_length_from(200, None, Some(777)), Some(777));
        assert_eq!(stream_length_from(200, None, Some(0)), None);
        assert_eq!(stream_length_from(200, None, None), None);
    }

    #[tokio::test]
    async fn chunked_body_without_length_is_capped_while_writing() {
        // Regression: the per-song cap was only checked against Content-Length,
        // so a chunked (length-less) reply could write unboundedly to disk.
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req = [0u8; 1024];
                let _ = sock.read(&mut req).await;
                let payload = vec![b'x'; 4096];
                let mut resp = String::from("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nTransfer-Encoding: chunked\r\n\r\n")
                    .into_bytes();
                resp.extend_from_slice(format!("{:x}\r\n", payload.len()).as_bytes());
                resp.extend_from_slice(&payload);
                resp.extend_from_slice(b"\r\n0\r\n\r\n");
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
            }
        });
        let dir = std::env::temp_dir().join(format!("k4-streamcap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("out.part");
        let stream = Stream::new(format!("http://127.0.0.1:{port}/song"), StreamSource::Saavn);
        let result = save_stream(&reqwest::Client::new(), &stream, &dest, Some(1024), None).await;
        let err = result.expect_err("oversized chunked body must be refused");
        assert!(err.contains("too large"), "unexpected error: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trim_evicts_oldest_first_and_stale_parts() {
        let dir = std::env::temp_dir().join(format!("k4-trim-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mk = |name: &str, bytes: usize, age_secs: u64| {
            let p = dir.join(name);
            std::fs::write(&p, vec![7u8; bytes]).expect("write");
            let f = std::fs::OpenOptions::new().write(true).open(&p).expect("open");
            let _ = f.set_modified(std::time::SystemTime::now() - Duration::from_secs(age_secs));
        };
        mk("old.bin", 100, 300);
        mk("mid.bin", 100, 200);
        mk("new.bin", 100, 100);
        mk("stale.part", 50, 7200);
        mk("fresh.part", 50, 10);
        trim_dir(&dir, 250);
        assert!(!dir.join("old.bin").exists(), "oldest evicted first");
        assert!(dir.join("mid.bin").exists());
        assert!(dir.join("new.bin").exists());
        assert!(!dir.join("stale.part").exists(), "stale part swept");
        assert!(dir.join("fresh.part").exists(), "fresh part kept");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
