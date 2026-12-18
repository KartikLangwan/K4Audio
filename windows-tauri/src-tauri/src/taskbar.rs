//! Previous / Play-Pause / Next under K4 Audio's taskbar thumbnail (port of `Taskbar.kt`), through
//! ITaskbarList3. Anything unavailable just leaves the thumbnail without buttons.
//! Everything here runs on the window's own (main) thread.

use std::ffi::c_void;
use std::sync::OnceLock;

type Ptr = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const CLSID_TASKBAR_LIST: Guid = Guid(0x56FDF344, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
const IID_TASKBAR_LIST3: Guid = Guid(0xEA1AFB91, 0x9E28, 0x4B86, [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF]);

/// Win32 `THUMBBUTTON`.
#[repr(C)]
struct ThumbButton {
    mask: u32,
    id: u32,
    bitmap: u32,
    icon: Ptr,
    tip: [u16; 260],
    flags: u32,
}
/// Win32 `ICONINFO`.
#[repr(C)]
struct IconInfo {
    icon: i32,
    x: u32,
    y: u32,
    mask: Ptr,
    color: Ptr,
}

type SubclassProc = unsafe extern "system" fn(Ptr, u32, usize, isize, usize, usize) -> isize;
#[link(name = "ole32")]
extern "system" {
    fn CoCreateInstance(class: *const Guid, outer: Ptr, context: u32, iid: *const Guid, out: *mut Ptr) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CreateIconIndirect(info: *const IconInfo) -> Ptr;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateBitmap(width: i32, height: i32, planes: u32, bits: u32, data: *const c_void) -> Ptr;
    fn DeleteObject(object: Ptr) -> i32;
}
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(window: Ptr, f: SubclassProc, id: usize, data: usize) -> i32;
    fn DefSubclassProc(window: Ptr, message: u32, w: usize, l: isize) -> isize;
}

const WM_COMMAND: u32 = 0x0111;
const THBN_CLICKED: usize = 0x1800;
const ADD_BUTTONS: usize = 15;
const UPDATE_BUTTONS: usize = 16;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Previous = 1,
    Toggle = 2,
    Next = 3,
}

struct Taskbar {
    list: usize,
    window: usize,
    /// previous, play, pause, next
    icons: [usize; 4],
    created: u32,
    on_button: Box<dyn Fn(Button) + Send + Sync>,
    playing: std::sync::atomic::AtomicBool,
}
static TASKBAR: OnceLock<Taskbar> = OnceLock::new();

/// Adds the buttons to `window`'s thumbnail. Call it on the main thread, before the window shows.
pub fn attach(window: usize, on_button: Box<dyn Fn(Button) + Send + Sync>) {
    // SAFETY: plain Win32/COM calls on the window's thread; every pointer outlives its call, and the
    // interface is only used after CoCreateInstance and HrInit reported success.
    unsafe {
        let mut list: Ptr = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_TASKBAR_LIST, std::ptr::null_mut(), 1, &IID_TASKBAR_LIST3, &mut list) != 0 || list.is_null() {
            crate::log::warn("Taskbar", "Thumbnail buttons unavailable");
            return;
        }
        let init: unsafe extern "system" fn(Ptr) -> i32 = std::mem::transmute(method(list, 3));
        if init(list) != 0 {
            return;
        }
        let name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
        let bar = Taskbar {
            list: list as usize,
            window,
            icons: [previous, play, pause, next].map(|f: fn(f64, f64) -> bool| icon(f) as usize),
            created: RegisterWindowMessageW(name.as_ptr()),
            on_button,
            playing: false.into(),
        };
        if TASKBAR.set(bar).is_ok() {
            SetWindowSubclass(window as Ptr, listen, 1, 0);
            send(ADD_BUTTONS);
        }
    }
}

/// Switches the middle button between play and pause. Main thread only.
pub fn set_playing(playing: bool) {
    if let Some(bar) = TASKBAR.get() {
        if bar.playing.swap(playing, std::sync::atomic::Ordering::Relaxed) != playing {
            send(UPDATE_BUTTONS);
        }
    }
}

unsafe fn method(object: Ptr, slot: usize) -> *const c_void {
    *(*(object as *const *const *const c_void)).add(slot)
}

unsafe extern "system" fn listen(window: Ptr, message: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    if let Some(bar) = TASKBAR.get() {
        if message == WM_COMMAND {
            if let Some(b) = clicked(w) {
                (bar.on_button)(b);
                return 0;
            }
        } else if message == bar.created && bar.created != 0 {
            // The taskbar button is new (first show, or Explorer restarted): the buttons go on again.
            send(ADD_BUTTONS);
        }
    }
    DefSubclassProc(window, message, w, l)
}

fn clicked(w: usize) -> Option<Button> {
    if (w >> 16) & 0xFFFF != THBN_CLICKED {
        return None;
    }
    [Button::Previous, Button::Toggle, Button::Next].into_iter().find(|b| *b as usize == w & 0xFFFF)
}

fn send(slot: usize) {
    let Some(bar) = TASKBAR.get() else { return };
    let playing = bar.playing.load(std::sync::atomic::Ordering::Relaxed);
    let button = |id: Button, icon: usize, text: &str| {
        let mut tip = [0u16; 260];
        for (slot, c) in tip.iter_mut().zip(text.encode_utf16().take(259)) {
            *slot = c;
        }
        // THB_ICON | THB_TOOLTIP | THB_FLAGS
        ThumbButton { mask: 0x2 | 0x4 | 0x8, id: id as u32, bitmap: 0, icon: icon as Ptr, tip, flags: 0 }
    };
    let buttons = [
        button(Button::Previous, bar.icons[0], "Previous"),
        button(Button::Toggle, bar.icons[if playing { 2 } else { 1 }], if playing { "Pause" } else { "Play" }),
        button(Button::Next, bar.icons[3], "Next"),
    ];
    // SAFETY: `list` is a live ITaskbarList3 whose slots 15/16 take (window, count, buttons).
    unsafe {
        let list = bar.list as Ptr;
        let call: unsafe extern "system" fn(Ptr, Ptr, u32, *const ThumbButton) -> i32 = std::mem::transmute(method(list, slot));
        call(list, bar.window as Ptr, 3, buttons.as_ptr());
    }
}

const SIZE: usize = 32;
/// A white 32 px icon; the edge pixels are part transparent (4x4 samples each).
fn pixels(shape: fn(f64, f64) -> bool) -> Vec<u32> {
    (0..SIZE * SIZE)
        .map(|i| {
            let hits = (0..16)
                .filter(|s| {
                    let at = |p: usize, s: usize| (p as f64 + (s as f64 + 0.5) / 4.0) / SIZE as f64;
                    shape(at(i % SIZE, s % 4), at(i / SIZE, s / 4))
                })
                .count() as u32;
            (hits * 255 / 16) << 24 | 0x00FF_FFFF
        })
        .collect()
}

unsafe fn icon(shape: fn(f64, f64) -> bool) -> Ptr {
    let image = pixels(shape);
    let empty = [0u8; SIZE * SIZE / 8];
    let color = CreateBitmap(SIZE as i32, SIZE as i32, 1, 32, image.as_ptr().cast());
    let mask = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, empty.as_ptr().cast());
    let icon = CreateIconIndirect(&IconInfo { icon: 1, x: 0, y: 0, mask, color });
    DeleteObject(color);
    DeleteObject(mask);
    icon
}

/// Triangle with its flat side at `from` and its tip at `tip` (either direction), all in 0..1.
fn triangle(x: f64, y: f64, from: f64, tip: f64, half: f64) -> bool {
    let t = (x - from) / (tip - from);
    (0.0..=1.0).contains(&t) && (y - 0.5).abs() <= half * (1.0 - t)
}
fn bar(x: f64, y: f64, left: f64, width: f64, half: f64) -> bool {
    (left..=left + width).contains(&x) && (y - 0.5).abs() <= half
}
fn play(x: f64, y: f64) -> bool {
    triangle(x, y, 0.32, 0.8, 0.3)
}
fn pause(x: f64, y: f64) -> bool {
    bar(x, y, 0.24, 0.17, 0.3) || bar(x, y, 0.59, 0.17, 0.3)
}
fn previous(x: f64, y: f64) -> bool {
    bar(x, y, 0.2, 0.1, 0.28) || triangle(x, y, 0.8, 0.34, 0.28)
}
fn next(x: f64, y: f64) -> bool {
    bar(x, y, 0.7, 0.1, 0.28) || triangle(x, y, 0.2, 0.66, 0.28)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_name_their_button() {
        assert_eq!(clicked(0x1800 << 16 | 2), Some(Button::Toggle));
        assert_eq!(clicked(0x1800 << 16 | 9), None);
        assert_eq!(clicked(2), None); // a menu command, not a thumbnail button
    }

    #[test]
    fn button_layout_matches_windows() {
        assert_eq!(std::mem::size_of::<ThumbButton>(), 552);
        assert_eq!(std::mem::offset_of!(ThumbButton, icon), 16);
    }

    #[test]
    fn icons_have_a_shape() {
        for f in [previous, play, pause, next] {
            let solid = pixels(f).iter().filter(|p| **p >> 24 == 255).count();
            assert!((100..700).contains(&solid), "{solid}");
        }
        assert_eq!(pixels(play)[0] >> 24, 0);
    }
}
