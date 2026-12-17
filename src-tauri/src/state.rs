use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub enum LaunchSource {
    Launcher,
    AutoAttach,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub exe_path: String,
    pub install_dir: String, // ⬅️ NEW: Required for the ruthless directory-based killer
    pub start_time: u64,
    pub game_id: String,
    pub game_title: String,
    pub launched_by: LaunchSource,
    pub elevated: bool,
    pub elevated_stop_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub achievement_watcher_stop_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Debug)]
pub enum GameDbWrite {
    OverwritePlaytime {
        game_id: String,
        playtime_seconds: u64,
        last_played: Option<String>,
    },
    /** One finished play session: adds the time, counts it and stamps first/last played. */
    RecordSession {
        game_id: String,
        seconds: u64,
        started_at: String,
        ended_at: String,
    },
    /** Puts back the history of a game that was removed and added again. */
    RestoreStats {
        game_id: String,
        playtime_seconds: u64,
        session_count: u32,
        first_played: Option<String>,
        last_played: Option<String>,
    },
    InsertGame(crate::db::queries::NewGame),
    DeleteGame {
        game_id: String,
    },
    UpdateGame {
        game: crate::db::queries::Game,
    },
    UpdateAssets {
        game_id: String,
        cover_path: Option<String>,
        background_path: Option<String>,
        logo_path: Option<String>,
    },
    UpdateRunAsAdmin {
        game_id: String,
        enabled: bool,
    },
    UpdateSteamAppId {
        game_id: String,
        steam_app_id: Option<u32>,
    },
    UpdateAchievementCounts {
        game_id: String,
        unlocked: u32,
        total: u32,
    },
    UpdateStats {
        game_id: String,
        session_count: u32,
        first_played: Option<String>,
        achievements_unlocked: u32,
        achievements_total: u32,
    },
    UpdateManualAchievementPath {
        game_id: String,
        path: Option<String>,
    },
    UpdateManualSavePath {
        game_id: String,
        path: Option<String>,
    },
    UpdateDetectedAchievementPaths {
        game_id: String,
        metadata: Option<String>,
        earned_state: Option<String>,
    },
    ToggleFavorite {
        game_id: String,
    },
    UpdateGameOrders {
        orders: Vec<(String, i32)>,
    },
}

#[derive(Debug)]
pub enum SettingsDbWrite {
    UpdateSettings(crate::settings::AppSettings),
    UpdateFolders(String),
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct UserProfile {
    pub id: String,
    pub username: String,
    pub steam_id: Option<String>,
    pub avatar_url: Option<String>,
    pub xp: u64,
    pub supabase_user_id: Option<String>,
    pub is_cloud_synced: bool,
    pub private_key: Option<String>,
    pub public_key: Option<String>,  
}

#[derive(Debug, Clone)]
pub struct AchSync {
    pub api_name: String,
    pub title: String,
    pub description: String,
    pub earned_time: u64,
    pub xp: u64,
}

#[derive(Debug)]
pub enum ProfileDbWrite {
    UnlockAchievement {
        game_id: String,
        api_name: String,
        title: String,
        desc: String,
        unlock_time: String,
    },
    SyncEarnedAchievements {
        game_id: String,
        earned: Vec<AchSync>,
    },
    UpdateProfile(UserProfile),
    AddXp(u64),
    SaveLocalMessage {
        id: String,
        contact_id: String,
        is_mine: bool,
        plain_text: String,
        timestamp: u64,
    },
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct OsIntegration {
    pub game_id: String,
    pub has_desktop_shortcut: bool,
    pub has_start_menu_shortcut: bool,
    pub has_registry_entry: bool,
}

#[derive(Debug)]
pub enum OsDbWrite {
    UpdateIntegration(OsIntegration),
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum DbWrite {
    Game(GameDbWrite),
    Settings(SettingsDbWrite),
    Profile(ProfileDbWrite),
    Os(OsDbWrite),
}

pub type DbWriteSender = tokio::sync::mpsc::UnboundedSender<DbWrite>;

#[allow(dead_code)]
pub struct AppState {
    pub running_games: Arc<Mutex<HashMap<String, ProcessIdentity>>>,
    pub db_tx: DbWriteSender,
    pub read_pool: Pool<SqliteConnectionManager>,
    pub metadata_provider: Arc<dyn crate::metadata::MetadataProvider>,
    pub image_cache: Arc<crate::metadata::ImageCache>,
    pub metadata_refresh_lock: tokio::sync::Mutex<std::collections::HashSet<String>>,
    /** Games whose launch is in progress, so two launch requests can't start a game twice. */
    pub launching: Mutex<std::collections::HashSet<String>>,
}