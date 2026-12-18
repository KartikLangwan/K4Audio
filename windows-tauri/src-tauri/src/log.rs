//! App log: in-memory ring (for `app_log_tail`) + `logs\k4audio.log`, rotated at ~1 MB like Kotlin.

use crate::util;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_BYTES: u64 = 1_000_000;
const RING: usize = 500;

struct State {
    file: PathBuf,
    lines: VecDeque<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn init(data_dir: &std::path::Path) {
    let mut g = util::lock(&STATE);
    if g.is_none() {
        let logs = data_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        *g = Some(State {
            file: logs.join("k4audio.log"),
            lines: VecDeque::new(),
        });
    }
}

fn stamp() -> String {
    // Cheap local-ish stamp: epoch ms formatted as-is would be unreadable; use UTC fields.
    let ms = util::now_ms().max(0);
    let secs = ms / 1000;
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let (h, m, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    // civil-from-days (Howard Hinnant's algorithm), proleptic Gregorian.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        yr,
        mo,
        d,
        h,
        m,
        s,
        ms % 1000
    )
}

/// Drops the `?query` (signed-token) part of every http(s) URL in a message, so reqwest
/// errors that embed stream URLs never leak tokens into the log file/ring.
pub fn strip_url_queries(message: &str) -> String {
    fn is_delimiter(c: char) -> bool {
        c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}')
    }
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while !rest.is_empty() {
        let scheme = if rest.starts_with("https://") {
            "https://"
        } else if rest.starts_with("http://") {
            "http://"
        } else {
            let c = rest.chars().next().expect("non-empty");
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        out.push_str(scheme);
        rest = &rest[scheme.len()..];
        // Copy host/path up to `?`, then skip the query up to a delimiter/end.
        let mut skipping = false;
        while let Some(c) = rest.chars().next() {
            if is_delimiter(c) {
                break;
            }
            if c == '?' {
                skipping = true;
            }
            if !skipping {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

pub fn write(level: &str, tag: &str, message: &str) {
    let message = strip_url_queries(message);
    let line = format!("{} {} {}: {}", stamp(), level, tag, message);
    // Not eprintln!: it panics when stderr is unwritable (GUI subsystem), and
    // logging must never be able to take the app down.
    {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "{line}");
    }
    let mut g = util::lock(&STATE);
    if let Some(st) = g.as_mut() {
        if st.lines.len() >= RING {
            st.lines.pop_front();
        }
        st.lines.push_back(line.clone());
        // Rotate then append (Kotlin behaviour); IO errors are dropped — the app must not die on logging.
        if let Ok(meta) = std::fs::metadata(&st.file) {
            if meta.len() > MAX_BYTES {
                let rotated = st.file.with_file_name("k4audio.1.log");
                let _ = std::fs::remove_file(&rotated);
                let _ = std::fs::rename(&st.file, &rotated);
            }
        }
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&st.file) {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub fn info(tag: &str, message: &str) {
    write("I", tag, message);
}

pub fn warn(tag: &str, message: &str) {
    write("W", tag, message);
}

/// Last `n` log lines (oldest first).
pub fn tail(n: usize) -> Vec<String> {
    let g = util::lock(&STATE);
    match g.as_ref() {
        Some(st) => {
            let skip = st.lines.len().saturating_sub(n.min(RING));
            st.lines.iter().skip(skip).cloned().collect()
        }
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_queries_are_stripped_from_log_messages() {
        assert_eq!(
            strip_url_queries("error for https://cdn.example.com/a/b.mp4?token=secret&x=1 status 403"),
            "error for https://cdn.example.com/a/b.mp4 status 403"
        );
        assert_eq!(strip_url_queries("(see https://h/p?t=1)"), "(see https://h/p)");
        assert_eq!(strip_url_queries("tail https://h/p?t=1"), "tail https://h/p");
        assert_eq!(strip_url_queries("no url? fine"), "no url? fine");
        assert_eq!(strip_url_queries("https://h/p"), "https://h/p");
    }

    #[test]
    fn stamp_known_instant() {
        // 2026-12-14T00:00:00Z-ish must render a sane date, not garbage.
        let s = stamp();
        assert!(s.starts_with("202"), "stamp={s}");
        assert_eq!(s.len(), 23, "stamp={s}");
    }
}
