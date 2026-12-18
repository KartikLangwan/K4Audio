//! Where K4 Audio keeps its files — same layout as the Kotlin app (`AppPaths.kt`), so settings,
//! queue, downloads and the stream cache are shared between the two builds:
//! roaming `%APPDATA%\K4 Audio`, local `%LOCALAPPDATA%\K4 Audio`; `K4_DATA_DIR` overrides both
//! for dev runs (`<dir>\roaming`, `<dir>\local`).

use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct AppPaths {
    pub data: PathBuf,
    pub local: PathBuf,
    tool_candidates: Vec<PathBuf>,
}

impl AppPaths {
    pub fn new() -> AppPaths {
        let override_dir = std::env::var_os("K4_DATA_DIR").map(PathBuf::from);
        let (data, local) = match &override_dir {
            Some(o) => (o.join("roaming"), o.join("local")),
            None => (
                moved(&env_dir("APPDATA")),
                moved(&env_dir("LOCALAPPDATA")),
            ),
        };
        let _ = std::fs::create_dir_all(&data);
        let _ = std::fs::create_dir_all(&local);

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(d) = std::env::var_os("K4_TOOLS_DIR") {
            candidates.push(PathBuf::from(d));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.to_path_buf());
                candidates.push(dir.join("tools"));
                candidates.push(dir.join("windows-x64"));
                candidates.push(dir.join("resources"));
                // The old K4 Audio installed beside this one brings the same tools.
                candidates.push(dir.join("app").join("resources"));
            }
        }
        AppPaths {
            data,
            local,
            tool_candidates: candidates,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }
    pub fn library_file(&self) -> PathBuf {
        self.data.join("library.json")
    }
    pub fn lyrics_file(&self) -> PathBuf {
        self.data.join("lyrics.json")
    }
    pub fn graphics_marker(&self) -> PathBuf {
        self.local.join("webview-starting")
    }
    pub fn clear_graphics_marker(&self) {
        if let Err(error) = std::fs::remove_file(self.graphics_marker()) {
            if error.kind() != std::io::ErrorKind::NotFound {
                crate::log::warn("Graphics", &format!("Could not clear GPU startup marker: {error}"));
            }
        }
    }
    /// The old Kotlin app's library.
    pub fn legacy_library_file(&self) -> PathBuf {
        self.data.join("data.db")
    }
    /// Covers found inside local music files.
    pub fn covers_dir(&self) -> PathBuf {
        self.local.join("image-cache").join("local")
    }
    pub fn queue_file(&self) -> PathBuf {
        self.data.join("queue.json")
    }
    pub fn queue_pos_file(&self) -> PathBuf {
        self.data.join("queue.pos")
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.local.join("downloads")
    }
    /// Downloaded installers of newer versions.
    pub fn updates_dir(&self) -> PathBuf {
        self.local.join("updates")
    }
    pub fn stream_cache_dir(&self) -> PathBuf {
        self.local.join("stream-cache")
    }
    /// First existing native-tool file (`libmpv-2.dll`, `yt-dlp\yt-dlp.exe`, `qjs.exe`), if any.
    pub fn find_tool(&self, rel: &str) -> Option<PathBuf> {
        self.tool_candidates
            .iter()
            .map(|c| c.join(rel))
            .find(|p| p.is_file())
    }

    /// Directory reported as `toolsDir` (first candidate; may not exist when tools are missing).
    pub fn tools_dir(&self) -> PathBuf {
        self.tool_candidates
            .first()
            .cloned()
            .unwrap_or_else(|| self.local.clone())
    }
}

fn env_dir(var: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home_dir(),
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The app was called "K4 Music" before: move its folder once (Kotlin `AppPaths.moved`).
fn moved(base: &Path) -> PathBuf {
    let new = base.join("K4 Audio");
    let old = base.join("K4 Music");
    if !new.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &new);
    }
    let _ = std::fs::create_dir_all(&new);
    new
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Per-call temp name for `atomic_write`: unique per (process, call), so two
/// concurrent writers to the same target (queue saver loop vs. position saves,
/// flush-on-close vs. the async loop) can never clobber each other's tmp file.
fn tmp_path(path: &Path) -> PathBuf {
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("tmp.{}-{n}", std::process::id()))
}

/// Moves a corrupt store file aside to `<name>.json.bad` (replacing any older
/// backup) so its bytes survive the next save. Rename first (atomic, exact
/// preservation); copy is the fallback where rename is refused.
pub fn preserve_corrupt(file: &Path) {
    let bad = file.with_extension("json.bad");
    if std::fs::rename(file, &bad).is_err() {
        let _ = std::fs::copy(file, &bad);
    }
}

/// Write a unique sibling and replace the destination only after syncing it.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_build(path, |f| std::fs::File::create(f)?.write_all(bytes))
}

/// Build into a private sibling, close any writers, sync it and replace the destination.
pub(crate) fn atomic_build(path: &Path, build: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path);
    let f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    drop(f);
    let result = (|| {
        build(&tmp)?;
        let f = std::fs::OpenOptions::new().write(true).open(&tmp)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// SHA-256 hex of a track id — the on-disk file name for downloads/stream-cache (Kotlin `safeName`).
pub fn safe_name(id: &str) -> String {
    let mut h = Sha256::new();
    h.update(id.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_existing_and_leaves_no_tmp() {
        let dir = std::env::temp_dir().join(format!("k4-paths-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("queue.json");
        atomic_write(&target, b"first").unwrap();
        atomic_write(&target, b"second").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second");
        assert!(!target.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_concurrent_writers_never_clobber_each_other() {
        // Regression: a fixed `<path>.tmp` name let concurrent writers truncate
        // each other's temp file mid-write.
        let dir = std::env::temp_dir().join(format!("k4-paths-conc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("queue.json");
        let mut handles = Vec::new();
        for v in 0..8u8 {
            let target = target.clone();
            handles.push(std::thread::spawn(move || {
                let payload = vec![b'a' + v; 8192];
                atomic_write(&target, &payload).unwrap();
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let got = std::fs::read(&target).unwrap();
        assert_eq!(got.len(), 8192, "final file must be one whole payload, not a torn mix");
        assert!(got.iter().all(|b| *b == got[0]), "payload bytes must be uniform");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "no tmp leftovers: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserve_corrupt_moves_the_file_aside() {
        let dir = std::env::temp_dir().join(format!("k4-paths-bad-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("library.json");
        std::fs::write(&target, b"not json").unwrap();
        preserve_corrupt(&target);
        assert!(!target.exists(), "corrupt original moved aside");
        assert_eq!(std::fs::read(dir.join("library.json.bad")).unwrap(), b"not json");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_name_is_stable_hex() {
        let a = safe_name("spotify:0VjIjW4GlUZAMYd2vXMi3b");
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(a, safe_name("spotify:0VjIjW4GlUZAMYd2vXMi3b"));
        assert_ne!(a, safe_name("other"));
    }
}
