//! App services bundle, constructed once in `lib.rs` setup and managed by Tauri.
//! Everything is Arc-shared; commands receive `State<'_, AppServices>`.

use crate::downloads::Downloads;
use crate::innertube::Innertube;
use crate::lyrics::LyricsStore;
use crate::library::LibraryStore;
use crate::mediakeys::MediaKeys;
use crate::mpv::Mpv;
use crate::paths::AppPaths;
use crate::player::Player;
use crate::resolver::StreamResolver;
use crate::saavn::SaavnClient;
use crate::settings::SettingsStore;
use crate::smtc::Smtc;
use crate::stream_cache::StreamCache;
use crate::transfer::Transfer;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppServices {
    pub paths: Arc<AppPaths>,
    pub settings: Arc<SettingsStore>,
    pub library: Arc<LibraryStore>,
    pub restore_error: Arc<Mutex<Option<String>>>,
    pub graphics_recovered: Arc<std::sync::atomic::AtomicBool>,
    pub update_job: Arc<crate::updater::UpdateJob>,
    pub resolver: Arc<StreamResolver>,
    pub downloads: Arc<Downloads>,
    pub player: Arc<Player>,
    pub stream_cache: Arc<StreamCache>,
    pub mpv: Arc<Mpv>,
    pub innertube: Arc<Innertube>,
    pub saavn: Arc<SaavnClient>,
    pub smtc: Arc<Smtc>,
    pub media_keys: Arc<MediaKeys>,
    pub lyrics: Arc<LyricsStore>,
    pub transfer: Arc<Transfer>,
    /// A link this app was started with, until the UI takes it.
    pub startup_link: Arc<tokio::sync::Mutex<Option<String>>>,
    /// Search/Spotify client (shared reqwest pool).
    pub http: reqwest::Client,
}
