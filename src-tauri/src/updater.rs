//! In-app updates.
//!
//! `tauri-plugin-updater` checks the release manifest, downloads, verifies the minisign
//! signature and runs the installer. This module tells the UI whether this build can verify
//! updates (it has a public key), and installs downloaded updates without prompting.

use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// True when `plugins.updater.pubkey` is set in `tauri.conf.json`.
///
/// Without a key the plugin loads fine but can never verify a download, so the
/// frontend uses this to show a helpful "set up signing" hint instead of a
/// confusing signature error after the user clicked *Install*.
#[tauri::command]
pub fn updater_configured(app: AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|cfg| cfg.get("pubkey"))
        .and_then(|key| key.as_str())
        .map(|key| !key.trim().is_empty())
        .unwrap_or(false)
}

// ── Automatic updates ─────────────────────────────────────────────────────────
//
// A new version is downloaded (and its signature verified) in the background and held in
// memory. It is installed when CiraLaunch quits, or while it sits idle in the tray.

/// The installer options are fixed when an update is looked up, so there is one handle per mode.
struct Staged {
    version: String,
    on_quit: Update,
    on_idle: Update,
    now: Update,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub struct StagedUpdate(Mutex<Option<Staged>>);

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallMode {
    /// Silent, and CiraLaunch stays closed.
    Quit,
    /// Silent, then back to the tray.
    Idle,
    /// The user asked: progress bar, then reopen.
    Now,
}

/// NSIS switches. The app's own launch arguments are never passed on, so an update can't
/// restart a game that CiraLaunch was first opened to launch.
fn installer_args(mode: InstallMode) -> &'static [&'static str] {
    match mode {
        InstallMode::Quit => &["/S"],
        InstallMode::Idle => &["/S", "/R", "/ARGS", "--hidden"],
        InstallMode::Now => &["/R"],
    }
}

/// Remembers the last version installed unattended, so a broken one isn't retried forever.
fn attempt_marker(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("update-attempted.txt"))
}

/// The release on offer, set up to install the way `mode` needs.
async fn find(app: &AppHandle, mode: InstallMode) -> Result<Option<Update>, String> {
    let fail = |e: tauri_plugin_updater::Error| e.to_string();
    app.updater_builder()
        .restart_after_install(false)
        .installer_args(installer_args(mode).iter().copied())
        .build()
        .map_err(fail)?
        .check()
        .await
        .map_err(fail)
}

fn staged(app: &AppHandle) -> std::sync::MutexGuard<'_, Option<Staged>> {
    app.state::<StagedUpdate>().inner().0.lock().unwrap_or_else(|p| p.into_inner())
}

#[tauri::command]
pub async fn stage_update(app: AppHandle, skip: Option<String>) -> Result<Option<String>, String> {
    let tried = attempt_marker(&app).and_then(|p| std::fs::read_to_string(p).ok());
    let update = find(&app, InstallMode::Quit)
        .await?
        .filter(|u| skip.as_deref() != Some(u.version.as_str()) && tried.as_deref() != Some(u.version.as_str()));
    let Some(on_quit) = update else {
        *staged(&app) = None;
        return Ok(None);
    };
    let version = on_quit.version.clone();
    if staged(&app).as_ref().is_some_and(|s| s.version == version) {
        return Ok(Some(version));
    }

    let (Some(on_idle), Some(now)) = (find(&app, InstallMode::Idle).await?, find(&app, InstallMode::Now).await?) else {
        return Ok(None);
    };
    if on_idle.version != version || now.version != version {
        // A release landed mid-way; the next check picks it up.
        return Ok(None);
    }
    // Downloading also verifies the signature against the public key in this build.
    let bytes = on_quit.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    *staged(&app) = Some(Staged { version: version.clone(), on_quit, on_idle, now, bytes });
    Ok(Some(version))
}

#[tauri::command]
pub fn clear_staged_update(app: AppHandle) {
    *staged(&app) = None;
}

/// Starts the installer. On success this process exits and the call never returns.
fn install_staged(app: &AppHandle, mode: InstallMode) -> Result<(), String> {
    let Some(ready) = staged(app).take() else {
        return Err("No update has been downloaded".into());
    };
    if mode != InstallMode::Now {
        if let Some(marker) = attempt_marker(app) {
            let _ = std::fs::write(marker, &ready.version);
        }
    }
    let update = match mode {
        InstallMode::Quit => ready.on_quit,
        InstallMode::Idle => ready.on_idle,
        InstallMode::Now => ready.now,
    };
    update.install(ready.bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_staged_update(app: AppHandle, mode: InstallMode) -> Result<(), String> {
    crate::APP_EXITING.store(true, Ordering::SeqCst);
    crate::process::monitor::flush_running_sessions(&app);
    let result = install_staged(&app, mode);
    if result.is_err() {
        crate::APP_EXITING.store(false, Ordering::SeqCst);
    }
    result
}

/// Saves running sessions and exits. A downloaded update is installed on the way out,
/// unless a game is running.
pub fn quit(app: &AppHandle) {
    log::info!("Quitting");
    let game_running = app
        .try_state::<crate::state::AppState>()
        .is_some_and(|s| s.running_games.lock().is_ok_and(|g| !g.is_empty()));
    crate::APP_EXITING.store(true, Ordering::SeqCst);
    crate::process::monitor::flush_running_sessions(app);
    let ready = staged(app).is_some();
    if ready && !game_running {
        if let Err(e) = install_staged(app, InstallMode::Quit) {
            log::warn!("[Updater] Could not install on quit: {}", e);
        }
    }
    app.exit(0);
}
