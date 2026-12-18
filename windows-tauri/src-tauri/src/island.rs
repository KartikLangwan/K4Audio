//! The music island (port of `MusicIsland.kt`): a small always-on-top window at the top centre of the
//! screen. It rests as a dot; with the pointer on it, it opens into a glass player card. The window keeps
//! one size and is transparent around the card; a light pointer watch lets clicks fall through everywhere
//! but on the card, and tells the page when the pointer is on it.

use crate::log;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "island";
/// Card (520) + lyrics (280) + room for the spring and the shadow on each side.
const WINDOW: (f64, f64) = (860.0, 170.0);

/// The part that takes the mouse: centred at the top, in logical pixels. `hold`: a slider is being dragged.
#[derive(Clone, Copy)]
struct Shape {
    left: f64,
    width: f64,
    height: f64,
    hold: bool,
}
const RESTING_SHAPE: Shape = Shape { left: (WINDOW.0 - 192.0) / 2.0, width: 192.0, height: 36.0, hold: false };
static SHAPE: Mutex<Shape> = Mutex::new(RESTING_SHAPE);
static WATCH_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Is the pointer on the shape? `x`, `y`: physical pixels from the window's top left.
fn hit(shape: Shape, x: f64, y: f64, scale: f64) -> bool {
    shape.hold || ((shape.left * scale..=(shape.left + shape.width) * scale).contains(&x)
        && (0.0..=shape.height * scale).contains(&y))
}

/// Opens or closes the island to match the settings, and passes them on to it.
pub fn apply(app: &AppHandle, settings: &crate::settings::SettingsData) {
    let wanted = settings.flag("playerDockEnabled", true);
    match (app.get_webview_window(LABEL), wanted) {
        (Some(w), false) => {
            WATCH_GENERATION.fetch_add(1, Ordering::Relaxed);
            let _ = w.destroy();
        }
        (Some(w), true) => {
            let _ = w.emit("island://settings", settings);
        }
        (None, true) => {
            let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("island.html".into()))
                .title("K4 Audio island")
                .inner_size(WINDOW.0, WINDOW.1)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .focusable(false)
                .visible(false)
                .build();
            match built {
                Ok(w) => {
                    *crate::util::lock(&SHAPE) = RESTING_SHAPE;
                    let _ = w.set_ignore_cursor_events(true);
                    if !headless() {
                        let generation = WATCH_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move { watch(app, w, generation).await });
                    }
                }
                // A bonus: the app works without it.
                Err(e) => log::warn("Island", &format!("The music island could not start: {e}")),
            }
        }
        _ => {}
    }
}

fn headless() -> bool {
    std::env::var_os("K4_HEADLESS").is_some()
}

/// Fits the transparent host inside the monitor's work area, including high-DPI displays.
fn place(w: &WebviewWindow, alignment: &str) -> Option<(f64, f64, f64, [i32; 4])> {
    let m = w.primary_monitor().ok()??;
    let work = m.work_area();
    let scale = m.scale_factor();
    let width = (f64::from(work.size.width) / scale).min(WINDOW.0);
    let spare = f64::from(work.size.width) - width * scale;
    let offset = match alignment { "Left" => 0.0, "Right" => spare, _ => spare / 2.0 };
    let left = work.position.x + offset.round() as i32;
    let top = work.position.y;
    if w.outer_position().ok().map(|p| (p.x, p.y)) != Some((left, top)) {
        let _ = w.set_position(PhysicalPosition::new(left, top));
    }
    if w.inner_size().ok().map(|s| s.width) != Some((width * scale).round() as u32) {
        let _ = w.set_size(LogicalSize::new(width, WINDOW.1));
    }
    let screen = [m.position().x, m.position().y, m.position().x + m.size().width as i32, m.position().y + m.size().height as i32];
    Some((f64::from(left), f64::from(top), scale, screen))
}

async fn watch(app: AppHandle, w: WebviewWindow, generation: u64) {
    let (mut over, mut shown) = (false, false);
    let mut at = None;
    let mut next_check = std::time::Instant::now();
    while WATCH_GENERATION.load(Ordering::Relaxed) == generation {
        let now = std::time::Instant::now();
        if now >= next_check {
            let Some(svc) = app.try_state::<crate::state::AppServices>() else { return };
            let snap = svc.settings.snapshot();
            let position = snap.extra.get("islandPosition").and_then(|v| v.as_str()).unwrap_or("Center");
            at = place(&w, position);
            let hide = (snap.flag("islandHideIdle", false) && svc.player.status().current.is_none())
                || (snap.flag("islandHideFullscreen", false) && at.is_some_and(|(_, _, _, screen)| full_screen_app(&app, screen)));
            if shown == hide {
                let result = if hide { w.hide() } else { w.show() };
                if result.is_ok() { shown = !hide; }
            }
            next_check = now + Duration::from_millis(360);
        }
        let mut delay = 80;
        if let (true, Some((left, top, scale, _)), Some((x, y))) = (shown, at, pointer()) {
            if (y - top).abs() <= WINDOW.1 * scale { delay = 24; }
            let on_card = hit(*crate::util::lock(&SHAPE), x - left, y - top, scale);
            if on_card != over && w.set_ignore_cursor_events(!on_card).is_ok() {
                over = on_card;
                let _ = w.emit("island://hover", over);
            }
        } else if over {
            over = false;
            let _ = w.set_ignore_cursor_events(true);
            let _ = w.emit("island://hover", false);
        }
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        pub fn GetCursorPos(point: *mut [i32; 2]) -> i32;
        pub fn GetForegroundWindow() -> *mut c_void;
        pub fn GetWindowRect(window: *mut c_void, rect: *mut [i32; 4]) -> i32;
        pub fn GetWindowThreadProcessId(window: *mut c_void, pid: *mut u32) -> u32;
        pub fn GetClassNameW(window: *mut c_void, text: *mut u16, max: i32) -> i32;
        pub fn IsZoomed(window: *mut c_void) -> i32;
    }
}

#[cfg(windows)]
fn pointer() -> Option<(f64, f64)> {
    let mut p = [0i32; 2];
    // SAFETY: the buffer is a valid POINT (two i32).
    (unsafe { win::GetCursorPos(&mut p) } != 0).then_some((p[0] as f64, p[1] as f64))
}

/// Another app covers the whole main screen (a game, a film); the desktop itself does not count.
#[cfg(windows)]
fn full_screen_app(app: &AppHandle, screen: [i32; 4]) -> bool {
    // SAFETY: every buffer outlives its call and has the size Windows expects; a null window is checked.
    unsafe {
        let front = win::GetForegroundWindow();
        if front.is_null() {
            return false;
        }
        let (mut pid, mut rect, mut name) = (0u32, [0i32; 4], [0u16; 64]);
        win::GetWindowThreadProcessId(front, &mut pid);
        let len = win::GetClassNameW(front, name.as_mut_ptr(), 64).max(0) as usize;
        let name = String::from_utf16_lossy(&name[..len]);
        let desktop = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&name.as_str());
        if desktop || win::GetWindowRect(front, &mut rect) == 0 {
            return false;
        }
        let maximized = win::IsZoomed(front) != 0;
        if pid == std::process::id() {
            return app.get_webview_window("main").is_some_and(|window| {
                window.hwnd().is_ok_and(|hwnd| hwnd.0 == front) && window.is_fullscreen().unwrap_or(false)
                    && covers_monitor(rect, screen, false)
            });
        }
        covers_monitor(rect, screen, maximized)
    }
}

#[cfg(not(windows))]
fn pointer() -> Option<(f64, f64)> {
    None
}
#[cfg(not(windows))]
fn full_screen_app(_app: &AppHandle, _screen: [i32; 4]) -> bool {
    false
}

#[cfg(any(windows, test))]
fn covers_monitor(window: [i32; 4], monitor: [i32; 4], maximized: bool) -> bool {
    !maximized && window[0] <= monitor[0] && window[1] <= monitor[1] && window[2] >= monitor[2] && window[3] >= monitor[3]
}

#[tauri::command]
pub async fn island_shape(left: Option<f64>, width: f64, height: f64, hold: bool) {
    let left = left.unwrap_or((WINDOW.0 - width) / 2.0);
    if left.is_finite() && width.is_finite() && height.is_finite() {
        *crate::util::lock(&SHAPE) = Shape { left: left.clamp(0.0, WINDOW.0), width: width.clamp(0.0, WINDOW.0), height: height.clamp(0.0, WINDOW.1), hold };
    }
}

#[tauri::command]
pub async fn island_show_player(app: AppHandle) {
    crate::show_main(&app);
    let _ = app.emit("open-player", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shape_takes_the_mouse() {
        let dot = Shape { left: 12.0, width: 192.0, height: 36.0, hold: false };
        assert!(hit(dot, 12.0, 0.0, 1.0));
        assert!(hit(dot, 204.0, 36.0, 1.0));
        assert!(!hit(dot, 205.0, 10.0, 1.0));
        assert!(!hit(dot, 12.0, 37.0, 1.0));
        assert!(!hit(dot, 12.0, -1.0, 1.0));
        assert!(hit(dot, 140.0, 50.0, 1.5));
        assert!(hit(Shape { hold: true, ..dot }, 900.0, 900.0, 1.0)); // dragging a slider
    }

    #[test]
    fn dock_hides_only_for_fullscreen_on_its_monitor() {
        let monitor = [-1920, 0, 0, 1080];
        assert!(covers_monitor(monitor, monitor, false));
        assert!(!covers_monitor(monitor, monitor, true));
        assert!(!covers_monitor([-1920, 0, 0, 1040], monitor, false));
        assert!(!covers_monitor([0, 0, 1920, 1080], monitor, false));
    }
}
