use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn upload_custom_cover(
    _game_id: String,
    file_path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state
        .image_cache
        .upload_custom_cover(&file_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn upload_custom_background(
    _game_id: String,
    file_path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state
        .image_cache
        .upload_custom_background(&file_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn upload_custom_logo(
    _game_id: String,
    file_path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state
        .image_cache
        .upload_custom_logo(&file_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_url_to_cache(
    url: String,
    image_type: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state
        .image_cache
        .download_url_to_cache(&url, &image_type)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn read_image_base64(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read file: {}", e))?;
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("jpg")
        .to_lowercase();

    let mime = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    };

    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{};base64,{}", mime, b64))
}

#[tauri::command]
pub async fn read_audio_base64(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read audio file: {}", e))?;
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("mp3")
        .to_lowercase();

    let mime = match ext.as_str() {
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        _ => "audio/mpeg",
    };

    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{};base64,{}", mime, b64))
}

// ── NEW: Raw Binary Reader (Fixes 200MB+ Memory Leaks & Tauri Scopes) ──
// Uses tauri::ipc::Response to stream raw bytes without JSON array serialization!
#[tauri::command]
pub fn read_local_file_bytes(path: String) -> Result<tauri::ipc::Response, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read file bytes: {}", e))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn fetch_steam_app_details(app_id: String) -> Result<serde_json::Value, String> {
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}",
        app_id
    );
    let client = reqwest::Client::new();
    let res = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(json)
}

/// Cover, hero and logo addresses for a Steam game.
#[tauri::command]
pub async fn fetch_steam_artwork(app_id: u32) -> Result<crate::metadata::steam_assets::SteamArtwork, String> {
    let id = i64::from(app_id);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(crate::metadata::steam_assets::lookup(&client, &[id])
        .await
        .remove(&id)
        .unwrap_or_else(|| crate::metadata::steam_assets::classic(id)))
}

#[tauri::command]
pub async fn fetch_steam_reviews(app_id: String) -> Result<serde_json::Value, String> {
    let url = format!(
        "https://store.steampowered.com/appreviews/{}?json=1",
        app_id
    );
    let client = reqwest::Client::new();
    let res = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(json)
}

#[tauri::command]
pub async fn fetch_global_achievement_percentages(
    app_id: String,
) -> Result<serde_json::Value, String> {
    let url = format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={}", app_id);
    let client = reqwest::Client::new();
    let res = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(json)
}

#[tauri::command]
pub async fn search_metadata_providers(
    query: String,
    provider: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::metadata::online::UniversalMetadataItem>, String> {
    let settings = crate::settings::get_settings(&state.read_pool).unwrap_or_default();
    crate::metadata::online::search_universal(&query, &provider, &settings)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_metadata_details(
    provider: String,
    external_id: String,
    state: State<'_, AppState>,
) -> Result<crate::metadata::online::UniversalMetadataItem, String> {
    let settings = crate::settings::get_settings(&state.read_pool).unwrap_or_default();
    crate::metadata::online::fetch_universal_details(&provider, &external_id, &settings)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_steamgriddb_artwork(
    title: String,
    state: State<'_, AppState>,
) -> Result<crate::metadata::online::SteamGridDbArtwork, String> {
    let settings = crate::settings::get_settings(&state.read_pool).unwrap_or_default();
    crate::metadata::online::fetch_steamgriddb_artwork(&title, &settings)
        .await
        .map_err(|e| e.to_string())
}