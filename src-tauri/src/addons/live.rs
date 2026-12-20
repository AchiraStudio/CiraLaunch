//! Keeps add-on achievements current while a game is running.

use super::{find_for_game, run_script, save_progress, ScriptGame, ScriptResult};
use crate::achievement_watcher::AchievementUnlockedPayload;
use crate::state::AppState;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_secs(2);

struct Tracked {
    script: PathBuf,
    game: ScriptGame,
    title: String,
    custom_sound: Option<String>,
    watch: Vec<PathBuf>,
    stamps: Vec<Option<SystemTime>>,
    unlocked: HashSet<String>,
}

fn stamps(files: &[PathBuf]) -> Vec<Option<SystemTime>> {
    files.iter().map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).collect()
}

fn unlocked_ids(result: &ScriptResult) -> HashSet<String> {
    result.achievements.iter().filter(|a| a.earned).map(|a| a.api_name.clone()).collect()
}

fn publish(app: &AppHandle, game_id: &str, result: &ScriptResult) {
    let Some(state) = app.try_state::<AppState>() else { return };
    save_progress(&state.db_tx, game_id, &result.achievements);
    let _ = app.emit(
        "achievements-changed",
        serde_json::json!({
            "game_id": game_id,
            "unlocked": result.achievements.iter().filter(|a| a.earned).count(),
            "total": result.achievements.len(),
        }),
    );
}

/// Reads a game's script for the first time. Nothing already unlocked raises a pop-up.
fn begin(app: &AppHandle, dir: &Path, game_id: &str) -> Option<Tracked> {
    let state = app.try_state::<AppState>()?;
    let row = crate::db::queries::get_game_by_id(&state.read_pool, game_id).ok()??;
    let game = ScriptGame::from(&row);
    let (script, result) = find_for_game(dir, &game)?;
    publish(app, game_id, &result);
    Some(Tracked {
        script,
        title: game.title.clone(),
        game,
        custom_sound: row.custom_ach_sound_path,
        stamps: stamps(&result.watch),
        unlocked: unlocked_ids(&result),
        watch: result.watch,
    })
}

fn refresh(app: &AppHandle, game_id: &str, tracked: &mut Tracked) {
    let current = stamps(&tracked.watch);
    if current == tracked.stamps {
        return;
    }
    // Noted even if the script fails, so it is retried when a file next changes, not every tick.
    tracked.stamps = current;
    let result = match run_script(&tracked.script, &tracked.game) {
        Ok(Some(r)) => r,
        Ok(None) => return,
        Err(e) => {
            log::warn!("[Addons] {}: {}", tracked.script.display(), e);
            return;
        }
    };

    for a in result.achievements.iter().filter(|a| a.earned && !tracked.unlocked.contains(&a.api_name)) {
        if result.notify {
            if let Some(overlay) = app.get_webview_window("achievement-overlay") {
                overlay.show().ok();
                overlay.set_always_on_top(true).ok();
            }
            let _ = app.emit(
                "achievement-unlocked",
                AchievementUnlockedPayload {
                    api_name: a.api_name.clone(),
                    display_name: a.display_name.clone(),
                    game_title: tracked.title.clone(),
                    description: a.description.clone(),
                    icon: a.icon_path.clone(),
                    icon_gray: a.icon_gray_path.clone(),
                    earned_time: a.earned_time.unwrap_or(0),
                    global_percent: a.global_percent,
                    xp: a.xp,
                    is_debug: false,
                    custom_sound_path: tracked.custom_sound.clone(),
                },
            );
        }
    }
    tracked.unlocked = unlocked_ids(&result);
    publish(app, game_id, &result);
}

/// Fills in the totals for every game once, then follows whichever games are running.
pub fn start(app: AppHandle, dir: PathBuf) {
    std::thread::spawn(move || {
        if let Some(state) = app.try_state::<AppState>() {
            for row in crate::db::queries::get_all_games(&state.read_pool).unwrap_or_default() {
                if let Some((_, result)) = find_for_game(&dir, &ScriptGame::from(&row)) {
                    publish(&app, &row.id, &result);
                }
            }
        }

        // `None` records that no script handles the game, so it isn't asked again every tick.
        let mut tracked: HashMap<String, Option<Tracked>> = HashMap::new();
        loop {
            std::thread::sleep(POLL);
            let Some(state) = app.try_state::<AppState>() else { continue };
            let running: HashSet<String> = state.running_games.lock().map(|g| g.keys().cloned().collect()).unwrap_or_default();

            tracked.retain(|id, entry| {
                let still_running = running.contains(id);
                if !still_running {
                    if let Some(t) = entry {
                        // Catch an unlock written just before the game closed.
                        refresh(&app, id, t);
                    }
                }
                still_running
            });
            for id in &running {
                match tracked.get_mut(id) {
                    Some(Some(t)) => refresh(&app, id, t),
                    Some(None) => {}
                    None => {
                        let entry = begin(&app, &dir, id);
                        tracked.insert(id.clone(), entry);
                    }
                }
            }
        }
    });
}
