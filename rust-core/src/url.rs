//! URL/HTML chores copied from Tauri `util.rs` (the pure parts only: the
//! lock helpers and `now_ms` stay behind — time is an input in k4-core).

/// Split `scheme://[user@]host[:port]/path?query#frag` without a URL crate.
/// `host` is lowercased and port-free; `rest` is path+query+frag verbatim.
///
/// Tightened vs the Tauri original: an empty scheme or an empty host is
/// rejected (the original returned `Some` with empty strings, which every
/// trust-rule caller then had to re-check), and a bracketed IPv6 host keeps
/// its colons (the original split on the last `:` and mangled `[::1]`).
///
/// Adversarial tightening (final sweep): malformed bracketed hosts
/// (unclosed `[`, junk after `]`, empty `[]`), bracket/colon characters in
/// a bare host, hosts with empty labels (`.scdn.co`, `a..b`) or `%`/control
/// bytes, and non-numeric/overflowing ports all reject the whole URL
/// (`None`) instead of yielding a host a trust-rule caller might accept —
/// previously `https://[p.scdn.co/x` and `https://p.scdn.co:notaport/x`
/// passed `is_scdn_url`. An empty port (`host:/x`) is kept as `None`
/// (RFC 3986 default-port semantics).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlParts {
    pub scheme: String,
    pub host: String,
    pub has_userinfo: bool,
    pub port: Option<u16>,
    pub rest: String,
}

/// Strict port parse: empty means absent, digits-only u16 otherwise.
/// `None` (the outer one) rejects the whole URL.
fn parse_port(p: &str) -> Option<Option<u16>> {
    if p.is_empty() {
        return Some(None);
    }
    if !p.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    p.parse::<u16>().ok().map(Some)
}

pub fn parse_url(url: &str) -> Option<UrlParts> {
    let (scheme, after) = url.split_once("://")?;
    // RFC 3986 scheme: ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ).
    if !scheme
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic())
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let authority_end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let authority = &after[..authority_end];
    let rest = after[authority_end..].to_string();
    let (hostport, has_userinfo) = match authority.rfind('@') {
        Some(at) => (&authority[at + 1..], true),
        None => (authority, false),
    };
    let (host, port) = if let Some(stripped) = hostport.strip_prefix('[') {
        // Bracketed IPv6: host runs to ']', an optional ":port" may follow.
        let end = stripped.find(']')?;
        if end == 0 {
            return None; // empty "[]" host
        }
        let host = &hostport[..end + 2];
        let tail = &hostport[end + 2..];
        let port = match tail.strip_prefix(':') {
            Some(p) => parse_port(p)?,
            None if tail.is_empty() => None,
            None => return None, // junk after ']'
        };
        (host, port)
    } else {
        if hostport.contains(['[', ']']) {
            return None;
        }
        match hostport.rfind(':') {
            Some(colon) => {
                let host = &hostport[..colon];
                if host.contains(':') {
                    return None; // bare host with colons is not IPv6 syntax
                }
                (host, parse_port(&hostport[colon + 1..])?)
            }
            None => (hostport, None),
        }
    };
    if host.is_empty()
        || host.starts_with('.')
        || host.contains("..")
        || host.bytes().any(|b| b <= b' ' || b == 0x7f || b == b'%')
    {
        return None;
    }
    Some(UrlParts {
        scheme: scheme.to_ascii_lowercase(),
        host: host.to_ascii_lowercase(),
        has_userinfo,
        port,
        rest,
    })
}

/// Percent-encode a query component (space becomes %20), Tauri semantics.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Minimal percent-decoding for query values (`+` is a space, invalid `%XX`
/// sequences stay literal), Tauri semantics.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            match u8::from_str_radix(hex, 16) {
                Ok(v) => {
                    out.push(v);
                    i += 3;
                }
                Err(_) => {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// HTML entity unescape in the Kotlin order (`&amp;` first, so `&amp;quot;`
/// becomes `"` — same as before).
pub fn html_unescape(t: &str) -> String {
    t.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Does `haystack` contain `word` bounded by non-alphanumerics (or edges)?
/// (`\bword\b` without regex.) Caller passes an already-lowercased haystack.
pub fn contains_word(haystack_lower: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    for (idx, _) in haystack_lower.match_indices(word) {
        let before_ok = idx == 0
            || !haystack_lower[..idx]
                .chars()
                .next_back()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        let after_idx = idx + word.len();
        let after_ok = after_idx >= haystack_lower.len()
            || !haystack_lower[after_idx..]
                .chars()
                .next()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_round_trip() {
        // Tauri util tests.
        assert_eq!(percent_encode("a b&c"), "a%20b%26c");
        assert_eq!(percent_decode("a+b%26c"), "a b&c");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn percent_decode_edges() {
        assert_eq!(percent_decode("%2"), "%2");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%41%42"), "AB");
        assert_eq!(percent_decode(""), "");
        assert_eq!(percent_encode(""), "");
        assert_eq!(percent_encode("~ok-._"), "~ok-._");
        // A decoded byte that is not valid UTF-8 becomes U+FFFD, never a panic.
        assert_eq!(percent_decode("%FF"), "\u{FFFD}");
    }

    #[test]
    fn url_parts_split() {
        // Tauri util test.
        let p = parse_url("https://user@Example.COM:8443/p?q=1").expect("parse");
        assert_eq!(p.scheme, "https");
        assert_eq!(p.host, "example.com");
        assert!(p.has_userinfo);
        assert_eq!(p.port, Some(8443));
        assert_eq!(p.rest, "/p?q=1");
    }

    #[test]
    fn url_parse_edges() {
        assert_eq!(parse_url("notaurl"), None);
        assert_eq!(parse_url("https://"), None);
        assert_eq!(parse_url("://host/x"), None);
        assert_eq!(parse_url("ht tp://host/x"), None);
        let bare = parse_url("https://example.com").expect("bare host");
        assert_eq!(bare.host, "example.com");
        assert_eq!(bare.rest, "");
        assert_eq!(bare.port, None);
        assert!(!bare.has_userinfo);
        // Final-sweep tightening: a bad port rejects the URL outright
        // (was tolerated as port=None, which trust callers read as default).
        assert_eq!(parse_url("https://example.com:notaport/x"), None);
        assert_eq!(parse_url("https://example.com:99999/x"), None, "port overflow");
        assert_eq!(parse_url("https://example.com:+443/x"), None, "signed port");
        assert_eq!(parse_url("https://example.com:44x3/x"), None);
        let empty_port = parse_url("https://example.com:/x").expect("empty port = default");
        assert_eq!(empty_port.host, "example.com");
        assert_eq!(empty_port.port, None);
        assert_eq!(parse_url("1https://example.com/x"), None, "scheme must start ALPHA");
        assert_eq!(parse_url("https://.example.com/x"), None, "leading-dot host");
        assert_eq!(parse_url("https://a..example.com/x"), None, "empty label");
        assert_eq!(parse_url("https://exa mple.com/x"), None, "space in host");
        assert_eq!(parse_url("https://%65xample.com/x"), None, "percent in host");
        assert_eq!(parse_url("https://example.com:443:443/x"), None, "colon in bare host");
    }

    #[test]
    fn url_bracket_hosts_must_be_well_formed() {
        assert_eq!(parse_url("https://[p.scdn.co/x.mp3"), None, "unclosed bracket");
        assert_eq!(parse_url("https://[]/x"), None, "empty bracket host");
        assert_eq!(parse_url("https://[::1]junk/x"), None, "junk after ']'");
        assert_eq!(parse_url("https://[::1]:notaport/x"), None, "bad bracket port");
        assert_eq!(parse_url("https://foo[bar/x"), None, "bracket inside bare host");
        let p = parse_url("https://[2001:db8::1]:443/x").expect("good ipv6");
        assert_eq!(p.host, "[2001:db8::1]");
        assert_eq!(p.port, Some(443));
        // Hostile-input sweep: none of these may panic or parse as a host.
        for junk in [
            "https://[",
            "https://[]:443/",
            "https://[::1",
            "https://user@[::1]:99999999999999999999/",
            "://",
            "https://@/",
            "https://@@/",
            "h\u{0}ttps://example.com/",
            "https://exa\u{2603}mple.com/",
        ] {
            let _ = parse_url(junk);
            let _ = percent_decode(junk);
            let _ = percent_encode(junk);
            let _ = html_unescape(junk);
        }
        // Percent-decode edges never panic and stay literal on bad hex.
        for junk in ["%", "%1", "%zz", "%1z", "a%", "%%41", "%c3%28", "%e2%98"] {
            let _ = percent_decode(junk);
        }
        assert_eq!(percent_decode("%%41"), "%A");
    }

    #[test]
    fn url_ipv6_host_keeps_colons() {
        let p = parse_url("https://[2001:db8::1]:8443/x").expect("ipv6");
        assert_eq!(p.host, "[2001:db8::1]");
        assert_eq!(p.port, Some(8443));
        let p2 = parse_url("https://[2001:db8::1]/x").expect("ipv6 no port");
        assert_eq!(p2.host, "[2001:db8::1]");
        assert_eq!(p2.port, None);
    }

    #[test]
    fn word_bounds() {
        // Tauri util test.
        assert!(contains_word("a live version", "live"));
        assert!(!contains_word("alive", "live"));
        assert!(contains_word("sped up!", "sped up"));
    }

    #[test]
    fn html_unescape_order() {
        assert_eq!(html_unescape("&amp;quot;"), "\"");
        assert_eq!(html_unescape("Tom &amp; Jerry &lt;3 &#039;hi&#039;"), "Tom & Jerry <3 'hi'");
        assert_eq!(html_unescape("plain"), "plain");
    }
}
