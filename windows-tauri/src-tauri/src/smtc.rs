//! Windows System Media Transport Controls (SMTC) — the media session in the volume flyout,
//! on the lock screen, and on Bluetooth/keyboard media keys.
//! Port of `Smtc.kt`: raw COM vtable calls into `combase.dll` (RoInitialize /
//! RoGetActivationFactory / WindowsCreateString), interface slots copied verbatim from the
//! Kotlin code whose slot numbers were read from Windows' own metadata. Anything unavailable
//! leaves the app working without a media session (callers fall back to RegisterHotKey).

use crate::models::Track;
use crate::util;
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Smtc {
    imp: SmtcImp,
    active: Arc<AtomicBool>,
    callback: Arc<dyn Fn(u8) + Send + Sync>,
}

struct SmtcImp {
    inner: Mutex<SmtcInner>,
}

#[derive(Default)]
struct SmtcInner {
    controls: usize,
    controls2: usize,
    updater: usize,
    timeline: usize,
    shown_track_id: Option<String>,
    _handler_keepalive: usize,
    _table_keepalive: usize,
}

impl Smtc {
    pub fn new(callback: Arc<dyn Fn(u8) + Send + Sync>) -> Smtc {
        Smtc {
            imp: SmtcImp {
                inner: Mutex::new(SmtcInner::default()),
            },
            active: Arc::new(AtomicBool::new(false)),
            callback,
        }
    }

    pub fn active_flag(&self) -> Arc<AtomicBool> {
        self.active.clone()
    }

    #[cfg(windows)]
    pub fn attach(&self, hwnd: usize) -> bool {
        imp::attach(&self.imp.inner, hwnd, &self.callback, &self.active)
    }

    #[cfg(not(windows))]
    pub fn attach(&self, _hwnd: usize) -> bool {
        false
    }

    pub fn update(&self, track: Option<&Track>, playing: bool, buffering: bool, duration_seconds: f64, position_seconds: f64) {
        #[cfg(windows)]
        imp::update(&self.imp.inner, track, playing, buffering, duration_seconds, position_seconds);
        #[cfg(not(windows))]
        {
            let _ = (track, playing, buffering, duration_seconds, position_seconds);
        }
    }

    pub fn timeline(&self, duration_seconds: f64, position_seconds: f64) {
        #[cfg(windows)]
        imp::timeline(&self.imp.inner, duration_seconds, position_seconds);
        #[cfg(not(windows))]
        {
            let _ = (duration_seconds, position_seconds);
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::log;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;
    const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;

    const IID_INTEROP: &str = "DDB0472D-C911-4A1F-86D9-DC3D71A95F5A";
    const IID_SMTC: &str = "99FA3FF4-1742-42A6-902E-087D41F965EC";
    const IID_SMTC2: &str = "EA98D2F6-7F3C-4AF2-A586-72889808EFB1";
    const IID_MUSIC2: &str = "00368462-97D3-44B9-B00F-008AFCEFAF18";
    const IID_TIMELINE: &str = "5125316A-C3A2-475B-8507-93534DC88F15";
    const IID_STREAM_REF_STATICS: &str = "857309DC-3FBF-4E7D-986F-EF3B1A07A964";
    const IID_URI_FACTORY: &str = "44A9796F-723E-4FDF-A218-033E75B0C084";
    const IID_HANDLER: &str = "0557E996-7B23-5BAE-AA81-EA0D671143A4";
    const IID_IUNKNOWN: &str = "00000000-0000-0000-C000-000000000046";
    const IID_AGILE: &str = "94EA2B94-E9CC-49E0-C0FF-EE64CA8F5B90";

    const STATUS_CLOSED: i32 = 0;
    const STATUS_CHANGING: i32 = 1;
    const STATUS_PLAYING: i32 = 3;
    const STATUS_PAUSED: i32 = 4;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    fn parse_guid(s: &str) -> Option<Guid> {
        let hex: String = s.chars().filter(|c| *c != '-').collect();
        // ASCII-hex only: slicing a multibyte-containing string at fixed byte
        // offsets below would panic on a non-char-boundary.
        if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let p = |a: usize, b: usize| u32::from_str_radix(&hex[a..b], 16).ok();
        let mut data4 = [0u8; 8];
        for i in 0..8 {
            // data4 is hex chars 16..32 (the old offset 20 read past the end and
            // panicked on every real GUID — SMTC attach could never succeed).
            data4[i] = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16).ok()?;
        }
        Some(Guid {
            data1: p(0, 8)?,
            data2: p(8, 12)? as u16,
            data3: p(12, 16)? as u16,
            data4,
        })
    }

    fn guid_bytes(g: &Guid) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&g.data1.to_le_bytes());
        out[4..6].copy_from_slice(&g.data2.to_le_bytes());
        out[6..8].copy_from_slice(&g.data3.to_le_bytes());
        out[8..16].copy_from_slice(&g.data4);
        out
    }

    type Fn0 = unsafe extern "system" fn(*mut c_void) -> i32;
    type Fn1P = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    type Fn1I = unsafe extern "system" fn(*mut c_void, i32) -> i32;
    type Fn1L = unsafe extern "system" fn(*mut c_void, i64) -> i32;
    type Fn2P = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
    type FnGetForWindow = unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, *mut *mut c_void) -> i32;
    type FnQi = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;

    unsafe fn slot_ptr(obj: usize, slot: usize) -> usize {
        let vtable = *(obj as *const *const usize);
        *vtable.add(slot)
    }

    unsafe fn call0(obj: usize, slot: usize) -> i32 {
        if obj == 0 {
            return E_NOINTERFACE;
        }
        let f: Fn0 = std::mem::transmute(slot_ptr(obj, slot));
        f(obj as *mut c_void)
    }

    unsafe fn put_i32(obj: usize, slot: usize, value: i32) -> i32 {
        if obj == 0 {
            return E_NOINTERFACE;
        }
        let f: Fn1I = std::mem::transmute(slot_ptr(obj, slot));
        f(obj as *mut c_void, value)
    }

    unsafe fn put_i64(obj: usize, slot: usize, value: i64) -> i32 {
        if obj == 0 {
            return E_NOINTERFACE;
        }
        let f: Fn1L = std::mem::transmute(slot_ptr(obj, slot));
        f(obj as *mut c_void, value)
    }

    unsafe fn put_ptr(obj: usize, slot: usize, value: usize) -> i32 {
        if obj == 0 {
            return E_NOINTERFACE;
        }
        let f: Fn1P = std::mem::transmute(slot_ptr(obj, slot));
        f(obj as *mut c_void, value as *mut c_void)
    }

    unsafe fn get_ptr(obj: usize, slot: usize) -> usize {
        if obj == 0 {
            return 0;
        }
        let mut out: *mut c_void = std::ptr::null_mut();
        let f: Fn1P = std::mem::transmute(slot_ptr(obj, slot));
        let _ = f(obj as *mut c_void, &mut out as *mut *mut c_void as *mut c_void);
        out as usize
    }

    unsafe fn qi(obj: usize, guid: &Guid) -> usize {
        if obj == 0 {
            return 0;
        }
        let mut out: *mut c_void = std::ptr::null_mut();
        let f: FnQi = std::mem::transmute(slot_ptr(obj, 0));
        let hr = f(obj as *mut c_void, guid, &mut out);
        if hr == S_OK {
            out as usize
        } else {
            0
        }
    }

    unsafe fn release(obj: usize) {
        if obj != 0 {
            let _ = call0(obj, 2);
        }
    }

    struct Combase {
        _lib: libloading::Library,
        ro_initialize: unsafe extern "system" fn(i32) -> i32,
        ro_get_activation_factory: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        ro_activate_instance: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32,
        create_string: unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32,
        delete_string: unsafe extern "system" fn(*mut c_void) -> i32,
    }

    fn combase() -> Option<&'static Combase> {
        static CELL: OnceLock<Result<Combase, String>> = OnceLock::new();
        let r = CELL.get_or_init(|| {
            let lib = unsafe { libloading::Library::new("combase.dll") }
                .map_err(|e| format!("combase.dll: {e}"))?;
            macro_rules! sym {
                ($name:expr, $t:ty) => {
                    match unsafe { lib.get::<$t>($name.as_bytes()) } {
                        Ok(s) => *s,
                        Err(e) => return Err(format!("symbol {name}: {e}", name = $name)),
                    }
                };
            }
            Ok(Combase {
                ro_initialize: sym!("RoInitialize", unsafe extern "system" fn(i32) -> i32),
                ro_get_activation_factory: sym!(
                    "RoGetActivationFactory",
                    unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32
                ),
                ro_activate_instance: sym!("RoActivateInstance", unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32),
                create_string: sym!("WindowsCreateString", unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32),
                delete_string: sym!("WindowsDeleteString", unsafe extern "system" fn(*mut c_void) -> i32),
                _lib: lib,
            })
        });
        match r {
            Ok(c) => Some(c),
            Err(e) => {
                log::warn("Smtc", &format!("combase unavailable: {e}"));
                None
            }
        }
    }

    thread_local! {
        static RO_INITIALIZED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Lazily RoInitializes the *calling* thread. WinRT activation calls fail on
    /// threads that never initialised an apartment, and `attach()` only runs on the
    /// setup thread — `update()`/`thumbnail()`/`timeline()` run on tokio workers.
    /// S_FALSE (already initialised) and RPC_E_CHANGED_MODE (already initialised with
    /// the other mode) both count as initialised; anything else is retried next call.
    fn ensure_ro_initialized(c: &Combase) {
        RO_INITIALIZED.with(|done| {
            if done.get() {
                return;
            }
            let hr = unsafe { (c.ro_initialize)(1) }; // RO_INIT_MULTITHREADED
            if hr == S_OK || hr == S_FALSE || hr == RPC_E_CHANGED_MODE {
                done.set(true);
            }
        });
    }

    fn warn_factory_once(class_name: &str, hr: i32) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        if !WARNED.swap(true, Ordering::SeqCst) {
            log::warn("Smtc", &format!("Activation factory for {class_name} unavailable (0x{:x})", hr as u32));
        }
    }

    fn hstring(text: &str) -> Option<usize> {
        let c = combase()?;
        ensure_ro_initialized(c);
        let wide: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().collect();
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { (c.create_string)(wide.as_ptr(), wide.len() as u32, &mut out) };
        if hr == S_OK && !out.is_null() {
            Some(out as usize)
        } else {
            None
        }
    }

    fn delete_hstring(h: usize) {
        if h != 0 {
            if let Some(c) = combase() {
                unsafe {
                    (c.delete_string)(h as *mut c_void);
                }
            }
        }
    }

    fn put_hstring(obj: usize, slot: usize, text: &str) -> i32 {
        let h = match hstring(text) {
            Some(h) => h,
            None => return E_NOINTERFACE,
        };
        let hr = unsafe { put_ptr(obj, slot, h) };
        delete_hstring(h);
        hr
    }

    fn factory(class_name: &str, iid: &str) -> usize {
        let c = match combase() {
            Some(c) => c,
            None => return 0,
        };
        ensure_ro_initialized(c);
        let guid = match parse_guid(iid) {
            Some(g) => g,
            None => {
                warn_factory_once(class_name, E_NOINTERFACE);
                return 0;
            }
        };
        let class_id = match hstring(class_name) {
            Some(h) => h,
            None => {
                warn_factory_once(class_name, E_NOINTERFACE);
                return 0;
            }
        };
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { (c.ro_get_activation_factory)(class_id as *mut c_void, &guid, &mut out) };
        delete_hstring(class_id);
        if hr == S_OK && !out.is_null() {
            out as usize
        } else {
            warn_factory_once(class_name, hr);
            0
        }
    }

    fn with_hstring<T>(text: &str, f: impl FnOnce(usize) -> T) -> Option<T> {
        let h = hstring(text)?;
        let r = f(h);
        delete_hstring(h);
        Some(r)
    }

    // ---- the hand-built ButtonPressed handler (Kotlin Smtc.hook) ----

    static CALLBACK: OnceLock<Arc<dyn Fn(u8) + Send + Sync>> = OnceLock::new();
    static ANSWERS: OnceLock<Vec<[u8; 16]>> = OnceLock::new();

    unsafe extern "system" fn handler_qi(self_: *mut c_void, riid: *const u8, out: *mut *mut c_void) -> i32 {
        if out.is_null() || riid.is_null() {
            return E_NOINTERFACE;
        }
        let asked = std::slice::from_raw_parts(riid, 16);
        let ok = ANSWERS
            .get()
            .map(|list| list.iter().any(|g| g.as_slice() == asked))
            .unwrap_or(false);
        if ok {
            *out = self_;
            S_OK
        } else {
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn handler_addref(_self: *mut c_void) -> u32 {
        2
    }

    unsafe extern "system" fn handler_release(_self: *mut c_void) -> u32 {
        1
    }

    unsafe extern "system" fn handler_invoke(_self: *mut c_void, _sender: *mut c_void, args: *mut c_void) -> i32 {
        if args.is_null() {
            return S_OK;
        }
        type FnGetButton = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
        let mut button: i32 = 0;
        let f: FnGetButton = std::mem::transmute(slot_ptr(args as usize, 6));
        let _ = f(args, &mut button);
        if let Some(cb) = CALLBACK.get() {
            cb(button as u8);
        }
        S_OK
    }

    fn hook(controls: usize, callback: &Arc<dyn Fn(u8) + Send + Sync>, keep: &mut (usize, usize)) {
        let _ = CALLBACK.set(callback.clone());
        let _ = ANSWERS.set(
            [IID_IUNKNOWN, IID_AGILE, IID_HANDLER]
                .iter()
                .filter_map(|s| parse_guid(s).map(|g| guid_bytes(&g)))
                .collect(),
        );
        type FnInvoke = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
        type FnQr = unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32;
        type FnRef = unsafe extern "system" fn(*mut c_void) -> u32;
        let qi: FnQr = handler_qi;
        let addref: FnRef = handler_addref;
        let release_: FnRef = handler_release;
        let invoke: FnInvoke = handler_invoke;
        let table = Box::new([
            qi as usize,
            addref as usize,
            release_ as usize,
            invoke as usize,
        ]);
        let table_ptr = Box::leak(table).as_mut_ptr();
        let handler = Box::new([table_ptr as usize]);
        let handler_ptr = Box::leak(handler).as_mut_ptr();
        keep.0 = handler_ptr as usize;
        keep.1 = table_ptr as usize;
        let mut token: u64 = 0;
        type FnAdd = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u64) -> i32;
        let hr = unsafe {
            let f: FnAdd = std::mem::transmute(slot_ptr(controls, 32));
            f(
                controls as *mut c_void,
                handler_ptr as *mut c_void,
                &mut token,
            )
        };
        if hr != S_OK {
            log::warn("Smtc", &format!("Windows refused the button handler (0x{:x})", hr as u32));
        }
    }

    pub fn attach(
        inner: &Mutex<SmtcInner>,
        hwnd: usize,
        callback: &Arc<dyn Fn(u8) + Send + Sync>,
        active: &AtomicBool,
    ) -> bool {
        let mut g = util::lock(inner);
        if g.controls != 0 {
            return active.load(Ordering::SeqCst);
        }
        let c = match combase() {
            Some(c) => c,
            None => return false,
        };
        ensure_ro_initialized(c);
        let factory_obj = factory("Windows.Media.SystemMediaTransportControls", IID_INTEROP);
        if factory_obj == 0 {
            return false;
        }
        let guid = match parse_guid(IID_SMTC) {
            Some(x) => x,
            None => {
                unsafe { release(factory_obj) };
                return false;
            }
        };
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            let f: FnGetForWindow = std::mem::transmute(slot_ptr(factory_obj, 6));
            f(
                factory_obj as *mut c_void,
                hwnd as *mut c_void,
                &guid,
                &mut out,
            )
        };
        unsafe { release(factory_obj) };
        if hr != S_OK || out.is_null() {
            log::warn("Smtc", &format!("Windows refused the media session (0x{:x})", hr as u32));
            return false;
        }
        let controls = out as usize;
        unsafe {
            put_i32(controls, 11, 1); // IsEnabled
            put_i32(controls, 13, 1); // IsPlayEnabled
            put_i32(controls, 17, 1); // IsPauseEnabled
            put_i32(controls, 25, 1); // IsPreviousEnabled
            put_i32(controls, 27, 1); // IsNextEnabled
        }
        let updater = unsafe { get_ptr(controls, 8) };
        let controls2 = parse_guid(IID_SMTC2).map(|g| unsafe { qi(controls, &g) }).unwrap_or(0);
        let mut keep = (0usize, 0usize);
        hook(controls, callback, &mut keep);
        g.controls = controls;
        g.controls2 = controls2;
        g.updater = updater;
        g._handler_keepalive = keep.0;
        g._table_keepalive = keep.1;
        active.store(true, Ordering::SeqCst);
        log::info("Smtc", "Media session ready");
        true
    }

    fn thumbnail(updater: usize, url: Option<&str>) {
        let url = match url {
            Some(u) if u.starts_with("https://") => u,
            _ => return,
        };
        let uri_factory = factory("Windows.Foundation.Uri", IID_URI_FACTORY);
        if uri_factory == 0 {
            return;
        }
        let statics = factory("Windows.Storage.Streams.RandomAccessStreamReference", IID_STREAM_REF_STATICS);
        if statics == 0 {
            unsafe { release(uri_factory) };
            return;
        }
        let uri = with_hstring(url, |h| unsafe {
            let mut out: *mut c_void = std::ptr::null_mut();
            let f: Fn2P = std::mem::transmute(slot_ptr(uri_factory, 6));
            let _ = f(
                uri_factory as *mut c_void,
                h as *mut c_void,
                &mut out as *mut *mut c_void as *mut c_void,
            );
            out as usize
        })
        .unwrap_or(0);
        if uri != 0 {
            let mut reference: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let f: Fn2P = std::mem::transmute(slot_ptr(statics, 7));
                f(
                    statics as *mut c_void,
                    uri as *mut c_void,
                    &mut reference as *mut *mut c_void as *mut c_void,
                )
            };
            if hr == S_OK && !reference.is_null() {
                unsafe {
                    put_ptr(updater, 11, reference as usize);
                }
            }
            unsafe { release(reference as usize) };
        }
        unsafe {
            release(uri);
            release(statics);
            release(uri_factory);
        }
    }

    fn timeline_locked(g: &mut SmtcInner, duration_seconds: f64, position_seconds: f64) {
        if g.controls2 == 0 {
            return;
        }
        if g.timeline == 0 {
            let c = match combase() {
                Some(c) => c,
                None => return,
            };
            ensure_ro_initialized(c);
            let class_id = match hstring("Windows.Media.SystemMediaTransportControlsTimelineProperties") {
                Some(h) => h,
                None => return,
            };
            let mut created: *mut c_void = std::ptr::null_mut();
            let hr = unsafe { (c.ro_activate_instance)(class_id as *mut c_void, &mut created) };
            delete_hstring(class_id);
            if hr != S_OK || created.is_null() {
                return;
            }
            let typed = parse_guid(IID_TIMELINE).map(|guid| unsafe { qi(created as usize, &guid) }).unwrap_or(0);
            unsafe { release(created as usize) };
            if typed == 0 {
                return;
            }
            g.timeline = typed;
        }
        let t = g.timeline;
        let ticks = |s: f64| -> i64 {
            if !s.is_finite() || s <= 0.0 {
                0
            } else {
                (s * 10_000_000.0) as i64
            }
        };
        let end = ticks(duration_seconds);
        let pos_source = if duration_seconds > 0.0 {
            position_seconds.min(duration_seconds)
        } else {
            position_seconds
        };
        unsafe {
            put_i64(t, 7, 0); // StartTime
            put_i64(t, 9, end); // EndTime
            put_i64(t, 11, 0); // MinSeekTime
            put_i64(t, 13, end); // MaxSeekTime
            put_i64(t, 15, ticks(pos_source)); // Position
            let _ = put_ptr(g.controls2, 12, t); // UpdateTimelineProperties
        }
    }

    pub fn timeline(inner: &Mutex<SmtcInner>, duration_seconds: f64, position_seconds: f64) {
        let mut g = util::lock(inner);
        if g.controls == 0 {
            return;
        }
        timeline_locked(&mut g, duration_seconds, position_seconds);
    }

    pub fn update(
        inner: &Mutex<SmtcInner>,
        track: Option<&Track>,
        playing: bool,
        buffering: bool,
        duration_seconds: f64,
        position_seconds: f64,
    ) {
        let mut g = util::lock(inner);
        if g.controls == 0 || g.updater == 0 {
            return;
        }
        let controls = g.controls;
        let updater = g.updater;
        let Some(track) = track else {
            unsafe {
                put_i32(controls, 7, STATUS_CLOSED);
                call0(updater, 16); // ClearAll
                call0(updater, 17); // Update
            }
            g.shown_track_id = None;
            return;
        };
        if g.shown_track_id.as_deref() != Some(track.id.as_str()) {
            g.shown_track_id = Some(track.id.clone());
            unsafe {
                put_i32(updater, 7, 1); // Type = Music
            }
            let music = unsafe { get_ptr(updater, 12) };
            if music != 0 {
                put_hstring(music, 7, &track.title);
                put_hstring(music, 11, track.artists.as_deref().unwrap_or(""));
                put_hstring(music, 9, track.artists.as_deref().unwrap_or(""));
                if let Some(album) = track.album.as_deref().filter(|a| !a.is_empty()) {
                    let second = parse_guid(IID_MUSIC2).map(|guid| unsafe { qi(music, &guid) }).unwrap_or(0);
                    if second != 0 {
                        unsafe {
                            put_hstring(second, 7, album);
                            release(second);
                        }
                    }
                }
                unsafe { release(music) };
            }
            thumbnail(updater, track.thumbnail_url.as_deref());
            unsafe {
                call0(updater, 17); // Update
            }
        }
        let status = if buffering {
            STATUS_CHANGING
        } else if playing {
            STATUS_PLAYING
        } else {
            STATUS_PAUSED
        };
        unsafe {
            put_i32(controls, 7, status);
        }
        timeline_locked(&mut g, duration_seconds, position_seconds);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parse_guid_rejects_non_ascii_without_panicking() {
            // Regression: fixed-offset slicing of a string whose byte 21..23 is a
            // multibyte char panicked ("not a char boundary") instead of None.
            let tricky = format!("{}é{}", "a".repeat(21), "b".repeat(9));
            assert_eq!(tricky.len(), 32);
            assert!(parse_guid(&tricky).is_none());
            assert!(parse_guid("not-a-guid").is_none());
            let ok = parse_guid("DDB0472D-C911-4A1F-86D9-DC3D71A95F5A").expect("known guid");
            assert_eq!(ok.data1, 0xDDB0_472D);
            assert_eq!(ok.data2, 0xC911);
            assert_eq!(ok.data3, 0x4A1F);
            assert_eq!(ok.data4, [0x86, 0xD9, 0xDC, 0x3D, 0x71, 0xA9, 0x5F, 0x5A]);
        }

        #[test]
        fn ro_initialize_is_per_thread_and_idempotent() {
            // Regression: only attach() (setup thread) RoInitialized, so factory()
            // and RoActivateInstance on tokio workers failed forever.
            let c = combase().expect("combase.dll present on Windows");
            ensure_ro_initialized(c);
            assert!(RO_INITIALIZED.with(|d| d.get()), "this thread initialised");
            ensure_ro_initialized(c); // second call is a no-op, not an error
            assert!(RO_INITIALIZED.with(|d| d.get()));
            // A fresh thread has its own uninitialised cell and initialises itself.
            let fresh = std::thread::spawn(move || {
                assert!(!RO_INITIALIZED.with(|d| d.get()));
                ensure_ro_initialized(c);
                RO_INITIALIZED.with(|d| d.get())
            })
            .join()
            .expect("worker thread");
            assert!(fresh);
        }
    }
}
