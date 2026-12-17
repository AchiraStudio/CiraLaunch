//! Desktop / Start Menu shortcuts, the uninstall registry entry and shortcut icons.
//!
//! A shortcut is ours only if it mentions the game's id, so a shortcut with the same name
//! made by a game installer is never overwritten or deleted.

mod icon;

use anyhow::{anyhow, Result};
use mslnk::ShellLink;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::*;
use winreg::RegKey;

use crate::state::{AppState, DbWrite, OsDbWrite, OsIntegration};

const UNINSTALL_REG_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

pub struct OsIntegrationInfo {
    pub game_id: String,
    pub title: String,
    pub exe_path: String,
    pub install_dir: String,
    pub size_kb: u64,
}

fn load_info(conn: &Connection, game_id: &str) -> Result<OsIntegrationInfo> {
    let (title, exe_path, install_dir, size): (String, String, Option<String>, Option<i64>) = conn
        .query_row(
            "SELECT title, exe_path, install_dir, installed_size FROM games WHERE id = ?1",
            [game_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|e| anyhow!("Game not found: {}", e))?;

    let install_dir = install_dir.filter(|d| !d.is_empty()).unwrap_or_else(|| {
        Path::new(&exe_path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    });

    Ok(OsIntegrationInfo {
        game_id: game_id.to_string(),
        title,
        exe_path,
        install_dir,
        size_kb: size.map(|s| (s.max(0) as u64) / 1024).unwrap_or(0),
    })
}

// ── Shortcut files ───────────────────────────────────────────────────────────

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            ':' => ' ',
            '\\' | '/' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect()
}

fn start_menu_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Microsoft\\Windows\\Start Menu\\Programs\\CiraLaunch"))
}

fn desktop_dir() -> Option<PathBuf> {
    dirs::desktop_dir()
}

/// `.lnk` stores its arguments as ANSI or UTF-16, so look for the id both ways.
fn mentions(path: &Path, game_id: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let utf16: Vec<u8> = game_id.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [game_id.as_bytes(), &utf16]
        .iter()
        .any(|needle| !needle.is_empty() && bytes.windows(needle.len()).any(|w| w == *needle))
}

fn shortcuts_of(dir: &Path, game_id: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("url"))
                && mentions(p, game_id)
        })
        .collect()
}

fn remove_shortcuts_in(dir: &Path, game_id: &str) {
    for path in shortcuts_of(dir, game_id) {
        if let Err(e) = fs::remove_file(&path) {
            log::warn!("Couldn't remove {}: {}", path.display(), e);
        }
    }
}

fn write_shortcut(dir: &Path, info: &OsIntegrationInfo) -> Result<()> {
    fs::create_dir_all(dir)?;
    remove_shortcuts_in(dir, &info.game_id);

    let name = sanitize_filename(&info.title);
    let mut path = dir.join(format!("{}.lnk", name));
    if path.exists() {
        path = dir.join(format!("{} (CiraLaunch).lnk", name));
    }

    let current_exe = std::env::current_exe()?;
    let mut link = ShellLink::new(current_exe.to_string_lossy().as_ref())?;
    link.set_arguments(Some(format!("--launch-game {}", info.game_id)));
    link.set_working_dir(Some(info.install_dir.clone()));
    link.set_icon_location(Some(
        icon::for_game(&info.exe_path, &info.install_dir, &info.game_id)
            .unwrap_or_else(|| info.exe_path.clone()),
    ));
    link.create_lnk(&path)?;
    Ok(())
}

fn create_desktop(info: &OsIntegrationInfo) -> Result<()> {
    write_shortcut(&desktop_dir().ok_or_else(|| anyhow!("No desktop folder"))?, info)
}

fn create_start_menu(info: &OsIntegrationInfo) -> Result<()> {
    write_shortcut(&start_menu_dir().ok_or_else(|| anyhow!("No Start Menu folder"))?, info)
}

fn remove_desktop(game_id: &str) {
    if let Some(dir) = desktop_dir() {
        remove_shortcuts_in(&dir, game_id);
    }
}

fn remove_start_menu(game_id: &str) {
    if let Some(dir) = start_menu_dir() {
        remove_shortcuts_in(&dir, game_id);
        // Only succeeds when the folder is empty
        fs::remove_dir(&dir).ok();
    }
}

// ── Registry ─────────────────────────────────────────────────────────────────

fn register_uninstall_info(info: &OsIntegrationInfo) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(format!("{}\\CiraLaunch_{}", UNINSTALL_REG_PATH, info.game_id))?;

    let current_exe = std::env::current_exe()?.to_string_lossy().to_string();
    key.set_value("DisplayName", &info.title)?;
    key.set_value("UninstallString", &format!("\"{}\" --remove-game {}", current_exe, info.game_id))?;
    key.set_value("DisplayIcon", &current_exe)?;
    key.set_value("Publisher", &"CiraLaunch")?;
    key.set_value("EstimatedSize", &(info.size_kb as u32))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("DisplayVersion", &"1.0.0")?;
    key.set_value("URLInfoAbout", &"https://github.com/AchiraStudio/CiraLaunch")?;
    Ok(())
}

fn remove_uninstall_info(game_id: &str) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for prefix in ["CiraLaunch_", "ChiraLauncher_"] {
        hkcu.delete_subkey_all(format!("{}\\{}{}", UNINSTALL_REG_PATH, prefix, game_id)).ok();
    }
}

// ── Whole-game cleanup ───────────────────────────────────────────────────────

pub fn remove_os_integration(game_id: &str) {
    remove_desktop(game_id);
    remove_start_menu(game_id);
    remove_uninstall_info(game_id);
}

pub fn remove_os_integration_by_id(conn: &Connection, game_id: &str) -> Result<()> {
    load_info(conn, game_id)?;
    remove_os_integration(game_id);
    Ok(())
}

pub fn cleanup_game_icon_cache(game_id: &str) {
    icon::remove_all(game_id);
}

/// Rewrites the shortcuts a game already has, after its title, exe or icon changed.
pub fn refresh_shortcuts(info: &OsIntegrationInfo) {
    let has = |dir: Option<PathBuf>| dir.is_some_and(|d| !shortcuts_of(&d, &info.game_id).is_empty());
    if has(desktop_dir()) {
        if let Err(e) = create_desktop(info) {
            log::warn!("Couldn't refresh the desktop shortcut: {}", e);
        }
    }
    if has(start_menu_dir()) {
        if let Err(e) = create_start_menu(info) {
            log::warn!("Couldn't refresh the Start Menu shortcut: {}", e);
        }
    }
    icon::notify_shell();
}

// ── Commands ─────────────────────────────────────────────────────────────────

fn integration_of(state: &AppState, game_id: &str) -> Result<OsIntegration, String> {
    let conn = state.read_pool.get().map_err(|e| e.to_string())?;
    Ok(conn
        .query_row(
            "SELECT has_desktop_shortcut, has_start_menu_shortcut, has_registry_entry FROM os_integration WHERE game_id = ?1",
            [game_id],
            |row| {
                Ok(OsIntegration {
                    game_id: game_id.to_string(),
                    has_desktop_shortcut: row.get::<_, i32>(0)? != 0,
                    has_start_menu_shortcut: row.get::<_, i32>(1)? != 0,
                    has_registry_entry: row.get::<_, i32>(2)? != 0,
                })
            },
        )
        .unwrap_or(OsIntegration {
            game_id: game_id.to_string(),
            has_desktop_shortcut: false,
            has_start_menu_shortcut: false,
            has_registry_entry: false,
        }))
}

fn save(state: &AppState, integration: OsIntegration) {
    state
        .db_tx
        .send(DbWrite::Os(OsDbWrite::UpdateIntegration(integration)))
        .ok();
}

fn info_for(state: &AppState, game_id: &str) -> Result<OsIntegrationInfo, String> {
    let conn = state.read_pool.get().map_err(|e| e.to_string())?;
    load_info(&conn, game_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_os_integration(
    game_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<OsIntegration, String> {
    integration_of(&state, &game_id)
}

#[tauri::command]
pub async fn toggle_os_integration(
    game_id: String,
    integration_type: String,
    state: tauri::State<'_, AppState>,
) -> Result<OsIntegration, String> {
    let mut current = integration_of(&state, &game_id)?;
    let info = info_for(&state, &game_id)?;
    let fail = |e: anyhow::Error| e.to_string();

    match integration_type.as_str() {
        "desktop" => {
            if current.has_desktop_shortcut {
                remove_desktop(&game_id);
            } else {
                create_desktop(&info).map_err(fail)?;
            }
            current.has_desktop_shortcut = !current.has_desktop_shortcut;
        }
        "start_menu" => {
            if current.has_start_menu_shortcut {
                remove_start_menu(&game_id);
            } else {
                create_start_menu(&info).map_err(fail)?;
            }
            current.has_start_menu_shortcut = !current.has_start_menu_shortcut;
        }
        "registry" => {
            if current.has_registry_entry {
                remove_uninstall_info(&game_id);
            } else {
                register_uninstall_info(&info).map_err(fail)?;
            }
            current.has_registry_entry = !current.has_registry_entry;
        }
        _ => return Err("Invalid integration type".to_string()),
    }

    save(&state, current.clone());
    Ok(current)
}

#[tauri::command]
pub async fn create_all_shortcuts(
    game_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let info = info_for(&state, &game_id)?;
    create_desktop(&info).map_err(|e| e.to_string())?;
    create_start_menu(&info).map_err(|e| e.to_string())?;
    let mut current = integration_of(&state, &game_id)?;
    current.has_desktop_shortcut = true;
    current.has_start_menu_shortcut = true;
    save(&state, current);
    Ok(())
}

#[tauri::command]
pub async fn remove_all_shortcuts(
    game_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    remove_os_integration(&game_id);
    save(
        &state,
        OsIntegration {
            game_id,
            has_desktop_shortcut: false,
            has_start_menu_shortcut: false,
            has_registry_entry: false,
        },
    );
    Ok(())
}

/// The icon the game's shortcuts use, as a PNG data URL.
#[tauri::command]
pub async fn get_game_icon(
    game_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, String> {
    let info = info_for(&state, &game_id)?;
    Ok(icon::for_game(&info.exe_path, &info.install_dir, &info.game_id)
        .and_then(|path| icon::preview(&path)))
}

/// Uses an image of the user's choice for the game's shortcuts. `None` goes back to the exe's icon.
#[tauri::command]
pub async fn set_game_icon(
    game_id: String,
    source_path: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, String> {
    let info = info_for(&state, &game_id)?;
    let preview = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        icon::set_custom(&info.game_id, source_path.as_deref().map(Path::new))
            .map_err(|e| e.to_string())?;
        refresh_shortcuts(&info);
        Ok(icon::for_game(&info.exe_path, &info.install_dir, &info.game_id)
            .and_then(|path| icon::preview(&path)))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(preview)
}

#[cfg(windows)]
pub fn set_launcher_aumid() {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    let wide: Vec<u16> = std::ffi::OsStr::new("CiraLaunch.Host")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shortcuts_that_mention_the_game_are_ours() {
        let dir = tempfile::tempdir().unwrap();
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let utf16: Vec<u8> = format!("--launch-game {id}").encode_utf16().flat_map(u16::to_le_bytes).collect();
        fs::write(dir.path().join("Ours.lnk"), utf16).unwrap();
        fs::write(dir.path().join("Old.url"), format!("URL=ciralaunch://launch/{id}")).unwrap();
        fs::write(dir.path().join("Installer.lnk"), "C:\\Games\\Game.exe").unwrap();
        fs::write(dir.path().join("notes.txt"), id).unwrap();

        remove_shortcuts_in(dir.path(), id);

        assert!(!dir.path().join("Ours.lnk").exists());
        assert!(!dir.path().join("Old.url").exists());
        assert!(dir.path().join("Installer.lnk").exists());
        assert!(dir.path().join("notes.txt").exists());
    }
}
