//! k4-core: the pure, platform-independent logic shared by the Windows Tauri
//! backend and the Android app. No tauri, no tokio, no OS APIs, no network:
//! every function here is deterministic given its inputs (time is passed in,
//! never read), so Windows and Android run byte-identical decision logic.
//!
//! Ported from `windows-tauri/src-tauri/src/` (copied, not moved) and
//! cross-checked against the Kotlin originals (`app/.../k4/`,
//! `app/.../playlistimport/`, `windows/.../BoundedCache.kt`). Divergences
//! found during the port are listed in DESIGN.md.
//!
//! FFI posture: owned structs only, `Result<_, CoreError>` / `Option<_>`
//! returns, no lifetimes in public signatures. The optional `ffi` feature
//! (off by default) adds plain `extern "C"` JSON-string exports for JNI.

pub mod cache;
pub mod clock;
pub mod matching;
pub mod resolver;
pub mod saavn;
pub mod spotify;
pub mod track;
pub mod url;
pub mod youtube;

#[cfg(feature = "ffi")]
pub mod ffi;

use std::fmt;

/// The one error type of the public API. `String`-ish variants only: safe to
/// hand across FFI as JSON, and no payload borrows from the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Caller handed us something invalid (bad id, bad JSON, null FFI pointer).
    InvalidInput(String),
    /// The input was well-formed enough to try, but nothing matched/was found
    /// (the Kotlin `null` cases: no link, no embed entity, no match page).
    NotFound(String),
    /// A field we needed had the wrong shape (JSON parse failure, missing keys).
    Parse(String),
}

impl CoreError {
    pub fn invalid(message: impl Into<String>) -> Self {
        CoreError::InvalidInput(message.into())
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        CoreError::NotFound(message.into())
    }
    pub fn parse(message: impl Into<String>) -> Self {
        CoreError::Parse(message.into())
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::InvalidInput(m) => write!(f, "invalid input: {m}"),
            CoreError::NotFound(m) => write!(f, "not found: {m}"),
            CoreError::Parse(m) => write!(f, "parse error: {m}"),
        }
    }
}

impl std::error::Error for CoreError {}

/// Lock-poison recovery shared by the cache (copied from Tauri `util::lock`):
/// a poisoned mutex still holds usable data, and panicking on a cache lock
/// would be worse than using it. Internal only.
pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}
