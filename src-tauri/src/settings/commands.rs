use crate::settings::AppSettings;
use crate::state::AppState;
use tauri::State;

#[cfg(all(target_os = "windows", not(debug_assertions)))]
use winreg::{enums::*, RegKey};

#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn apply_windows_autostart(enable: bool) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        KEY_SET_VALUE | KEY_READ,
    ) {
        let app_name = "CiraLaunch";
        let _ = key.delete_value("ChiraLauncher");
        if enable {
            if let Ok(exe_path) = std::env::current_exe() {
                // Ensure quotes wrap the path in case of spaces
                let launch_cmd = format!("\"{}\" --hidden", exe_path.to_string_lossy());
                let _: std::io::Result<()> = key.set_value(app_name, &launch_cmd);
                log::info!("Added CiraLaunch to Windows Startup: {}", launch_cmd);
            }
        } else {
            let _: std::io::Result<()> = key.delete_value(app_name);
            log::info!("Removed CiraLaunch from Windows Startup");
        }
    }
}

#[cfg(all(target_os = "windows", debug_assertions))]
fn apply_windows_autostart(_enable: bool) {
    log::info!("Skipping Windows Startup registry modification in development mode");
}

#[tauri::command]
pub async fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    crate::settings::get_settings(&state.read_pool).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_app_settings(
    settings: AppSettings,
    state: State<'_, AppState>,
    downloads: State<'_, std::sync::Arc<crate::commands::http_dl::HttpDownloadEngine>>,
) -> Result<(), String> {
    // Apply the download speed limit immediately (it is otherwise only read from the database at startup)
    downloads.set_speed_limit_kbps(settings.max_download_speed_kbps);

    state
        .db_tx
        .send(crate::state::DbWrite::Settings(
            crate::state::SettingsDbWrite::UpdateSettings(settings.clone()),
        ))
        .map_err(|_| "Failed to send settings to database thread".to_string())?;

    #[cfg(target_os = "windows")]
    apply_windows_autostart(settings.auto_launch_on_boot);

    Ok(())
}

#[derive(serde::Serialize)]
pub struct DetectedVodkaPaths {
    pub data_dir: Option<String>,
    pub cache_dir: Option<String>,
    pub config_found: bool,
}

/// Reads `%APPDATA%\app.skuza.vodka\launcher-config.json` (if present) so users
/// bypassing `vodka-launcher.exe` inherit the exact same save and shader cache folders.
pub fn read_vodka_launcher_config() -> DetectedVodkaPaths {
    let config_path = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .map(|d| d.join("app.skuza.vodka").join("launcher-config.json"));

    let Some(path) = config_path else {
        return DetectedVodkaPaths { data_dir: None, cache_dir: None, config_found: false };
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return DetectedVodkaPaths { data_dir: None, cache_dir: None, config_found: false };
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return DetectedVodkaPaths { data_dir: None, cache_dir: None, config_found: true };
    };
    let pick = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| json.get(*k).and_then(|v| v.as_str()))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    DetectedVodkaPaths {
        data_dir: pick(&["dataDir", "data_dir"]),
        cache_dir: pick(&["cacheDir", "cache_dir"]),
        config_found: true,
    }
}

#[tauri::command]
pub async fn detect_vodka_config() -> Result<DetectedVodkaPaths, String> {
    Ok(read_vodka_launcher_config())
}
