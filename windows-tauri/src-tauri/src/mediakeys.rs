//! Keyboard/Bluetooth media keys (fallback when SMTC is unavailable), port of the
//! `mediaKeys` thread in `Taskbar.kt`: a `RegisterHotKey` thread waits for WM_HOTKEY.
//! Keys are held only while K4 Audio is playing (+10 min grace after pause, handled by the
//! player), because a second hotkey registration would act twice alongside an SMTC session —
//! the thread re-checks `smtc_active` before registering anything.

use crate::log;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaButton {
    Toggle,
    Next,
    Previous,
}

pub struct MediaKeys {
    wanted: Arc<AtomicBool>,
    started: AtomicBool,
    thread_id: Arc<AtomicU32>,
    #[cfg(windows)]
    inner: imp::Inner,
    #[cfg(not(windows))]
    inner: stub::Inner,
}

#[cfg(not(windows))]
mod stub {
    pub struct Inner;
}

impl MediaKeys {
    /// `smtc_active` is shared with the Smtc object: while SMTC owns the keys this thread
    /// must not register its own.
    pub fn new(smtc_active: Arc<AtomicBool>) -> MediaKeys {
        MediaKeys {
            wanted: Arc::new(AtomicBool::new(false)),
            started: AtomicBool::new(false),
            thread_id: Arc::new(AtomicU32::new(0)),
            #[cfg(windows)]
            inner: imp::Inner::new(smtc_active),
            #[cfg(not(windows))]
            inner: stub::Inner,
        }
    }

    /// Starts the message thread (once). No-op off Windows.
    pub fn start(&self, on_button: Arc<dyn Fn(MediaButton) + Send + Sync>) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        #[cfg(windows)]
        self.inner.start(on_button, self.wanted.clone(), self.thread_id.clone());
        #[cfg(not(windows))]
        {
            let _ = on_button;
            log::info("MediaKeys", "unavailable off Windows");
        }
    }

    pub fn set_wanted(&self, wanted: bool) {
        let was = self.wanted.swap(wanted, Ordering::SeqCst);
        if was == wanted {
            return;
        }
        #[cfg(windows)]
        imp::post_follow(self.thread_id.load(Ordering::SeqCst));
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};

    const WM_HOTKEY: u32 = 0x0312;
    const WM_FOLLOW_KEYS: u32 = 0x8001; // WM_APP + 1: re-read whether keys should be held
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_MEDIA_PREVIOUS: u32 = 0xB1;
    const VK_MEDIA_PLAY_PAUSE: u32 = 0xB3;
    const VK_MEDIA_NEXT: u32 = 0xB0;
    const ID_PREVIOUS: i32 = 1;
    const ID_PLAY: i32 = 2;
    const ID_NEXT: i32 = 3;

    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        lprivate: u32,
    }

    type FnPeekMessage = unsafe extern "system" fn(*mut Msg, *mut c_void, u32, u32, u32) -> i32;
    type FnGetMessage = unsafe extern "system" fn(*mut Msg, *mut c_void, u32, u32) -> i32;
    type FnRegisterHotKey = unsafe extern "system" fn(*mut c_void, i32, u32, u32) -> i32;
    type FnUnregisterHotKey = unsafe extern "system" fn(*mut c_void, i32) -> i32;
    type FnGetCurrentThreadId = unsafe extern "system" fn() -> u32;
    type FnPostThreadMessage = unsafe extern "system" fn(u32, u32, usize, isize) -> i32;

    struct User32 {
        peek_message: FnPeekMessage,
        get_message: FnGetMessage,
        register_hot_key: FnRegisterHotKey,
        unregister_hot_key: FnUnregisterHotKey,
        get_current_thread_id: FnGetCurrentThreadId,
        // Library handles drop last (after every fn pointer has been used):
        // unloading a DLL whose symbols are still callable would be UB.
        _lib: libloading::Library,
        _kernel: libloading::Library,
    }

    fn user32() -> Option<User32> {
        let lib = unsafe { libloading::Library::new("user32.dll") }.ok()?;
        macro_rules! sym {
            ($name:expr, $t:ty) => {
                match unsafe { lib.get::<$t>($name.as_bytes()) } {
                    Ok(s) => *s,
                    Err(_) => return None,
                }
            };
        }
        // GetCurrentThreadId lives in kernel32; resolved through user32's import is not
        // guaranteed, so load kernel32 separately. The handle is kept in the struct
        // (dropping last) instead of the old mem::forget leak.
        let kernel = match unsafe { libloading::Library::new("kernel32.dll") } {
            Ok(k) => k,
            Err(_) => return None,
        };
        let thread_id: FnGetCurrentThreadId = match unsafe { kernel.get::<FnGetCurrentThreadId>(b"GetCurrentThreadId") } {
            Ok(s) => *s,
            Err(_) => return None,
        };
        Some(User32 {
            peek_message: sym!("PeekMessageW", FnPeekMessage),
            get_message: sym!("GetMessageW", FnGetMessage),
            register_hot_key: sym!("RegisterHotKey", FnRegisterHotKey),
            unregister_hot_key: sym!("UnregisterHotKey", FnUnregisterHotKey),
            get_current_thread_id: thread_id,
            _lib: lib,
            _kernel: kernel,
        })
    }

    pub fn post_follow(thread_id: u32) {
        if thread_id == 0 {
            return;
        }
        if let Ok(lib) = unsafe { libloading::Library::new("user32.dll") } {
            if let Ok(f) = unsafe { lib.get::<FnPostThreadMessage>(b"PostThreadMessageW") } {
                unsafe {
                    (*f)(thread_id, WM_FOLLOW_KEYS, 0, 0);
                }
            }
        }
    }

    pub struct Inner {
        smtc_active: Arc<AtomicBool>,
    }

    impl Inner {
        pub fn new(smtc_active: Arc<AtomicBool>) -> Inner {
            Inner { smtc_active }
        }

        pub fn start(
            &self,
            on_button: Arc<dyn Fn(MediaButton) + Send + Sync>,
            wanted: Arc<AtomicBool>,
            thread_id: Arc<AtomicU32>,
        ) {
            let smtc_active = self.smtc_active.clone();
            let spawned = std::thread::Builder::new()
                .name("K4 media keys".to_string())
                .spawn(move || {
                    let u = match user32() {
                        Some(u) => u,
                        None => {
                            log::warn("MediaKeys", "user32 unavailable");
                            return;
                        }
                    };
                    let keys: [(u32, i32); 3] = [
                        (VK_MEDIA_PREVIOUS, ID_PREVIOUS),
                        (VK_MEDIA_PLAY_PAUSE, ID_PLAY),
                        (VK_MEDIA_NEXT, ID_NEXT),
                    ];
                    let mut msg = Msg::default();
                    // Creates this thread's message queue before anyone posts to it.
                    unsafe {
                        (u.peek_message)(&mut msg, std::ptr::null_mut(), 0, 0, 0);
                    }
                    let mut registered: Vec<i32> = Vec::new();
                    let follow = |u: &User32, registered: &mut Vec<i32>, wanted: &AtomicBool, smtc_active: &AtomicBool| {
                        let want = wanted.load(AtomicOrdering::SeqCst);
                        if want && !smtc_active.load(AtomicOrdering::SeqCst) && registered.is_empty() {
                            for (vk, id) in keys {
                                let ok = unsafe {
                                    (u.register_hot_key)(std::ptr::null_mut(), id, MOD_NOREPEAT, vk)
                                };
                                if ok != 0 {
                                    registered.push(id);
                                }
                            }
                            log::info("MediaKeys", &format!("holding {} of {} media keys", registered.len(), keys.len()));
                        } else if !want && !registered.is_empty() {
                            for id in registered.drain(..) {
                                unsafe {
                                    (u.unregister_hot_key)(std::ptr::null_mut(), id);
                                }
                            }
                        }
                    };
                    thread_id.store(unsafe { (u.get_current_thread_id)() }, AtomicOrdering::SeqCst);
                    follow(&u, &mut registered, &wanted, &smtc_active);
                    loop {
                        let got = unsafe { (u.get_message)(&mut msg, std::ptr::null_mut(), 0, 0) };
                        if got <= 0 {
                            break;
                        }
                        if msg.message == WM_HOTKEY {
                            let button = match msg.wparam as i32 {
                                ID_PREVIOUS => Some(MediaButton::Previous),
                                ID_PLAY => Some(MediaButton::Toggle),
                                ID_NEXT => Some(MediaButton::Next),
                                _ => None,
                            };
                            if let Some(b) = button {
                                on_button(b);
                            }
                        } else if msg.message == WM_FOLLOW_KEYS {
                            follow(&u, &mut registered, &wanted, &smtc_active);
                        }
                    }
                });
            if let Err(e) = spawned {
                log::warn("MediaKeys", &format!("could not spawn the media-key thread: {e}"));
            }
        }
    }
}
