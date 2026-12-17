//! Steam's library artwork. Newer games keep it under hashed paths, so the
//! address has to be asked for instead of built from the App ID.

use serde::Serialize;
use std::collections::HashMap;

const ASSET_HOST: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";

#[derive(Debug, Clone, Serialize)]
pub struct SteamArtwork {
    pub cover: String,
    pub background: String,
    pub logo: String,
}

/// The fixed addresses older games use; also the fallback when the lookup fails.
pub fn classic(app_id: i64) -> SteamArtwork {
    let base = format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}", app_id);
    SteamArtwork {
        cover: format!("{base}/library_600x900.jpg"),
        background: format!("{base}/library_hero.jpg"),
        logo: format!("{base}/logo_2x.png"),
    }
}

fn from_item(app_id: i64, item: &serde_json::Value) -> SteamArtwork {
    let mut art = classic(app_id);
    let assets = &item["assets"];
    let Some(format) = assets["asset_url_format"].as_str() else {
        return art;
    };
    let url = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| assets[*n].as_str())
            .map(|file| format!("{ASSET_HOST}{}", format.replace("${FILENAME}", file)))
    };
    if let Some(cover) = url(&["library_capsule_2x", "library_capsule"]) {
        art.cover = cover;
    }
    if let Some(background) = url(&["library_hero_2x", "library_hero"]) {
        art.background = background;
    }
    art
}

/// Artwork for several games in one request. Every id gets an entry.
pub async fn lookup(client: &reqwest::Client, app_ids: &[i64]) -> HashMap<i64, SteamArtwork> {
    let mut found: HashMap<i64, SteamArtwork> = app_ids.iter().map(|&id| (id, classic(id))).collect();
    let input = serde_json::json!({
        "ids": app_ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true },
    });

    let response = async {
        client
            .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            .query(&[("input_json", input.to_string())])
            .send()
            .await?
            .error_for_status()?
            .json::<serde_json::Value>()
            .await
    }
    .await;

    match response {
        Ok(json) => {
            for item in json["response"]["store_items"].as_array().into_iter().flatten() {
                if let Some(id) = item["appid"].as_i64() {
                    found.insert(id, from_item(id, item));
                }
            }
        }
        Err(e) => log::warn!("Steam artwork lookup failed: {}", e),
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_hashed_urls_and_keeps_the_classic_logo() {
        let item = serde_json::json!({ "appid": 1, "assets": {
            "asset_url_format": "steam/apps/1/${FILENAME}?t=9",
            "library_capsule": "ab/library_capsule.jpg",
            "library_hero_2x": "cd/library_hero_2x.jpg",
        }});
        let art = from_item(1, &item);
        assert_eq!(art.cover, format!("{ASSET_HOST}steam/apps/1/ab/library_capsule.jpg?t=9"));
        assert_eq!(art.background, format!("{ASSET_HOST}steam/apps/1/cd/library_hero_2x.jpg?t=9"));
        assert_eq!(art.logo, classic(1).logo);
    }
}
