//! Native Windows shell identity and the main window's caption colors.

use std::ffi::c_void;

const APP_ID: &str = "KartikLangwan.K4Audio";
const USE_DARK_MODE: u32 = 20;
const LEGACY_DARK_MODE: u32 = 19;
const BORDER_COLOR: u32 = 34;
const CAPTION_COLOR: u32 = 35;
const TEXT_COLOR: u32 = 36;
const COLOR_DEFAULT: u32 = u32::MAX;

#[link(name = "shell32")]
extern "system" {
    fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(window: *mut c_void, attribute: u32, value: *const u32, size: u32) -> i32;
}

pub fn set_app_id() -> i32 {
    let id: Vec<_> = APP_ID.encode_utf16().chain(Some(0)).collect();
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) }
}

pub fn color_ref(hex: &str) -> Result<u32, String> {
    let digits = hex.strip_prefix('#').filter(|digits| {
        digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    }).ok_or("Expected a six-digit caption color")?;
    let rgb = u32::from_str_radix(digits, 16).map_err(|_| "Invalid caption color".to_owned())?;
    Ok((rgb >> 16) | (rgb & 0x00ff00) | ((rgb & 0xff) << 16))
}

/// Older Windows builds may support the dark flag but reject the Windows 11 color attributes.
pub fn apply_caption(window: &tauri::WebviewWindow, palette: Option<(bool, u32, u32)>) {
    let Ok(handle) = window.hwnd() else { return };
    let set = |attribute, value| {
        let status = unsafe {
            DwmSetWindowAttribute(handle.0, attribute, &value, std::mem::size_of::<u32>() as u32)
        };
        #[cfg(debug_assertions)]
        crate::log::info("Caption", &format!("DWM attribute {attribute} value {value:08x} status {status}"));
        status
    };
    let (dark, backdrop, foreground) = palette.unwrap_or((false, COLOR_DEFAULT, COLOR_DEFAULT));
    if set(USE_DARK_MODE, u32::from(dark)) < 0 {
        set(LEGACY_DARK_MODE, u32::from(dark));
    }
    set(BORDER_COLOR, backdrop);
    set(CAPTION_COLOR, backdrop);
    set(TEXT_COLOR, foreground);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "shell32")]
    extern "system" {
        fn GetCurrentProcessExplicitAppUserModelID(out: *mut *mut u16) -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(p: *mut c_void);
    }

    #[test]
    fn shell_accepts_the_original_kotlin_identity() {
        assert_eq!(set_app_id(), 0);
        let mut actual = std::ptr::null_mut();
        assert_eq!(unsafe { GetCurrentProcessExplicitAppUserModelID(&mut actual) }, 0);
        assert!(!actual.is_null());
        let expected: Vec<_> = "KartikLangwan.K4Audio\0".encode_utf16().collect();
        let matches = expected.iter().enumerate().all(|(index, &unit)| unsafe { *actual.add(index) == unit });
        unsafe { CoTaskMemFree(actual.cast()) };
        assert!(matches);
    }

    #[test]
    fn css_rgb_uses_win32_color_order() {
        assert_eq!(color_ref("#1234AB"), Ok(0xab3412));
        for bad in ["#fff", "#100010ff", "#00000🖌", "transparent", "123456", "#00-000"] {
            assert!(color_ref(bad).is_err(), "{bad}");
        }
    }
}
