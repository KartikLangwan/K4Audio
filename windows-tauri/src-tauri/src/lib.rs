//! K4 Audio — light Tauri v2 backend. The UI lives in `windows-tauri/ui/` (another agent);
//! this crate owns playback (libmpv), the stream resolver, catalogue search, library and
//! downloads persistence, tray, SMTC/media keys, and single-instance link handling.
//! Contract for the UI: `windows-tauri/API.md`.

mod browse;
mod cache;
mod commands;
#[cfg(windows)]
mod discord;
mod downloads;
mod finder;
mod innertube;
mod island;
mod legacy;
mod library;
mod log;
mod lyrics;
mod mediakeys;
mod models;
mod mpv;
mod paths;
mod player;
mod resolver;
mod saavn;
mod settings;
mod smtc;
mod spotify;
mod state;
mod stream_cache;
mod system;
#[cfg(windows)]
mod taskbar;
mod transfer;
mod updater;
mod util;
#[cfg(windows)]
mod windows_shell;

use mediakeys::MediaButton;
use state::AppServices;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Listener, Manager};
use std::time::Duration;

static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// A short message for the user, shown by the page.
pub(crate) fn notice(text: &str) {
    if let Some(app) = APP.get() {
        let _ = app.emit("notice", text);
    }
}

/// Runs only in the owning process, immediately before creating its first WebView.
fn choose_graphics(paths: &paths::AppPaths, settings: &settings::SettingsStore, software: bool) -> bool {
    const OPTIONS: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    let args = std::env::var(OPTIONS).unwrap_or_default();
    let already_software = args.split_whitespace().any(|arg| arg == "--disable-gpu");
    let marker = paths.graphics_marker();
    let configured_gpu = settings.snapshot().flag("hardwareAcceleration", true);
    let recovered = configured_gpu && marker.is_file();
    if recovered {
        if let Err(error) = settings.try_update_patch(&serde_json::json!({"hardwareAcceleration": false})) {
            log::warn("Graphics", &error);
        }
        log::warn("Graphics", "Recovering from an unfinished GPU startup");
    }
    // One renderer for the window and the dock, the network service inside the browser process,
    // and no Edge extras (translate, SmartScreen, component updates): about 30 MB less in total.
    // Keeps wry's own defaults, because these replace its argument list.
    let mut args = format!("{args} {LEAN_BROWSER_ARGS}");
    if software || !configured_gpu || recovered {
        if !already_software {
            args.push_str(" --disable-gpu");
        }
    } else if !already_software {
        if let Err(error) = paths::atomic_write(&marker, b"GPU startup in progress\n") {
            log::warn("Graphics", &format!("Could not record GPU startup: {error}"));
        }
    }
    std::env::set_var(OPTIONS, args.trim());
    recovered
}

const LEAN_BROWSER_ARGS: &str = "--renderer-process-limit=1 --enable-features=NetworkServiceInProcess2 \
--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msEdgeTranslate,Translate,AutofillServerCommunication,SpareRendererForSitePerProcess \
--disable-background-networking --disable-component-update";

/// Hidden or minimized: WebView2 drops caches and decoded pictures until the window is back, and
/// the main page counts as hidden (a hidden window alone leaves it "visible", still drawing).
pub(crate) fn trim_webviews(app: &tauri::AppHandle, low: bool) {
    #[cfg(windows)]
    for window in app.webview_windows().into_values() {
        let main = window.label() == "main";
        let _ = window.with_webview(move |view| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            };
            use windows_core::Interface;
            let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            if main {
                let _ = view.controller().SetIsVisible(!low);
            }
            if let Ok(core) = view.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_19>()) {
                let _ = core.SetMemoryUsageTargetLevel(level);
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (app, low);
}

pub fn run() {
    let builder = tauri::Builder::default()
        // Second launch: focus the running app and forward a link from argv (if any).
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // The installer asks the running app to close properly before it replaces files.
            if argv.iter().any(|a| a == QUIT_ARG) {
                save_window(app);
                app.exit(0);
                return;
            }
            show_main(app);
            for arg in argv.iter().skip(1) {
                if let Some(kind) = commands::classify_link(arg) {
                    let _ = app.emit(
                        "open-link",
                        serde_json::json!({ "text": arg, "kind": kind }),
                    );
                    break;
                }
            }
        }))
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            let args: Vec<String> = std::env::args().skip(1).collect();
            if args.iter().any(|a| a == QUIT_ARG) {
                std::process::exit(0); // nothing was running to close
            }
            #[cfg(windows)]
            let shell_status = windows_shell::set_app_id();
            let services = build_services(app.handle());
            #[cfg(windows)]
            if shell_status < 0 {
                log::warn("Windows", &format!("Could not set the taskbar identity (HRESULT {shell_status:#x})"));
            }
            let mut startup_link = services.startup_link.clone().try_lock_owned()
                .expect("startup link is private before app state is registered");
            *startup_link = args.iter().find(|a| commands::classify_link(a).is_some()).cloned();
            let recovered = choose_graphics(&services.paths, &services.settings, args.iter().any(|arg| arg == "--software"));
            services.graphics_recovered.store(recovered, std::sync::atomic::Ordering::Relaxed);
            let snap = services.settings.snapshot();
            // Before any window: its page asks for settings and playlists at once, and a command
            // that comes before this fails.
            app.manage(services.clone());
            let main = app.config().app.windows.iter().find(|window| window.label == "main")
                .ok_or("Missing main window configuration")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), main)?.build()?;
            build_tray(app.handle());
            #[cfg(windows)]
            if std::env::var_os("K4_DATA_DIR").is_none() {
                if let Err(error) = system::startup_init(&services.settings) {
                    log::warn("Startup", &error);
                }
            }
            let hidden = startup_link.is_none() && app.tray_by_id("main").is_some()
                && (args.iter().any(|a| a == "--minimized")
                    || (args.iter().any(|a| a == "--startup") && snap.start_minimized_on_startup));
            #[cfg(windows)]
            attach_taskbar(app.handle());
            open_window(app.handle(), &snap, hidden);
            island::apply(app.handle(), &snap);
            // Tray, SMTC/media keys, warm-ups and queue restore — all best-effort at startup.
            follow_player(app.handle());
            attach_media_session(app.handle(), &services);
            if !hidden {
                let yt = services.innertube.clone();
                tauri::async_runtime::spawn(async move { yt.warm_up().await });
            }
            let svc = services.clone();
            tauri::async_runtime::spawn(async move {
                if svc.player.restore_saved(startup_link.is_none() && !hidden).await {
                    log::info("App", "Restored the saved queue");
                }
                // A startup link must open after the saved queue has been restored.
                drop(startup_link);
            });
            let svc = services.clone();
            tauri::async_runtime::spawn(async move { housekeeping(svc).await });
            #[cfg(windows)]
            tauri::async_runtime::spawn(discord::run(services.player.clone(), services.settings.clone()));
            let svc = services.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    let st = svc.player.status();
                    if st.playing && st.current.is_some() {
                        svc.smtc.timeline(st.duration_seconds, st.position_seconds);
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::Resized(_) = event {
                if window.is_minimized().unwrap_or(false) {
                    trim_webviews(window.app_handle(), true);
                }
            }
            if let tauri::WindowEvent::Focused(true) = event {
                trim_webviews(window.app_handle(), false);
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let minimize = window
                    .app_handle()
                    .try_state::<AppServices>()
                    .map(|s| s.settings.minimize_to_tray())
                    .unwrap_or(false);
                save_window(window.app_handle());
                if minimize && window.app_handle().tray_by_id("main").is_some() && window.hide().is_ok() {
                    api.prevent_close();
                    trim_webviews(window.app_handle(), true);
                } else {
                    // The island is a window too: without this the app would live on inside it.
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::player_play,
            commands::lyrics_translate,
            commands::player_play_at,
            commands::player_toggle,
            commands::player_pause,
            commands::player_resume,
            commands::player_next,
            commands::player_previous,
            commands::player_seek,
            commands::player_stop,
            commands::player_clear_queue,
            commands::player_add_to_queue,
            commands::player_insert_next,
            commands::player_remove_at,
            commands::player_move,
            commands::player_set_shuffle,
            commands::player_set_repeat,
            commands::player_set_volume,
            commands::player_set_muted,
            commands::player_set_speed,
            commands::player_set_audio_device,
            commands::player_audio_devices,
            commands::player_state,
            commands::player_stats,
            commands::player_cycle_ab_loop,
            commands::player_set_sleep_timer,
            commands::player_restore_saved_queue,
            commands::resolve_stream,
            commands::reject_stream,
            commands::search_all,
            commands::search_youtube,
            commands::search_saavn,
            commands::search_suggestions,
            commands::get_youtube_song,
            commands::spotify_parse_link,
            commands::spotify_fetch_collection,
            commands::open_link,
            commands::library_scan_local,
            commands::library_list_songs,
            commands::library_upsert_song,
            commands::library_toggle_like,
            commands::library_is_liked,
            commands::library_delete_song,
            commands::library_record_play,
            commands::library_history,
            commands::playlists_list,
            commands::playlists_create,
            commands::playlists_get,
            commands::playlists_rename,
            commands::playlists_delete,
            commands::playlists_add_tracks,
            commands::playlists_remove_track,
            commands::playlists_move_track,
            commands::downloads_state,
            commands::download_start,
            commands::download_cancel,
            commands::download_delete,
            commands::download_delete_all,
            commands::download_file_path,
            commands::stream_cache_stats,
            commands::stream_cache_clear,
            commands::get_settings,
            commands::update_settings,
            commands::app_info,
            commands::app_log_tail,
            commands::startup_get,
            commands::startup_set,
            commands::scheme_import,
            commands::library_export,
            commands::library_import,
            commands::library_restore_status,
            commands::library_cancel_restore,
            commands::library_restart_for_restore,
            commands::main_window_ready,
            commands::window_set_caption,
            commands::ytdlp_version,
            commands::ytdlp_update,
            commands::startup_link,
            commands::import_match,
            commands::warm_track,
            island::island_shape,
            island::island_show_player,
            commands::play_radio,
            commands::play_seed,
            commands::browse_page,
            commands::browse_related,
            commands::browse_explore,
            commands::search_cards,
            commands::search_page,
            commands::lyrics_get,
            commands::lyrics_set,
            commands::library_saved,
            commands::library_set_saved,
            commands::library_clear_history,
            commands::pick_folder,
            commands::pick_backup_file,
            commands::pick_image,
            commands::open_music_folder,
            commands::open_url,
            commands::update_check,
            commands::update_install,
            commands::update_cancel,
            commands::window_fullscreen,
            commands::open_app_folder,
            commands::transfer_start,
            commands::transfer_stop,
            commands::transfer_state,
        ]);

    let mut context = tauri::generate_context!();
    if let Some(path) = std::env::var_os("K4_DATA_DIR") {
        let path = std::path::absolute(&path).unwrap_or_else(|_| path.into());
        let key = path.to_string_lossy();
        let key = if cfg!(windows) { key.to_ascii_lowercase() } else { key.into_owned() };
        use std::hash::{Hash, Hasher};
        let mut hash = std::hash::DefaultHasher::new();
        key.hash(&mut hash);
        let name = hash.finish();
        context.config_mut().identifier.push_str(&format!(".profile-{name:x}"));
    }
    let app = match builder.build(context) {
        Ok(a) => a,
        Err(e) => {
            // GUI subsystem: stderr is invisible in release, so log to file too.
            crate::log::warn("App", &format!("Failed to build the app: {e}"));
            eprintln!("K4 Audio: failed to build the app: {e}");
            std::process::exit(1);
        }
    };
    app.run(|handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            if let Some(svc) = handle.try_state::<AppServices>() {
                svc.paths.clear_graphics_marker();
                let svc = (*svc).clone();
                tauri::async_runtime::block_on(async move {
                    svc.player.close().await;
                    svc.downloads.close().await;
                });
            }
        }
    });
}

fn build_services(handle: &tauri::AppHandle) -> AppServices {
    let paths = Arc::new(paths::AppPaths::new());
    log::init(&paths.data);
    log::info("App", "K4 Audio (Tauri) starting");

    let restore_error = library::LibraryStore::recover_backup(&paths.library_file(), &paths.settings_file())
        .and_then(|()| library::LibraryStore::apply_pending_restore(&paths.library_file())).err();
    if let Some(error) = &restore_error {
        log::warn("Library", error);
    }
    let settings = Arc::new(settings::SettingsStore::new(paths.settings_file()));
    let library = Arc::new(library::LibraryStore::new(
        paths.library_file(),
        paths.downloads_dir(),
    ));
    library.set_app(handle.clone());
    // `local:` playback is limited to saved/scanned library folders (see LibraryStore).
    library.approve_local_roots(&settings.snapshot().music_folders());
    // Covers of local songs are files; the page may show exactly that folder.
    let _ = std::fs::create_dir_all(paths.covers_dir());
    let _ = handle.asset_protocol_scope().allow_directory(paths.covers_dir(), false);
    if let Some(image) = settings.snapshot().extra.get("backgroundImage").and_then(|v| v.as_str()) {
        if library::is_image_path(std::path::Path::new(image)) {
            let _ = handle.asset_protocol_scope().allow_file(image);
        }
    }

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(2)
        .build()
        // Client::new() here would panic on the same TLS failure with no
        // context; a startup-fatal claim deserves its own message.
        .expect("HTTP client failed to build (TLS backend unavailable)");
    let download_http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(2)
        .build()
        .expect("HTTP client failed to build (TLS backend unavailable)");

    let innertube = Arc::new(innertube::Innertube::new(http.clone()));
    let saavn = Arc::new(saavn::SaavnClient::new(http.clone()));
    let stream_cache = Arc::new(stream_cache::StreamCache::new(
        paths.stream_cache_dir(),
        download_http.clone(),
    ));
    let resolver = Arc::new(resolver::StreamResolver::new(
        http.clone(),
        innertube.clone(),
        saavn.clone(),
        paths.clone(),
        settings.clone(),
        library.clone(),
        stream_cache.clone(),
    ));
    let downloads = Arc::new(downloads::Downloads::new(
        resolver.clone(),
        library.clone(),
        settings.clone(),
        download_http.clone(),
        paths.downloads_dir(),
    ));
    downloads.set_app(handle.clone());
    downloads.sweep_partials();

    let lyrics = Arc::new(lyrics::LyricsStore::new(library.lyrics_path(), http.clone(), innertube.clone()));
    if restore_error.is_none() {
        import_old_library(&paths, &library, &lyrics);
    }

    let mpv = Arc::new(mpv::Mpv::new(paths.clone()));
    let player = player::Player::new(
        mpv.clone(),
        resolver.clone(),
        library.clone(),
        settings.clone(),
        paths.clone(),
        innertube.clone(),
        http.clone(),
    );
    player.set_app(handle.clone());

    // SMTC button callback (numbers per Main.kt: 0 play, 1 pause, 2 stop, 6 next, 7 previous).
    let app_for_smtc = handle.clone();
    let player_for_smtc = player.clone();
    let smtc_callback: Arc<dyn Fn(u8) + Send + Sync> = Arc::new(move |button: u8| {
        let app = app_for_smtc.clone();
        let player = player_for_smtc.clone();
        tauri::async_runtime::spawn(async move {
            let name = match button {
                0 => "play",
                1 => "pause",
                2 => "stop",
                6 => "next",
                7 => "previous",
                _ => "unknown",
            };
            let _ = app.emit("media://button", serde_json::json!({ "button": name }));
            match button {
                0 => {
                    if !player.status().playing {
                        player.toggle().await;
                    }
                }
                1 => {
                    if player.status().playing {
                        player.toggle().await;
                    }
                }
                2 => player.pause().await,
                6 => player.next().await,
                7 => player.previous().await,
                _ => {}
            }
        });
    });
    let smtc = Arc::new(smtc::Smtc::new(smtc_callback));
    player.attach_smtc(smtc.clone());

    let app_for_keys = handle.clone();
    let player_for_keys = player.clone();
    let keys_callback: Arc<dyn Fn(MediaButton) + Send + Sync> = Arc::new(move |button: MediaButton| {
        let app = app_for_keys.clone();
        let player = player_for_keys.clone();
        tauri::async_runtime::spawn(async move {
            let name = match button {
                MediaButton::Toggle => if player.status().playing { "pause" } else { "play" },
                MediaButton::Next => "next",
                MediaButton::Previous => "previous",
            };
            let _ = app.emit("media://button", serde_json::json!({ "button": name }));
            match button {
                MediaButton::Toggle => player.toggle().await,
                MediaButton::Next => player.next().await,
                MediaButton::Previous => player.previous().await,
            }
        });
    });
    let media_keys = Arc::new(mediakeys::MediaKeys::new(smtc.active_flag()));
    player.attach_media_keys(media_keys.clone());
    // The callback is handed to the thread in attach_media_session (needs the SMTC outcome
    // first); stashed on the services via a process-wide slot set there.
    keys_callback_slot().set(keys_callback).ok();

    AppServices {
        paths: paths.clone(),
        settings,
        transfer: transfer::Transfer::new(library.clone()),
        lyrics,
        startup_link: Arc::default(),
        library,
        restore_error: Arc::new(std::sync::Mutex::new(restore_error)),
        graphics_recovered: std::sync::atomic::AtomicBool::new(false).into(),
        update_job: Arc::default(),
        resolver,
        downloads,
        player,
        stream_cache,
        mpv,
        innertube,
        saavn,
        smtc,
        media_keys,
        http,
    }
}

const QUIT_ARG: &str = "--quit";

/// First start after the Kotlin app: its library (`data.db`) and download list come along.
/// The old files are read-only. Later edits stay in the library of the app that made them.
fn import_old_library(paths: &paths::AppPaths, library: &library::LibraryStore, lyrics: &lyrics::LyricsStore) {
    let file = paths.legacy_library_file();
    if !library.needs_legacy_import() || !file.is_file() {
        return;
    }
    match legacy::read(&file, util::now_ms()) {
        Ok(mut old) => {
            lyrics.import(std::mem::take(&mut old.lyrics));
            let downloads = std::fs::read_to_string(paths.downloads_dir().join("downloads.properties"))
                .map(|t| legacy::read_downloads(&t)).unwrap_or_default();
            let added = library.merge_legacy(old, downloads, true);
            log::info("Library", &format!("Took over the old library: {added} songs"));
        }
        // Not marked done: the next start tries again.
        Err(e) => log::warn("Library", &e),
    }
}

/// The window starts hidden (no white flash), gets last session's size, then shows.
fn open_window(app: &tauri::AppHandle, s: &settings::SettingsData, hidden: bool) {
    let Some(w) = app.get_webview_window("main") else { return };
    let (mut min_w, mut min_h) = (700.0_f64, 450.0_f64);
    let (mut width, mut height) = (s.window_width as f64, s.window_height as f64);
    if let Some(monitor) = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten()) {
        let work = &monitor.work_area().size;
        let scale = monitor.scale_factor();
        let (frame_w, frame_h) = w.outer_size().ok().zip(w.inner_size().ok())
            .map_or((0, 0), |(outer, inner)| (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height)));
        let max_w = (f64::from(work.width.saturating_sub(frame_w)) / scale).max(1.0).floor();
        let max_h = (f64::from(work.height.saturating_sub(frame_h)) / scale).max(1.0).floor();
        min_w = min_w.min(max_w);
        min_h = min_h.min(max_h);
        width = width.min(max_w);
        height = height.min(max_h);
        let _ = w.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)));
    }
    let _ = w.set_size(tauri::LogicalSize::new(width.max(min_w), height.max(min_h)));
    let _ = w.center();
    if !hidden {
        show_main(app);
    }
}

pub(crate) fn save_window(app: &tauri::AppHandle) {
    let (Some(w), Some(svc)) = (app.get_webview_window("main"), app.try_state::<AppServices>()) else { return };
    // Full screen covers the monitor and a minimized window has no size: keep the one from before.
    if w.is_fullscreen().unwrap_or(false) || w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let mut patch = serde_json::json!({ "windowMaximized": maximized });
    if let (false, Ok(size), Ok(scale)) = (maximized, w.inner_size(), w.scale_factor()) {
        let size = size.to_logical::<f64>(scale);
        patch["windowWidth"] = serde_json::json!(size.width.round() as i64);
        patch["windowHeight"] = serde_json::json!(size.height.round() as i64);
    }
    svc.settings.update_patch(&patch);
}

/// Keeps yt-dlp current: an old one stops working whenever YouTube changes. Weekly, only counted
/// when it worked, and again right after an app update (which brings back the bundled one).
async fn housekeeping(svc: AppServices) {
    svc.stream_cache.trim();
    updater::cleanup(&svc.paths.updates_dir());
    tokio::time::sleep(Duration::from_secs(60)).await;
    loop {
        let extra = svc.settings.snapshot().extra;
        let at = extra.get("ytDlpCheckedAt").and_then(|v| v.as_i64()).unwrap_or(0);
        let version = extra.get("ytDlpCheckedVersion").and_then(|v| v.as_str()).unwrap_or("");
        let due = version != env!("CARGO_PKG_VERSION") || util::now_ms() - at >= 7 * 24 * 60 * 60 * 1000;
        // K4_TOOLS_DIR points a development run at the pinned source copy: leave it as it is.
        if due && std::env::var_os("K4_TOOLS_DIR").is_none() && svc.paths.find_tool("yt-dlp/yt-dlp.exe").is_some() {
            match resolver::yt_dlp_update(&svc.paths, &svc.http).await {
                Ok(_) => commands::remember_ytdlp_update(&svc),
                Err(e) => log::warn("Maintenance", &format!("yt-dlp update skipped: {e}")),
            }
        }
        tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
    }
}

fn keys_callback_slot() -> &'static std::sync::OnceLock<Arc<dyn Fn(MediaButton) + Send + Sync>> {
    static SLOT: std::sync::OnceLock<Arc<dyn Fn(MediaButton) + Send + Sync>> = std::sync::OnceLock::new();
    &SLOT
}

/// SMTC first (it owns the media keys when it works); RegisterHotKey thread only as fallback.
fn attach_media_session(handle: &tauri::AppHandle, services: &AppServices) {
    let attached = match handle.get_webview_window("main") {
        Some(window) => {
            #[cfg(windows)]
            {
                match window.hwnd() {
                    Ok(hwnd) => services.smtc.attach(hwnd.0 as usize),
                    Err(e) => {
                        log::warn("Smtc", &format!("could not get the window handle: {e}"));
                        false
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = window;
                false
            }
        }
        None => false,
    };
    if !attached {
        if let Some(cb) = keys_callback_slot().get() {
            services.media_keys.start(cb.clone());
        }
    }
}

pub(crate) fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let was_hidden = !window.is_visible().unwrap_or(true);
        trim_webviews(app, false);
        let _ = window.show();
        let _ = window.unminimize();
        if was_hidden && !window.is_fullscreen().unwrap_or(false)
            && app.try_state::<AppServices>().is_some_and(|s| s.settings.snapshot().window_maximized)
        {
            let _ = window.maximize();
        }
        let _ = window.set_focus();
    }
}

/// Buttons under the taskbar thumbnail.
#[cfg(windows)]
fn attach_taskbar(app: &tauri::AppHandle) {
    let Some(hwnd) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) else { return };
    let app = app.clone();
    taskbar::attach(hwnd.0 as usize, Box::new(move |b| tray_action(&app, match b {
        taskbar::Button::Previous => TrayAction::Previous,
        taskbar::Button::Toggle => TrayAction::Toggle,
        taskbar::Button::Next => TrayAction::Next,
    })));
}

/// The tray tip names the song, and the taskbar button shows play or pause.
fn follow_player(app: &tauri::AppHandle) {
    #[derive(serde::Deserialize)]
    struct Now { playing: bool, current: Option<Song> }
    #[derive(serde::Deserialize)]
    struct Song { title: String, artists: Option<String> }
    let handle = app.clone();
    let last = std::sync::Mutex::new(String::new());
    app.listen("player://state", move |event| {
        let Ok(now) = serde_json::from_str::<Now>(event.payload()) else { return };
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        let tip = now.current.map_or_else(|| "K4 Audio".to_string(), |s| format!("{} • {}\nK4 Audio", cut(&s.title, 50), cut(s.artists.as_deref().unwrap_or("K4 Audio"), 30)));
        let app = handle.clone();
        let changed = std::mem::replace(&mut *util::lock(&last), tip.clone()) != tip;
        let _ = handle.run_on_main_thread(move || {
            #[cfg(windows)]
            taskbar::set_playing(now.playing);
            if changed {
                if let Some(tray) = app.tray_by_id("main") {
                    let _ = tray.set_tooltip(Some(&tip));
                }
            }
        });
    });
}

fn build_tray(app: &tauri::AppHandle) {
    let toggle = match MenuItem::with_id(app, "toggle", "Play / Pause", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let next = match MenuItem::with_id(app, "next", "Next", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let previous = match MenuItem::with_id(app, "previous", "Previous", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let show = match MenuItem::with_id(app, "show", "Show K4 Audio", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let quit = match MenuItem::with_id(app, "quit", "Quit", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let mute = match MenuItem::with_id(app, "mute", "Mute / Unmute", true, None::<&str>) {
        Ok(i) => i,
        Err(e) => {
            log::warn("Tray", &format!("menu item failed: {e}"));
            return;
        }
    };
    let menu = match Menu::with_items(app, &[&toggle, &next, &previous, &mute, &show, &quit]) {
        Ok(m) => m,
        Err(e) => {
            log::warn("Tray", &format!("menu failed: {e}"));
            return;
        }
    };
    let built = TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().map_or_else(tray_image, |i| i.clone().to_owned()))
        .show_menu_on_left_click(false)
        .tooltip("K4 Audio")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => tray_action(app, TrayAction::Toggle),
            "next" => tray_action(app, TrayAction::Next),
            "previous" => tray_action(app, TrayAction::Previous),
            "mute" => tray_action(app, TrayAction::Mute),
            "show" => show_main(app),
            "quit" => {
                save_window(app);
                app.exit(0)
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app);
    if let Err(e) = built {
        log::warn("Tray", &format!("tray unavailable: {e}"));
    }
}

enum TrayAction {
    Toggle,
    Next,
    Previous,
    Mute,
}

fn tray_action(app: &tauri::AppHandle, action: TrayAction) {
    let Some(svc) = app.try_state::<AppServices>() else { return };
    let svc = (*svc).clone();
    tauri::async_runtime::spawn(async move {
        match action {
            TrayAction::Toggle => svc.player.toggle().await,
            TrayAction::Next => svc.player.next().await,
            TrayAction::Previous => svc.player.previous().await,
            TrayAction::Mute => svc.player.set_muted(!svc.settings.snapshot().muted).await,
        }
    });
}

/// A generated 32×32 white play-triangle icon (RGBA) — no image file needed at runtime.
fn tray_image() -> tauri::image::Image<'static> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let inside = (9..=23).contains(&x) && {
                let dx = x - 9;
                let half = dx / 2;
                y >= 8 + half && y <= 23 - half
            };
            if inside {
                let i = (y * size + x) * 4;
                rgba[i] = 255;
                rgba[i + 1] = 255;
                rgba[i + 2] = 255;
                rgba[i + 3] = 255;
            }
        }
    }
    tauri::image::Image::new_owned(rgba, size as u32, size as u32)
}
