pub mod achievement_watcher;
pub mod achievements;
pub mod addons;
pub mod commands;
pub mod db;
mod logging;
pub mod metadata;
pub mod os_integration;
pub mod patcher;
mod process;
pub mod profile;
pub mod settings;
mod state;
pub mod stats;
pub mod steamworks_sync;
mod tray;
pub mod updater;

use crate::state::{AppState, DbWrite};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Manager};

pub static APP_EXITING: AtomicBool = AtomicBool::new(false);

fn parse_launch_uri(arg: &str) -> Option<String> {
    arg.strip_prefix("ciralaunch://launch/")
        .or_else(|| arg.strip_prefix("chiralauncher://launch/"))
        .map(|id| id.trim_end_matches('/').to_string())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) {
    if std::fs::create_dir_all(dst).is_err() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(src) {
        for entry in entries.flatten() {
            let from = entry.path();
            let to = dst.join(entry.file_name());
            if from.is_dir() {
                copy_dir_recursive(&from, &to);
            } else if !to.exists() {
                let _ = std::fs::copy(&from, &to);
            }
        }
    }
}

/// Migrate existing ChiraLauncher user data to CiraLaunch on first launch after rename.
fn migrate_legacy_app_data(app_dir: &std::path::Path) {
    if app_dir.join("data.db").exists() {
        return;
    }
    let Some(legacy_dir) = dirs::data_dir().map(|d| d.join("com.achira.chira-launcher")) else {
        return;
    };
    if !legacy_dir.join("data.db").exists() {
        return;
    }
    log::info!("Migrating legacy ChiraLauncher data from {:?} to {:?}", legacy_dir, app_dir);
    copy_dir_recursive(&legacy_dir, app_dir);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = dotenvy::dotenv();

    let args: Vec<String> = std::env::args().collect();
    if let Some(id) = args.iter().skip_while(|a| *a != "--remove-game").nth(1) {
        println!("Remove game requested for ID: {}", id);
        let app_dir = dirs::data_dir()
            .map(|d| d.join("com.achira.cira-launch"))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let db_path = app_dir.join("data.db");
        if let Ok(conn) = rusqlite::Connection::open(&db_path) {
            match os_integration::remove_os_integration_by_id(&conn, id) {
                Ok(_) => println!("OS integration removed for game {}", id),
                Err(e) => eprintln!("Failed to remove OS integration: {}", e),
            }
            os_integration::cleanup_game_icon_cache(id);
        }
        std::process::exit(0);
    }

    #[cfg(windows)]
    os_integration::set_launcher_aumid();

    #[cfg(windows)]
    {
        if let Ok(pd) = std::env::var("ProgramData") {
            let udf = format!("{}\\CiraLaunch\\WebView2", pd);
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", udf);
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let mut game_to_launch = None;
            for arg in &args {
                if let Some(id) = parse_launch_uri(arg) {
                    game_to_launch = Some(id);
                }
            }
            if let Some(id) = args.iter().skip_while(|a| *a != "--launch-game").nth(1) {
                game_to_launch = Some(id.to_string());
            }

            let is_background_launch = args.iter().any(|a| a == "--hidden") || game_to_launch.is_some();

            if !is_background_launch {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }

            if let Some(game_id) = game_to_launch {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(state) = app_handle.try_state::<crate::state::AppState>() {
                        let _ = crate::commands::launcher::launch_game_internal(game_id, &state, &app_handle).await;
                    }
                });
            }
            let _ = app.emit("single-instance", &args);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updater::StagedUpdate::default())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .setup(move |app| {
            #[cfg(windows)]
            {
                use std::os::windows::ffi::OsStrExt;
                use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

                let id: Vec<u16> = std::ffi::OsStr::new("com.achira.cira-launch")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                unsafe {
                    SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
                }
            }

            let app_dir = app.path().app_data_dir()?;
            migrate_legacy_app_data(&app_dir);
            logging::init(&app_dir);
            log::info!(
                "CiraLaunch {} started {:?}",
                env!("CARGO_PKG_VERSION"),
                std::env::args().skip(1).collect::<Vec<_>>()
            );
            let db_path = app_dir.join("data.db");

            db::initialize(app)?;

            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                app.deep_link().register("ciralaunch")?;
            }

            let read_pool = db::create_read_pool(&db_path);
            let app_settings = crate::settings::get_settings(&read_pool).unwrap_or_default();

            let max_concurrent = if app_settings.max_concurrent_downloads == 0 { 4 } else { app_settings.max_concurrent_downloads as usize };
            let http_engine = std::sync::Arc::new(
                commands::http_dl::HttpDownloadEngine::new(db_path.clone(), max_concurrent)
            );

            http_engine.set_speed_limit_kbps(app_settings.max_download_speed_kbps);

            let args: Vec<String> = std::env::args().collect();
            
            let mut game_to_launch = None;
            for arg in &args {
                if let Some(id) = parse_launch_uri(arg) {
                    game_to_launch = Some(id);
                }
            }
            if let Some(id) = args.iter().skip_while(|a| *a != "--launch-game").nth(1) {
                game_to_launch = Some(id.to_string());
            }

            let is_hidden_startup = args.iter().any(|a| a == "--hidden") || game_to_launch.is_some();
            if is_hidden_startup {
                log::info!("Started minimized to tray due to --hidden flag or shortcut launch");
            } else {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel::<DbWrite>();
            let running_games = Arc::new(Mutex::new(HashMap::new()));

            let provider: Arc<dyn metadata::MetadataProvider> =
                { Arc::new(metadata::OfflineProvider::new()) };

            let app_state = AppState {
                running_games: running_games.clone(),
                db_tx: db_tx.clone(),
                read_pool: read_pool.clone(),
                metadata_provider: provider,
                image_cache: Arc::new(metadata::ImageCache::new(&app_dir)),
                metadata_refresh_lock: tokio::sync::Mutex::new(std::collections::HashSet::new()),
                launching: Default::default(),
            };

            app.manage(app_state);
            app.manage(achievement_watcher::ActiveWatchers::default());
            app.manage(http_engine.clone());

            {
                let engine_for_resume = http_engine.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(tokio::time::Duration::from_millis(800)).await;

                    let ids_to_resume: Vec<String> = {
                        let lock = engine_for_resume.tasks.read().await;
                        lock.values()
                            .filter(|t| t.status == "pending" || t.status == "paused")
                            .map(|t| t.id.clone())
                            .collect()
                    };

                    for id in ids_to_resume {
                        let engine_clone = engine_for_resume.clone();
                        tokio::spawn(async move {
                            crate::commands::http_dl::HttpDownloadEngine::start_download(engine_clone, id).await;
                        });
                    }
                });
            }

            if let Some(game_id) = game_to_launch {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(state) = app_handle.try_state::<crate::state::AppState>() {
                        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
                        let _ = crate::commands::launcher::launch_game_internal(game_id, &state, &app_handle).await;
                    }
                });
            }

            {
                use crate::achievement_watcher::{start_watching_for_game, ActiveWatchers};
                use tauri::Manager;

                let app_handle_for_watchers = app.handle().clone();
                let read_pool_for_watchers = read_pool.clone();

                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

                    let games = match crate::db::queries::get_all_games(&read_pool_for_watchers) {
                        Ok(g) => g,
                        Err(e) => {
                            log::error!(
                                "[Startup] Failed to load games for achievement watchers: {}",
                                e
                            );
                            return;
                        }
                    };

                    let active_watchers: tauri::State<ActiveWatchers> =
                        app_handle_for_watchers.state();
                    let startup_sync_permits = Arc::new(tokio::sync::Semaphore::new(3));

                    for game in games {
                        let has_manual_path = game
                            .manual_achievement_path
                            .as_deref()
                            .map(|p| !p.is_empty())
                            .unwrap_or(false);

                        if !has_manual_path {
                            let game_id = game.id.clone();
                            let install_dir = game.install_dir.clone().unwrap_or_default();
                            let db_tx = app_handle_for_watchers
                                .state::<crate::state::AppState>()
                                .db_tx
                                .clone();

                            let permits = startup_sync_permits.clone();
                            tauri::async_runtime::spawn(async move {
                                // The scan is blocking filesystem work. Previously every game was scanned at the
                                // same time on the async worker threads, starving IPC and the process monitor at
                                // startup. Now a few at a time, on the blocking pool.
                                let Ok(_permit) = permits.acquire_owned().await else {
                                    return;
                                };
                                let _ = tauri::async_runtime::spawn_blocking(move || {
                                    let db_app_id = game.steam_app_id.map(|id| id.to_string());
                                    let crack_type: Option<crate::achievements::CrackType> = game
                                        .crack_type
                                        .as_deref()
                                        .and_then(|s| serde_json::from_str(&format!("\"{}\"", s)).ok());

                                    let default_roots = crate::settings::default_scan_roots();
                                    let opts = crate::achievements::SyncOptions {
                                        crack_type,
                                        known_app_id: db_app_id.as_deref(),
                                        manual_metadata_path: None,
                                        manual_save_path: None,
                                        scan_roots: &default_roots,
                                        steam_api_key: None,
                                        db_tx: Some(&db_tx),
                                    };

                                    crate::achievements::sync_achievements(
                                        &game_id,
                                        &install_dir,
                                        db_app_id.as_deref(),
                                        &opts,
                                    );
                                })
                                .await;
                            });
                            continue;
                        }

                        let game_dir =
                            std::path::PathBuf::from(game.install_dir.as_deref().unwrap_or(""));
                        let app_id = game
                            .steam_app_id
                            .map(|id| id.to_string())
                            .unwrap_or_default();

                        let watcher_key = if app_id.is_empty() {
                            game.id.clone()
                        } else {
                            app_id.clone()
                        };

                        let crack_type: Option<crate::commands::scanner::CrackType> = game
                            .crack_type
                            .as_deref()
                            .and_then(|s| serde_json::from_str(&format!("\"{}\"", s)).ok());

                        {
                            let mut watchers = active_watchers.0.lock().unwrap();
                            if watchers.contains_key(&watcher_key) {
                                continue;
                            }

                            if let Some(watcher) = start_watching_for_game(
                                app_handle_for_watchers.clone(),
                                game.id.clone(),
                                game.title.clone(),
                                app_id,
                                game_dir,
                                crate::settings::default_scan_roots(),
                                game.manual_achievement_path,
                                game.manual_save_path,
                                crack_type,
                                game.custom_ach_sound_path,
                            ) {
                                watchers.insert(watcher_key, watcher);
                            }
                        }
                    }
                });
            }

            match addons::addons_dir(app.handle()) {
                Ok(dir) => {
                    addons::install_bundled(&dir);
                    addons::live::start(app.handle().clone(), dir);
                }
                Err(e) => log::warn!("[Addons] Unavailable: {}", e),
            }

            let _ = app_settings; // suppress unused warning

            process::monitor::recover_sessions(app.handle(), &read_pool, &db_path);

            tauri::async_runtime::spawn(crate::db::writer::run_db_writer(db_path, db_rx));

            process::monitor::start(
                app.handle().clone(),
                running_games.clone(),
                db_tx.clone(),
                read_pool.clone(),
            );

            #[cfg(desktop)]
            {
                let monitor = app.primary_monitor().ok().flatten();

                let (width, height, x, y) = if let Some(m) = monitor {
                    let scale = m.scale_factor();
                    let size = m.size();
                    let pos = m.position();
                    (
                        size.width as f64 / scale,
                        size.height as f64 / scale,
                        pos.x as f64,
                        pos.y as f64,
                    )
                } else {
                    (1920.0_f64, 1080.0_f64, 0.0_f64, 0.0_f64)
                };

                let overlay = tauri::WebviewWindowBuilder::new(
                    app,
                    "achievement-overlay",
                    tauri::WebviewUrl::App("overlay.html".into()),
                )
                .title("CiraLaunch Overlay")
                .inner_size(width, height)
                .position(x, y)
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(false)
                .visible(false)
                .focused(false)
                .build();

                if let Ok(overlay_window) = overlay {
                    let _ = overlay_window.set_ignore_cursor_events(true);
                }
            }

            #[cfg(desktop)]
            {
                let tray_window = tauri::WebviewWindowBuilder::new(
                    app,
                    "tray",
                    tauri::WebviewUrl::App("index.html".into()),
                )
                .title("CiraLaunch Tray")
                .inner_size(320.0, 460.0)
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .resizable(false)
                .shadow(false)
                .build();

                if let Ok(window) = tray_window {
                    let window_clone = window.clone();
                    window.on_window_event(move |event| {
                        if let tauri::WindowEvent::Focused(false) = event {
                            if !crate::APP_EXITING.load(Ordering::SeqCst) {
                                let _ = window_clone.hide();
                            }
                        }
                    });
                }
            }

            tray::create_tray(app.handle())?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if crate::APP_EXITING.load(Ordering::SeqCst) {
                    return;
                }
                // Launch-splash windows are created per shortcut launch and must really close.
                // They used to be hidden instead, leaking a webview process on every launch.
                if window.label().starts_with("splash") {
                    return;
                }
                // Only the main window honours the "close hides to tray" setting. The tray and overlay
                // windows are long-lived and are always hidden, never destroyed.
                let hide_to_tray = window.label() != "main"
                    || window
                        .app_handle()
                        .try_state::<AppState>()
                        .and_then(|state| settings::get_settings(&state.read_pool).ok())
                        .map(|s| s.minimize_to_tray)
                        .unwrap_or(true);
                if hide_to_tray {
                    let _ = window.hide();
                    api.prevent_close();
                } else {
                    updater::quit(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::greet,
            updater::updater_configured,
            updater::stage_update,
            updater::clear_staged_update,
            updater::install_staged_update,
            commands::toggle_devtools,
            commands::game::get_all_games,
            commands::game::add_game,
            commands::game::delete_game,
            commands::game::update_game,
            commands::game::update_game_assets,
            commands::game::overwrite_playtime,
            commands::launcher::launch_game,
            commands::launcher::get_running_games,
            commands::launcher::force_stop_game,
            commands::launcher::force_borderless,
            commands::launcher::toggle_run_as_admin,
            commands::launcher::open_path_in_explorer,
            commands::launcher::resolve_game_app_id,
            commands::launcher::refresh_game_metadata,
            commands::metadata::upload_custom_cover,
            commands::metadata::upload_custom_background,
            commands::metadata::upload_custom_logo,
            commands::metadata::download_url_to_cache,
            commands::metadata::read_image_base64,
            commands::metadata::read_audio_base64,
            commands::metadata::read_local_file_bytes,
            commands::audio::get_track_info,
            commands::metadata::fetch_steam_app_details,
            commands::metadata::fetch_steam_reviews,
            commands::metadata::fetch_steam_artwork,
            commands::metadata::fetch_global_achievement_percentages,
            commands::metadata::search_metadata_providers,
            commands::metadata::fetch_metadata_details,
            commands::metadata::search_steamgriddb_artwork,
            addons::list_addons,
            addons::set_addon_enabled,
            addons::import_addon,
            commands::achievements::get_achievements,
            commands::achievements::sync_game_achievements,
            commands::achievements::check_local_achievements,
            commands::achievements::get_achievement_diagnostics,
            commands::achievements::patch_achievement_percentages,
            achievements::fetcher::fetch_and_write_achievements,
            achievements::fetcher::validate_steam_api_key,
            commands::cleaner::clean_title,
            commands::scanner::scan_directory,
            commands::scanner::scan_single_game,
            settings::commands::get_app_settings,
            settings::commands::update_app_settings,
            commands::folder::load_folders,
            commands::folder::save_folders,
            tray::show_main_window,
            tray::quit_app,
            profile::get_profile,
            profile::update_profile,
            profile::is_first_launch,
            os_integration::get_os_integration,
            os_integration::toggle_os_integration,
            os_integration::create_all_shortcuts,
            os_integration::remove_all_shortcuts,
            os_integration::get_game_icon,
            os_integration::set_game_icon,
            achievement_watcher::watch_game_achievements,
            achievement_watcher::stop_game_achievement_watch,
            achievement_watcher::debug_fire_achievement,
            achievement_watcher::debug_fire_custom,
            commands::game::set_manual_achievement_path,
            commands::game::set_manual_save_path,
            commands::game::toggle_favorite,
            commands::game::update_game_orders,
            commands::game::sync_steam_achievements,
            commands::reset::reset_application,
            commands::http_dl::resolve_link,
            commands::http_dl::add_http_downloads,
            commands::http_dl::get_http_downloads,
            commands::http_dl::cancel_http_download,
            commands::http_dl::pause_http_download,
            commands::http_dl::resume_http_download,
            commands::http_dl::delete_http_download,
            commands::http_dl::retry_http_download,
            commands::http_dl::get_max_concurrent_downloads,
            commands::http_dl::set_max_concurrent_downloads,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
