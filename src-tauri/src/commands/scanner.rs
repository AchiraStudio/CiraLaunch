use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

// ── Ignore lists ──────────────────────────────────────────────────────────────

const IGNORE_DIRS: &[&str] = &[
    "windows",
    "temp",
    "node_modules",
    "appdata",
    "$recycle.bin",
    "program files",
    "program files (x86)",
    "unity",
    "unrealengine",
    "__pycache__",
    "directx",
    "dotnetfx",
    "vcredist",
    "_commonredist",
    "commonredist",
    "_redist",
    "redist",
    "installers",
];

const IGNORE_FILES: &[&str] = &[
    "setup",
    "install",
    "unins",
    "uninstall",
    "crashreporter",
    "dxsetup",
    "vcredist",
    "benchmark",
    "updater",
    "helper",
    "crash",
    "report",
    "redist",
    "prereq",
    "gamelaunchhelper",
    "easyanticheat",
    "eosbootstrapper",
];

// ── Types ─────────────────────────────────────────────────────────────────────

/// Which emulator/crack was detected in the game directory.
#[derive(Debug, serde::Serialize, serde::Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CrackType {
    Codex,
    Goldberg,
    Anadius,
    Voices38,
    Unknown,
    Rune,
    Official,
}

#[derive(serde::Serialize, Clone)]
pub struct ScannerProgress {
    pub files_scanned: usize,
    pub candidates_found: usize,
    pub percentage: u8,
}

#[derive(serde::Serialize, Clone)]
pub struct ScannedGame {
    pub executable_path: String,
    pub guessed_title: String,
    pub install_dir: String,
    pub crack_type: CrackType,
    pub app_id: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone, PartialEq, Eq)]
pub struct EmulatorInfo {
    pub crack_type: CrackType,
    pub app_id: String,
    pub install_dir: String,
}



// ── Crack detection ───────────────────────────────────────────────────────────

fn has_v38_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("v38"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// Detect emulator type and app_id from a game directory.
/// Only reads a few small files — never does a recursive walk.
pub fn detect_crack(dir: &Path) -> (CrackType, String, Option<PathBuf>) {
    // Anadius: anadius.cfg in the game root
    let anadius_cfg = dir.join("anadius.cfg");
    if anadius_cfg.exists() {
        let id = parse_anadius_content_id(&anadius_cfg).unwrap_or_default();
        log::info!("[Crack] Anadius at {} (content_id={})", dir.display(), id);
        return (CrackType::Anadius, id, Some(dir.to_path_buf()));
    }

    // Voices38: .v38 file in the game root
    if has_v38_file(dir) {
        let steam_settings = dir.join("steam_settings");
        let id = if steam_settings.exists() && steam_settings.is_dir() {
            read_goldberg_app_id(&steam_settings)
                .or_else(|| read_plain_app_id(dir))
                .unwrap_or_default()
        } else {
            read_plain_app_id(dir).unwrap_or_default()
        };
        log::info!("[Crack] Voices38 via .v38 at {} (app_id={})", dir.display(), id);
        return (CrackType::Voices38, id, Some(dir.to_path_buf()));
    }

    // CODEX: steam_emu.ini
    let steam_emu = dir.join("steam_emu.ini");
    if steam_emu.exists() {
        let id = parse_steam_emu_app_id(&steam_emu).unwrap_or_default();
        log::info!("[Crack] CODEX via steam_emu.ini at {} (app_id={})", dir.display(), id);
        return (CrackType::Codex, id, Some(dir.to_path_buf()));
    }

    // CODEX: any *.cdx file
    if has_cdx_file(dir) {
        let id = read_plain_app_id(dir).unwrap_or_default();
        log::info!("[Crack] CODEX via .cdx at {} (app_id={})", dir.display(), id);
        return (CrackType::Codex, id, Some(dir.to_path_buf()));
    }

    // Goldberg: steam_settings/ folder is the canonical marker
    let steam_settings = dir.join("steam_settings");
    if steam_settings.exists() && steam_settings.is_dir() {
        let id = read_goldberg_app_id(&steam_settings)
            .or_else(|| read_plain_app_id(dir))
            .unwrap_or_default();
        log::info!("[Crack] Goldberg at {} (app_id={})", dir.display(), id);
        return (CrackType::Goldberg, id, Some(dir.to_path_buf()));
    }

    // Deep search for Steamworks / steam_api64.dll
    // This finds cracks where steam_api lives in Engine/Binaries/ThirdParty/Steamworks/<ver>/Win64/
    // and steam_settings is a subfolder there (Goldberg / Voices38 in UE games)
    if let Some((ct, id, crack_dir)) = find_deep_crack(dir) {
        log::info!("[Crack] Deep scan found {:?} at {} (app_id={})", ct, crack_dir.display(), id);
        return (ct, id, Some(crack_dir));
    }

    // steam_appid.txt with no other marker
    if let Some(id) = read_plain_app_id(dir) {
        log::info!("[Crack] steam_appid.txt at {} (app_id={})", dir.display(), id);
        return (CrackType::Unknown, id, Some(dir.to_path_buf()));
    }

    (CrackType::Unknown, String::new(), None)
}

pub fn find_deep_crack(root: &Path) -> Option<(CrackType, String, PathBuf)> {
    let mut official = None;
    for entry in WalkDir::new(root).max_depth(10).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() { continue; }
        
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let is_custom_dll = name.ends_with(".dll") && (name.contains("rune") || name.contains("goldberg") || name.contains("voices38") || name.contains("codex"));
        
        // Trigger analysis if we see a signature file of ANY known crack, or steam_api
        if name == "steam_api64.dll" || name == "steam_api.dll" || name == "steam_emu.ini" || name == "anadius.cfg" || name == "ms_emu.json" || name.ends_with(".cdx") || name.ends_with(".v38") || is_custom_dll {
            let parent = path.parent().unwrap_or(path);
            
            if is_custom_dll {
                let id = read_app_id_in_dir(parent).unwrap_or_default();
                if name.contains("rune") { return Some((CrackType::Rune, id, parent.to_path_buf())); }
                if name.contains("goldberg") { return Some((CrackType::Goldberg, id, parent.to_path_buf())); }
                if name.contains("voices38") { return Some((CrackType::Voices38, id, parent.to_path_buf())); }
                if name.contains("codex") { return Some((CrackType::Codex, id, parent.to_path_buf())); }
            }
            
            if parent.join("anadius.cfg").exists() {
                let id = read_app_id_in_dir(parent).unwrap_or_default();
                return Some((CrackType::Anadius, id, parent.to_path_buf()));
            }
            if parent.join("steam_api64.rne").exists() {
                let id = read_app_id_in_dir(parent).unwrap_or_default();
                let id = if id.is_empty() {
                    parse_steam_emu_app_id(&parent.join("steam_emu.ini")).unwrap_or_default()
                } else { id };
                return Some((CrackType::Rune, id, parent.to_path_buf()));
            }
            if has_v38_file(parent) {
                // v38 cracks store config in steam_settings next to the DLL
                let id = read_app_id_in_dir(parent).unwrap_or_default();
                return Some((CrackType::Voices38, id, parent.to_path_buf()));
            }
            let steam_emu = parent.join("steam_emu.ini");
            if steam_emu.exists() {
                let id = parse_steam_emu_app_id(&steam_emu).unwrap_or_default();
                let content = fs::read_to_string(&steam_emu).unwrap_or_default();
                if content.contains("-RUNE-") || content.contains("RUNE") {
                    return Some((CrackType::Rune, id, parent.to_path_buf()));
                }
                return Some((CrackType::Codex, id, parent.to_path_buf()));
            }
            if has_cdx_file(parent) {
                let id = parse_steam_emu_app_id(&steam_emu).or_else(|| read_app_id_in_dir(parent)).unwrap_or_default();
                return Some((CrackType::Codex, id, parent.to_path_buf()));
            }
            let steam_settings = parent.join("steam_settings");
            if steam_settings.exists() && steam_settings.is_dir() {
                // Goldberg and Voices38 both use steam_settings folder next to the DLL
                // (common in UE games: Engine/Binaries/ThirdParty/Steamworks/SteamvXXX/Win64/steam_settings/)
                let id = read_goldberg_app_id(&steam_settings)
                    .or_else(|| read_plain_app_id(parent))
                    .unwrap_or_default();
                // Distinguish Voices38 from Goldberg by checking for .v38 anywhere nearby
                // or for the emu.ini marker. Goldberg has no .ini, v38 uses steam_settings similarly.
                // Check parent folder of parent too (the Steamvxxx folder) for .v38
                let is_v38 = parent.parent().map(|p| has_v38_file(p)).unwrap_or(false)
                    || has_v38_file(parent);
                if is_v38 {
                    return Some((CrackType::Voices38, id, parent.to_path_buf()));
                }
                return Some((CrackType::Goldberg, id, parent.to_path_buf()));
            }
            
            // Microsoft Store / Game Pass emulator. RUNE ships its DLL next to this file.
            if name == "ms_emu.json" {
                let kind = if parent.join("RUNE.dll").exists() { CrackType::Rune } else { CrackType::Unknown };
                return Some((kind, read_app_id_in_dir(parent).unwrap_or_default(), parent.to_path_buf()));
            }

            // If it's just the steam_api DLLs with no crack config files, assume Official.
            if (name == "steam_api64.dll" || name == "steam_api.dll") && official.is_none() {
                let id = read_app_id_in_dir(parent).unwrap_or_default();
                official = Some((CrackType::Official, id, parent.to_path_buf()));
            }
        }
    }
    official
}

/// Walk UP from the exe to find the real game root (the folder containing
/// crack markers). Handles games whose exe lives in bin/win64 subfolders.
pub fn infer_install_dir(exe_path: &Path) -> PathBuf {
    let immediate = exe_path.parent().unwrap_or(exe_path);

    if let Some(root) = unreal_root(exe_path).or_else(|| gdk_root(exe_path)) {
        return root;
    }

    const BIN_DIRS: &[&str] = &[
        "bin", "binaries", "win64", "win32", "x64", "x86",
        "game", "shipping", "retail", "engine", "wingdk",
    ];

    let mut current = immediate;
    let mut found_crack_dir = None;

    for _ in 0..5 {
        if has_crack_marker(current) && found_crack_dir.is_none() {
            // Remember the highest crack marker we found, but don't return yet
            // if we are still inside a bin/win64 folder!
            found_crack_dir = Some(current.to_path_buf());
        }
        let name = current
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if BIN_DIRS.iter().any(|d| name == *d) {
            if let Some(parent) = current.parent() {
                current = parent;
                continue;
            }
        }
        // If we are not in a BIN_DIR and we found a crack marker anywhere in the chain,
        // or if THIS dir has a crack marker, we are done walking up.
        if found_crack_dir.is_some() || has_crack_marker(current) {
            return current.to_path_buf();
        }
        match current.parent() {
            Some(p) => current = p,
            None => break,
        }
    }

    immediate.to_path_buf()
}

// ── Unreal Engine & Microsoft Store layouts ──────────────────────────────────

fn name_is(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
}

/// Unreal games live in `<root>/<Project>/Binaries/<Platform>/`, next to `<root>/Engine`.
fn unreal_root(exe_path: &Path) -> Option<PathBuf> {
    let binaries = exe_path.ancestors().skip(1).find(|a| name_is(a, "binaries"))?;
    let project = binaries.parent()?;
    let root = project.parent()?;
    (name_is(project, "engine") || root.join("Engine").is_dir()).then(|| root.to_path_buf())
}

/// Microsoft Store (GDK) games have their config at the install root.
fn gdk_root(exe_path: &Path) -> Option<PathBuf> {
    exe_path
        .ancestors()
        .skip(1)
        .take(5)
        .find(|a| a.join("MicrosoftGame.config").is_file())
        .map(Path::to_path_buf)
}

pub fn is_shipping_exe(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with("-shipping.exe"))
}

/// The real game behind an Unreal starter exe: `<Project>/Binaries/*/*-Shipping.exe`.
pub fn find_shipping_exe(root: &Path) -> Option<PathBuf> {
    let subdirs = |dir: PathBuf| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };
    let mut found: Vec<PathBuf> = subdirs(root.to_path_buf())
        .into_iter()
        .filter(|project| project.is_dir() && !name_is(project, "engine"))
        .flat_map(|project| subdirs(project.join("Binaries")))
        .flat_map(subdirs)
        .filter(|p| p.is_file() && is_shipping_exe(p))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Text of a config file, honouring a UTF-8 or UTF-16 byte order mark.
fn read_text(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(encoding_rs::UTF_8.decode(&bytes).0.into_owned())
}

/// 480 is Spacewar, the placeholder that online fixes report instead of the real game.
fn valid_app_id(value: &str) -> Option<String> {
    let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    (value.len() >= 2 && value.chars().all(|c| c.is_ascii_digit()) && value != "480" && value.parse::<u32>().is_ok_and(|n| n > 0))
        .then(|| value.to_string())
}

fn json_app_id(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .find_map(|(k, v)| {
                let key = k.to_lowercase().replace('_', "");
                if key == "appid" || key == "steamappid" {
                    let text = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                    valid_app_id(&text)
                } else {
                    None
                }
            })
            .or_else(|| map.values().find_map(json_app_id)),
        serde_json::Value::Array(items) => items.iter().find_map(json_app_id),
        _ => None,
    }
}

/// Looks through the odd ini / cfg / txt / json files emulators leave behind for a Steam App ID.
pub fn app_id_from_configs(dir: &Path) -> Option<String> {
    let mut files: Vec<PathBuf> = [dir.to_path_buf(), dir.join("steam_settings")]
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .collect();
    files.sort();

    let mut fallback = None;
    for path in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !matches!(ext.as_str(), "ini" | "cfg" | "txt" | "json") {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let Some(text) = read_text(&path) else { continue };

        if name == "steam_appid.txt" || name == "appid.txt" {
            if let Some(id) = valid_app_id(&text) {
                return Some(id);
            }
        }
        if ext == "json" {
            if let Some(id) = serde_json::from_str(&text).ok().as_ref().and_then(json_app_id) {
                fallback.get_or_insert(id);
            }
            continue;
        }
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with(['#', ';']) || line.starts_with("//") {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim().to_lowercase().replace(['_', ' '], "");
            // TENOKE's ini calls it just "id"
            let is_id = key == "appid" || key == "steamappid" || (key == "id" && name.contains("tenoke"));
            let value = value.split(['#', ';']).next().unwrap_or("");
            if key == "realappid" {
                if let Some(id) = valid_app_id(value) {
                    return Some(id);
                }
            } else if is_id {
                if let Some(id) = valid_app_id(value) {
                    fallback.get_or_insert(id);
                }
            }
        }
    }
    fallback
}

#[derive(Debug, Default, Clone)]
pub struct StoreInfo {
    pub title: Option<String>,
    /** Microsoft Store product id, e.g. 9P5786PJB9RP. Not a Steam App ID. */
    pub store_id: Option<String>,
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let len = text[from..].find(end)?;
    Some(text[from..from + len].trim())
}

/// Reads the real title of a Microsoft Store game from its config or the emulator's copy of it.
pub fn read_store_info(root: &Path, emulator_dir: Option<&Path>) -> StoreInfo {
    let real = |s: &str| (!s.is_empty() && !s.starts_with("ms-resource:")).then(|| s.to_string());
    let mut info = StoreInfo::default();

    if let Some(text) = read_text(&root.join("MicrosoftGame.config")) {
        info.title = between(&text, "DefaultDisplayName=\"", "\"").and_then(real);
        info.store_id = between(&text, "<StoreId>", "</StoreId>").and_then(real);
    }

    let emu = emulator_dir
        .and_then(|d| read_text(&d.join("ms_emu.json")))
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    if let Some(json) = emu {
        let package = &json["Packages"][0];
        let field = |a: &str, b: &str| package[a][b].as_str().and_then(real);
        info.title = info
            .title
            .or_else(|| field("StoreProduct", "Title"))
            .or_else(|| field("PackageDetails", "DisplayName"));
        info.store_id = info.store_id.or_else(|| field("StoreProduct", "StoreId"));
    }
    info
}

/// Names of the emulator / crack files sitting in a folder, so the user can see what was found.
fn emulator_files(dir: &Path) -> Vec<String> {
    const KNOWN: &[&str] = &[
        "rune.dll", "ms_emu.json", "winmm.dll", "xgameruntime.dll", "steam_api.dll", "steam_api64.dll",
        "steam_emu.ini", "steam_appid.txt", "steam_settings", "anadius.cfg", "cream_api.ini", "onlinefix.ini",
        "onlinefix64.dll", "tenoke.ini", "coldclientloader.ini", "steam_api64.rne",
    ];
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| {
            let n = n.to_lowercase();
            KNOWN.contains(&n.as_str()) || n.ends_with(".cdx") || n.ends_with(".v38")
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Best name for a game: what the game says about itself, else the exe or folder name.
fn guess_title(exe_path: &Path, root: &Path, store: &StoreInfo) -> String {
    use crate::commands::cleaner::clean_title;
    if let Some(title) = &store.title {
        return title.clone();
    }
    let folder = || clean_title(&format!("{}.dir", root.file_name().unwrap_or_default().to_string_lossy()));
    // "Project-Win64-Shipping" says less than the folder the game is installed in.
    if is_shipping_exe(exe_path) {
        return folder();
    }
    let title = clean_title(&exe_path.file_name().unwrap_or_default().to_string_lossy());
    if is_generic_title(&title) { folder() } else { title }
}

fn has_crack_marker(dir: &Path) -> bool {
    dir.join("steam_emu.ini").exists()
        || dir.join("anadius.cfg").exists()
        || dir.join("steam_settings").exists()
        || dir.join("steam_appid.txt").exists()
        || dir.join("steam_api64.dll").exists()
        || dir.join("steam_api.dll").exists()
        || has_cdx_file(dir)
        || has_v38_file(dir)
}

fn has_cdx_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("cdx"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

// ── App ID / Content ID parsers ───────────────────────────────────────────────

/// Parse `AppId=` from a CODEX `steam_emu.ini`.
///
/// The real CODEX steam_emu.ini looks like this:
///
/// ```text
/// ### ÜÛÛÛÛÛ  Ü ...CODEX ASCII art...
/// ### Game data stored at %SystemDrive%\Users\Public\Documents\Steam\CODEX\883710
/// ###
/// [Settings]
/// ###
/// ### Game identifier ([http://store.steampowered.com/app/883710](http://store.steampowered.com/app/883710))
/// ###
/// AppId=883710
/// UserName=Achira
/// ...
/// ```
///
/// We skip all `###` art/comment lines and read `AppId=` inside `[Settings]`.
pub fn parse_steam_emu_app_id(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_settings = false;

    for line in content.lines() {
        let line = line.trim();

        // Skip CODEX art and comment lines
        if line.starts_with("###") || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            continue;
        }

        if line.starts_with('[') {
            let section = line.trim_start_matches('[').trim_end_matches(']').trim();
            in_settings = section.eq_ignore_ascii_case("Settings");
            continue;
        }

        if !in_settings {
            continue;
        }

        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim().trim_matches('"');
            if key.eq_ignore_ascii_case("AppId")
                && !val.is_empty()
                && val.chars().all(|c| c.is_ascii_digit())
            {
                return Some(val.to_string());
            }
        }
    }
    None
}

pub fn parse_steam_emu_save_path(path: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if line.contains("Game data is stored at") || line.contains("Game data stored at") {
            let mut parts = line.split("at ");
            if let Some(path_str) = parts.nth(1) {
                let path_str = path_str.trim();
                let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
                let public = std::env::var("PUBLIC").unwrap_or_else(|_| format!("{}\\Users\\Public", sys_drive));
                let localappdata = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| format!("{}\\Users\\Default\\AppData\\Local", sys_drive));
                let appdata = std::env::var("APPDATA").unwrap_or_else(|_| format!("{}\\Users\\Default\\AppData\\Roaming", sys_drive));

                let resolved = path_str.replace("%SystemDrive%", &sys_drive)
                    .replace("%Public%", &public)
                    .replace("%LOCALAPPDATA%", &localappdata)
                    .replace("%APPDATA%", &appdata);

                return Some(PathBuf::from(resolved));
            }
        }
    }
    None
}

/// Parse `ContentId` from an Anadius `anadius.cfg` (Valve KeyValues format).
///
/// The file looks like:
/// ```text
/// properties
/// "Config2"
/// {
///     "Game"
///     {
///         "ContentId"             "16425677"
///         ...
///     }
/// }
/// ```
pub fn parse_anadius_content_id(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        // Look for "ContentId" (case-insensitive) at start of quoted token
        if trimmed.starts_with("\"ContentId\"") || trimmed.to_lowercase().contains("\"contentid\"") {
            if let Some(val) = extract_last_quoted_token(trimmed) {
                if !val.is_empty() && val.chars().all(|c| c.is_ascii_digit()) {
                    return Some(val);
                }
            }
        }
    }
    None
}

/// Extract the value of the last `"..."` token on a line.
fn extract_last_quoted_token(line: &str) -> Option<String> {
    let mut last: Option<String> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut token = String::new();
            for inner in chars.by_ref() {
                if inner == '"' {
                    break;
                }
                token.push(inner);
            }
            last = Some(token);
        }
    }
    last
}

fn read_goldberg_app_id(steam_settings: &Path) -> Option<String> {
    let id = fs::read_to_string(steam_settings.join("steam_appid.txt")).ok()?;
    let id = id.trim().to_string();
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id)
    } else {
        None
    }
}

fn read_plain_app_id(dir: &Path) -> Option<String> {
    let id = fs::read_to_string(dir.join("steam_appid.txt")).ok()?;
    let id = id.trim().to_string();
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id)
    } else {
        None
    }
}

/// Read app_id from a directory, checking steam_settings subfolder first (Goldberg/Voices38 style),
/// then falling back to steam_appid.txt at the same level.
fn read_app_id_in_dir(dir: &Path) -> Option<String> {
    let steam_settings = dir.join("steam_settings");
    if steam_settings.exists() && steam_settings.is_dir() {
        if let Some(id) = read_goldberg_app_id(&steam_settings) {
            return Some(id);
        }
    }
    read_plain_app_id(dir)
}

#[tauri::command]
pub async fn scan_directory(
    path: String,
    app: AppHandle,
) -> Result<Vec<ScannedGame>, String> {
    let root = PathBuf::from(&path);
    if !root.exists() || !root.is_dir() {
        return Err("Invalid directory path".to_string());
    }

    let _ = app.emit("scan_progress", ScannerProgress { files_scanned: 0, candidates_found: 0, percentage: 0 });

    // Step 1: Rust filesystem traversal to find game candidate directories
    let (dirs, total_files) = tauri::async_runtime::spawn_blocking(move || {
        let mut install_dirs = HashSet::new();
        let mut count = 0;
        for entry in WalkDir::new(&root).into_iter().filter_entry(|e| !is_ignored_dir(e)).filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                count += 1;
                let pth = entry.into_path();
                if is_candidate_executable(&pth) {
                    install_dirs.insert(infer_install_dir(&pth));
                }
            }
        }
        (install_dirs, count)
    }).await.map_err(|e| e.to_string())?;

    if dirs.is_empty() {
        return Ok(Vec::new());
    }

    let scanned_count = Arc::new(AtomicUsize::new(0));
    let total_dirs = dirs.len();
    let mut tasks = Vec::new();

    // Use a bounded semaphore to avoid too many concurrent disk walks
    let semaphore = Arc::new(tokio::sync::Semaphore::new(10));

    for dir in dirs {
        let app_handle = app.clone();
        let counter = scanned_count.clone();
        let sem = semaphore.clone();

        let task = tokio::spawn(async move {
            let _permit = sem.acquire().await.unwrap();

            let c = counter.fetch_add(1, Ordering::Relaxed) + 1;
            let pct = ((c as f32 / total_dirs as f32) * 100.0) as u8;
            let _ = app_handle.emit("scan_progress", ScannerProgress {
                files_scanned: total_files,
                candidates_found: c,
                percentage: pct,
            });

            log::info!("Running native scanner on {:?}", dir);
            
            tokio::task::spawn_blocking(move || {
                let best_exe = find_shipping_exe(&dir).or_else(|| find_best_exe(&dir));
                let (crack_type, mut app_id, crack_dir) = detect_crack(&dir);
                if app_id.is_empty() {
                    app_id = app_id_from_configs(crack_dir.as_deref().unwrap_or(&dir)).unwrap_or_default();
                }
                let store = read_store_info(&dir, crack_dir.as_deref());

                let exe_path = best_exe.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                let guessed_title = guess_title(Path::new(&exe_path), &dir, &store);

                ScannedGame {
                    executable_path: exe_path,
                    guessed_title,
                    install_dir: dir.to_string_lossy().to_string(),
                    crack_type: crack_type.clone(),
                    app_id: app_id.clone(),
                }
            }).await.unwrap()
        });
        tasks.push(task);
    }

    let mut results = Vec::new();
    for task in tasks {
        if let Ok(game) = task.await {
            results.push(game);
        }
    }

    results.sort_by(|a, b| a.guessed_title.cmp(&b.guessed_title));
    Ok(results)
}

#[derive(serde::Serialize)]
pub struct SingleScanResult {
    pub executable_path: String,
    pub guessed_title: String,
    pub install_dir: String,
    pub crack_type: CrackType,
    pub app_id: String,
    pub achievements_ini: Option<String>,
    pub achievements_json: Option<String>,
    pub achievements_xml: Option<String>,
    pub store_id: Option<String>,
    pub emulator_files: Vec<String>,
}

#[tauri::command]
pub async fn scan_single_game(
    path: String,
    _app: AppHandle,
) -> Result<SingleScanResult, String> {
    let mut exe_path = PathBuf::from(&path);
    if !exe_path.exists() || !exe_path.is_file() {
        return Err("Invalid executable path".to_string());
    }

    let install_dir = infer_install_dir(&exe_path);
    
    // A starter exe at the root of an Unreal game just launches the shipping exe.
    if exe_path.parent() == Some(install_dir.as_path()) {
        if let Some(shipping) = find_shipping_exe(&install_dir) {
            log::info!("Using the Unreal shipping exe: {:?}", shipping);
            exe_path = shipping;
        }
    }

    log::info!("Running single native scanner on {:?}", install_dir);

    let (crack_type, mut app_id, crack_dir) = detect_crack(&install_dir);
    if app_id.is_empty() {
        app_id = app_id_from_configs(crack_dir.as_deref().unwrap_or(&install_dir)).unwrap_or_default();
    }
    let store = read_store_info(&install_dir, crack_dir.as_deref());
    let guessed_title = guess_title(&exe_path, &install_dir, &store);
    let emulator_files = crack_dir.as_deref().map(emulator_files).unwrap_or_default();

    let app_id_ref = if app_id.is_empty() { None } else { Some(app_id.as_str()) };
    let default_roots = crate::settings::default_scan_roots();
    let opts = crate::achievements::SyncOptions {
        crack_type: Some(crack_type.clone()),
        known_app_id: app_id_ref,
        manual_metadata_path: None,
        manual_save_path: None,
        scan_roots: &default_roots,
        ..Default::default()
    };

    let mut achievements_ini = None;
    let mut achievements_json = None;
    let mut achievements_xml = None;

    let discovery = crate::achievements::discover_achievements(&install_dir, app_id_ref, &opts);
    if let Some(save_path) = discovery.save_path {
        log::info!("[Scanner] Rust found save: {}", save_path.display());
        match save_path.extension().and_then(|e| e.to_str()) {
            Some("ini") => achievements_ini = Some(save_path.to_string_lossy().to_string()),
            Some("json") => achievements_json = Some(save_path.to_string_lossy().to_string()),
            Some("xml")  => achievements_xml = Some(save_path.to_string_lossy().to_string()),
            _ => {}
        }
    }

    Ok(SingleScanResult {
        executable_path: exe_path.to_string_lossy().to_string(),
        guessed_title,
        install_dir: install_dir.to_string_lossy().to_string(),
        crack_type,
        app_id,
        achievements_ini,
        achievements_json,
        achievements_xml,
        store_id: store.store_id,
        emulator_files,
    })
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn is_generic_title(t: &str) -> bool {
    t.len() < 2
        || t.eq_ignore_ascii_case("game")
        || t.eq_ignore_ascii_case("bin")
        || t.eq_ignore_ascii_case("win64")
        || t.eq_ignore_ascii_case("win32")
        || t.eq_ignore_ascii_case("launcher")
        || t.eq_ignore_ascii_case("start")
        || t.eq_ignore_ascii_case("play")
}

#[allow(dead_code)]
fn score_executable(path_lower: &str, title_lower: &str) -> i32 {
    let mut score = 0i32;
    if path_lower.contains(&title_lower.to_lowercase()) {
        score += 10;
    }
    if path_lower.contains("64") || path_lower.contains("x64") {
        score += 10;
    }
    if path_lower.contains("dx12") || path_lower.contains("dx11") {
        score += 10;
    }
    if path_lower.contains("shipping") || path_lower.contains("retail") || path_lower.contains("final") {
        score += 15;
    }
    // Penalise depth but give a free pass for first 4 levels
    let depth =
        path_lower.matches('\\').count() + path_lower.matches('/').count();
    score -= (depth as i32).saturating_sub(4);
    score
}

fn is_ignored_dir(entry: &walkdir::DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let name = entry.file_name().to_string_lossy().to_lowercase();
    IGNORE_DIRS.iter().any(|&ig| name == ig)
}

fn is_candidate_executable(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    #[cfg(windows)]
    let valid_ext = ext.eq_ignore_ascii_case("exe");
    #[cfg(not(windows))]
    let valid_ext = ext.is_empty();

    if !valid_ext {
        return false;
    }
    if IGNORE_FILES.iter().any(|&bl| name.contains(bl)) {
        return false;
    }
    fs::metadata(path)
        .map(|m| m.len() >= 1024 * 1024)
        .unwrap_or(false)
}

pub fn find_best_exe(dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    let root_name_lower = dir.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    for entry in WalkDir::new(dir).into_iter().filter_entry(|e| !is_ignored_dir(e)).filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let pth = entry.into_path();
            if is_candidate_executable(&pth) {
                let path_lower = pth.to_string_lossy().to_lowercase();
                let score = score_executable(&path_lower, &root_name_lower);
                candidates.push((score, pth));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

// #[tauri::command]
// pub async fn detect_game_emulator(path: String) -> Result<EmulatorInfo, String> {
//     tauri::async_runtime::spawn_blocking(move || {
//         let p = Path::new(&path);
//         if !p.exists() {
//             return Err("Path does not exist".to_string());
//         }
//
//         let install_dir = if p.is_file() {
//             infer_install_dir(p)
//         } else {
//             p.to_path_buf()
//         };
//
//         match detect_crack(&install_dir) {
//             (crack_type, app_id) => Ok(EmulatorInfo {
//                 crack_type,
//                 app_id,
//                 install_dir: install_dir.to_string_lossy().to_string(),
//             }),
//         }
//     })
//     .await
//     .map_err(|e| e.to_string())?
// }

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_parse_steam_emu_app_id_real_format() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("steam_emu.ini");
        fs::write(
            &path,
            "### CODEX art line\n### another art line\n\n[Settings]\n### comment\nAppId=883710\nUserName=Achira\n",
        )
        .unwrap();
        assert_eq!(parse_steam_emu_app_id(&path), Some("883710".to_string()));
    }

    #[test]
    fn test_parse_anadius_content_id() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("anadius.cfg");
        fs::write(
            &path,
            "properties\n\"Config2\"\n{\n    \"Game\"\n    {\n        \"ContentId\"\t\t\"16425677\"\n    }\n}\n",
        )
        .unwrap();
        assert_eq!(
            parse_anadius_content_id(&path),
            Some("16425677".to_string())
        );
    }

    #[test]
    fn test_detect_crack_codex() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("steam_emu.ini"), "[Settings]\nAppId=12345\n").unwrap();
        let (ct, id, _) = detect_crack(dir.path());
        assert_eq!(ct, CrackType::Codex);
        assert_eq!(id, "12345");
    }

    #[test]
    fn test_detect_crack_anadius() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("anadius.cfg"), "\"ContentId\"\t\"16425677\"\n").unwrap();
        let (ct, id, _) = detect_crack(dir.path());
        assert_eq!(ct, CrackType::Anadius);
        assert_eq!(id, "16425677");
    }

    #[test]
    fn test_detect_crack_goldberg() {
        let dir = tempdir().unwrap();
        let ss = dir.path().join("steam_settings");
        fs::create_dir(&ss).unwrap();
        fs::write(ss.join("steam_appid.txt"), "99999").unwrap();
        let (ct, id, _) = detect_crack(dir.path());
        assert_eq!(ct, CrackType::Goldberg);
        assert_eq!(id, "99999");
    }

    /// The layout of a RUNE release of an Unreal + Microsoft Store game.
    fn gdk_unreal_game(root: &Path) -> (PathBuf, PathBuf) {
        let bin = root.join("Dungeons").join("Binaries").join("WinGDK");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(root.join("Engine").join("Binaries").join("ThirdParty")).unwrap();
        fs::write(root.join("Engine/Binaries/ThirdParty/steam_api64.dll"), "").unwrap();
        fs::write(
            root.join("MicrosoftGame.config"),
            "\u{feff}<Game><ShellVisuals DefaultDisplayName=\"Minecraft Dungeons II\" /><StoreId>9P5786PJB9RP</StoreId></Game>",
        )
        .unwrap();
        for name in ["RUNE.dll", "winmm.dll", "xgameruntime.dll"] {
            fs::write(bin.join(name), "").unwrap();
        }
        fs::write(bin.join("ms_emu.json"), r#"{"TitleId":"6B9DE498","Packages":[{"StoreProduct":{"Title":"Other"}}]}"#).unwrap();
        let shipping = bin.join("Dungeons-WinGDK-Shipping.exe");
        fs::write(&shipping, "").unwrap();
        let starter = root.join("Dungeons.exe");
        fs::write(&starter, "").unwrap();
        (starter, shipping)
    }

    #[test]
    fn reads_an_unreal_store_game_with_a_rune_emulator() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Minecraft Dungeons II");
        let (starter, shipping) = gdk_unreal_game(&root);

        assert_eq!(infer_install_dir(&starter), root);
        assert_eq!(infer_install_dir(&shipping), root);
        assert_eq!(find_shipping_exe(&root), Some(shipping.clone()));

        // RUNE wins over the engine's own steam_api dll, wherever the walk meets it first
        let (kind, app_id, emulator_dir) = detect_crack(&root);
        assert_eq!(kind, CrackType::Rune);
        assert_eq!(app_id, "");
        let emulator_dir = emulator_dir.unwrap();
        assert_eq!(emulator_dir, shipping.parent().unwrap());

        let store = read_store_info(&root, Some(&emulator_dir));
        assert_eq!(store.store_id.as_deref(), Some("9P5786PJB9RP"));
        assert_eq!(guess_title(&shipping, &root, &store), "Minecraft Dungeons II");
        assert_eq!(emulator_files(&emulator_dir), ["ms_emu.json", "RUNE.dll", "winmm.dll", "xgameruntime.dll"]);
    }

    #[test]
    fn finds_app_ids_in_unusual_config_files() {
        let read = |name: &str, text: &str| {
            let dir = tempdir().unwrap();
            fs::write(dir.path().join(name), text).unwrap();
            app_id_from_configs(dir.path())
        };
        assert_eq!(read("OnlineFix.ini", "[Main]\nFakeAppId=480\nRealAppId=1245620\n").as_deref(), Some("1245620"));
        assert_eq!(read("cream_api.ini", "[steam]\nappid = 367520 ; comment\n").as_deref(), Some("367520"));
        assert_eq!(read("tenoke.ini", "[TENOKE]\nid = 2050650 # game\n").as_deref(), Some("2050650"));
        assert_eq!(read("emu.json", r#"{"settings":{"SteamAppId":892970}}"#).as_deref(), Some("892970"));
        assert_eq!(read("appid.txt", " 413150\n").as_deref(), Some("413150"));
        assert_eq!(read("settings.ini", "id=55\nappid=480\n"), None);
    }

    #[test]
    fn test_infer_install_dir_walks_up_from_bin() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("steam_appid.txt"), "11111").unwrap();
        let bin = root.join("bin").join("win64");
        fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("game.exe");
        fs::write(&exe, vec![0u8; 2 * 1024 * 1024]).unwrap();
        assert_eq!(infer_install_dir(&exe), root);
    }
}