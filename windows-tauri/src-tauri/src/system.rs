//! System-integration pieces the Kotlin app has but the first Tauri port missed:
//! Windows login startup (HKCU Run key, port of `StartupManager.kt`), Spicetify
//! `color.ini` import (port of `ColorSchemes.parse`/`build`), and the library
//! backup bundle validation (the JSON analogue of Kotlin `Maintenance.backup`:
//! the Tauri store is `library.json`, not Room's `data.db`).
//! Everything here is pure logic plus one lazy advapi32 FFI; the registry calls
//! are cfg(windows) like `smtc.rs` and are never exercised by unit tests.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

pub const MAX_COLOR_INI_BYTES: usize = 64 * 1024;
pub const MAX_IMPORTED_SCHEMES: usize = 8;
pub const MAX_BACKUP_BYTES: u64 = 64 * 1024 * 1024;
pub const BUNDLE_FORMAT: &str = "k4audio-backup";
pub const BUNDLE_VERSION: i64 = 1;
/// settings.extra key holding the imported schemes (array of `ImportedScheme`).
pub const IMPORTED_SCHEMES_KEY: &str = "importedColorSchemes";

const MAX_BUNDLE_SONGS: usize = 100_000;
const MAX_BUNDLE_PLAYLISTS: usize = 10_000;
const MAX_BUNDLE_PLAYLIST_SONGS: usize = 500_000;
const MAX_BUNDLE_HISTORY: usize = 100_000;
const MAX_BUNDLE_DOWNLOADS: usize = 100_000;
const MAX_BUNDLE_PINS: usize = 10_000;

// ---------------------------------------------------------------------------
// Startup registration (Kotlin `StartupManager`)
// ---------------------------------------------------------------------------

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "K4Audio";
const STARTUP_PREFERENCE: &str = "launchAtStartup";
static STARTUP_CHANGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn startup_preference(settings: &crate::settings::SettingsStore) -> Value {
    settings.snapshot().extra.get(STARTUP_PREFERENCE).cloned().unwrap_or(Value::Null)
}

fn save_startup_preference(settings: &crate::settings::SettingsStore, value: Value) -> Result<(), String> {
    settings.try_update_patch(&json!({ (STARTUP_PREFERENCE): value }))?;
    Ok(())
}

pub fn startup_init(settings: &crate::settings::SettingsStore) -> Result<(), String> {
    let _change = crate::util::lock(&STARTUP_CHANGE);
    // Once initialized, the Run entry belongs to the user and Windows Startup settings.
    if startup_preference(settings).is_boolean() {
        return Ok(());
    }
    if !startup_is_enabled()? {
        startup_set_enabled(true)?;
    }
    save_startup_preference(settings, Value::Bool(true))
}

pub fn startup_set_preference(settings: &crate::settings::SettingsStore, enabled: bool) -> Result<(), String> {
    let _change = crate::util::lock(&STARTUP_CHANGE);
    let previous = startup_preference(settings);
    save_startup_preference(settings, Value::Bool(enabled))?;
    if let Err(error) = startup_set_enabled(enabled) {
        if let Err(rollback) = save_startup_preference(settings, previous) {
            return Err(format!("{error}. Could not restore the saved startup preference: {rollback}"));
        }
        return Err(error);
    }
    Ok(())
}

/// Kotlin `startupCommand`: `"\"$exe\" --startup"`. Note it is `--startup`,
/// not `--minimized` — `Main.kt` treats `--startup` (+ the
/// startMinimizedOnStartup setting) as start-minimized.
pub fn startup_command(exe: &str) -> String {
    format!("\"{exe}\" --startup")
}

/// An exe path safe to register: a real `.exe`, never java/javaw (Kotlin
/// `executablePath` refuses those), no quotes/control chars that would break
/// the quoted command line.
pub fn exe_path_ok(exe: &str) -> bool {
    if exe.is_empty() || exe.contains('"') || exe.chars().any(|c| c.is_control()) {
        return false;
    }
    let name = Path::new(exe)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".exe") && lower != "java.exe" && lower != "javaw.exe"
}

fn current_exe_string() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Could not find this app's executable: {e}"))?;
    let text = exe.to_string_lossy().into_owned();
    if exe_path_ok(&text) {
        Ok(text)
    } else {
        Err("Start with Windows needs the installed app".to_string())
    }
}

pub fn startup_is_enabled() -> Result<bool, String> {
    #[cfg(windows)]
    {
        imp::is_enabled()
    }
    #[cfg(not(windows))]
    {
        Err("Startup registration is Windows-only".to_string())
    }
}

pub fn startup_set_enabled(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        // Disabling must not depend on resolving a valid exe path.
        if enabled {
            imp::set_enabled(true, &current_exe_string()?)
        } else {
            imp::set_enabled(false, "")
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("Startup registration is Windows-only".to_string())
    }
}

#[cfg(windows)]
mod imp {
    use super::{exe_path_ok, startup_command, RUN_SUBKEY, RUN_VALUE_NAME};
    use crate::log;
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;

    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const REG_SZ: u32 = 1;
    // KEY_READ | KEY_WRITE, exactly as Kotlin's `0x20019 or 0x20006`.
    const KEY_READ_WRITE: u32 = 0x20019 | 0x20006;
    const KEY_QUERY_VALUE: u32 = 1;
    /// Sentinel for "advapi32 unavailable" in the code-only error channel.
    const ERR_UNAVAILABLE: i32 = -1;

    type FnOpen = unsafe extern "system" fn(*mut c_void, *const u16, u32, u32, *mut *mut c_void) -> i32;
    type FnCreate = unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        u32,
        *const u16,
        u32,
        u32,
        *const c_void,
        *mut *mut c_void,
        *mut u32,
    ) -> i32;
    type FnSet = unsafe extern "system" fn(*mut c_void, *const u16, u32, u32, *const u8, u32) -> i32;
    type FnQuery = unsafe extern "system" fn(*mut c_void, *const u16, *mut c_void, *mut u32, *mut u8, *mut u32) -> i32;
    type FnDelete = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    type FnClose = unsafe extern "system" fn(*mut c_void) -> i32;

    struct Advapi32 {
        _lib: libloading::Library,
        open: FnOpen,
        create: FnCreate,
        set_value: FnSet,
        query: FnQuery,
        delete_value: FnDelete,
        close: FnClose,
    }

    fn advapi() -> Option<&'static Advapi32> {
        static CELL: OnceLock<Result<Advapi32, String>> = OnceLock::new();
        let r = CELL.get_or_init(|| {
            let lib = unsafe { libloading::Library::new("advapi32.dll") }
                .map_err(|e| format!("advapi32.dll: {e}"))?;
            macro_rules! sym {
                ($name:expr, $t:ty) => {
                    match unsafe { lib.get::<$t>($name.as_bytes()) } {
                        Ok(s) => *s,
                        Err(e) => return Err(format!("symbol {}: {e}", $name)),
                    }
                };
            }
            Ok(Advapi32 {
                open: sym!("RegOpenKeyExW", FnOpen),
                create: sym!("RegCreateKeyExW", FnCreate),
                set_value: sym!("RegSetValueExW", FnSet),
                query: sym!("RegQueryValueExW", FnQuery),
                delete_value: sym!("RegDeleteValueW", FnDelete),
                close: sym!("RegCloseKey", FnClose),
                _lib: lib,
            })
        });
        match r {
            Ok(a) => Some(a),
            Err(e) => {
                log::warn("Startup", &format!("advapi32 unavailable: {e}"));
                None
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = OsStr::new(s).encode_wide().collect();
        v.push(0);
        v
    }

    fn hkcu() -> *mut c_void {
        0x8000_0001usize as *mut c_void // HKEY_CURRENT_USER
    }

    /// Opens (or creates) the Run key, hands it to `f`, always closes it.
    /// Errors travel as raw Windows codes; ERR_UNAVAILABLE means no advapi32.
    fn with_key<T>(subkey: &str, access: u32, create: bool, f: impl FnOnce(*const c_void, &Advapi32) -> Result<T, i32>) -> Result<T, i32> {
        let api = advapi().ok_or(ERR_UNAVAILABLE)?;
        let sub = wide(subkey);
        let mut handle: *mut c_void = std::ptr::null_mut();
        let code = if create {
            unsafe {
                (api.create)(
                    hkcu(),
                    sub.as_ptr(),
                    0,
                    std::ptr::null(),
                    0,
                    access,
                    std::ptr::null(),
                    &mut handle,
                    std::ptr::null_mut(),
                )
            }
        } else {
            unsafe { (api.open)(hkcu(), sub.as_ptr(), 0, access, &mut handle) }
        };
        if code != ERROR_SUCCESS {
            return Err(code);
        }
        if handle.is_null() {
            return Err(ERR_UNAVAILABLE);
        }
        let r = f(handle as *const c_void, api);
        unsafe {
            (api.close)(handle);
        }
        r
    }

    fn describe(code: i32, what: &str) -> String {
        if code == ERR_UNAVAILABLE {
            "Windows registry unavailable".to_string()
        } else {
            format!("{what} (Windows error {code})")
        }
    }

    pub fn is_enabled() -> Result<bool, String> {
        let name = wide(RUN_VALUE_NAME);
        let r = with_key(RUN_SUBKEY, KEY_QUERY_VALUE, false, |key, api| {
            let mut size: u32 = 0;
            // Null data + size pointer: ERROR_SUCCESS iff the value exists
            // (Kotlin `isEnabled` does exactly this query).
            let code = unsafe {
                (api.query)(
                    key as *mut c_void,
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut size,
                )
            };
            match code {
                ERROR_SUCCESS => Ok(true),
                ERROR_FILE_NOT_FOUND => Ok(false),
                other => Err(other),
            }
        });
        match r {
            Ok(b) => Ok(b),
            // A missing Run key means the value cannot exist (Kotlin: false).
            Err(ERROR_FILE_NOT_FOUND) => Ok(false),
            Err(c) => Err(describe(c, "Could not read the startup entry")),
        }
    }

    pub fn set_enabled(enabled: bool, exe: &str) -> Result<(), String> {
        if enabled {
            if !exe_path_ok(exe) {
                return Err("Start with Windows needs the installed app".to_string());
            }
            let command = startup_command(exe);
            let data: Vec<u8> = wide(&command).iter().flat_map(|u| u.to_le_bytes()).collect();
            let size = u32::try_from(data.len()).map_err(|_| "Startup entry is too long".to_string())?;
            let name = wide(RUN_VALUE_NAME);
            with_key(RUN_SUBKEY, KEY_READ_WRITE, true, |key, api| {
                let code = unsafe {
                    (api.set_value)(key as *mut c_void, name.as_ptr(), 0, REG_SZ, data.as_ptr(), size)
                };
                if code == ERROR_SUCCESS { Ok(()) } else { Err(code) }
            })
            .map_err(|c| describe(c, "Could not write the startup entry"))
        } else {
            let name = wide(RUN_VALUE_NAME);
            let r = with_key(RUN_SUBKEY, KEY_READ_WRITE, false, |key, api| {
                let code = unsafe { (api.delete_value)(key as *mut c_void, name.as_ptr()) };
                if code == ERROR_SUCCESS || code == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(code)
                }
            });
            match r {
                Ok(()) => Ok(()),
                Err(ERROR_FILE_NOT_FOUND) => Ok(()),
                Err(c) => Err(describe(c, "Could not remove the startup entry")),
            }
        }
    }

    pub(super) fn nsis_install_location() -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\K4 Audio";
        let value = wide("UninstallString");
        let mut data = vec![0u16; 32768];
        let mut size = (data.len() * 2) as u32;
        let mut kind = 0;
        with_key(UNINSTALL, KEY_QUERY_VALUE, false, |key, api| {
            let code = unsafe {
                (api.query)(key as *mut c_void, value.as_ptr(), std::ptr::null_mut(), &mut kind, data.as_mut_ptr().cast(), &mut size)
            };
            if code == ERROR_SUCCESS { Ok(()) } else { Err(code) }
        }).ok()?;
        // NSIS writes a quoted path with no command-line options.
        let path = data.get(..(size / 2) as usize)?;
        let path = path.split(|&unit| unit == 0).next()?;
        let quote = b'"' as u16;
        let path = path.strip_prefix(&[quote])?.strip_suffix(&[quote])?;
        if kind != REG_SZ || path.contains(&quote) {
            return None;
        }
        let uninstaller = std::path::PathBuf::from(std::ffi::OsString::from_wide(path));
        if !uninstaller.is_absolute() || uninstaller.file_name()? != "uninstall.exe" || !uninstaller.is_file() {
            return None;
        }
        uninstaller.parent()?.canonicalize().ok()
    }
}

pub(crate) fn installed_nsis() -> bool {
    #[cfg(windows)]
    {
        let directory = std::env::current_exe().ok().and_then(|exe| exe.parent()?.canonicalize().ok());
        directory.is_some_and(|directory| imp::nsis_install_location() == Some(directory))
    }
    #[cfg(not(windows))]
    false
}

// ---------------------------------------------------------------------------
// color.ini import (Kotlin `ColorSchemes.parse` / `build`)
// ---------------------------------------------------------------------------

/// One imported scheme. `colors` carries the 15 Spicetify keys (hyphenated,
/// as in the ini file) plus the four aliases the Tauri UI scheme tiles use
/// (`bg` = main, `line` = text, `card`, `accent` = button), all `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedScheme {
    pub name: String,
    pub light: bool,
    pub colors: BTreeMap<String, String>,
}

type Rgb = (u8, u8, u8);

/// Kotlin `hexColor`: 6 hex digits (RGB) or 8 (ARGB, alpha dropped here).
fn hex_rgb(hex: &str) -> Option<Rgb> {
    if (hex.len() != 6 && hex.len() != 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some((((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8))
}

fn rgb_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// Kotlin `isLightColor` (Theme.kt): luma > 0.62 counts as light.
fn is_light(c: Rgb) -> bool {
    0.299 * f32::from(c.0) / 255.0 + 0.587 * f32::from(c.1) / 255.0 + 0.114 * f32::from(c.2) / 255.0 > 0.62
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

/// Parses Spicetify `color.ini` text exactly like Kotlin `ColorSchemes.parse`
/// (sections, `;`/`#` comments, `key = hex[#]RRGGBB[AA]` with `;` trailing
/// comments, key normalisation, sections needing `main` or `text`, defaults
/// from `build`), plus a UTF-8 BOM strip and the 64 KiB input cap. Errors
/// when the text holds no usable scheme (junk in, error out).
pub fn parse_color_ini(text: &str) -> Result<Vec<ImportedScheme>, String> {
    if text.len() > MAX_COLOR_INI_BYTES {
        return Err(format!("Colour scheme file is too large (max {} KiB)", MAX_COLOR_INI_BYTES / 1024));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut sections: Vec<(String, Vec<(String, Rgb)>)> = Vec::new();
    let mut current: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            let name = line[1..line.len() - 1].trim().to_string();
            current = Some(match sections.iter().position(|(n, _)| *n == name) {
                Some(i) => i,
                None => {
                    sections.push((name, Vec::new()));
                    sections.len() - 1
                }
            });
            continue;
        }
        let (Some(at), Some(idx)) = (line.find('='), current) else {
            continue;
        };
        let key = line[..at]
            .trim()
            .to_lowercase()
            .replace([' ', '_'], "-");
        let after = &line[at + 1..];
        let before_comment = after.split(';').next().unwrap_or("");
        let hex = before_comment.trim().strip_prefix('#').unwrap_or(before_comment.trim());
        let Some(rgb) = hex_rgb(hex) else { continue };
        let entries = &mut sections[idx].1;
        match entries.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = rgb,
            None => entries.push((key, rgb)),
        }
    }
    let schemes: Vec<ImportedScheme> = sections
        .iter()
        .filter_map(|(name, entries)| build_scheme(name, entries))
        .collect();
    if schemes.is_empty() {
        return Err("No colours were found in that file. Choose a Spicetify color.ini.".to_string());
    }
    Ok(schemes)
}

fn build_scheme(name: &str, entries: &[(String, Rgb)]) -> Option<ImportedScheme> {
    // Kotlin only requires a non-blank section name with main/text; refuse
    // names too long or with control chars so persisted ids stay sane.
    if name.is_empty()
        || name.chars().count() > 128
        || name.chars().any(|c| c.is_control())
    {
        return None;
    }
    let get = |k: &str| entries.iter().find(|(ek, _)| ek == k).map(|(_, v)| *v);
    if get("main").is_none() && get("text").is_none() {
        return None; // Kotlin: sections with neither main nor text are skipped
    }
    let main = get("main").unwrap_or((0x12, 0x12, 0x12));
    let text_c = get("text").unwrap_or(if is_light(main) { (0, 0, 0) } else { (255, 255, 255) });
    let sidebar = get("sidebar").unwrap_or(main);
    let player = get("player").unwrap_or(sidebar);
    let card = get("card").unwrap_or_else(|| lerp(main, text_c, 0.12));
    let button = get("button").unwrap_or(card);
    let mut colors: BTreeMap<String, String> = BTreeMap::new();
    let put = |colors: &mut BTreeMap<String, String>, key: &str, c: Rgb| {
        colors.insert(key.to_string(), rgb_hex(c));
    };
    put(&mut colors, "text", text_c);
    put(&mut colors, "subtext", get("subtext").unwrap_or_else(|| lerp(text_c, main, 0.3)));
    put(&mut colors, "main", main);
    put(&mut colors, "sidebar", sidebar);
    put(&mut colors, "player", player);
    put(&mut colors, "card", card);
    put(&mut colors, "shadow", get("shadow").unwrap_or(main));
    put(&mut colors, "selected-row", get("selected-row").unwrap_or(text_c));
    put(&mut colors, "button", button);
    put(&mut colors, "button-active", get("button-active").unwrap_or(card));
    put(&mut colors, "button-disabled", get("button-disabled").unwrap_or_else(|| lerp(main, text_c, 0.25)));
    put(&mut colors, "tab-active", get("tab-active").unwrap_or(card));
    put(&mut colors, "notification", get("notification").unwrap_or(button));
    put(&mut colors, "notification-error", get("notification-error").unwrap_or((0xe2, 0x21, 0x34)));
    put(&mut colors, "misc", get("misc").unwrap_or_else(|| lerp(main, text_c, 0.5)));
    // Aliases matching the Tauri UI scheme tiles (ui/src/main.ts SCHEMES):
    // bg=#main background, line=#text, card, accent=#button.
    put(&mut colors, "bg", main);
    put(&mut colors, "line", text_c);
    put(&mut colors, "accent", button);
    Some(ImportedScheme {
        name: name.to_string(),
        light: is_light(main),
        colors,
    })
}

/// True iff `s` is exactly `#rrggbb` (any case).
pub fn is_rrggbb(s: &str) -> bool {
    s.len() == 7
        && s.starts_with('#')
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

const KNOWN_COLOR_KEYS: &[&str] = &[
    "text", "subtext", "main", "sidebar", "player", "card", "shadow", "selected-row",
    "button", "button-active", "button-disabled", "tab-active", "notification",
    "notification-error", "misc", "bg", "line", "accent",
];

/// Validates one stored scheme value (settings.extra or a backup): a sane
/// name plus the four UI tokens as `#rrggbb`. Unknown colour keys and bad
/// values are dropped; a scheme without the core tokens is refused (None).
fn normalize_scheme_value(v: &Value) -> Option<ImportedScheme> {
    let obj = v.as_object()?;
    let name = obj.get("name")?.as_str()?.trim();
    if name.is_empty() || name.chars().count() > 128 || name.chars().any(|c| c.is_control()) {
        return None;
    }
    let raw = obj.get("colors")?.as_object()?;
    let mut colors: BTreeMap<String, String> = BTreeMap::new();
    for (k, val) in raw {
        if !KNOWN_COLOR_KEYS.contains(&k.as_str()) {
            continue;
        }
        let Some(hex) = val.as_str() else { continue };
        if is_rrggbb(hex) {
            colors.insert(k.clone(), hex.to_ascii_lowercase());
        }
    }
    for required in ["bg", "line", "card", "accent"] {
        if !colors.contains_key(required) {
            return None;
        }
    }
    let light = match obj.get("light").and_then(Value::as_bool) {
        Some(b) => b,
        None => colors
            .get("bg")
            .and_then(|h| hex_rgb(h.trim_start_matches('#')))
            .map(is_light)
            .unwrap_or(false),
    };
    Some(ImportedScheme {
        name: name.to_string(),
        light,
        colors,
    })
}

/// Sanitises a stored imported-schemes value: valid entries only, capped.
pub fn sanitize_imported_schemes(value: &Value) -> Vec<ImportedScheme> {
    let Some(arr) = value.as_array() else { return Vec::new() };
    let mut out: Vec<ImportedScheme> = Vec::new();
    for entry in arr {
        if let Some(s) = normalize_scheme_value(entry) {
            match out.iter_mut().find(|x| x.name == s.name) {
                Some(slot) => *slot = s,
                None => {
                    if out.len() >= MAX_IMPORTED_SCHEMES {
                        break;
                    }
                    out.push(s);
                }
            }
        }
    }
    out
}

/// Merges freshly parsed schemes into the stored ones (same name replaces,
/// Kotlin `ColorSchemes.import` semantics). Errors past the 8-scheme cap so
/// the command persists nothing on an over-the-cap import.
pub fn merge_imported_schemes(existing: &Value, incoming: &[ImportedScheme]) -> Result<Vec<ImportedScheme>, String> {
    let mut out = sanitize_imported_schemes(existing);
    for s in incoming {
        match out.iter_mut().find(|x| x.name == s.name) {
            Some(slot) => *slot = s.clone(),
            None => {
                if out.len() >= MAX_IMPORTED_SCHEMES {
                    return Err(format!("Too many imported colour schemes (max {MAX_IMPORTED_SCHEMES})"));
                }
                out.push(s.clone());
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Library backup bundle (JSON analogue of Kotlin `Maintenance` backup/restore)
// ---------------------------------------------------------------------------

/// A user-chosen backup path: absolute, local-disk, no `..`. Relative,
/// drive-relative, UNC/verbatim and root-only paths are refused.
pub fn validate_backup_path(path: &str) -> Result<PathBuf, String> {
    let p = path.trim();
    if p.is_empty() {
        return Err("Choose a backup file path".to_string());
    }
    if p.chars().any(|c| c.is_control()) {
        return Err("Invalid backup path".to_string());
    }
    if p.ends_with('\\') || p.ends_with('/') {
        return Err("Backup path must name a file".to_string());
    }
    if p.split(['\\', '/']).any(|seg| seg == "..") {
        return Err("Backup path must not contain ..".to_string());
    }
    if p.starts_with("\\\\") || p.starts_with("//") {
        return Err("Backup path must be a local file, not a network path".to_string());
    }
    let path = PathBuf::from(p);
    if !path.is_absolute() {
        return Err("Backup path must be absolute".to_string());
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir => return Err("Backup path must not contain ..".to_string()),
            Component::Prefix(prefix) => {
                // Disk prefixes look like `C:`; UNC/verbatim (`\\server\share`,
                // `\\?\C:\`) do not — only a local disk is accepted.
                let pfx = prefix.as_os_str().to_string_lossy();
                if !(pfx.len() == 2 && pfx.ends_with(':')) {
                    return Err("Backup path must be a local file, not a network path".to_string());
                }
            }
            _ => {}
        }
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Backup path must name a file".to_string())?;
    if name.contains(':') || name.ends_with('.') || name.ends_with(' ') {
        return Err("Invalid backup file name".to_string());
    }
    Ok(path)
}

fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    ["token", "secret", "password", "passwd", "apikey", "api_key", "api-key", "authorization", "privatekey", "private_key", "private-key"]
        .iter()
        .any(|p| lower.contains(p))
}

/// Recursively drops object entries whose key looks like a secret. Settings
/// values like `ytCookies` (an enum name, not a credential) are kept.
fn strip_secrets(v: &Value) -> Value {
    match v {
        Value::Object(obj) => {
            let mut out = Map::new();
            for (k, val) in obj {
                if !is_secret_key(k) {
                    out.insert(k.clone(), strip_secrets(val));
                }
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(strip_secrets).collect()),
        other => other.clone(),
    }
}

/// Settings as stored in a bundle: secrets stripped, and any imported
/// schemes re-validated (junk entries dropped, key removed when empty).
pub fn sanitize_settings_value(v: &Value) -> Value {
    let mut v = strip_secrets(v);
    if let Value::Object(obj) = &mut v {
        if let Some(raw) = obj.remove(IMPORTED_SCHEMES_KEY) {
            let cleaned = sanitize_imported_schemes(&raw);
            if !cleaned.is_empty() {
                if let Ok(clean) = serde_json::to_value(&cleaned) {
                    obj.insert(IMPORTED_SCHEMES_KEY.to_string(), clean);
                }
            }
        }
    }
    v
}

type LyricsSnapshot = std::collections::HashMap<String, crate::lyrics::Lyrics>;

pub struct BackupBundle {
    pub library: Value,
    pub settings: Value,
    pub lyrics: Option<LyricsSnapshot>,
}

/// Builds the versioned bundle written by `library_export`.
pub fn build_bundle(bundle: BackupBundle, exported_at_ms: i64) -> Result<Value, String> {
    let BackupBundle { library, settings, lyrics } = bundle;
    let mut value = json!({
        "format": BUNDLE_FORMAT,
        "version": BUNDLE_VERSION,
        "exportedAtMs": exported_at_ms,
        "library": library,
        "settings": sanitize_settings_value(&settings),
    });
    if let Some(lyrics) = lyrics {
        if lyrics.len() > MAX_BUNDLE_SONGS || lyrics.keys().any(|id| !valid_lyrics_backup_id(id)) {
            return Err("The saved lyrics exceed the backup limits or contain an invalid song ID".into());
        }
        value["lyrics"] = json!(lyrics);
    }
    Ok(value)
}

fn valid_lyrics_backup_id(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= 4096 && !id.chars().any(char::is_control)
}

fn check_count(obj: &Map<String, Value>, key: &str, cap: usize) -> Result<(), String> {
    if let Some(arr) = obj.get(key).and_then(Value::as_array) {
        if arr.len() > cap {
            return Err(format!("Backup is too large: too many {key}"));
        }
    }
    Ok(())
}

/// Parses + validates a backup bundle, returning library, settings and optional lyrics with
/// settings secret-stripped. The library is count-capped here and fully
/// de-duplicated and sanitized by `LibraryStore::restore_backup`.
pub fn parse_bundle(bytes: &[u8]) -> Result<BackupBundle, String> {
    if bytes.len() as u64 > MAX_BACKUP_BYTES {
        return Err("Backup file is too large (max 64 MiB)".to_string());
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|e| format!("Damaged backup file: {e}"))?;
    let obj = root.as_object().ok_or_else(|| "Damaged backup file".to_string())?;
    if obj.get("format").and_then(Value::as_str) != Some(BUNDLE_FORMAT) {
        return Err("This file is not a K4 Audio backup".to_string());
    }
    if obj.get("version").and_then(Value::as_i64) != Some(BUNDLE_VERSION) {
        return Err("This backup is from an incompatible version".to_string());
    }
    let library = obj
        .get("library")
        .filter(|v| v.is_object())
        .ok_or_else(|| "Damaged backup file: missing library".to_string())?;
    if let Some(lib) = library.as_object() {
        check_count(lib, "songs", MAX_BUNDLE_SONGS)?;
        check_count(lib, "playlists", MAX_BUNDLE_PLAYLISTS)?;
        check_count(lib, "playlistSongs", MAX_BUNDLE_PLAYLIST_SONGS)?;
        check_count(lib, "history", MAX_BUNDLE_HISTORY)?;
        if let Some(d) = lib.get("downloads").and_then(Value::as_object) {
            if d.len() > MAX_BUNDLE_DOWNLOADS {
                return Err("Backup is too large: too many downloads".to_string());
            }
        }
        if let Some(p) = lib.get("fallbackPins").and_then(Value::as_object) {
            if p.len() > MAX_BUNDLE_PINS {
                return Err("Backup is too large: too many fallback pins".to_string());
            }
        }
    }
    let settings = match obj.get("settings") {
        Some(s) if s.is_object() => sanitize_settings_value(s),
        Some(_) => return Err("Damaged backup file: settings must be an object".to_string()),
        None => json!({}),
    };
    let lyrics = obj.get("lyrics").map(|value| {
        let entries = value.as_object().ok_or("Damaged backup file: lyrics must be an object")?;
        if entries.len() > MAX_BUNDLE_SONGS {
            return Err("Backup is too large: too many lyrics entries".into());
        }
        let mut lyrics = LyricsSnapshot::with_capacity(entries.len());
        for (id, value) in entries {
            if !valid_lyrics_backup_id(id) || !value.is_object() {
                return Err("Damaged backup file: invalid lyrics entry".into());
            }
            let text: crate::lyrics::Lyrics = serde_json::from_value(value.clone())
                .map_err(|e| format!("Damaged backup lyrics: {e}"))?;
            if !text.is_empty() {
                lyrics.insert(id.clone(), text);
            }
        }
        Ok::<_, String>(lyrics)
    }).transpose()?;
    Ok(BackupBundle { library: library.clone(), settings, lyrics })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::atomic_write;
    use serde_json::json;

    #[test]
    fn startup_command_matches_kotlin_exactly() {
        // Kotlin StartupManager.startupCommand: "\"$exe\" --startup" (not --minimized).
        assert_eq!(
            startup_command(r"C:\Program Files\K4 Audio\k4-audio.exe"),
            r#""C:\Program Files\K4 Audio\k4-audio.exe" --startup"#
        );
        assert!(!startup_command("C:\\k4.exe").contains("--minimized"));
    }

    #[test]
    fn exe_path_ok_rejects_java_quotes_and_non_exe() {
        assert!(exe_path_ok(r"C:\app\k4-audio.exe"));
        assert!(exe_path_ok(r"C:\app\K4.EXE"));
        assert!(!exe_path_ok(r"C:\app\java.exe"));
        assert!(!exe_path_ok(r"C:\app\javaw.exe"));
        assert!(!exe_path_ok(r"C:\app\k4-audio"));
        assert!(!exe_path_ok(r#"C:\app\bad"name.exe"#));
        assert!(!exe_path_ok("C:\\app\\bad\u{1}name.exe"));
        assert!(!exe_path_ok(""));
    }

    #[test]
    fn color_ini_parses_like_kotlin_with_bom_crlf_and_comments() {
        let ini = "\u{feff}; a Spicetify theme\r\n# comment\r\n[my-theme]\r\n\
                   text = #FFFFFF ; inline note\r\nmain = 101010\r\n\
                   button = FF8800\r\nSelected_Row = AABBCC\r\nbogus = zzzzzz\r\n";
        let schemes = parse_color_ini(ini).expect("valid ini");
        assert_eq!(schemes.len(), 1);
        let s = &schemes[0];
        assert_eq!(s.name, "my-theme");
        assert!(!s.light);
        // UI aliases (main.ts SCHEMES: bg/line/card/accent).
        assert_eq!(s.colors["bg"], "#101010");
        assert_eq!(s.colors["line"], "#ffffff");
        assert_eq!(s.colors["accent"], "#ff8800");
        // card default = lerp(main, text, 0.12): 16 + (255-16)*0.12 = 44.68 -> 45.
        assert_eq!(s.colors["card"], "#2d2d2d");
        // Spicetify keys, key normalisation (Selected_Row -> selected-row).
        assert_eq!(s.colors["selected-row"], "#aabbcc");
        assert_eq!(s.colors["sidebar"], "#101010", "sidebar defaults to main");
        assert_eq!(s.colors["player"], "#101010", "player defaults to sidebar");
        assert_eq!(s.colors["button-active"], "#2d2d2d", "button-active defaults to card");
        assert_eq!(s.colors["notification"], "#ff8800", "notification defaults to button");
        assert_eq!(s.colors["notification-error"], "#e22134", "Kotlin default");
        for (k, v) in &s.colors {
            assert!(is_rrggbb(v), "{k}={v} must be #rrggbb");
        }
    }

    #[test]
    fn color_ini_light_main_defaults_text_to_black() {
        let schemes = parse_color_ini("[pale]\nmain = FFFFFF\n").expect("valid");
        assert!(schemes[0].light);
        assert_eq!(schemes[0].colors["line"], "#000000");
        assert_eq!(schemes[0].colors["text"], "#000000");
        // subtext default lerp(text=black, main=white, 0.3) = 76.5 -> 77 (0x4d).
        assert_eq!(schemes[0].colors["subtext"], "#4d4d4d");
    }

    #[test]
    fn color_ini_accepts_argb_and_text_only_sections() {
        let ini = "[argb]\ntext = 80FF0000\n[only-text]\ntext = 112233\n";
        let schemes = parse_color_ini(ini).expect("valid");
        assert_eq!(schemes.len(), 2);
        assert_eq!(schemes[0].colors["text"], "#ff0000", "alpha dropped, RGB kept");
        assert_eq!(schemes[0].colors["main"], "#121212", "Kotlin main default");
        assert_eq!(schemes[1].colors["line"], "#112233");
    }

    #[test]
    fn color_ini_rejects_junk_oversize_and_unusable_sections() {
        assert!(parse_color_ini("").is_err());
        assert!(parse_color_ini("hello world\nfoo = bar\n").is_err(), "no section");
        assert!(parse_color_ini("[x]\nbutton = AABBCC\n").is_err(), "needs main or text");
        assert!(parse_color_ini("[x]\nmain = nothex\n").is_err());
        let big = format!("[x]\nmain = 000000\n{}", ";".repeat(MAX_COLOR_INI_BYTES));
        assert!(parse_color_ini(&big).is_err(), "over 64 KiB refused");
        // Lines before any section are ignored (Kotlin), valid section still parses.
        let ok = parse_color_ini("main = 000000\n[s]\nmain = 000000\n").expect("valid");
        assert_eq!(ok.len(), 1);
    }

    #[test]
    fn merge_imported_replaces_same_name_and_caps_at_eight() {
        let one = parse_color_ini("[a]\nmain = 000000\ntext = FFFFFF\n").expect("valid");
        let merged = merge_imported_schemes(&Value::Null, &one).expect("merge");
        assert_eq!(merged.len(), 1);
        let changed = parse_color_ini("[a]\nmain = FFFFFF\n").expect("valid");
        let merged = merge_imported_schemes(&serde_json::to_value(&merged).unwrap(), &changed).expect("merge");
        assert_eq!(merged.len(), 1, "same name replaces");
        assert_eq!(merged[0].colors["bg"], "#ffffff");

        let many: Vec<ImportedScheme> = (0..9)
            .map(|i| ImportedScheme {
                name: format!("s{i}"),
                light: false,
                colors: BTreeMap::from([("bg".into(), "#000000".into())]),
            })
            .collect();
        assert!(merge_imported_schemes(&Value::Null, &many).is_err(), "9th scheme refused");
    }

    #[test]
    fn sanitize_imported_drops_bad_hex_and_junk() {
        assert!(sanitize_imported_schemes(&json!("junk")).is_empty());
        assert!(sanitize_imported_schemes(&json!({})).is_empty());
        let v = json!([{"name":"bad","colors":{"bg":"red"}}]);
        assert!(sanitize_imported_schemes(&v).is_empty(), "missing core tokens refused");
        let good = json!([{"name":"ok","light":true,"colors":{"bg":"#AABBCC","line":"#000000","card":"#111111","accent":"#222222","bogus":"#333333"}}]);
        let out = sanitize_imported_schemes(&good);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].colors["bg"], "#aabbcc", "normalised lowercase");
        assert!(!out[0].colors.contains_key("bogus"), "unknown keys dropped");
    }

    #[test]
    fn backup_path_must_be_absolute_local_without_dotdot() {
        assert!(validate_backup_path(r"C:\backups\k4-backup.json").is_ok());
        assert!(validate_backup_path(r"D:\k4.json").is_ok());
        for bad in [
            "",
            "   ",
            "backup.json",
            r"C:backup.json",
            r"\backup.json",
            r"\\server\share\backup.json",
            "//server/share/backup.json",
            r"C:\a\..\backup.json",
            r"C:\a/../backup.json",
            r"C:\",
            r"C:\backups\",
            r"C:\backups\backup.json:hidden",
        ] {
            assert!(validate_backup_path(bad).is_err(), "must reject {bad:?}");
        }
    }

    #[test]
    fn bundle_round_trips_and_strips_secrets() {
        let library = json!({"version":1,"songs":[],"playlists":[],"playlistSongs":[],"history":[],"downloads":{},"fallbackPins":{}});
        let settings = json!({
            "volume": 50,
            "ytCookies": "Chrome",
            "myToken": "hunter2",
            "nested": {"api_key": "xyz", "keep": 1},
            "importedColorSchemes": [
                {"name":"ok","colors":{"bg":"#000000","line":"#ffffff","card":"#111111","accent":"#222222"}},
                {"name":"bad","colors":{"bg":"oops"}}
            ]
        });
        let fixture = crate::lyrics::Lyrics { plain: "Saved text".into(), synced: "[00:05]Saved text".into() };
        let bundle = build_bundle(BackupBundle {
            library: library.clone(), settings, lyrics: Some(LyricsSnapshot::from([("song".into(), fixture.clone())])),
        }, 123).unwrap();
        assert_eq!(bundle["format"], "k4audio-backup");
        assert_eq!(bundle["version"], 1);
        assert_eq!(bundle["exportedAtMs"], 123);
        let s = &bundle["settings"];
        assert_eq!(s["volume"], 50);
        assert_eq!(s["ytCookies"], "Chrome", "enum name is not a credential");
        assert!(s.get("myToken").is_none(), "secret key stripped");
        assert!(s["nested"].get("api_key").is_none(), "nested secret stripped");
        assert_eq!(s["nested"]["keep"], 1);
        assert_eq!(s["importedColorSchemes"].as_array().map(Vec::len), Some(1), "bad scheme dropped");

        let bytes = serde_json::to_vec(&bundle).unwrap();
        let decoded = parse_bundle(&bytes).expect("round trip");
        assert_eq!(decoded.library, library);
        assert_eq!(decoded.settings["volume"], 50);
        assert_eq!(decoded.lyrics.unwrap()["song"], fixture);
    }

    #[test]
    fn bundle_rejects_wrong_format_version_and_junk() {
        assert!(parse_bundle(b"not json").is_err());
        assert!(parse_bundle(b"[1,2]").is_err());
        for (label, v) in [
            ("format", json!({"format":"other","version":1,"library":{}})),
            ("version", json!({"format":"k4audio-backup","version":2,"library":{}})),
            ("no-library", json!({"format":"k4audio-backup","version":1})),
            ("settings-not-object", json!({"format":"k4audio-backup","version":1,"library":{},"settings":5})),
            ("lyrics-not-object", json!({"format":"k4audio-backup","version":1,"library":{},"lyrics":null})),
            ("malformed-lyrics", json!({"format":"k4audio-backup","version":1,"library":{},"lyrics":{"a":{"synced":5}}})),
        ] {
            let bytes = serde_json::to_vec(&v).unwrap();
            assert!(parse_bundle(&bytes).is_err(), "{label} must be refused");
        }
        // Count caps: an absurd song count is refused before deserialisation cost matters.
        let huge = json!({"format":"k4audio-backup","version":1,
            "library":{"songs": vec![Value::Null; MAX_BUNDLE_SONGS + 1]}});
        let bytes = serde_json::to_vec(&huge).unwrap();
        assert!(parse_bundle(&bytes).is_err());
    }

    #[test]
    fn bundle_export_writes_atomically_via_the_shared_helper_shape() {
        // The command writes with paths::atomic_write; prove the bundle bytes
        // survive that helper unchanged at a validated path.
        let dir = std::env::temp_dir().join(format!("k4-bundle-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = validate_backup_path(&dir.join("k4-backup.json").to_string_lossy()).expect("temp path ok");
        let bundle = build_bundle(BackupBundle { library: json!({"version":1}), settings: json!({}), lyrics: None }, 7).unwrap();
        atomic_write(&target, &serde_json::to_vec(&bundle).unwrap()).unwrap();
        let decoded = parse_bundle(&std::fs::read(&target).unwrap()).expect("re-read");
        assert_eq!(decoded.library["version"], 1);
        assert!(decoded.lyrics.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
