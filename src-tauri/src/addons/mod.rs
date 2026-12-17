//! User add-ons: Lua scripts that supply achievements for games CiraLaunch can't read itself.
//!
//! Scripts live in `<app data>/addons/*.lua`. A script returns a table with `name`, `matches(game)`
//! and `achievements(game)`. It runs in a sandbox: it can read files and save images into its
//! own cache folder, but cannot change anything else, start programs or reach the network. Renaming a script to `*.lua.disabled` turns it off.

pub mod live;

use crate::achievements::{calculate_xp, Achievement};
use mlua::{HookTriggers, Lua, LuaOptions, LuaSerdeExt, StdLib, Table, Value, VmState};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::Manager;

/// Shipped with the app and copied into the add-ons folder on first use.
const BUNDLED: &[(&str, &str)] = &[("vodka-achievements.lua", include_str!("../../addons/vodka-achievements.lua"))];

const TIME_LIMIT: Duration = Duration::from_secs(3);
const MEMORY_LIMIT: usize = 128 * 1024 * 1024;
const MAX_READ: u64 = 64 * 1024 * 1024;
const MAX_IMAGE: usize = 2 * 1024 * 1024;

/// What a script is told about a game.
#[derive(Debug, Clone, Serialize)]
pub struct ScriptGame {
    pub id: String,
    pub title: String,
    pub exe: String,
    pub args: String,
    pub install_dir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u32>,
}

impl From<&crate::db::queries::Game> for ScriptGame {
    fn from(g: &crate::db::queries::Game) -> Self {
        Self {
            id: g.id.clone(),
            title: g.title.clone(),
            exe: g.exe_path.clone(),
            args: g.launch_args.clone().unwrap_or_default(),
            install_dir: g.install_dir.clone().unwrap_or_default(),
            steam_app_id: g.steam_app_id,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ScriptAchievement {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    unlocked: bool,
    #[serde(default)]
    unlocked_at: Option<u64>,
    #[serde(default)]
    progress: Option<f32>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    rarity: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct ScriptOutput {
    list: Vec<ScriptAchievement>,
    #[serde(default)]
    watch: Vec<String>,
}

pub struct ScriptResult {
    pub script: String,
    pub achievements: Vec<Achievement>,
    /// Files whose changes mean the achievements should be read again.
    pub watch: Vec<PathBuf>,
    /// Whether CiraLaunch should show its own pop-up for new unlocks.
    pub notify: bool,
}

#[derive(Debug, Serialize)]
pub struct AddonInfo {
    pub file: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub error: Option<String>,
}

pub fn addons_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("addons");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// The `version = "1.2"` line of a script, as numbers.
fn version_of(code: &str) -> Option<Vec<u32>> {
    let value = code.lines().find_map(|l| l.trim().strip_prefix("version = \""))?;
    value.split('"').next()?.split('.').map(|n| n.parse().ok()).collect()
}

/// Writes bundled scripts that are missing and updates older copies, keeping the old one as `.bak`.
/// A copy at the current version is left alone so edits survive.
pub fn install_bundled(dir: &Path) {
    for (file, code) in BUNDLED {
        let enabled = dir.join(file);
        let disabled = dir.join(format!("{file}.disabled"));
        let target = if !enabled.exists() && disabled.exists() { disabled } else { enabled };
        if target.exists() {
            let installed = std::fs::read_to_string(&target).ok().and_then(|c| version_of(&c));
            if !matches!((installed, version_of(code)), (Some(old), Some(new)) if old < new) {
                continue;
            }
            if let Err(e) = std::fs::copy(&target, dir.join(format!("{file}.bak"))) {
                log::warn!("[Addons] Not updating {file}, could not back it up: {e}");
                continue;
            }
        }
        if let Err(e) = std::fs::write(&target, code) {
            log::warn!("[Addons] Could not write {}: {}", target.display(), e);
        }
    }
}

/// Where a script may save images: `cache/<script name>` beside it.
fn cache_dir(script: &Path) -> PathBuf {
    let file = script.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = file.trim_end_matches(".disabled").trim_end_matches(".lua").replace(|c: char| !c.is_alphanumeric() && c != '-', "_");
    script.parent().unwrap_or(Path::new(".")).join("cache").join(stem)
}

/// Saves a PNG, JPEG or WebP under a plain name. Anything else is refused.
fn save_image(folder: &Path, name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let plain = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let extension = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return None,
    };
    if !plain || bytes.len() > MAX_IMAGE {
        return None;
    }
    let path = folder.join(format!("{name}.{extension}"));
    if std::fs::read(&path).map(|old| old != bytes).unwrap_or(true) {
        std::fs::create_dir_all(folder).ok()?;
        std::fs::write(&path, bytes).ok()?;
    }
    Some(path)
}

fn lua_string(lua: &Lua, bytes: Vec<u8>) -> mlua::Result<Value> {
    Ok(Value::String(lua.create_string(&bytes)?))
}

/// The `host` table scripts use to look at the computer.
fn host_table(lua: &Lua, script: String, cache: PathBuf) -> mlua::Result<Table> {
    let host = lua.create_table()?;
    host.set("save_image", lua.create_function(move |_, (name, data): (String, mlua::String)| {
        let bytes = data.as_bytes();
        Ok(save_image(&cache, &name, &bytes).map(|p| p.to_string_lossy().into_owned()))
    })?)?;
    host.set("read", lua.create_function(|lua, path: String| {
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= MAX_READ => match std::fs::read(&path) {
                Ok(bytes) => lua_string(lua, bytes),
                Err(_) => Ok(Value::Nil),
            },
            _ => Ok(Value::Nil),
        }
    })?)?;
    host.set("exists", lua.create_function(|_, path: String| Ok(Path::new(&path).exists()))?)?;
    host.set("list", lua.create_function(|_, path: String| {
        Ok(std::fs::read_dir(path)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>())
            .unwrap_or_default())
    })?)?;
    host.set("env", lua.create_function(|_, name: String| Ok(std::env::var(name).ok()))?)?;
    host.set("json", lua.create_function(|lua, text: mlua::String| {
        let bytes = text.as_bytes();
        let bytes: &[u8] = &bytes;
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let parsed: serde_json::Value = serde_json::from_slice(bytes).map_err(mlua::Error::external)?;
        lua.to_value_with(&parsed, mlua::SerializeOptions::new().serialize_none_to_null(false).serialize_unit_to_null(false))
    })?)?;
    host.set("log", lua.create_function(move |_, message: String| {
        log::info!("[Addon {script}] {message}");
        Ok(())
    })?)?;
    Ok(host)
}

/// Runs a script file and returns its table, inside the sandbox and its time/memory limits.
fn load(path: &Path) -> Result<(Lua, Table), String> {
    let code = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let fail = |e: mlua::Error| e.to_string();

    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8, LuaOptions::default()).map_err(fail)?;
    lua.set_memory_limit(MEMORY_LIMIT).map_err(fail)?;
    let started = Instant::now();
    lua.set_hook(HookTriggers::new().every_nth_instruction(10_000), move |_, _| {
        if started.elapsed() > TIME_LIMIT {
            Err(mlua::Error::runtime("script took too long"))
        } else {
            Ok(VmState::Continue)
        }
    })
    .map_err(fail)?;
    for unsafe_global in ["dofile", "loadfile", "load", "require"] {
        lua.globals().set(unsafe_global, Value::Nil).map_err(fail)?;
    }
    lua.globals().set("host", host_table(&lua, name.clone(), cache_dir(path)).map_err(fail)?).map_err(fail)?;
    let table: Table = lua.load(&code).set_name(name).eval().map_err(fail)?;
    Ok((lua, table))
}

/// Runs one script for one game. `Ok(None)` means the script does not handle this game.
pub fn run_script(path: &Path, game: &ScriptGame) -> Result<Option<ScriptResult>, String> {
    let fail = |e: mlua::Error| e.to_string();
    let (lua, table) = load(path)?;
    let arg = lua.to_value(game).map_err(fail)?;

    let matches: mlua::Function = table.get("matches").map_err(fail)?;
    if !matches.call::<bool>(arg.clone()).map_err(fail)? {
        return Ok(None);
    }
    let achievements: mlua::Function = table.get("achievements").map_err(fail)?;
    let value: Value = achievements.call(arg).map_err(fail)?;
    let output: ScriptOutput = lua.from_value(value).map_err(fail)?;

    Ok(Some(ScriptResult {
        script: table.get::<Option<String>>("name").map_err(fail)?.unwrap_or_else(|| "Add-on".into()),
        notify: table.get::<Option<bool>>("notify").map_err(fail)?.unwrap_or(true),
        watch: output.watch.into_iter().map(PathBuf::from).collect(),
        achievements: output
            .list
            .into_iter()
            .map(|a| Achievement {
                api_name: a.id,
                display_name: a.name,
                description: a.description,
                hidden: a.hidden,
                earned: a.unlocked,
                earned_time: a.unlocked_at,
                icon_path: a.icon,
                icon_gray_path: None,
                global_percent: a.rarity,
                xp: calculate_xp(a.rarity),
                progress: a.progress,
            })
            .collect(),
    }))
}

fn script_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|p| p.is_file() && p.to_string_lossy().to_lowercase().ends_with(".lua"));
    files.sort();
    files
}

/// The first enabled script that handles this game. A broken script is logged and skipped.
pub fn find_for_game(dir: &Path, game: &ScriptGame) -> Option<(PathBuf, ScriptResult)> {
    for path in script_files(dir) {
        match run_script(&path, game) {
            Ok(Some(result)) => return Some((path, result)),
            Ok(None) => {}
            Err(e) => log::warn!("[Addons] {}: {}", path.display(), e),
        }
    }
    None
}

/// Saves the totals the library cards show and awards XP for unlocks not seen before.
pub fn save_progress(db_tx: &crate::state::DbWriteSender, game_id: &str, list: &[Achievement]) {
    if list.is_empty() {
        return;
    }
    let earned: Vec<crate::state::AchSync> = list
        .iter()
        .filter(|a| a.earned)
        .map(|a| crate::state::AchSync {
            api_name: a.api_name.clone(),
            title: a.display_name.clone(),
            description: a.description.clone(),
            earned_time: a.earned_time.unwrap_or(0),
            xp: a.xp,
        })
        .collect();
    let _ = db_tx.send(crate::state::DbWrite::Game(crate::state::GameDbWrite::UpdateAchievementCounts {
        game_id: game_id.to_string(),
        unlocked: earned.len() as u32,
        total: list.len() as u32,
    }));
    if !earned.is_empty() {
        let _ = db_tx.send(crate::state::DbWrite::Profile(crate::state::ProfileDbWrite::SyncEarnedAchievements {
            game_id: game_id.to_string(),
            earned,
        }));
    }
}

fn describe(path: &Path) -> AddonInfo {
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let enabled = !file.ends_with(".disabled");
    let mut info = AddonInfo {
        name: file.trim_end_matches(".disabled").trim_end_matches(".lua").to_string(),
        file,
        version: String::new(),
        description: String::new(),
        enabled,
        error: None,
    };
    match load(path) {
        Ok((_lua, t)) => {
            let text = |key: &str| t.get::<Option<String>>(key).ok().flatten();
            info.name = text("name").unwrap_or(info.name);
            info.version = text("version").unwrap_or_default();
            info.description = text("description").unwrap_or_default();
            if t.get::<mlua::Function>("matches").is_err() || t.get::<mlua::Function>("achievements").is_err() {
                info.error = Some("Missing matches(game) or achievements(game)".into());
            }
        }
        Err(e) => info.error = Some(e),
    }
    info
}

#[derive(Serialize)]
pub struct AddonList {
    pub folder: String,
    pub addons: Vec<AddonInfo>,
}

#[tauri::command]
pub async fn list_addons(app: tauri::AppHandle) -> Result<AddonList, String> {
    let dir = addons_dir(&app)?;
    install_bundled(&dir);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let n = p.to_string_lossy().to_lowercase();
            p.is_file() && (n.ends_with(".lua") || n.ends_with(".lua.disabled"))
        })
        .collect();
    paths.sort();
    let addons = tokio::task::spawn_blocking(move || paths.iter().map(|p| describe(p)).collect())
        .await
        .map_err(|e| e.to_string())?;
    Ok(AddonList { folder: dir.to_string_lossy().into_owned(), addons })
}

/// A script name as listed, never a path.
fn plain_name(file: &str) -> Result<&str, String> {
    if Path::new(file).file_name().and_then(|n| n.to_str()) == Some(file) {
        Ok(file)
    } else {
        Err("Invalid add-on file name".into())
    }
}

#[tauri::command]
pub async fn set_addon_enabled(app: tauri::AppHandle, file: String, enabled: bool) -> Result<(), String> {
    let dir = addons_dir(&app)?;
    let file = plain_name(&file)?;
    let base = file.trim_end_matches(".disabled");
    let target = if enabled { base.to_string() } else { format!("{base}.disabled") };
    if target != file {
        std::fs::rename(dir.join(file), dir.join(target)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn import_addon(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let source = PathBuf::from(path);
    let name = source.file_name().and_then(|n| n.to_str()).ok_or("Choose a .lua file")?.to_string();
    if !name.to_lowercase().ends_with(".lua") {
        return Err("Choose a .lua file".into());
    }
    let target = addons_dir(&app)?.join(&name);
    if target.exists() {
        return Err(format!("An add-on called {name} is already installed"));
    }
    std::fs::copy(&source, target).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> ScriptGame {
        ScriptGame { id: "g".into(), title: "T".into(), exe: "C:\\x\\game.exe".into(), args: String::new(), install_dir: String::new(), steam_app_id: None }
    }

    fn script(name: &str, code: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("ciralaunch-addon-test-{}-{name}.lua", std::process::id()));
        std::fs::write(&path, code).unwrap();
        path
    }

    #[test]
    fn reads_achievements_from_a_script() {
        let path = script("ok", r#"return { name = "Demo", notify = false,
            matches = function(g) return g.title == "T" end,
            achievements = function() return { list = {
                { id = "1", name = "First", unlocked = true, unlocked_at = 10 },
                { id = "2", name = "Second", progress = 40 } } } end }"#);
        let result = run_script(&path, &game()).unwrap().unwrap();
        assert_eq!(result.script, "Demo");
        assert!(!result.notify);
        assert!(result.achievements[0].earned);
        assert_eq!(result.achievements[1].progress, Some(40.0));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn sandbox_has_no_way_to_write_or_run_programs() {
        let path = script("sandbox", r#"assert(os == nil and io == nil and package == nil and debug == nil)
            assert(dofile == nil and loadfile == nil and load == nil and require == nil)
            return { matches = function() return false end, achievements = function() end }"#);
        assert!(run_script(&path, &game()).unwrap().is_none());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn scripts_can_only_save_images_into_their_cache() {
        let folder = std::env::temp_dir().join(format!("ciralaunch-images-{}", std::process::id()));
        let png = b"\x89PNG\r\n\x1a\nrest";
        assert_eq!(save_image(&folder, "1", png), Some(folder.join("1.png")));
        assert_eq!(std::fs::read(folder.join("1.png")).unwrap(), png);
        assert_eq!(save_image(&folder, "..\\escape", png), None);
        assert_eq!(save_image(&folder, "a/b", png), None);
        assert_eq!(save_image(&folder, "script", b"MZ\x90\x00"), None);
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn older_bundled_scripts_are_updated_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("ciralaunch-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, code) = BUNDLED[0];
        std::fs::write(dir.join(file), "version = \"0.9\"").unwrap();
        install_bundled(&dir);
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), code);
        assert!(dir.join(format!("{file}.bak")).exists());

        std::fs::write(dir.join(file), format!("{code}-- my edit")).unwrap();
        install_bundled(&dir);
        assert!(std::fs::read_to_string(dir.join(file)).unwrap().ends_with("-- my edit"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn endless_scripts_are_stopped() {
        let path = script("loop", "while true do end");
        assert!(run_script(&path, &game()).err().unwrap().contains("too long"));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn vodka_script_follows_the_data_folder_setting() {
        let root = std::env::temp_dir().join(format!("ciralaunch-vodka-test-{}", std::process::id()));
        let write = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("game/mods/Achievements.dll", "junk\0# id\tname\tdescription\r\n1\tFirst\tComplete one.\r\n2\tSecret one\tHidden. Hint: look.\r\n");
        write("custom/achievements/progress.txt", "# id percent unlocked_unix\n1 100 1700000000\n2 40 0\n");
        write("appdata/app.skuza.vodka/data/achievements/progress.txt", "# id percent unlocked_unix\n1 10 0\n");
        let config = |data_dir: &str| {
            let json = serde_json::json!({ "paths": { "dataDir": data_dir, "modsDir": "" } });
            write("appdata/app.skuza.vodka/launcher-config.json", &format!("\u{feff}{json}"));
        };
        std::env::set_var("APPDATA", root.join("appdata"));
        std::env::remove_var("LARP_DATA_DIR");

        let script = root.join("vodka-achievements.lua");
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("addons/vodka-achievements.lua"), &script).unwrap();
        // Two tiny "PNGs", one per achievement, in id order.
        let mut dll = std::fs::read(root.join("game/mods/Achievements.dll")).unwrap();
        for tag in [b'A', b'B'] {
            dll.extend_from_slice(b"\x89PNG\r\n\x1a\n\0\0\0\x01IDAT");
            dll.push(tag);
            dll.extend_from_slice(b"crc!\0\0\0\0IENDcrc!");
        }
        std::fs::write(root.join("game/mods/Achievements.dll"), dll).unwrap();
        let mut vodka = game();
        vodka.exe = root.join("game").join("vodka-launcher.exe").to_string_lossy().into_owned();
        let run = || run_script(&script, &vodka).unwrap().unwrap();

        // A custom folder, chosen in Vodka's settings.
        config(&root.join("custom").to_string_lossy());
        let custom = run();
        assert_eq!(custom.achievements.len(), 2);
        assert_eq!((custom.achievements[0].earned, custom.achievements[0].earned_time), (true, Some(1700000000)));
        assert_eq!(custom.achievements[1].display_name, "Hidden achievement");
        assert_eq!(custom.achievements[1].progress, Some(40.0));
        assert!(custom.watch[0].starts_with(root.join("custom")));
        let icon = custom.achievements[0].icon_path.as_deref().expect("built-in icon");
        assert!(std::fs::read(icon).unwrap().windows(9).any(|w| w == b"IDATAcrc!"));
        // A locked secret keeps its picture hidden.
        assert_eq!(custom.achievements[1].icon_path, None);

        // The achievements folder itself works too.
        config(&root.join("custom").join("achievements").to_string_lossy());
        assert!(run().achievements[0].earned);

        // Cleared setting: back to Vodka's default folder.
        config("");
        let default = run();
        assert!(!default.achievements[0].earned);
        assert_eq!(default.achievements[0].progress, Some(10.0));

        std::fs::remove_dir_all(root).ok();
    }
}
