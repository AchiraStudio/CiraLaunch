use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;

use crate::db::queries::get_game_exe_map;
use crate::process::checkpoint;
use crate::process::identity::{get_process_start_time, is_process_alive};
use crate::state::{DbWrite, DbWriteSender, LaunchSource, ProcessIdentity};

pub fn start(
    app: tauri::AppHandle,
    running: Arc<Mutex<HashMap<String, ProcessIdentity>>>,
    db_tx: DbWriteSender,
    read_pool: Pool<SqliteConnectionManager>,
) {
    tauri::async_runtime::spawn(async move {
        let mut sys = sysinfo::System::new();

        let mut process_interval = tokio::time::interval(Duration::from_secs(2));

        // FIX: Replaced Instant subtraction with an Option to prevent underflow panics
        // on systems that have recently booted.
        let mut last_db_refresh: Option<Instant> = None;
        let checkpoint_path = checkpoint_path(&app);
        let mut saved_games: BTreeSet<String> = BTreeSet::new();
        let mut saved_at = Instant::now();
        let mut last_overlay_refresh = Instant::now();

        let mut exe_map: HashMap<String, String> = HashMap::new();

        use tauri::Manager;

        loop {
            process_interval.tick().await;

            sys.refresh_processes_specifics(
                sysinfo::ProcessesToUpdate::All,
                sysinfo::ProcessRefreshKind::new()
                    .with_memory()
                    .with_exe(sysinfo::UpdateKind::OnlyIfNotSet)
                    .with_cmd(sysinfo::UpdateKind::OnlyIfNotSet),
            );

            // FIX: Safely evaluate if 20 seconds have passed, or if this is the very first run
            let needs_db_refresh = last_db_refresh
                .map(|i| i.elapsed() > Duration::from_secs(20))
                .unwrap_or(true);

            if needs_db_refresh {
                if let Ok(map) = get_game_exe_map(&read_pool) {
                    exe_map = map;
                }
                last_db_refresh = Some(Instant::now());
            }

            if last_overlay_refresh.elapsed() > Duration::from_secs(4) {
                let has_running_games = {
                    let tracked = running.lock().unwrap();
                    !tracked.is_empty()
                };

                if has_running_games {
                    if let Some(overlay) = app.get_webview_window("achievement-overlay") {
                        if overlay.is_visible().unwrap_or(false) {
                            let _ = overlay.set_always_on_top(true);
                        }
                    }
                }
                last_overlay_refresh = Instant::now();
            }

            // === PHASE A: Tracking Already-Running Games ===
            let mut to_remove_keys = Vec::new();
            let mut stopped_identities = Vec::new();

            {
                let mut tracked = running.lock().unwrap();
                let mut keys_to_drop = Vec::new();

                for (game_id, identity) in tracked.iter_mut() {
                    if !is_process_alive(
                        identity.pid,
                        &identity.exe_path,
                        &identity.install_dir,
                        &sys,
                    ) {
                        keys_to_drop.push(game_id.clone());

                        if let Some(flag) = &identity.elevated_stop_flag {
                            flag.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }

                for k in keys_to_drop {
                    if let Some(id) = tracked.remove(&k) {
                        to_remove_keys.push(k);
                        stopped_identities.push(id);
                    }
                }
            }

            for game_id in &to_remove_keys {
                if let Ok(Some(game)) = crate::db::queries::get_game_by_id(&read_pool, game_id) {
                    let has_manual_path = game
                        .manual_achievement_path
                        .as_deref()
                        .map(|p| !p.is_empty())
                        .unwrap_or(false);

                    if has_manual_path {
                        log::info!(
                            "[Monitor] Preserving persistent achievement prober for game {}",
                            game_id
                        );
                        continue;
                    }

                    if let Some(state) =
                        app.try_state::<crate::achievement_watcher::ActiveWatchers>()
                    {
                        let mut watchers = state.0.lock().unwrap();

                        if let Some(flag) = watchers.remove(game_id) {
                            flag.store(true, std::sync::atomic::Ordering::Relaxed);
                        }

                        if let Some(app_id) = game.steam_app_id.map(|id| id.to_string()) {
                            if let Some(flag) = watchers.remove(&app_id) {
                                flag.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                    log::info!(
                        "[Monitor] Achievement prober task stopped for game {}",
                        game_id
                    );
                }
            }

            if !to_remove_keys.is_empty() {
                let still_running = { running.lock().unwrap().len() };
                if still_running == 0 {
                    if let Some(overlay) = app.get_webview_window("achievement-overlay") {
                        overlay.hide().ok();
                    }
                }
            }

            for identity in stopped_identities {
                let session = Session::finish(&identity);

                db_tx
                    .send(DbWrite::Game(crate::state::GameDbWrite::RecordSession {
                        game_id: identity.game_id.clone(),
                        seconds: session.seconds,
                        started_at: session.started_at.to_rfc3339(),
                        ended_at: session.ended_at.to_rfc3339(),
                    }))
                    .ok();

                save_session_stats(&identity, &session, &read_pool);

                app.emit(
                    "game-stopped",
                    json!({
                        "game_id": identity.game_id,
                        "game_title": identity.game_title,
                        "elapsed_seconds": session.seconds,
                        "last_played": session.ended_at.to_rfc3339(),
                    }),
                )
                .ok();

                log::info!("Game stopped tracking: ID {}", identity.game_id);
            }

            // === PHASE B: Auto-Attach to New Processes ===
            for (pid, process) in sys.processes() {
                let pid_u32 = pid.as_u32();

                let is_already_tracked = {
                    let tracked = running.lock().unwrap();
                    tracked.values().any(|identity| identity.pid == pid_u32)
                };
                if is_already_tracked || is_shader_preparation(process.cmd()) {
                    continue;
                }

                let mut matched_game_id = None;
                let mut matched_game_title = String::new();
                let mut resolved_exe_path = String::new();
                let mut resolved_install_dir = String::new();

                if let Some(p) = process.exe() {
                    let path_str = p.to_string_lossy().to_lowercase();
                    if !path_str.is_empty() {
                        if let Some(id) = exe_map.get(&path_str) {
                            matched_game_id = Some(id.clone());
                            resolved_exe_path = path_str;
                            if let Ok(Some(g)) = crate::db::queries::get_game_by_id(&read_pool, id)
                            {
                                matched_game_title = g.title.clone();
                                resolved_install_dir = g.install_dir.unwrap_or_else(|| {
                                    std::path::Path::new(&g.exe_path)
                                        .parent()
                                        .map(|p| p.to_string_lossy().to_string())
                                        .unwrap_or_default()
                                });
                            }
                        }
                    }
                }

                if matched_game_id.is_none() && process.exe().is_none() {
                    let proc_name = process.name().to_string_lossy().to_lowercase();
                    for (mapped_path, id) in &exe_map {
                        let mapped_file_name = std::path::Path::new(mapped_path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_lowercase())
                            .unwrap_or_default();

                        if proc_name == mapped_file_name
                            || proc_name == format!("{}.exe", mapped_file_name)
                        {
                            matched_game_id = Some(id.clone());
                            resolved_exe_path = mapped_path.clone();
                            if let Ok(Some(g)) = crate::db::queries::get_game_by_id(&read_pool, id)
                            {
                                matched_game_title = g.title.clone();
                                resolved_install_dir = g.install_dir.unwrap_or_else(|| {
                                    std::path::Path::new(&g.exe_path)
                                        .parent()
                                        .map(|p| p.to_string_lossy().to_string())
                                        .unwrap_or_default()
                                });
                            }
                            break;
                        }
                    }
                }

                if let Some(game_id) = matched_game_id {
                    let do_attach = {
                        let mut tracked = running.lock().unwrap();
                        match tracked.get_mut(&game_id) {
                            Some(identity) => {
                                // Follow the game once Vodka's launcher has started it, so Stop
                                // closes the game and an open Vodka window stops counting.
                                if is_vodka_handoff(&identity.exe_path, &resolved_exe_path) {
                                    identity.pid = pid_u32;
                                    identity.exe_path = resolved_exe_path.clone();
                                }
                                false
                            }
                            None => true,
                        }
                    };

                    if do_attach {
                        let attached_pid = pid.as_u32();
                        let recorded_until = crate::db::queries::get_game_by_id(&read_pool, &game_id)
                            .ok()
                            .flatten()
                            .and_then(|g| g.last_played)
                            .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
                            .map(|t| t.timestamp() as u64)
                            .unwrap_or(0);
                        let start_time = get_process_start_time(attached_pid, &sys)
                            .map(|t| t.max(recorded_until))
                            .unwrap_or(0);

                        let identity = ProcessIdentity {
                            pid: attached_pid,
                            exe_path: resolved_exe_path,
                            install_dir: resolved_install_dir,
                            start_time,
                            game_id: game_id.clone(),
                            game_title: matched_game_title.clone(),
                            launched_by: LaunchSource::AutoAttach,
                            elevated: false,
                            elevated_stop_flag: None,
                            achievement_watcher_stop_flag: None,
                        };

                        running.lock().unwrap().insert(game_id.clone(), identity);

                        app.emit(
                            "game-started",
                            json!({
                                "game_id": game_id,
                                "source": "AutoAttach"
                            }),
                        )
                        .ok();

                        log::info!(
                            "Auto-attached to externally launched game: {} (PID {})",
                            game_id,
                            attached_pid
                        );

                        start_achievement_watcher_for_game(&game_id, &read_pool, &app);
                    }
                }
            }

            // Note on disk what is being played, when it changes and every 30 seconds after.
            if let Some(path) = &checkpoint_path {
                if !crate::APP_EXITING.load(std::sync::atomic::Ordering::SeqCst) {
                    let tracked = running.lock().unwrap();
                    let games: BTreeSet<String> = tracked.keys().cloned().collect();
                    if games != saved_games || saved_at.elapsed() >= Duration::from_secs(30) {
                        let now = chrono::Utc::now().timestamp() as u64;
                        match checkpoint::save(path, tracked.values(), now) {
                            Ok(()) => {
                                saved_games = games;
                                saved_at = Instant::now();
                            }
                            Err(e) => log::warn!("[Monitor] Couldn't save the running session: {}", e),
                        }
                    }
                }
            }
        }
    });
}

/// `vodka.exe prepare-shaders` is the same program as the game, but nobody is playing.
fn is_shader_preparation(cmd: &[std::ffi::OsString]) -> bool {
    cmd.iter().any(|arg| arg == "prepare-shaders")
}

/// Whether `found` (lowercase) is the game that the tracked Vodka launcher started.
fn is_vodka_handoff(tracked: &str, found: &str) -> bool {
    tracked
        .to_lowercase()
        .strip_suffix("vodka-launcher.exe")
        .is_some_and(|dir| found == format!("{dir}vodka.exe"))
}

#[cfg(test)]
mod tests {
    use super::{is_shader_preparation, is_vodka_handoff};

    #[test]
    fn tracking_moves_from_the_launcher_to_the_game_it_started() {
        assert!(is_vodka_handoff(r"D:\Vodka\vodka-launcher.exe", r"d:\vodka\vodka.exe"));
        assert!(!is_vodka_handoff(r"D:\Vodka\vodka-launcher.exe", r"e:\other\vodka.exe"));
        assert!(!is_vodka_handoff(r"D:\mc\mc.exe", r"d:\mc\mc.exe"));
    }

    #[test]
    fn preparing_shaders_is_not_playing() {
        assert!(is_shader_preparation(&["vodka.exe".into(), "prepare-shaders".into()]));
        assert!(!is_shader_preparation(&["vodka.exe".into(), "run".into()]));
    }
}

struct Session {
    seconds: u64,
    started_at: chrono::DateTime<chrono::Utc>,
    ended_at: chrono::DateTime<chrono::Utc>,
}

impl Session {
    fn finish(identity: &ProcessIdentity) -> Self {
        Self::finish_at(identity, chrono::Utc::now())
    }

    fn finish_at(identity: &ProcessIdentity, ended_at: chrono::DateTime<chrono::Utc>) -> Self {
        let now = ended_at.timestamp() as u64;
        let seconds = if identity.start_time > 0 {
            now.saturating_sub(identity.start_time)
        } else {
            0
        };
        let started_at = ended_at - chrono::Duration::seconds(seconds as i64);
        Session { seconds, started_at, ended_at }
    }
}

/// The JSON copy outside the database, used to restore history when a game is re-added.
fn save_session_stats(
    identity: &ProcessIdentity,
    session: &Session,
    read_pool: &Pool<SqliteConnectionManager>,
) {
    use crate::stats::{load_game_stats, save_game_stats, GameStats};

    let game = crate::db::queries::get_game_by_id(read_pool, &identity.game_id).ok().flatten();
    let mut stats = load_game_stats(&identity.game_id).unwrap_or_else(|| GameStats {
        game_id: identity.game_id.clone(),
        // A game that already has history in the database keeps it in the backup too.
        total_playtime_secs: game.as_ref().map(|g| g.playtime_seconds).unwrap_or(0),
        stats_version: 2,
        ..Default::default()
    });

    match &game {
        Some(g) => {
            stats.app_id = g.steam_app_id.map(|id| id.to_string());
            stats.game_title = g.title.clone();
        }
        None => stats.game_title = identity.game_title.clone(),
    }

    stats.total_playtime_secs += session.seconds;
    stats.session_count += 1;
    stats.first_played = stats.first_played.or(Some(session.started_at));
    stats.last_played = Some(session.ended_at);

    if let Err(e) = save_game_stats(&stats) {
        log::error!("[Stats] Failed to save stats for {}: {}", identity.game_id, e);
    }
}

/// Saves the sessions of games that are still running when CiraLaunch quits.
/// Writes straight to the database because the app is about to exit.
pub fn flush_running_sessions(app: &tauri::AppHandle) {
    use tauri::Manager;

    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    let identities: Vec<ProcessIdentity> = {
        let mut running = state.running_games.lock().unwrap_or_else(|p| p.into_inner());
        running.drain().map(|(_, v)| v).collect()
    };
    if identities.is_empty() {
        return;
    }
    let Ok(dir) = app.path().app_data_dir() else {
        return;
    };
    let finished: Vec<(ProcessIdentity, Session)> = identities
        .into_iter()
        .map(|i| {
            let session = Session::finish(&i);
            (i, session)
        })
        .collect();
    if write_sessions(&dir.join("data.db"), &state.read_pool, &finished) {
        if let Some(path) = checkpoint_path(app) {
            let _ = checkpoint::remove(&path);
        }
    }
}

/// Records sessions without the queued writer, for before it starts and as the app exits.
fn write_sessions(
    db_path: &std::path::Path,
    read_pool: &Pool<SqliteConnectionManager>,
    finished: &[(ProcessIdentity, Session)],
) -> bool {
    // The read pool is read-only.
    let conn = match rusqlite::Connection::open(db_path) {
        Ok(conn) => conn,
        Err(e) => {
            log::error!("[Monitor] Couldn't open the database to save sessions: {}", e);
            return false;
        }
    };
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
    let mut saved = true;
    for (identity, session) in finished {
        save_session_stats(identity, session, read_pool);
        if let Err(e) = crate::db::queries::record_session_conn(
            &conn,
            &identity.game_id,
            session.seconds,
            &session.started_at.to_rfc3339(),
            &session.ended_at.to_rfc3339(),
        ) {
            log::error!("[Monitor] Couldn't save the session: {}", e);
            saved = false;
        }
    }
    saved
}

fn checkpoint_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path().app_data_dir().ok().map(|dir| dir.join("running.json"))
}

/// Records what was being played when CiraLaunch last stopped without saving it: a crash, a
/// power cut or a forced shutdown. Runs before the monitor starts.
pub fn recover_sessions(app: &tauri::AppHandle, read_pool: &Pool<SqliteConnectionManager>, db_path: &std::path::Path) {
    let Some(path) = checkpoint_path(app) else {
        return;
    };
    let saved = checkpoint::load(&path);
    if saved.is_empty() {
        return;
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All);
    let processes: Vec<(String, u64)> = sys
        .processes()
        .values()
        .map(|p| (p.name().to_string_lossy().into_owned(), p.start_time()))
        .collect();

    let finished: Vec<(ProcessIdentity, Session)> = saved
        .into_iter()
        // A game still running is picked up again by the monitor, counted from when it started.
        .filter(|c| !checkpoint::still_running(c, processes.iter().map(|(n, t)| (n.as_str(), *t))))
        .filter_map(|c| {
            let ended_at = chrono::DateTime::from_timestamp(c.last_seen as i64, 0)?;
            let identity = ProcessIdentity {
                pid: 0,
                exe_path: c.exe_path,
                install_dir: String::new(),
                start_time: c.start_time,
                game_id: c.game_id,
                game_title: c.game_title,
                launched_by: LaunchSource::AutoAttach,
                elevated: false,
                elevated_stop_flag: None,
                achievement_watcher_stop_flag: None,
            };
            let session = Session::finish_at(&identity, ended_at);
            (session.seconds > 0).then_some((identity, session))
        })
        .collect();

    for (identity, session) in &finished {
        log::warn!("[Monitor] Recovered {} seconds of {}", session.seconds, identity.game_title);
    }
    if finished.is_empty() || write_sessions(db_path, read_pool, &finished) {
        let _ = checkpoint::remove(&path);
    }
}

fn start_achievement_watcher_for_game(
    game_id: &str,
    read_pool: &Pool<SqliteConnectionManager>,
    app: &tauri::AppHandle,
) {
    use crate::achievement_watcher;
    use tauri::Manager;

    let game = match crate::db::queries::get_game_by_id(read_pool, game_id) {
        Ok(Some(g)) => g,
        Ok(None) => {
            log::warn!(
                "[Monitor] Game {} not found in DB, skipping achievement watcher",
                game_id
            );
            return;
        }
        Err(e) => {
            log::warn!("[Monitor] DB error looking up game {}: {}", game_id, e);
            return;
        }
    };

    let install_dir = match &game.install_dir {
        Some(d) => d.clone(),
        None => {
            log::info!(
                "[Monitor] Game {} has no install_dir, skipping achievement watcher",
                game_id
            );
            return;
        }
    };

    let game_path = PathBuf::from(&install_dir);
    let app_id = crate::achievements::resolve_app_id(&game_path)
        .or_else(|| game.steam_app_id.map(|id| id.to_string()))
        .unwrap_or_default();

    if app_id.is_empty()
        && game
            .manual_achievement_path
            .as_deref()
            .map(|p| p.is_empty())
            .unwrap_or(true)
    {
        log::info!(
            "[Monitor] No app_id and no manual path for game {}, skipping achievement watcher",
            game_id
        );
        return;
    }

    if let Some(overlay) = app.get_webview_window("achievement-overlay") {
        overlay.show().ok();
        overlay.set_always_on_top(true).ok();
    }

    let watcher_key = if app_id.is_empty() {
        game_id.to_string()
    } else {
        app_id.clone()
    };

    if let Some(state) = app.try_state::<achievement_watcher::ActiveWatchers>() {
        let mut watchers = state.0.lock().unwrap();
        if watchers.contains_key(&watcher_key) {
            log::info!(
                "[Monitor] Watcher for {} already exists, skipping",
                watcher_key
            );
            return;
        }

        let crack_type: Option<crate::commands::scanner::CrackType> = game
            .crack_type
            .as_deref()
            .and_then(|s| serde_json::from_str(&format!("\"{}\"", s)).ok());

        if let Some(stop_flag) = achievement_watcher::start_watching_for_game(
            app.clone(),
            game_id.to_string(),
            game.title,
            app_id.clone(),
            game_path.clone(),
            crate::settings::default_scan_roots(),
            game.manual_achievement_path,
            game.manual_save_path,
            crack_type,
            game.custom_ach_sound_path,
        ) {
            watchers.insert(watcher_key, stop_flag);
            log::info!(
                "[Monitor] Achievement prober task started for game {} (app_id={})",
                game_id,
                app_id
            );
        } else {
            log::info!(
                "[Monitor] Could not initialize prober task for game {}",
                game_id
            );
            if let Some(overlay) = app.get_webview_window("achievement-overlay") {
                overlay.hide().ok();
            }
        }
    }
}
