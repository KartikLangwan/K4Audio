//! libmpv playback over direct FFI (port of `player/Mpv.kt`): the `libmpv-2.dll` is loaded
//! lazily on a background thread (it is big; the window must not wait), events arrive on a
//! dedicated thread through a channel. Same mpv options as Kotlin (audio-only, 8 MiB ahead, 4 MiB behind
//! both ways, ranged "curl" requests so YouTube does not throttle one long download).

use crate::paths::AppPaths;
use crate::util;
use crate::log;
use serde::Serialize;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, Mutex, RwLock};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub enum MpvEventMsg {
    Position(f64),
    Duration(f64),
    Paused(bool),
    Buffering(bool),
    Loaded,
    Ended(Option<String>),
    Log { level: String, text: String },
}

const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const EVENT_SHUTDOWN: c_int = 1;
const EVENT_LOG_MESSAGE: c_int = 2;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const EVENT_PROPERTY_CHANGE: c_int = 22;
const END_EOF: c_int = 0;
const END_ERROR: c_int = 4;
const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct MpvLogMessage {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
    log_level: c_int,
}

#[repr(C)]
struct MpvProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

type FnCreate = unsafe extern "C" fn() -> *mut c_void;
type FnInitialize = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnTerminate = unsafe extern "C" fn(*mut c_void);
type FnSetOption = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnSetPropStr = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnGetProp = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type FnGetPropStr = unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char;
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnCommand = unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int;
type FnObserve = unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut c_void, f64) -> *mut MpvEvent;
type FnWakeup = unsafe extern "C" fn(*mut c_void);
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnRequestLog = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;

struct Lib {
    create: FnCreate,
    initialize: FnInitialize,
    terminate_destroy: FnTerminate,
    set_option_string: FnSetOption,
    set_property_string: FnSetPropStr,
    get_property: FnGetProp,
    get_property_string: FnGetPropStr,
    free: FnFree,
    command: FnCommand,
    observe_property: FnObserve,
    wait_event: FnWaitEvent,
    wakeup: FnWakeup,
    error_string: FnErrorString,
    request_log_messages: FnRequestLog,
    // Drops last: the DLL must stay loaded while any copied fn pointer could run.
    _lib: libloading::Library,
}

impl Lib {
    fn load(paths: &AppPaths) -> Result<Lib, String> {
        let library = unsafe {
            match paths.find_tool("libmpv-2.dll") {
                Some(p) => libloading::Library::new(&p).map_err(|e| format!("load libmpv-2.dll at {}: {e}", p.display()))?,
                None => libloading::Library::new("libmpv-2.dll").map_err(|e| format!("load libmpv-2.dll: {e}"))?,
            }
        };
        macro_rules! sym {
            ($name:expr, $t:ty) => {
                match unsafe { library.get::<$t>($name.as_bytes()) } {
                    Ok(s) => *s,
                    Err(e) => return Err(format!("symbol {name}: {e}", name = $name)),
                }
            };
        }
        Ok(Lib {
            create: sym!("mpv_create", FnCreate),
            initialize: sym!("mpv_initialize", FnInitialize),
            terminate_destroy: sym!("mpv_terminate_destroy", FnTerminate),
            set_option_string: sym!("mpv_set_option_string", FnSetOption),
            set_property_string: sym!("mpv_set_property_string", FnSetPropStr),
            get_property: sym!("mpv_get_property", FnGetProp),
            get_property_string: sym!("mpv_get_property_string", FnGetPropStr),
            free: sym!("mpv_free", FnFree),
            command: sym!("mpv_command", FnCommand),
            observe_property: sym!("mpv_observe_property", FnObserve),
            wait_event: sym!("mpv_wait_event", FnWaitEvent),
            wakeup: sym!("mpv_wakeup", FnWakeup),
            error_string: sym!("mpv_error_string", FnErrorString),
            request_log_messages: sym!("mpv_request_log_messages", FnRequestLog),
            _lib: library,
        })
    }

    fn error_text(&self, code: c_int) -> String {
        unsafe {
            let p = (self.error_string)(code);
            if p.is_null() {
                return format!("mpv error {code}");
            }
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

struct Started {
    ctx: usize,
    lib: Arc<Lib>,
}

/// Outcome of the background mpv-start thread: the started player plus its event thread.
type StartOutcome = Result<(Started, std::thread::JoinHandle<()>), String>;

pub struct Mpv {
    starting: Mutex<Option<std::thread::JoinHandle<StartOutcome>>>,
    events_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    started: Mutex<Option<Arc<Started>>>,
    failure: Mutex<Option<String>>,
    closed: Arc<AtomicBool>,
    listener: Arc<Mutex<Option<mpsc::Sender<MpvEventMsg>>>>,
    load_lock: Mutex<()>,
    /// Serialises ensure_started joiners (see ensure_started).
    start_lock: Mutex<()>,
    /// Read-held by every FFI call, write-held only by close() around
    /// mpv_terminate_destroy, so no call can run on a destroyed handle.
    ops: RwLock<()>,
}

impl Mpv {
    /// Starts loading libmpv on a background thread; the first call that needs it waits there.
    pub fn new(paths: Arc<AppPaths>) -> Mpv {
        let listener: Arc<Mutex<Option<mpsc::Sender<MpvEventMsg>>>> = Arc::new(Mutex::new(None));
        let listener_start = listener.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let closed_start = closed.clone();
        let handle = std::thread::Builder::new()
            .name("mpv-start".to_string())
            .spawn(move || {
                let started_at = std::time::Instant::now();
                let result = start_inner(&paths, listener_start, closed_start);
                match &result {
                    Ok(_) => log::info("mpv", &format!("Ready in {}ms", started_at.elapsed().as_millis())),
                    Err(e) => log::warn("mpv", &format!("Could not start the player: {e}")),
                }
                result
            });
        let (starting, failure) = match handle {
            Ok(h) => (Some(h), None),
            Err(e) => {
                log::warn("mpv", &format!("Could not spawn the mpv-start thread: {e}"));
                (None, Some(format!("could not spawn the mpv-start thread: {e}")))
            }
        };
        Mpv {
            starting: Mutex::new(starting),
            events_handle: Mutex::new(None),
            started: Mutex::new(None),
            failure: Mutex::new(failure),
            closed,
            listener,
            load_lock: Mutex::new(()),
            start_lock: Mutex::new(()),
            ops: RwLock::new(()),
        }
    }

    pub fn set_listener(&self, tx: mpsc::Sender<MpvEventMsg>) {
        *util::lock(&self.listener) = Some(tx);
    }

    pub fn dll_available(&self, paths: &AppPaths) -> bool {
        paths.find_tool("libmpv-2.dll").is_some()
    }

    pub fn failure(&self) -> Option<String> {
        util::lock(&self.failure).clone()
    }

    /// Joins the start thread on first use (Kotlin `withHandle`); Err carries the failure text.
    /// Concurrent first callers serialise on `start_lock`: the old take-then-join
    /// let every loser see `starting == None` and fail with "mpv not started"
    /// while the winner was still loading the DLL (spurious load failures and
    /// silently dropped volume/device settings at startup).
    fn ensure_started(&self) -> Result<Arc<Started>, String> {
        if let Some(s) = util::lock(&self.started).clone() {
            return Ok(s);
        }
        let _start_guard = util::lock(&self.start_lock);
        if let Some(s) = util::lock(&self.started).clone() {
            return Ok(s);
        }
        let handle = util::lock(&self.starting).take();
        let result = match handle {
            Some(h) => match h.join() {
                Ok(r) => r,
                Err(_) => Err("mpv start thread panicked".to_string()),
            },
            None => Err(util::lock(&self.failure).clone().unwrap_or_else(|| "mpv not started".to_string())),
        };
        match result {
            Ok((started, events)) => {
                *util::lock(&self.events_handle) = Some(events);
                let arc = Arc::new(started);
                *util::lock(&self.started) = Some(arc.clone());
                Ok(arc)
            }
            Err(e) => {
                *util::lock(&self.failure) = Some(e.clone());
                Err(e)
            }
        }
    }

    fn with_started<T>(&self, fallback: T, f: impl FnOnce(&Started) -> T) -> T {
        match self.ensure_started() {
            Ok(s) => {
                // Read lock held across the FFI call; close() takes the write
                // lock to destroy the handle, and the closed check happens
                // inside the lock, so no call can slip onto a destroyed ctx.
                let _ops = util::rw_read(&self.ops);
                if self.closed.load(std::sync::atomic::Ordering::SeqCst) {
                    fallback
                } else {
                    f(&s)
                }
            }
            Err(_) => fallback,
        }
    }

    fn mpv_error(&self, code: c_int) -> String {
        self.with_started(format!("mpv error {code}"), |s| s.lib.error_text(code))
    }

    fn cstr(s: &str) -> Result<CString, String> {
        CString::new(s).map_err(|_| "string contains a NUL byte".to_string())
    }

    fn set_prop(&self, name: &str, value: &str) {
        self.with_started((), |s| {
            if let (Ok(n), Ok(v)) = (Self::cstr(name), Self::cstr(value)) {
                unsafe {
                    (s.lib.set_property_string)(s.ctx as *mut c_void, n.as_ptr(), v.as_ptr());
                }
            }
        });
    }

    /// mpv_command result code (<0 on error; -1 when the call never ran, e.g.
    /// a NUL byte in an argument — load() must not report success for those).
    fn command(&self, args: &[&str]) -> c_int {
        self.with_started(-1, |s| {
            let mut owned: Vec<CString> = Vec::with_capacity(args.len());
            for a in args {
                match Self::cstr(a) {
                    Ok(c) => owned.push(c),
                    Err(_) => return -1,
                }
            }
            let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            unsafe { (s.lib.command)(s.ctx as *mut c_void, ptrs.as_ptr()) }
        })
    }

    /// Plays `url` from `start_seconds`, with per-file HTTP headers (yt-dlp streams need them).
    pub fn load(&self, url: &str, start_seconds: f64, headers: &std::collections::BTreeMap<String, String>) -> Result<(), String> {
        let _guard = util::lock(&self.load_lock);
        let _started = self.ensure_started()?;
        if self.closed.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("player is closed".to_string());
        }
        self.command(&["change-list", "http-header-fields", "clr", ""]);
        let ua = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("User-Agent"))
            .map(|(_, v)| v.as_str())
            .unwrap_or(DEFAULT_USER_AGENT);
        self.set_prop("user-agent", ua);
        for (key, value) in headers {
            if key.eq_ignore_ascii_case("User-Agent") {
                continue;
            }
            self.command(&["change-list", "http-header-fields", "append", &format!("{key}: {value}")]);
        }
        let start = if start_seconds.is_finite() && start_seconds > 0.5 {
            start_seconds
        } else {
            0.0
        };
        let options = if start > 0.5 {
            format!("start={start:.2}")
        } else {
            String::new()
        };
        // The old code ignored mpv_command's result: a NUL in the URL or a
        // rejected loadfile returned Ok and the player hung in "buffering".
        let rc = self.command(&["loadfile", url, "replace", "-1", &options]);
        if rc < 0 {
            return Err(self.mpv_error(rc));
        }
        Ok(())
    }

    pub fn stop(&self) {
        self.command(&["stop"]);
    }

    pub fn seek(&self, seconds: f64) {
        self.command(&["seek", &format!("{seconds:.3}"), "absolute"]);
    }

    pub fn set_paused(&self, paused: bool) {
        self.set_prop("pause", if paused { "yes" } else { "no" });
    }

    pub fn set_volume(&self, percent: i64) {
        self.set_prop("volume", &percent.clamp(0, 100).to_string());
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_prop("mute", if muted { "yes" } else { "no" });
    }

    pub fn set_speed(&self, speed: f64) {
        self.set_prop("speed", &format!("{speed}"));
    }

    /// Audio filter chain (equalizer, effects, normalization, skip silence). Empty clears it.
    pub fn set_audio_filters(&self, chain: &str) {
        self.set_prop("af", chain);
    }

    pub fn set(&self, name: &str, value: &str) {
        self.set_prop(name, value);
    }

    /// A property as text, or None when unavailable.
    pub fn get_string(&self, name: &str) -> Option<String> {
        self.with_started(None, |s| {
            let n = Self::cstr(name).ok()?;
            let p = unsafe { (s.lib.get_property_string)(s.ctx as *mut c_void, n.as_ptr()) };
            if p.is_null() {
                return None;
            }
            let text = unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() };
            unsafe {
                (s.lib.free)(p as *mut c_void);
            }
            Some(text)
        })
    }

    /// mpv's real pause flag (events only fire on change, so state must not rely on them alone).
    pub fn is_paused(&self) -> bool {
        self.with_started(true, |s| {
            let mut out: c_int = 0;
            let n = match Self::cstr("pause") {
                Ok(n) => n,
                Err(_) => return true,
            };
            let rc = unsafe {
                (s.lib.get_property)(
                    s.ctx as *mut c_void,
                    n.as_ptr(),
                    FORMAT_FLAG,
                    &mut out as *mut c_int as *mut c_void,
                )
            };
            rc < 0 || out != 0
        })
    }

    /// Windows sound outputs (speakers, headphones, Bluetooth…), plus "auto".
    pub fn audio_devices(&self) -> Vec<AudioDevice> {
        let json_text = match self.get_string("audio-device-list") {
            Some(j) => j,
            None => return Vec::new(),
        };
        let value: serde_json::Value = match serde_json::from_str(&json_text) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let arr = match value.as_array() {
            Some(a) => a,
            None => return Vec::new(),
        };
        let mut out = Vec::new();
        for e in arr {
            let name = match e.get("name").and_then(|n| n.as_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            if name != "auto" && !name.starts_with("wasapi/") {
                continue;
            }
            let description = e
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or(&name)
                .to_string();
            out.push(AudioDevice { name, description });
        }
        out
    }

    pub fn set_audio_device(&self, name: &str) {
        self.set_prop("audio-device", name);
    }

    pub fn reload_audio(&self) {
        self.command(&["ao-reload"]);
    }

    /// Stops the event thread before freeing the handle it waits on.
    pub fn close(&self) {
        if self.closed.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        // Join the start thread first (it may still be initialising), serialised
        // with ensure_started so the handle cannot be taken by both paths.
        let started_arc = {
            let _start_guard = util::lock(&self.start_lock);
            let handle = util::lock(&self.starting).take();
            if let Some(h) = handle {
                match h.join() {
                    Ok(Ok((s, events))) => {
                        *util::lock(&self.events_handle) = Some(events);
                        Some(Arc::new(s))
                    }
                    Ok(Err(e)) => {
                        *util::lock(&self.failure) = Some(e);
                        None
                    }
                    Err(_) => None,
                }
            } else {
                util::lock(&self.started).take()
            }
        };
        let started = match started_arc {
            Some(s) => s,
            None => return,
        };
        // Wake the event thread, then join it, then destroy the handle it waits on.
        unsafe {
            (started.lib.wakeup)(started.ctx as *mut c_void);
        }
        if let Some(events) = util::lock(&self.events_handle).take() {
            let _ = events.join();
        }
        // Exclude any in-flight FFI call before destroying the handle.
        {
            let _ops = util::rw_write(&self.ops);
            unsafe {
                (started.lib.terminate_destroy)(started.ctx as *mut c_void);
            }
        }
        *util::lock(&self.started) = None;
    }
}

fn start_inner(
    paths: &AppPaths,
    listener: Arc<Mutex<Option<mpsc::Sender<MpvEventMsg>>>>,
    closed: Arc<AtomicBool>,
) -> Result<(Started, std::thread::JoinHandle<()>), String> {
    let lib = Arc::new(Lib::load(paths)?);
    let ctx = unsafe { (lib.create)() };
    if ctx.is_null() {
        return Err("mpv_create failed".to_string());
    }
    let ctx_usize = ctx as usize;
    let options: [(&str, &str); 17] = [
        ("vid", "no"),
        ("video", "no"),
        ("audio-display", "no"),
        ("ytdl", "no"),
        ("terminal", "no"),
        ("input-default-bindings", "no"),
        ("idle", "yes"),
        ("keep-open", "no"),
        ("cache", "yes"),
        ("demuxer-max-bytes", "8MiB"),
        ("demuxer-max-back-bytes", "4MiB"),
        ("cache-pause-wait", "0.5"),
        ("network-timeout", "15"),
        ("audio-client-name", "K4 Audio"),
        ("volume-max", "100"),
        ("gapless-audio", "weak"),
        // YouTube throttles one long download; ranged requests arrive at full speed.
        ("curl-max-request-size", "1MiB"),
    ];
    for (name, value) in options {
        if let (Ok(n), Ok(v)) = (Mpv::cstr(name), Mpv::cstr(value)) {
            unsafe {
                (lib.set_option_string)(ctx, n.as_ptr(), v.as_ptr());
            }
        }
    }
    let initialized = unsafe { (lib.initialize)(ctx) };
    if initialized < 0 {
        let text = lib.error_text(initialized);
        unsafe {
            (lib.terminate_destroy)(ctx);
        }
        return Err(format!("mpv_initialize failed: {text}"));
    }
    let log_level = std::env::var("K4_MPV_LOG").unwrap_or_else(|_| "warn".to_string());
    if let Ok(lvl) = Mpv::cstr(&log_level) {
        unsafe {
            (lib.request_log_messages)(ctx, lvl.as_ptr());
        }
    }
    for (userdata, name, format) in [
        (1u64, "time-pos", FORMAT_DOUBLE),
        (2u64, "duration", FORMAT_DOUBLE),
        (3u64, "pause", FORMAT_FLAG),
        (4u64, "paused-for-cache", FORMAT_FLAG),
    ] {
        if let Ok(n) = Mpv::cstr(name) {
            unsafe {
                (lib.observe_property)(ctx, userdata, n.as_ptr(), format);
            }
        }
    }
    let lib_clone = lib.clone();
    let events = match std::thread::Builder::new()
        .name("mpv-events".to_string())
        .spawn(move || event_loop(lib_clone, ctx_usize, listener, closed))
    {
        Ok(h) => h,
        Err(e) => {
            // Never leak an initialised ctx on this path.
            unsafe {
                (lib.terminate_destroy)(ctx);
            }
            return Err(format!("spawn mpv-events thread: {e}"));
        }
    };
    Ok((
        Started {
            ctx: ctx_usize,
            lib,
        },
        events,
    ))
}

fn event_loop(lib: Arc<Lib>, ctx_usize: usize, listener: Arc<Mutex<Option<mpsc::Sender<MpvEventMsg>>>>, closed: Arc<AtomicBool>) {
    let ctx = ctx_usize as *mut c_void;
    let send = |msg: MpvEventMsg| {
        let tx = util::lock(&listener).clone();
        if let Some(tx) = tx {
            let _ = tx.send(msg);
        }
    };
    loop {
        let ev_ptr = unsafe { (lib.wait_event)(ctx, -1.0) };
        if ev_ptr.is_null() {
            // mpv_wakeup surfaces as a null/NONE return. The old loop always
            // re-blocked in wait_event, so close()'s join-before-terminate
            // could hang forever; exit once closed, and never busy-spin.
            if closed.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        // Copy everything we need before the next wait (mpv owns this memory).
        let (event_id, data) = unsafe {
            let ev = &*ev_ptr;
            (ev.event_id, ev.data)
        };
        if event_id == 0 && closed.load(std::sync::atomic::Ordering::SeqCst) {
            return; // MPV_EVENT_NONE from the close() wakeup
        }
        match event_id {
            EVENT_SHUTDOWN => return,
            EVENT_LOG_MESSAGE => {
                if !data.is_null() {
                    let (level, text) = unsafe {
                        let m = &*(data as *const MpvLogMessage);
                        (cstr_lossy(m.level), cstr_lossy(m.text))
                    };
                    log::write(
                        match level.as_str() {
                            "warn" => "W",
                            "error" | "fatal" => "E",
                            _ => "I",
                        },
                        "mpv",
                        text.trim_end(),
                    );
                    if level == "error" && text.to_lowercase().contains("audio device") {
                        send(MpvEventMsg::Log {
                            level: "error".to_string(),
                            text: "audio device".to_string(),
                        });
                    }
                }
            }
            EVENT_FILE_LOADED => send(MpvEventMsg::Loaded),
            EVENT_PLAYBACK_RESTART => send(MpvEventMsg::Buffering(false)),
            EVENT_END_FILE => {
                if !data.is_null() {
                    let end = unsafe { &*(data as *const MpvEndFile) };
                    match end.reason {
                        END_EOF => send(MpvEventMsg::Ended(None)),
                        END_ERROR => send(MpvEventMsg::Ended(Some(lib.error_text(end.error)))),
                        _ => {}
                    }
                }
            }
            EVENT_PROPERTY_CHANGE if !data.is_null() => {
                let prop = unsafe { &*(data as *const MpvProperty) };
                let name = cstr_lossy(prop.name);
                if prop.data.is_null() {
                    continue;
                }
                match name.as_str() {
                    "time-pos" => {
                        let v = unsafe { *(prop.data as *const f64) };
                        send(MpvEventMsg::Position(v));
                    }
                    "duration" => {
                        let v = unsafe { *(prop.data as *const f64) };
                        send(MpvEventMsg::Duration(v));
                    }
                    "pause" => {
                        let v = unsafe { *(prop.data as *const c_int) };
                        send(MpvEventMsg::Paused(v != 0));
                    }
                    "paused-for-cache" => {
                        let v = unsafe { *(prop.data as *const c_int) };
                        send(MpvEventMsg::Buffering(v != 0));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn cstr_lossy(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn concurrent_ensure_started_waiters_share_the_failure() {
        // Regression: concurrent first callers raced take() on the start
        // handle — losers immediately got "mpv not started" while the winner
        // was still joining the (slow DLL-loading) start thread. Serialised
        // on start_lock, every waiter must observe the same real failure.
        let slow = std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            Err("boom".to_string())
        });
        let mpv = Arc::new(Mpv {
            starting: Mutex::new(Some(slow)),
            events_handle: Mutex::new(None),
            started: Mutex::new(None),
            failure: Mutex::new(None),
            closed: Arc::new(AtomicBool::new(false)),
            listener: Arc::new(Mutex::new(None)),
            load_lock: Mutex::new(()),
            start_lock: Mutex::new(()),
            ops: RwLock::new(()),
        });
        let barrier = Arc::new(Barrier::new(8));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let mpv = mpv.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                mpv.ensure_started()
            }));
        }
        for h in handles {
            let result = h.join().expect("waiter thread");
            assert_eq!(result.err().expect("must fail"), "boom", "every waiter sees the real failure");
        }
    }
}
