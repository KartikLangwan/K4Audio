//! Small shared helpers: lock-poison recovery (no unwrap on any path), URL/HTML chores.
//! Pure URL/HTML logic migrated to `k4_core::url` (stricter: empty scheme/host
//! rejected, IPv6 hosts keep their colons, empty `contains_word` word is false).

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

pub fn rw_read<T>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    match m.read() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

pub fn rw_write<T>(m: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    match m.write() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// Epoch milliseconds (Kotlin `System.currentTimeMillis()`).
pub fn now_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(_) => 0,
    }
}

/// A child process that never flashes a console window (yt-dlp is a console program) and
/// dies with the future that waits for it.
pub fn hidden_command(exe: &std::path::Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

/// Hard cap for catalogue/search/embed HTTP bodies (16 MiB is far above any legit
/// payload here; a hostile/broken server must not be able to OOM the app by
/// streaming an unbounded body into `resp.text()`/`resp.json()`).
pub const MAX_HTTP_BODY: usize = 16 * 1024 * 1024;

/// Reads a response body, refusing it (None) once it exceeds `cap` bytes.
pub async fn body_bytes_capped(mut resp: reqwest::Response, cap: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(bytes)) => {
                if out.len() + bytes.len() > cap {
                    return None;
                }
                out.extend_from_slice(&bytes);
            }
            Ok(None) => return Some(out),
            Err(_) => return None,
        }
    }
}

/// Percent-encode a query component (space becomes %20), via k4-core.
pub fn percent_encode(s: &str) -> String {
    k4_core::url::percent_encode(s)
}

/// Minimal percent-decoding for query values, via k4-core.
pub fn percent_decode(s: &str) -> String {
    k4_core::url::percent_decode(s)
}

/// Split `scheme://[user@]host[:port]/path?query#frag` without a URL crate.
/// Returns (scheme lowercased, host lowercased without port, has_userinfo, port, path+query+frag remainder).
pub struct UrlParts {
    pub scheme: String,
    pub host: String,
    pub has_userinfo: bool,
    pub port: Option<u16>,
    pub rest: String,
}

pub fn parse_url(url: &str) -> Option<UrlParts> {
    let p = k4_core::url::parse_url(url)?;
    Some(UrlParts {
        scheme: p.scheme,
        host: p.host,
        has_userinfo: p.has_userinfo,
        port: p.port,
        rest: p.rest,
    })
}

/// HTML entity unescape in the Kotlin order (&amp; first), via k4-core.
pub fn html_unescape(t: &str) -> String {
    k4_core::url::html_unescape(t)
}

// `contains_word` lives in k4_core::url (empty word is false there).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_round_trip() {
        assert_eq!(percent_encode("a b&c"), "a%20b%26c");
        assert_eq!(percent_decode("a+b%26c"), "a b&c");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn url_parts_split() {
        let p = match parse_url("https://user@Example.COM:8443/p?q=1") {
            Some(p) => p,
            None => panic!("parse"),
        };
        assert_eq!(p.scheme, "https");
        assert_eq!(p.host, "example.com");
        assert!(p.has_userinfo);
        assert_eq!(p.port, Some(8443));
        assert_eq!(p.rest, "/p?q=1");
    }

    #[test]
    fn word_bounds() {
        assert!(k4_core::url::contains_word("a live version", "live"));
        assert!(!k4_core::url::contains_word("alive", "live"));
        assert!(k4_core::url::contains_word("sped up!", "sped up"));
        // Empty word never counts (the old impl matched at every boundary).
        assert!(!k4_core::url::contains_word("a live version", ""));
        assert!(!k4_core::url::contains_word("", ""));
    }

    #[test]
    fn url_parse_is_stricter_than_the_old_one() {
        // Empty scheme/host used to return Some with empty strings.
        assert!(parse_url("https://").is_none());
        assert!(parse_url("://host/x").is_none());
        assert!(parse_url("ht tp://host/x").is_none());
        // Bracketed IPv6 keeps its colons (old impl split on the last ':').
        let p = parse_url("https://[2001:db8::1]:8443/x").expect("ipv6");
        assert_eq!(p.host, "[2001:db8::1]");
        assert_eq!(p.port, Some(8443));
    }

    #[tokio::test]
    async fn body_cap_refuses_oversized_bodies() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn serve_once(body: Vec<u8>) -> u16 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let port = listener.local_addr().expect("addr").port();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut req = [0u8; 1024];
                    let _ = sock.read(&mut req).await;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/plain\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(head.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                    let _ = sock.shutdown().await;
                }
            });
            port
        }
        let client = reqwest::Client::new();
        let small = serve_once(vec![b'x'; 512]).await;
        let resp = client.get(format!("http://127.0.0.1:{small}/")).send().await.expect("get");
        assert_eq!(body_bytes_capped(resp, 1024).await.expect("small body").len(), 512);
        let big = serve_once(vec![b'x'; 4096]).await;
        let resp = client.get(format!("http://127.0.0.1:{big}/")).send().await.expect("get");
        assert!(body_bytes_capped(resp, 1024).await.is_none(), "oversized body must be refused");
    }
}
