//! Plain C-ABI surface for JNI (feature `ffi`, off by default).
//!
//! Contract: every string function takes NUL-terminated UTF-8 input and
//! returns a newly allocated NUL-terminated UTF-8 JSON string, or null on
//! any failure (null input, invalid UTF-8, no match, bad JSON). The caller
//! owns the return value and must release it with `k4_free_string` exactly
//! once — never with the C allocator's `free`, never twice, and pointers
//! not returned by a `k4_*` string function must never be passed to it.
//! Input pointers are borrowed only for the duration of the call: they
//! must stay valid, NUL-terminated and UTF-8 while the call runs; nothing
//! here retains them afterwards. All functions are pure/stateless and
//! safe to call concurrently from multiple threads; each returned string
//! is independently owned.
//!
//! Panic posture: inputs are validated before use (the parsers are
//! panic-free on hostile input — see their tests), and every entry point
//! is additionally wrapped in `catch_unwind` (`guard` below) so a panic
//! in an unwind build becomes null/0/-1 instead of crossing the boundary.
//! Caveat: the release profile in Cargo.toml sets `panic = "abort"`, under
//! which `catch_unwind` cannot catch — there, validation is the only
//! defence and a panic would abort the host process. Keep it that way in
//! mind if the profile ever changes for the cdylib.
//!
//! Why JSON strings and not UniFFI: see DESIGN.md. In short — our surface
//! is ~10 scalar/JSON functions, UniFFI is not in the local windows-gnu
//! cargo cache, and this adds zero dependencies.

use crate::matching::{pick_best_match, Candidate};
use crate::resolver::{decide_spotify_race, ResolverPolicy, SourceState, SpotifyRaceState};
use crate::spotify;
use crate::youtube;
use std::ffi::{c_char, c_int, c_longlong};

fn read_arg(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: caller contract is a NUL-terminated UTF-8 string (JNI passes
    // NewStringUTF / GetStringUTFChars data). to_str errors become None.
    let cstr = unsafe { std::ffi::CStr::from_ptr(ptr) };
    cstr.to_str().ok().map(|s| s.to_string())
}

fn pass_string(json: String) -> *mut c_char {
    match std::ffi::CString::new(json) {
        Ok(c) => {
            let raw = c.into_raw();
            // SAFETY: into_raw with default alloc; freed by k4_free_string.
            raw
        }
        Err(_) => std::ptr::null_mut(),
    }
}

fn null_result() -> *mut c_char {
    std::ptr::null_mut()
}

/// Run an FFI body, converting any panic into `fallback` (null/0/-1).
/// See the module docs for the `panic = "abort"` release-profile caveat.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(fallback)
}

fn source_state(code: c_int) -> Option<SourceState> {
    match code {
        0 => Some(SourceState::Pending),
        1 => Some(SourceState::Ready),
        2 => Some(SourceState::Empty),
        3 => Some(SourceState::Failed),
        _ => None,
    }
}

/// Free a string returned by any `k4_*` string function. Null is a no-op.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by a `k4_*` string
/// function and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn k4_free_string(ptr: *mut c_char) {
    guard((), || {
        if ptr.is_null() {
            return;
        }
        // SAFETY: ptr came from pass_string (CString::into_raw) and is freed once.
        unsafe {
            let _ = std::ffi::CString::from_raw(ptr);
        }
    });
}

/// Parse a Spotify link/URI. Returns JSON `{"kind":"track","id":"…"}` or null.
#[no_mangle]
pub extern "C" fn k4_parse_spotify_link(text: *const c_char) -> *mut c_char {
    guard(null_result(), || k4_parse_spotify_link_inner(text))
}

fn k4_parse_spotify_link_inner(text: *const c_char) -> *mut c_char {
    let Some(text) = read_arg(text) else {
        return null_result();
    };
    match spotify::parse_link(&text) {
        Ok(link) => pass_string(
            serde_json::json!({ "kind": link.kind.segment(), "id": link.id }).to_string(),
        ),
        Err(_) => null_result(),
    }
}

/// Parse a Spotify embed page into its collection JSON, or null.
#[no_mangle]
pub extern "C" fn k4_parse_spotify_embed(html: *const c_char) -> *mut c_char {
    guard(null_result(), || k4_parse_spotify_embed_inner(html))
}

fn k4_parse_spotify_embed_inner(html: *const c_char) -> *mut c_char {
    let Some(html) = read_arg(html) else {
        return null_result();
    };
    match spotify::parse_embed(&html) {
        Ok(c) => {
            let songs: Vec<serde_json::Value> = c
                .songs
                .iter()
                .map(|s| {
                    serde_json::json!({
                        "trackId": s.track_id,
                        "id": s.id,
                        "title": s.title,
                        "artist": s.artist,
                        "album": s.album,
                        "durationMs": s.duration_ms,
                        "thumbnailUrl": s.thumbnail_url,
                        "explicit": s.explicit,
                    })
                })
                .collect();
            pass_string(
                serde_json::json!({
                    "name": c.name,
                    "thumbnail": c.thumbnail,
                    "tracks": songs,
                })
                .to_string(),
            )
        }
        Err(_) => null_result(),
    }
}

/// Extract the trusted Spotify preview URL from an embed page, or null.
#[no_mangle]
pub extern "C" fn k4_spotify_preview_url(html: *const c_char) -> *mut c_char {
    guard(null_result(), || k4_spotify_preview_url_inner(html))
}

fn k4_spotify_preview_url_inner(html: *const c_char) -> *mut c_char {
    let Some(html) = read_arg(html) else {
        return null_result();
    };
    match spotify::parse_preview_url(&html) {
        Ok(url) => pass_string(serde_json::json!({ "url": url }).to_string()),
        Err(_) => null_result(),
    }
}

/// 1 when `url` is a trusted Spotify preview CDN URL, else 0.
#[no_mangle]
pub extern "C" fn k4_is_scdn_url(url: *const c_char) -> c_int {
    guard(0, || k4_is_scdn_url_inner(url))
}

fn k4_is_scdn_url_inner(url: *const c_char) -> c_int {
    match read_arg(url) {
        Some(u) => i32::from(spotify::is_scdn_url(&u)),
        None => 0,
    }
}

/// Extract+validate a YouTube video id from a pasted link.
/// Returns JSON `{"videoId":"…"}` or null.
#[no_mangle]
pub extern "C" fn k4_youtube_video_id(text: *const c_char) -> *mut c_char {
    guard(null_result(), || k4_youtube_video_id_inner(text))
}

fn k4_youtube_video_id_inner(text: *const c_char) -> *mut c_char {
    let Some(text) = read_arg(text) else {
        return null_result();
    };
    match youtube::youtube_video_id(&text) {
        Ok(id) => pass_string(serde_json::json!({ "videoId": id }).to_string()),
        Err(_) => null_result(),
    }
}

/// 1 when `id` is a valid 11-char YouTube video id, else 0.
#[no_mangle]
pub extern "C" fn k4_is_valid_youtube_id(id: *const c_char) -> c_int {
    guard(0, || k4_is_valid_youtube_id_inner(id))
}

fn k4_is_valid_youtube_id_inner(id: *const c_char) -> c_int {
    match read_arg(id) {
        Some(s) => i32::from(youtube::is_valid_youtube_id(&s)),
        None => 0,
    }
}

/// "3:45" -> milliseconds. Unparsable -> 0 (never an error, Kotlin parity).
#[no_mangle]
pub extern "C" fn k4_parse_clock_to_ms(text: *const c_char) -> c_longlong {
    guard(0, || k4_parse_clock_to_ms_inner(text))
}

fn k4_parse_clock_to_ms_inner(text: *const c_char) -> c_longlong {
    match read_arg(text) {
        Some(s) => crate::clock::parse_clock_to_ms(&s) as c_longlong,
        None => 0,
    }
}

/// Milliseconds -> "1:05" JSON string `{"duration":"1:05"}`.
#[no_mangle]
pub extern "C" fn k4_format_duration(ms: c_longlong) -> *mut c_char {
    guard(null_result(), || {
        pass_string(serde_json::json!({ "duration": crate::clock::format_duration(ms) }).to_string())
    })
}

/// Pick the candidate that is the wanted song.
/// `candidates_json` is a JSON array of
/// `{"title":…,"artist":…,"durationMs":…|null,"payload":…}`.
/// `duration_ms < 0` means unknown. Returns the winning candidate as JSON,
/// or null when nothing matches (or the JSON is malformed).
#[no_mangle]
pub extern "C" fn k4_pick_best_match(
    title: *const c_char,
    artist: *const c_char,
    duration_ms: c_longlong,
    candidates_json: *const c_char,
) -> *mut c_char {
    guard(null_result(), || {
        k4_pick_best_match_inner(title, artist, duration_ms, candidates_json)
    })
}

fn k4_pick_best_match_inner(
    title: *const c_char,
    artist: *const c_char,
    duration_ms: c_longlong,
    candidates_json: *const c_char,
) -> *mut c_char {
    let (Some(title), Some(artist), Some(json)) = (read_arg(title), read_arg(artist), read_arg(candidates_json)) else {
        return null_result();
    };
    let parsed: Result<Vec<Candidate>, _> = serde_json::from_str::<Vec<serde_json::Value>>(&json).map(|rows| {
        rows.iter()
            .map(|r| Candidate {
                title: r.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                artist: r.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                duration_ms: r.get("durationMs").and_then(|v| v.as_i64()),
                payload: r.get("payload").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            })
            .collect()
    });
    let candidates = match parsed {
        Ok(c) => c,
        Err(_) => return null_result(),
    };
    let wanted = if duration_ms < 0 { None } else { Some(duration_ms) };
    match pick_best_match(&title, &artist, wanted, &candidates) {
        Some(best) => pass_string(
            serde_json::json!({
                "title": best.title,
                "artist": best.artist,
                "durationMs": best.duration_ms,
                "payload": best.payload,
            })
            .to_string(),
        ),
        None => null_result(),
    }
}

/// The Spotify-race decision as an int code (see `RaceDecision::code`):
/// 0 wait, 1 YouTube, 2 JioSaavn, 3 Spotify preview, 4 fail, -1 bad input.
/// Source-state codes: 0 pending, 1 ready, 2 empty, 3 failed.
/// `preview_deadline_ms < 0` means "budget + preview-await window".
#[no_mangle]
pub extern "C" fn k4_decide_spotify_race(
    youtube_code: c_int,
    saavn_code: c_int,
    preview_code: c_int,
    elapsed_ms: c_longlong,
    patient: c_int,
    preview_deadline_ms: c_longlong,
) -> c_int {
    guard(-1, || {
        k4_decide_spotify_race_inner(
            youtube_code,
            saavn_code,
            preview_code,
            elapsed_ms,
            patient,
            preview_deadline_ms,
        )
    })
}

fn k4_decide_spotify_race_inner(
    youtube_code: c_int,
    saavn_code: c_int,
    preview_code: c_int,
    elapsed_ms: c_longlong,
    patient: c_int,
    preview_deadline_ms: c_longlong,
) -> c_int {
    let (Some(youtube), Some(saavn), Some(preview)) =
        (source_state(youtube_code), source_state(saavn_code), source_state(preview_code))
    else {
        return -1;
    };
    if elapsed_ms < 0 {
        return -1;
    }
    let mut state = SpotifyRaceState::new(youtube, saavn, preview, elapsed_ms as u64, patient != 0);
    if preview_deadline_ms >= 0 {
        state.preview_deadline_ms = Some(preview_deadline_ms as u64);
    }
    decide_spotify_race(&ResolverPolicy::default(), &state).code()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    fn c(s: &str) -> *const c_char {
        CString::new(s).expect("test string").into_raw()
    }

    fn take(ptr: *mut c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        // SAFETY: test-owned CString from pass_string; freed below.
        let s = unsafe { CString::from_raw(ptr) }.to_string_lossy().into_owned();
        Some(s)
    }

    #[test]
    fn spotify_link_round_trip() {
        let input = c("https://open.spotify.com/track/0VjIjW4GlUZAMYd2vXMi3b?si=x");
        let out = take(k4_parse_spotify_link(input));
        // SAFETY: input was CString::into_raw in this test.
        unsafe {
            let _ = CString::from_raw(input.cast_mut());
        }
        let out = out.expect("link json");
        assert!(out.contains(r#""kind":"track""#), "got: {out}");
        assert!(out.contains(r#""id":"0VjIjW4GlUZAMYd2vXMi3b""#), "got: {out}");
        assert!(take(k4_parse_spotify_link(std::ptr::null())).is_none());
        let junk = c("https://example.com/nope");
        assert!(take(k4_parse_spotify_link(junk)).is_none());
        unsafe {
            let _ = CString::from_raw(junk.cast_mut());
        }
    }

    #[test]
    fn clock_and_youtube_scalars() {
        let t = c("3:34");
        assert_eq!(k4_parse_clock_to_ms(t), 214_000);
        unsafe {
            let _ = CString::from_raw(t.cast_mut());
        }
        assert_eq!(k4_parse_clock_to_ms(std::ptr::null()), 0);
        let out = take(k4_format_duration(65_000));
        assert_eq!(out.as_deref(), Some(r#"{"duration":"1:05"}"#));
        let id = c("dQw4w9WgXcQ");
        assert_eq!(k4_is_valid_youtube_id(id), 1);
        unsafe {
            let _ = CString::from_raw(id.cast_mut());
        }
        let link = c("https://youtu.be/dQw4w9WgXcQ?si=x");
        assert_eq!(take(k4_youtube_video_id(link)).as_deref(), Some(r#"{"videoId":"dQw4w9WgXcQ"}"#));
        unsafe {
            let _ = CString::from_raw(link.cast_mut());
        }
        let evil = c("https://p.scdn.co:8443/x.mp3");
        assert_eq!(k4_is_scdn_url(evil), 0);
        unsafe {
            let _ = CString::from_raw(evil.cast_mut());
        }
    }

    #[test]
    fn pick_best_match_over_ffi() {
        let title = c("Song");
        let artist = c("Artist");
        let json = c(r#"[{"title":"Song","artist":"Artist","durationMs":205000,"payload":"early"},{"title":"Song","artist":"Artist","durationMs":200000,"payload":"exact"}]"#);
        let out = take(k4_pick_best_match(title, artist, 200_000, json));
        for p in [title, artist, json] {
            unsafe {
                let _ = CString::from_raw(p.cast_mut());
            }
        }
        let out = out.expect("winner");
        assert!(out.contains(r#""payload":"exact""#), "got: {out}");
        let bad = c("{broken");
        let t2 = c("Song");
        assert!(take(k4_pick_best_match(t2, t2, -1, bad)).is_none());
        unsafe {
            let _ = CString::from_raw(bad.cast_mut());
            let _ = CString::from_raw(t2.cast_mut());
        }
    }

    #[test]
    fn race_decision_codes() {
        // youtube ready=1, saavn pending=0, preview pending=0 @100ms -> YouTube (1)
        assert_eq!(k4_decide_spotify_race(1, 0, 0, 100, 0, -1), 1);
        // saavn ready, youtube pending, inside grace -> wait (0)
        assert_eq!(k4_decide_spotify_race(0, 1, 0, 1_000, 0, -1), 0);
        // same after grace -> Saavn (2)
        assert_eq!(k4_decide_spotify_race(0, 1, 0, 2_000, 0, -1), 2);
        // past budget, preview ready, non-patient -> preview (3)
        assert_eq!(k4_decide_spotify_race(1, 1, 1, 7_000, 0, -1), 3);
        // patient never preview -> fail (4)
        assert_eq!(k4_decide_spotify_race(1, 1, 1, 7_000, 1, -1), 4);
        // bad inputs -> -1
        assert_eq!(k4_decide_spotify_race(9, 0, 0, 0, 0, -1), -1);
        assert_eq!(k4_decide_spotify_race(0, 0, 0, -5, 0, -1), -1);
    }

    #[test]
    fn hostile_pointers_and_scalars_never_panic() {
        // Null everywhere.
        assert!(take(k4_parse_spotify_link(std::ptr::null())).is_none());
        assert!(take(k4_parse_spotify_embed(std::ptr::null())).is_none());
        assert!(take(k4_spotify_preview_url(std::ptr::null())).is_none());
        assert!(take(k4_youtube_video_id(std::ptr::null())).is_none());
        assert_eq!(k4_is_scdn_url(std::ptr::null()), 0);
        assert_eq!(k4_is_valid_youtube_id(std::ptr::null()), 0);
        assert_eq!(k4_parse_clock_to_ms(std::ptr::null()), 0);
        assert!(take(k4_pick_best_match(std::ptr::null(), std::ptr::null(), -1, std::ptr::null())).is_none());

        // Non-UTF-8 (0xFF...): string fns null, scalar fns 0.
        let bad: *const c_char = CString::new(vec![0xff_u8, 0xfe]).expect("bytes").into_raw();
        assert!(take(k4_parse_spotify_link(bad)).is_none());
        assert_eq!(k4_is_scdn_url(bad), 0);
        assert_eq!(k4_is_valid_youtube_id(bad), 0);
        assert_eq!(k4_parse_clock_to_ms(bad), 0);
        assert!(take(k4_youtube_video_id(bad)).is_none());
        // SAFETY: `bad` is the CString created above; k4_* only borrowed it.
        unsafe {
            let _ = CString::from_raw(bad.cast_mut());
        }

        // Huge input: linear rejection, no panic.
        let huge = c(&"a".repeat(1_000_000));
        assert!(take(k4_parse_spotify_link(huge)).is_none());
        assert_eq!(k4_parse_clock_to_ms(huge), 0);
        unsafe {
            let _ = CString::from_raw(huge.cast_mut());
        }

        // Extreme scalars.
        assert_eq!(take(k4_format_duration(c_longlong::MIN)).as_deref(), Some(r#"{"duration":"0:00"}"#));
        assert!(take(k4_format_duration(c_longlong::MAX)).is_some());
        assert_eq!(k4_decide_spotify_race(0, 0, 0, c_longlong::MAX, 0, -1), 4);
        assert_eq!(k4_decide_spotify_race(c_int::MIN, 0, 0, 0, 0, -1), -1);
        assert_eq!(k4_decide_spotify_race(0, 0, 0, 0, c_int::MIN, c_longlong::MAX), 0);

        // Deeply nested candidates JSON: serde depth limit -> null, no stack blowup.
        let deep = format!("{}0{}", "[".repeat(10_000), "]".repeat(10_000));
        let t = c("Song");
        let a = c("Artist");
        let dj: *const c_char = CString::new(deep).expect("deep").into_raw();
        assert!(take(k4_pick_best_match(t, a, -1, dj)).is_none());
        unsafe {
            let _ = CString::from_raw(t.cast_mut());
            let _ = CString::from_raw(a.cast_mut());
            let _ = CString::from_raw(dj.cast_mut());
        }

        // Unicode-expansion artist that used to panic in the pure layer.
        let t = c("Song");
        let a = c("İ,");
        let j = c(r#"[{"title":"Song","artist":"İ,","durationMs":null,"payload":"p"}]"#);
        let out = take(k4_pick_best_match(t, a, -1, j));
        assert!(out.is_some(), "İ artist over FFI must not panic");
        unsafe {
            let _ = CString::from_raw(t.cast_mut());
            let _ = CString::from_raw(a.cast_mut());
            let _ = CString::from_raw(j.cast_mut());
        }
    }

    #[test]
    fn returned_string_freed_by_k4_free_string() {
        let input = c("https://youtu.be/dQw4w9WgXcQ");
        let out = k4_youtube_video_id(input);
        assert!(!out.is_null());
        // SAFETY: out was returned by k4_youtube_video_id and is freed once,
        // here (not via CString::from_raw) to prove the ownership pairing.
        unsafe {
            k4_free_string(out);
        }
        unsafe {
            let _ = CString::from_raw(input.cast_mut());
        }
    }

    #[test]
    fn free_null_is_noop() {
        // SAFETY: null is explicitly a no-op for k4_free_string.
        unsafe { k4_free_string(std::ptr::null_mut()) };
    }
}
