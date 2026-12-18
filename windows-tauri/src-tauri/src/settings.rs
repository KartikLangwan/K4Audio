//! Settings: the playback-relevant subset of Kotlin's `settings.json`, typed, with every
//! unknown key preserved verbatim (appearance etc. is UI-owned and round-trips untouched).
//! Same file and key names as `windows/.../prefs/Settings.kt`, so both apps can share the file.

use crate::paths::atomic_write;
use crate::{log, util};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioQuality {
    DataSaver,
    Balanced,
    #[default]
    High,
}

impl AudioQuality {
    pub fn saavn(&self) -> &'static str {
        match self {
            AudioQuality::DataSaver => "96",
            AudioQuality::Balanced => "160",
            AudioQuality::High => "320",
        }
    }
    pub fn youtube_itags(&self) -> &'static [i64] {
        match self {
            AudioQuality::DataSaver => &[250, 249, 139],
            AudioQuality::Balanced => &[140, 251],
            AudioQuality::High => &[774, 251, 140], // 774: 256 kbps Opus when YouTube offers it
        }
    }
    pub fn from_name(s: &str) -> Option<AudioQuality> {
        match s {
            "DataSaver" => Some(AudioQuality::DataSaver),
            "Balanced" => Some(AudioQuality::Balanced),
            "High" => Some(AudioQuality::High),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn from_name(s: &str) -> Option<RepeatMode> {
        match s {
            "Off" => Some(RepeatMode::Off),
            "All" => Some(RepeatMode::All),
            "One" => Some(RepeatMode::One),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum YtCookies {
    #[default]
    None,
    Chrome,
    Edge,
    Firefox,
}

impl YtCookies {
    pub fn browser(&self) -> Option<&'static str> {
        match self {
            YtCookies::None => None,
            YtCookies::Chrome => Some("chrome"),
            YtCookies::Edge => Some("edge"),
            YtCookies::Firefox => Some("firefox"),
        }
    }
    pub fn from_name(s: &str) -> Option<YtCookies> {
        match s {
            "None" => Some(YtCookies::None),
            "Chrome" => Some(YtCookies::Chrome),
            "Edge" => Some(YtCookies::Edge),
            "Firefox" => Some(YtCookies::Firefox),
            _ => None,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_volume() -> i64 {
    80
}
fn default_speed() -> f64 {
    1.0
}
fn default_audio_device() -> String {
    "auto".to_string()
}
fn default_window_width() -> i64 {
    1280
}
fn default_window_height() -> i64 {
    800
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsData {
    #[serde(default = "default_true")]
    pub smart_fallback: bool,
    #[serde(default)]
    pub audio_quality: AudioQuality,
    #[serde(default)]
    pub yt_cookies: YtCookies,
    #[serde(default = "default_true")]
    pub persistent_queue: bool,
    #[serde(default = "default_true")]
    pub resume_on_start: bool,
    #[serde(default)]
    pub repeat_mode: RepeatMode,
    #[serde(default)]
    pub shuffle_enabled: bool,
    #[serde(default = "default_volume")]
    pub volume: i64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_audio_device")]
    pub audio_device: String,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub discord_presence: bool,
    #[serde(default = "default_true")]
    pub start_minimized_on_startup: bool,
    #[serde(default = "default_window_width")]
    pub window_width: i64,
    #[serde(default = "default_window_height")]
    pub window_height: i64,
    #[serde(default)]
    pub window_maximized: bool,
    #[serde(default)]
    pub local_folders: String,
    /// Every other key from settings.json, preserved verbatim on save.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Default for SettingsData {
    fn default() -> SettingsData {
        SettingsData {
            smart_fallback: true,
            audio_quality: AudioQuality::High,
            yt_cookies: YtCookies::None,
            persistent_queue: true,
            resume_on_start: true,
            repeat_mode: RepeatMode::Off,
            shuffle_enabled: false,
            volume: 80,
            muted: false,
            audio_device: "auto".to_string(),
            speed: 1.0,
            minimize_to_tray: true,
            discord_presence: true,
            start_minimized_on_startup: true,
            window_width: 1280,
            window_height: 800,
            window_maximized: false,
            local_folders: String::new(),
            extra: Map::new(),
        }
    }
}

pub struct SettingsStore {
    file: PathBuf,
    data: RwLock<SettingsData>,
    writer: Mutex<()>,
}

#[derive(Serialize, Deserialize)]
struct RestoreJournal {
    id: u64,
    previous: Option<String>,
    written_hash: String,
}

fn settings_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read_settings_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read restore state: {error}")),
    }
}

fn remove_restore_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clear restore state: {error}")),
    }
}

impl SettingsStore {
    pub fn new(file: PathBuf) -> SettingsStore {
        let data = load(&file);
        SettingsStore {
            file,
            data: RwLock::new(data),
            writer: Mutex::new(()),
        }
    }

    pub fn snapshot(&self) -> SettingsData {
        util::rw_read(&self.data).clone()
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        util::rw_read(&self.data).repeat_mode
    }

    pub fn discord_presence(&self) -> bool {
        util::rw_read(&self.data).discord_presence
    }

    pub fn minimize_to_tray(&self) -> bool {
        util::rw_read(&self.data).minimize_to_tray
    }

    /// Applies a JSON patch object: known keys are type-checked/clamped, unknown keys are
    /// kept in `extra`, `null` removes/resets. Persists immediately (tiny file).
    pub fn update_patch(&self, patch: &Value) -> SettingsData {
        self.try_update_patch(patch).unwrap_or_else(|error| {
            log::warn("Settings", &error);
            self.snapshot()
        })
    }

    pub fn try_update_patch(&self, patch: &Value) -> Result<SettingsData, String> {
        let obj = patch.as_object().ok_or("Settings patch must be an object.")?;
        // Readers keep seeing the last saved snapshot while disk I/O is in progress.
        let _writer = util::lock(&self.writer);
        let previous = self.snapshot();
        let next = patched_settings(&previous, obj);
        if next == previous {
            return Ok(next);
        }
        let bytes = serde_json::to_vec(&next).map_err(|e| format!("Could not encode settings: {e}"))?;
        atomic_write(&self.file, &bytes).map_err(|e| format!("Could not save settings: {e}"))?;
        *util::rw_write(&self.data) = next.clone();
        Ok(next)
    }

    pub fn restore_journal_path(file: &Path) -> PathBuf {
        file.with_extension("json.restore-journal")
    }

    /// Hold the settings writer until the library commits. Publish settings to readers only on success.
    pub(crate) fn restore_with_library(
        &self,
        patch: &Value,
        id: u64,
        commit_library: impl FnOnce() -> Result<(), String>,
    ) -> Result<SettingsData, String> {
        let obj = patch.as_object().ok_or("Settings patch must be an object.")?;
        let _writer = util::lock(&self.writer);
        let file = Self::restore_journal_path(&self.file);
        if self.has_restore_journal()? {
            return Err("Restart K4 Audio to finish recovering the previous JSON restore.".into());
        }
        let previous = self.snapshot();
        let next = patched_settings(&previous, obj);
        if previous == next {
            commit_library()?;
            return Ok(previous);
        }
        let bytes = serde_json::to_vec(&next).map_err(|e| format!("Could not encode restored settings: {e}"))?;
        let journal = RestoreJournal { id, previous: read_settings_text(&self.file)?, written_hash: settings_hash(&bytes) };
        let record = serde_json::to_vec(&journal).map_err(|e| format!("Could not encode restore recovery: {e}"))?;
        atomic_write(&file, &record).map_err(|e| format!("Could not record restore recovery: {e}"))?;

        if let Err(e) = atomic_write(&self.file, &bytes) {
            // The failed atomic write left the old settings in place.
            clear_restore_record(&file);
            return Err(format!("Could not save restored settings: {e}"));
        }
        if let Err(e) = commit_library() {
            if let Err(rollback) = Self::recover_restore(&self.file, |_| Ok(false)) {
                return Err(format!("{e}. Could not recover previous settings: {rollback}. Restart K4 Audio to retry recovery."));
            }
            return Err(e);
        }
        *util::rw_write(&self.data) = next.clone();
        clear_restore_record(&file);
        Ok(next)
    }

    fn has_restore_journal(&self) -> Result<bool, String> {
        match std::fs::metadata(Self::restore_journal_path(&self.file)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("Could not check restore recovery: {e}")),
        }
    }

    /// Run before opening either store. A matching library commit ID makes the new settings final.
    pub(crate) fn recover_restore(
        settings: &Path,
        library_committed: impl FnOnce(u64) -> Result<bool, String>,
    ) -> Result<(), String> {
        let file = Self::restore_journal_path(settings);
        let Some(record) = read_settings_text(&file)? else { return Ok(()) };
        let journal: RestoreJournal = serde_json::from_str(&record)
            .map_err(|e| format!("Damaged restore recovery record: {e}"))?;
        if !library_committed(journal.id)? {
            let current = read_settings_text(settings)?;
            // Recover only our write, preserving a later change made outside the transaction.
            if current.is_some_and(|text| settings_hash(text.as_bytes()) == journal.written_hash) {
                if let Some(previous) = journal.previous {
                    atomic_write(settings, previous.as_bytes()).map_err(|e| format!("Could not recover settings: {e}"))?;
                } else {
                    remove_restore_file(settings)?;
                }
            }
        }
        remove_restore_file(&file)
    }

    /// Sets one known key (persisted), used by player commands.
    pub fn put_one(&self, key: &str, value: Value) {
        let mut patch = Map::new();
        patch.insert(key.to_string(), value);
        let _ = self.update_patch(&Value::Object(patch));
    }

}

fn clear_restore_record(file: &Path) {
    if let Err(error) = remove_restore_file(file) {
        log::warn("Restore", &error);
    }
}

fn patched_settings(previous: &SettingsData, patch: &Map<String, Value>) -> SettingsData {
    let mut next = previous.clone();
    for (key, value) in patch {
        if let Some(&(_, rust)) = SHARED_APPEARANCE.iter().find(|&&(kotlin, _)| kotlin == key) {
            // Backups may contain both names. An explicit Rust key wins within one patch.
            if !patch.contains_key(rust) {
                if value.is_null() {
                    apply_key(&mut next, rust, value);
                } else if let Some(converted) = from_kotlin_appearance(rust, value) {
                    apply_key(&mut next, rust, &converted);
                    next.extra.insert(key.clone(), value.clone());
                }
            }
        } else {
            apply_key(&mut next, key, value);
        }
    }
    next
}

fn apply_key(st: &mut SettingsData, key: &str, value: &Value) {
    // `null` resets a known key to its default (unknown keys are removed below).
    // Every arm honours that now — previously only repeatMode did, the rest
    // silently kept the current value despite the documented contract.
    let reset = value.is_null();
    match key {
        "smartFallback" => st.smart_fallback = if reset { true } else { value.as_bool().unwrap_or(st.smart_fallback) },
        "audioQuality" => {
            if reset {
                st.audio_quality = AudioQuality::High;
            } else if let Some(s) = value.as_str() {
                if let Some(q) = AudioQuality::from_name(s) {
                    st.audio_quality = q;
                }
            }
        }
        "ytCookies" => {
            if reset {
                st.yt_cookies = YtCookies::None;
            } else if let Some(s) = value.as_str() {
                if let Some(c) = YtCookies::from_name(s) {
                    st.yt_cookies = c;
                }
            }
        }
        "persistentQueue" => st.persistent_queue = if reset { true } else { value.as_bool().unwrap_or(st.persistent_queue) },
        "resumeOnStart" => st.resume_on_start = if reset { true } else { value.as_bool().unwrap_or(st.resume_on_start) },
        "repeatMode" => match value.as_str().and_then(RepeatMode::from_name) {
            Some(m) => st.repeat_mode = m,
            None => {
                if reset {
                    st.repeat_mode = RepeatMode::Off;
                }
            }
        },
        "shuffleEnabled" => st.shuffle_enabled = if reset { false } else { value.as_bool().unwrap_or(st.shuffle_enabled) },
        "volume" => {
            if reset {
                st.volume = default_volume();
            } else if let Some(v) = value.as_i64() {
                st.volume = v.clamp(0, 100);
            } else if let Some(v) = value.as_f64() {
                st.volume = (v.round() as i64).clamp(0, 100);
            }
        }
        "muted" => st.muted = if reset { false } else { value.as_bool().unwrap_or(st.muted) },
        "audioDevice" => {
            if reset {
                st.audio_device = default_audio_device();
            } else if let Some(s) = value.as_str() {
                // Trust boundary: this string goes to mpv as a C string and is
                // persisted. Empty/oversize/control-char values are refused
                // (the player command additionally restricts to auto/wasapi).
                if !s.is_empty() && s.len() <= 512 && !s.chars().any(|c| c.is_control()) {
                    st.audio_device = s.to_string();
                }
            }
        }
        "speed" => {
            if reset {
                st.speed = default_speed();
            } else if let Some(v) = value.as_f64() {
                if v.is_finite() {
                    st.speed = v.clamp(0.25, 3.0);
                }
            }
        }
        "minimizeToTray" => st.minimize_to_tray = if reset { true } else { value.as_bool().unwrap_or(st.minimize_to_tray) },
        "discordPresence" => st.discord_presence = if reset { true } else { value.as_bool().unwrap_or(st.discord_presence) },
        "startMinimizedOnStartup" => st.start_minimized_on_startup = if reset { true } else { value.as_bool().unwrap_or(st.start_minimized_on_startup) },
        "windowWidth" => {
            if reset {
                st.window_width = default_window_width();
            } else if let Some(v) = value.as_i64() {
                st.window_width = v.clamp(320, 7680);
            }
        }
        "windowHeight" => {
            if reset {
                st.window_height = default_window_height();
            } else if let Some(v) = value.as_i64() {
                st.window_height = v.clamp(240, 4320);
            }
        }
        "windowMaximized" => st.window_maximized = if reset { false } else { value.as_bool().unwrap_or(st.window_maximized) },
        "localFolders" => {
            if reset {
                st.local_folders = String::new();
            } else if let Some(s) = value.as_str() {
                st.local_folders = s.to_string();
            }
        }
        "themeMode" if !reset => {
            if let Some(mode) = value.as_str().and_then(kotlin_theme_mode) {
                st.extra.insert(key.to_string(), mode.into());
            }
        }
        _ => {
            if reset {
                st.extra.remove(key);
            } else {
                st.extra.insert(key.to_string(), value.clone());
            }
            mirror_appearance_key(&mut st.extra, key, value);
        }
    }
}

fn is_known(key: &str) -> bool {
    matches!(
        key,
        "smartFallback"
            | "audioQuality"
            | "ytCookies"
            | "persistentQueue"
            | "resumeOnStart"
            | "repeatMode"
            | "shuffleEnabled"
            | "volume"
            | "muted"
            | "audioDevice"
            | "speed"
            | "minimizeToTray"
            | "discordPresence"
            | "startMinimizedOnStartup"
            | "windowWidth"
            | "windowHeight"
            | "windowMaximized"
            | "localFolders"
    )
}

fn load(file: &Path) -> SettingsData {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::InvalidData {
                log::warn("Settings", &format!("Unreadable settings (not UTF-8), using defaults: {e}"));
                crate::paths::preserve_corrupt(file);
            }
            return SettingsData::default();
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            log::warn("Settings", &format!("Unreadable settings, using defaults: {e}"));
            // Keep the damaged file (Kotlin behaviour): move aside, never destroy,
            // so the next save cannot silently overwrite the only copy.
            crate::paths::preserve_corrupt(file);
            return SettingsData::default();
        }
    };
    let obj = match value.as_object() {
        Some(o) => o.clone(),
        None => {
            log::warn("Settings", "Settings file is not a JSON object, using defaults");
            crate::paths::preserve_corrupt(file);
            return SettingsData::default();
        }
    };
    let mut st = SettingsData::default();
    for (key, value) in obj.iter() {
        if is_known(key) {
            apply_key(&mut st, key, value);
        } else {
            st.extra.insert(key.clone(), value.clone());
        }
    }
    adopt_old_names(&mut st.extra);
    st
}

const SHARED_APPEARANCE: &[(&str, &str)] = &[
    ("reducedMotion", "reduceMotion"),
    ("equalizerPreset", "eqPreset"),
    ("glassmorphism", "glass"),
    ("colorScheme", "scheme"),
    ("accentColorHex", "accent"),
];

fn from_kotlin_appearance(key: &str, value: &Value) -> Option<Value> {
    match key {
        "reduceMotion" | "glass" => value.as_bool().map(Value::from),
        "eqPreset" | "scheme" => value.as_str().map(Value::from),
        "accent" => value.as_str().filter(|s| crate::system::is_rrggbb(s))
            .map(|s| Value::from(if s.eq_ignore_ascii_case("#F5F5F5") { "" } else { s })),
        _ => None,
    }
}

/// Refresh aliases from the Kotlin keys. Kotlin preserves the Rust keys when
/// it writes, so an old alias can otherwise hide a more recent Kotlin choice.
fn adopt_old_names(extra: &mut Map<String, Value>) {
    if let Some(Value::String(mode)) = extra.get_mut("themeMode") {
        if let Some(canonical) = kotlin_theme_mode(mode) {
            *mode = canonical.into();
        }
    }
    for &(old, new) in SHARED_APPEARANCE {
        if let Some(shared) = extra.get(old) {
            // Keep a richer Rust representation (such as an imported scheme
            // prefix) when it already represents the same choice.
            let in_sync = extra.get(new).and_then(|value| to_kotlin_appearance(new, value))
                .is_some_and(|mirror| mirror == *shared);
            if !in_sync {
                if let Some(value) = from_kotlin_appearance(new, shared) {
                    extra.insert(new.to_string(), value);
                }
            }
        }
    }
    if !extra.contains_key("importedColorSchemes") {
        let schemes = extra.get("importedSchemes").and_then(Value::as_str)
            .and_then(|ini| crate::system::parse_color_ini(ini).ok());
        if let Some(mut schemes) = schemes {
            // The desktop UI supports up to eight imported themes. Keep the original INI intact.
            schemes.truncate(8);
            if let Ok(value) = serde_json::to_value(schemes) {
                extra.insert("importedColorSchemes".into(), value);
            }
        }
    }
}

fn kotlin_theme_mode(mode: &str) -> Option<&'static str> {
    match mode.to_ascii_lowercase().as_str() {
        "light" => Some("Light"),
        "dark" => Some("Dark"),
        "system" => Some("System"),
        _ => None,
    }
}

fn to_kotlin_appearance(key: &str, value: &Value) -> Option<Value> {
    match key {
        "reduceMotion" | "glass" => value.as_bool().map(Value::from),
        "eqPreset" => value.as_str().map(Value::from),
        "accent" => value.as_str().map(|accent| {
            Value::from(if accent.is_empty() { "#F5F5F5" } else { accent })
        }),
        "scheme" => value.as_str().map(|scheme| {
            Value::from(if matches!(scheme, "k4-light" | "k4-dark") {
                ""
            } else {
                scheme.strip_prefix("imported:").unwrap_or(scheme)
            })
        }),
        _ => None,
    }
}

fn mirror_appearance_key(extra: &mut Map<String, Value>, key: &str, value: &Value) {
    let Some(&(old, _)) = SHARED_APPEARANCE.iter().find(|&&(_, rust)| rust == key) else { return };
    if let Some(mirrored) = to_kotlin_appearance(key, value) {
        extra.insert(old.to_string(), mirrored);
    } else if value.is_null() {
        extra.remove(old);
    }
}

impl SettingsData {
    /// A pass-through switch saved by the UI (or by the old app).
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.extra.get(key).and_then(Value::as_bool).unwrap_or(default)
    }

    /// Folders of local music: the user's Music folder (always, as in the old app) plus the added ones.
    /// Separated by ';' — a comma is a legal character in a Windows folder name.
    pub fn music_folders(&self) -> Vec<String> {
        let music = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Music").display().to_string());
        let mut out: Vec<String> = Vec::new();
        for f in music.into_iter().chain(self.local_folders.split(';').map(|f| f.trim().to_string())) {
            if !f.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&f)) {
                out.push(f);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn failed_save_keeps_the_last_snapshot_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("k4-settings-write-test-{}", std::process::id()));
        let file = dir.join("settings.json");
        // Force an error at the replace step by using a directory as the destination.
        std::fs::create_dir_all(&file).unwrap();
        let store = SettingsStore::new(file.clone());
        assert!(store.try_update_patch(&json!({"volume": 12})).is_err());
        assert_eq!(store.snapshot().volume, 80);
        assert!(file.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn appearance_writes_remain_readable_by_kotlin() {
        let mut st = SettingsData::default();
        apply_key(&mut st, "themeMode", &json!("light"));
        apply_key(&mut st, "glass", &json!(false));
        apply_key(&mut st, "scheme", &json!("dracula"));
        apply_key(&mut st, "accent", &json!("#FF5E62"));
        assert_eq!(st.extra["themeMode"], "Light");
        assert_eq!(st.extra["glassmorphism"], false);
        assert_eq!(st.extra["colorScheme"], "dracula");
        assert_eq!(st.extra["accentColorHex"], "#FF5E62");
        apply_key(&mut st, "scheme", &json!("k4-light"));
        assert_eq!(st.extra["colorScheme"], "");
        apply_key(&mut st, "accent", &Value::Null);
        assert!(!st.extra.contains_key("accentColorHex"));
    }

    #[test]
    fn kotlin_appearance_changes_replace_stale_aliases() {
        let Value::Object(mut extras) = json!({
            "themeMode": "LIGHT", "scheme":"dracula", "colorScheme":"",
            "accent":"#FF5E62", "accentColorHex":"#f5f5f5",
            "glass":true, "glassmorphism":false,
            "eqPreset":"Flat", "equalizerPreset":"Vocal",
            "reduceMotion":false, "reducedMotion":true,
            "anotherPreference":"keep"
        }) else { unreachable!() };
        adopt_old_names(&mut extras);
        assert_eq!(extras["themeMode"], "Light");
        assert_eq!(extras["scheme"], "");
        assert_eq!(extras["accent"], "");
        assert_eq!(extras["glass"], false);
        assert_eq!(extras["eqPreset"], "Vocal");
        assert_eq!(extras["reduceMotion"], true);
        assert_eq!(extras["anotherPreference"], "keep");

        extras.insert("scheme".into(), "imported:Night".into());
        extras.insert("colorScheme".into(), "Night".into());
        extras.insert("glassmorphism".into(), "invalid".into());
        adopt_old_names(&mut extras);
        assert_eq!(extras["scheme"], "imported:Night");
        assert_eq!(extras["glass"], false);
    }

    #[test]
    fn settings_patches_handle_legacy_names_and_backups_with_both_aliases() {
        let patch = json!({"glassmorphism":false,"reducedMotion":true,"colorScheme":"nord-dark","accentColorHex":"#F5F5F5"});
        let previous = patched_settings(&SettingsData::default(), patch.as_object().unwrap());
        assert_eq!(previous.extra["glass"], false);
        assert_eq!(previous.extra["reduceMotion"], true);
        assert_eq!(previous.extra["scheme"], "nord-dark");
        assert_eq!(previous.extra["accent"], "");
        let patch = json!({"glassmorphism":false,"glass":true,"reducedMotion":null});
        let next = patched_settings(&previous, patch.as_object().unwrap());
        assert_eq!(next.extra["glass"], true);
        assert_eq!(next.extra["glassmorphism"], true);
        assert!(!next.extra.contains_key("reduceMotion"));
        assert!(!next.extra.contains_key("reducedMotion"));
    }

    #[test]
    fn default_player_settings() {
        let d = SettingsData::default();
        assert!(d.smart_fallback && d.persistent_queue && d.resume_on_start);
        assert_eq!(d.audio_quality, AudioQuality::High);
        assert_eq!(d.volume, 80);
        assert_eq!(d.audio_device, "auto");
        assert_eq!(d.speed, 1.0);
        // Derived enum defaults are the Kotlin ones (serde `default` relies on them).
        assert_eq!(AudioQuality::default(), AudioQuality::High);
        assert_eq!(RepeatMode::default(), RepeatMode::Off);
        assert_eq!(YtCookies::default(), YtCookies::None);
        assert_eq!(serde_json::to_value(RepeatMode::Off).unwrap(), "Off");
        assert_eq!(AudioQuality::default().saavn(), "320");
    }

    #[test]
    fn startup_visibility_and_discord_default_on_and_respect_saved_opt_outs() {
        let mut fresh: SettingsData = serde_json::from_value(json!({})).unwrap();
        assert!(fresh.minimize_to_tray);
        assert!(fresh.discord_presence);
        assert!(fresh.start_minimized_on_startup);
        let opted_out: SettingsData = serde_json::from_value(json!({"minimizeToTray":false})).unwrap();
        assert!(!opted_out.minimize_to_tray);
        apply_key(&mut fresh, "minimizeToTray", &json!(false));
        assert!(!fresh.minimize_to_tray);
        apply_key(&mut fresh, "minimizeToTray", &Value::Null);
        assert!(fresh.minimize_to_tray);
        for key in ["discordPresence", "startMinimizedOnStartup"] {
            apply_key(&mut fresh, key, &json!(false));
            assert_eq!(serde_json::to_value(&fresh).unwrap()[key], false);
            apply_key(&mut fresh, key, &Value::Null);
            assert_eq!(serde_json::to_value(&fresh).unwrap()[key], true);
        }
    }

    #[test]
    fn patch_clamps_and_preserves_unknown() {
        let mut st = SettingsData::default();
        apply_key(&mut st, "volume", &json!(250));
        assert_eq!(st.volume, 100);
        apply_key(&mut st, "speed", &json!(9.0));
        assert_eq!(st.speed, 3.0);
        apply_key(&mut st, "repeatMode", &json!("All"));
        assert_eq!(st.repeat_mode, RepeatMode::All);
        apply_key(&mut st, "glassStrength", &json!(70));
        assert_eq!(st.extra.get("glassStrength"), Some(&json!(70)));
        apply_key(&mut st, "glassStrength", &Value::Null);
        assert!(st.extra.get("glassStrength").is_none());
        // Invalid known values never clobber.
        apply_key(&mut st, "volume", &json!("loud"));
        assert_eq!(st.volume, 100);
        assert_eq!(AudioQuality::High.saavn(), "320");
        assert_eq!(AudioQuality::DataSaver.youtube_itags(), &[250, 249, 139]);
    }

    #[test]
    fn null_resets_every_known_key_to_its_default() {
        // Regression: only repeatMode honoured null before; the rest kept current.
        let mut st = SettingsData::default();
        apply_key(&mut st, "volume", &json!(10));
        apply_key(&mut st, "speed", &json!(2.0));
        apply_key(&mut st, "smartFallback", &json!(false));
        apply_key(&mut st, "audioQuality", &json!("Balanced"));
        apply_key(&mut st, "ytCookies", &json!("Chrome"));
        apply_key(&mut st, "shuffleEnabled", &json!(true));
        apply_key(&mut st, "audioDevice", &json!("wasapi/{abc}"));
        apply_key(&mut st, "windowWidth", &json!(640));
        apply_key(&mut st, "localFolders", &json!("C:\\music"));
        for key in [
            "volume", "speed", "smartFallback", "audioQuality", "ytCookies",
            "shuffleEnabled", "audioDevice", "windowWidth", "localFolders",
        ] {
            apply_key(&mut st, key, &Value::Null);
        }
        let d = SettingsData::default();
        assert_eq!(st.volume, d.volume);
        assert_eq!(st.speed, d.speed);
        assert_eq!(st.smart_fallback, d.smart_fallback);
        assert_eq!(st.audio_quality, d.audio_quality);
        assert_eq!(st.yt_cookies, d.yt_cookies);
        assert_eq!(st.shuffle_enabled, d.shuffle_enabled);
        assert_eq!(st.audio_device, d.audio_device);
        assert_eq!(st.window_width, d.window_width);
        assert_eq!(st.local_folders, d.local_folders);
    }

    #[test]
    fn audio_device_rejects_empty_control_and_oversize() {
        let mut st = SettingsData::default();
        apply_key(&mut st, "audioDevice", &json!("wasapi/{ok}"));
        assert_eq!(st.audio_device, "wasapi/{ok}");
        apply_key(&mut st, "audioDevice", &json!(""));
        assert_eq!(st.audio_device, "wasapi/{ok}", "empty refused");
        apply_key(&mut st, "audioDevice", &json!("bad\u{0}device"));
        assert_eq!(st.audio_device, "wasapi/{ok}", "NUL refused");
        apply_key(&mut st, "audioDevice", &json!("x".repeat(513)));
        assert_eq!(st.audio_device, "wasapi/{ok}", "oversize refused");
    }

    #[test]
    fn corrupt_settings_are_preserved_as_bad() {
        for (tag, content) in [("syntax", "{broken"), ("nonobject", "[1,2,3]")] {
            let dir = std::env::temp_dir().join(format!("k4-settings-{tag}-test-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("settings.json");
            std::fs::write(&file, content).unwrap();
            let store = SettingsStore::new(file.clone());
            assert_eq!(store.snapshot().volume, 80, "{tag}: defaults");
            assert!(!file.exists(), "{tag}: original moved aside");
            assert_eq!(std::fs::read(dir.join("settings.json.bad")).unwrap(), content.as_bytes(), "{tag}: preserved");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn interrupted_json_restore_recovers_using_the_library_commit_id() {
        use crate::library::LibraryStore;
        let dir = std::env::temp_dir().join(format!("k4-json-restore-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let library = dir.join("library.json");
        let settings = dir.join("settings.json");
        let record = SettingsStore::restore_journal_path(&settings);
        let before = "{ \"volume\": 80 }\n";
        let after = "{\"volume\":20}";
        for (id, committed, current, previous, expected) in [
            (41, false, after, Some(before), Some(before)),
            (42, true, after, Some(before), Some(after)),
            (43, false, after, None, None),
            (44, false, before, None, Some(before)),
        ] {
            let saved_id = if committed { id } else { 0 };
            atomic_write(&library, format!(r#"{{"version":1,"backupRestoreId":{saved_id}}}"#).as_bytes()).unwrap();
            let journal = RestoreJournal {
                id,
                previous: previous.map(str::to_owned),
                written_hash: settings_hash(after.as_bytes()),
            };
            atomic_write(&record, &serde_json::to_vec(&journal).unwrap()).unwrap();
            atomic_write(&settings, current.as_bytes()).unwrap();
            LibraryStore::recover_backup(&library, &settings).unwrap();
            assert_eq!(read_settings_text(&settings).unwrap().as_deref(), expected);
            assert!(!record.exists());
            LibraryStore::recover_backup(&library, &settings).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
