use crate::metadata::steam_assets;
use crate::settings::AppSettings;
use anyhow::{anyhow, Result};
use once_cell_or_lazy::IgdbTokenCache;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

mod once_cell_or_lazy {
    use std::sync::OnceLock;
    use std::time::Instant;
    use tokio::sync::Mutex;

    pub struct CachedToken {
        pub client_id: String,
        pub access_token: String,
        pub expires_at: Instant,
    }

    pub struct IgdbTokenCache;
    impl IgdbTokenCache {
        pub fn global() -> &'static Mutex<Option<CachedToken>> {
            static INSTANCE: OnceLock<Mutex<Option<CachedToken>>> = OnceLock::new();
            INSTANCE.get_or_init(|| Mutex::new(None))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniversalMetadataItem {
    pub provider: String, // "igdb" | "rawg" | "xbox" | "steam"
    pub external_id: String,
    pub title: String,
    pub release_date: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub platforms: Vec<String>,
    pub rating: Option<f32>,
    pub metacritic_score: Option<i32>,
    pub cover_url: Option<String>,
    pub background_url: Option<String>,
    pub logo_url: Option<String>,
    pub steam_app_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamGridDbArtwork {
    pub game_id: i64,
    pub game_name: String,
    pub cover_url: Option<String>,
    pub background_url: Option<String>,
    pub logo_url: Option<String>,
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("CiraLaunch/0.2 (+https://github.com/AchiraStudio/CiraLaunch)")
        .build()
        .map_err(|e| anyhow!(e))
}

fn resolve_igdb_creds(settings: &AppSettings) -> Option<(String, String)> {
    let cid = if !settings.igdb_client_id.trim().is_empty() {
        settings.igdb_client_id.trim().to_string()
    } else {
        std::env::var("IGDB_CLIENT_ID").unwrap_or_default().trim().to_string()
    };
    let secret = if !settings.igdb_client_secret.trim().is_empty() {
        settings.igdb_client_secret.trim().to_string()
    } else {
        std::env::var("IGDB_CLIENT_SECRET").unwrap_or_default().trim().to_string()
    };
    if cid.is_empty() || secret.is_empty() {
        None
    } else {
        Some((cid, secret))
    }
}

async fn get_igdb_token(client: &reqwest::Client, client_id: &str, client_secret: &str) -> Result<String> {
    {
        let guard = IgdbTokenCache::global().lock().await;
        if let Some(cached) = guard.as_ref() {
            if cached.client_id == client_id && cached.expires_at > Instant::now() + Duration::from_secs(60) {
                return Ok(cached.access_token.clone());
            }
        }
    }

    let res = client
        .post("https://id.twitch.tv/oauth2/token")
        .query(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("grant_type", "client_credentials"),
        ])
        .send()
        .await?;

    if !res.status().is_success() {
        return Err(anyhow!("Twitch OAuth failed ({}). Check your IGDB Client ID & Secret.", res.status()));
    }

    let body: serde_json::Value = res.json().await?;
    let token = body["access_token"]
        .as_str()
        .ok_or_else(|| anyhow!("Twitch OAuth did not return an access_token"))?
        .to_string();
    let expires_in = body["expires_in"].as_u64().unwrap_or(3600);

    let mut guard = IgdbTokenCache::global().lock().await;
    *guard = Some(once_cell_or_lazy::CachedToken {
        client_id: client_id.to_string(),
        access_token: token.clone(),
        expires_at: Instant::now() + Duration::from_secs(expires_in),
    });
    Ok(token)
}

fn igdb_img(image_id: &str, size: &str) -> String {
    format!("https://images.igdb.com/igdb/image/upload/{}/{}.jpg", size, image_id)
}

fn unix_to_iso_date(ts: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(ts, 0).map(|dt| dt.format("%Y-%m-%d").to_string())
}

fn parse_igdb_game(g: &serde_json::Value) -> Option<UniversalMetadataItem> {
    let id = g["id"].as_i64()?.to_string();
    let title = g["name"].as_str()?.to_string();

    let cover_url = g["cover"]["image_id"]
        .as_str()
        .map(|cid| igdb_img(cid, "t_cover_big_2x"));

    let background_url = g["artworks"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|a| a["image_id"].as_str())
        .or_else(|| {
            g["screenshots"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|s| s["image_id"].as_str())
        })
        .map(|aid| igdb_img(aid, "t_1080p"));

    let mut developer = None;
    let mut publisher = None;
    if let Some(companies) = g["involved_companies"].as_array() {
        for ic in companies {
            let name = ic["company"]["name"].as_str().map(str::to_string);
            if developer.is_none() && ic["developer"].as_bool().unwrap_or(false) {
                developer = name.clone();
            }
            if publisher.is_none() && ic["publisher"].as_bool().unwrap_or(false) {
                publisher = name;
            }
        }
    }

    let genres = g["genres"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let platforms = g["platforms"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    // Multiplatform proxy: extract Steam App ID (category == 1) when present on IGDB
    let steam_app_id = g["external_games"].as_array().and_then(|arr| {
        arr.iter().find_map(|eg| {
            let cat = eg["category"].as_i64().unwrap_or(0);
            if cat == 1 {
                eg["uid"].as_str().and_then(|u| u.parse::<i64>().ok())
            } else {
                None
            }
        })
    });

    let release_date = g["first_release_date"].as_i64().and_then(unix_to_iso_date);
    let rating = g["rating"].as_f64().map(|v| (v as f32).round());
    let metacritic_score = g["aggregated_rating"].as_f64().map(|v| v.round() as i32);

    Some(UniversalMetadataItem {
        provider: "igdb".to_string(),
        external_id: id,
        title,
        release_date,
        developer,
        publisher,
        description: g["summary"].as_str().map(str::to_string),
        genres,
        platforms,
        rating,
        metacritic_score,
        cover_url,
        background_url,
        logo_url: steam_app_id.map(|sid| format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}/logo_2x.png", sid)),
        steam_app_id,
    })
}

pub async fn search_igdb(query: &str, settings: &AppSettings) -> Result<Vec<UniversalMetadataItem>> {
    let Some((cid, secret)) = resolve_igdb_creds(settings) else {
        return Err(anyhow!("IGDB Client ID & Secret are not configured in Settings → Metadata & APIs."));
    };
    let client = http_client()?;
    let token = get_igdb_token(&client, &cid, &secret).await?;
    let safe_query = query.replace('"', "\\\"");
    let body = format!(
        "search \"{}\"; fields name,summary,first_release_date,rating,aggregated_rating,cover.image_id,artworks.image_id,screenshots.image_id,genres.name,platforms.name,involved_companies.developer,involved_companies.publisher,involved_companies.company.name,external_games.category,external_games.uid; limit 8;",
        safe_query
    );

    let res = client
        .post("https://api.igdb.com/v4/games")
        .header("Client-ID", &cid)
        .header("Authorization", format!("Bearer {}", token))
        .body(body)
        .send()
        .await?;

    if !res.status().is_success() {
        return Err(anyhow!("IGDB search failed ({})", res.status()));
    }
    let arr: Vec<serde_json::Value> = res.json().await?;
    Ok(arr.iter().filter_map(parse_igdb_game).collect())
}

pub async fn fetch_igdb_by_id(id: &str, settings: &AppSettings) -> Result<UniversalMetadataItem> {
    let Some((cid, secret)) = resolve_igdb_creds(settings) else {
        return Err(anyhow!("IGDB Client ID & Secret are not configured."));
    };
    let num_id: i64 = id.trim().parse().map_err(|_| anyhow!("Invalid IGDB ID"))?;
    let client = http_client()?;
    let token = get_igdb_token(&client, &cid, &secret).await?;
    let body = format!(
        "where id = {}; fields name,summary,first_release_date,rating,aggregated_rating,cover.image_id,artworks.image_id,screenshots.image_id,genres.name,platforms.name,involved_companies.developer,involved_companies.publisher,involved_companies.company.name,external_games.category,external_games.uid; limit 1;",
        num_id
    );
    let res = client
        .post("https://api.igdb.com/v4/games")
        .header("Client-ID", &cid)
        .header("Authorization", format!("Bearer {}", token))
        .body(body)
        .send()
        .await?;
    let arr: Vec<serde_json::Value> = res.json().await?;
    arr.first()
        .and_then(parse_igdb_game)
        .ok_or_else(|| anyhow!("IGDB game {} not found", id))
}

// ── RAWG ────────────────────────────────────────────────────────────────────

pub async fn search_rawg(query: &str, settings: &AppSettings) -> Result<Vec<UniversalMetadataItem>> {
    let key = settings.rawg_api_key.trim();
    if key.is_empty() {
        return Err(anyhow!("RAWG API key is not configured in Settings → Metadata & APIs."));
    }
    let client = http_client()?;
    let res = client
        .get("https://api.rawg.io/api/games")
        .query(&[("key", key), ("search", query), ("page_size", "8")])
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(anyhow!("RAWG search failed ({})", res.status()));
    }
    let json: serde_json::Value = res.json().await?;
    let results = json["results"].as_array().cloned().unwrap_or_default();

    Ok(results
        .iter()
        .filter_map(|g| {
            let id = g["id"].as_i64()?.to_string();
            let title = g["name"].as_str()?.to_string();
            let bg = g["background_image"].as_str().map(str::to_string);
            let genres = g["genres"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let platforms = g["platforms"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x["platform"]["name"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(UniversalMetadataItem {
                provider: "rawg".to_string(),
                external_id: id,
                title,
                release_date: g["released"].as_str().map(str::to_string),
                developer: None,
                publisher: None,
                description: None,
                genres,
                platforms,
                rating: g["rating"].as_f64().map(|v| (v * 20.0).round() as f32),
                metacritic_score: g["metacritic"].as_i64().map(|v| v as i32),
                cover_url: bg.clone(),
                background_url: bg,
                logo_url: None,
                steam_app_id: None,
            })
        })
        .collect())
}

pub async fn fetch_rawg_by_id(id: &str, settings: &AppSettings) -> Result<UniversalMetadataItem> {
    let key = settings.rawg_api_key.trim();
    if key.is_empty() {
        return Err(anyhow!("RAWG API key is not configured."));
    }
    let client = http_client()?;
    let url = format!("https://api.rawg.io/api/games/{}", id.trim());
    let res = client.get(&url).query(&[("key", key)]).send().await?;
    if !res.status().is_success() {
        return Err(anyhow!("RAWG detail fetch failed ({})", res.status()));
    }
    let g: serde_json::Value = res.json().await?;
    let title = g["name"]
        .as_str()
        .ok_or_else(|| anyhow!("Invalid RAWG game response"))?
        .to_string();
    let developer = g["developers"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|d| d["name"].as_str())
        .map(str::to_string);
    let publisher = g["publishers"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|p| p["name"].as_str())
        .map(str::to_string);
    let genres = g["genres"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let platforms = g["platforms"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x["platform"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let bg = g["background_image"].as_str().map(str::to_string);
    let bg_alt = g["background_image_additional"].as_str().map(str::to_string);

    Ok(UniversalMetadataItem {
        provider: "rawg".to_string(),
        external_id: id.trim().to_string(),
        title,
        release_date: g["released"].as_str().map(str::to_string),
        developer,
        publisher,
        description: g["description_raw"]
            .as_str()
            .or_else(|| g["description"].as_str())
            .map(str::to_string),
        genres,
        platforms,
        rating: g["rating"].as_f64().map(|v| (v * 20.0).round() as f32),
        metacritic_score: g["metacritic"].as_i64().map(|v| v as i32),
        cover_url: bg.clone(),
        background_url: bg_alt.or(bg),
        logo_url: None,
        steam_app_id: None,
    })
}

// ── Xbox Display Catalog (No API Key Required) ──────────────────────────────

fn normalize_ms_image_url(uri: &str) -> String {
    if uri.starts_with("//") {
        format!("https:{}", uri)
    } else {
        uri.to_string()
    }
}

fn parse_xbox_product(p: &serde_json::Value) -> Option<UniversalMetadataItem> {
    let product_id = p["ProductId"].as_str()?.to_string();
    let loc = p["LocalizedProperties"].as_array()?.first()?;
    let title = loc["ProductTitle"].as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }

    let description = loc["ProductDescription"]
        .as_str()
        .or_else(|| loc["ShortDescription"].as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let developer = loc["DeveloperName"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let publisher = loc["PublisherName"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut cover_url = None;
    let mut background_url = None;
    if let Some(images) = loc["Images"].as_array() {
        // Priority order for vertical 2:3 cover
        for purpose in ["Poster", "BoxArt", "BrandedKeyArt", "Tile"] {
            if let Some(img) = images.iter().find(|i| i["ImagePurpose"].as_str() == Some(purpose)) {
                if let Some(u) = img["Uri"].as_str() {
                    cover_url = Some(normalize_ms_image_url(u));
                    break;
                }
            }
        }
        // Priority order for widescreen hero background
        for purpose in ["SuperHeroArt", "TitledHeroArt", "BrandedKeyArt", "Screenshot", "FeaturePromotionalSquareArt"] {
            if let Some(img) = images.iter().find(|i| i["ImagePurpose"].as_str() == Some(purpose)) {
                if let Some(u) = img["Uri"].as_str() {
                    background_url = Some(normalize_ms_image_url(u));
                    break;
                }
            }
        }
    }

    let release_date = p["MarketProperties"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|m| m["OriginalReleaseDate"].as_str())
        .map(|s| s.split('T').next().unwrap_or(s).to_string());

    let mut genres: Vec<String> = Vec::new();
    if let Some(cat) = p["Properties"]["Category"].as_str() {
        if !cat.is_empty() {
            genres.push(cat.to_string());
        }
    }
    if let Some(cats) = p["Properties"]["Categories"].as_array() {
        for c in cats {
            if let Some(s) = c.as_str() {
                if !s.is_empty() && !genres.iter().any(|g| g.eq_ignore_ascii_case(s)) {
                    genres.push(s.to_string());
                }
            }
        }
    }

    let rating = p["MarketProperties"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|m| m["UsageData"].as_array())
        .and_then(|u| u.iter().find(|x| x["AggregateTimeSpan"].as_str() == Some("AllTime")))
        .and_then(|x| x["AverageRating"].as_f64())
        .filter(|&v| v > 0.0)
        .map(|v| (v * 20.0).round() as f32);

    Some(UniversalMetadataItem {
        provider: "xbox".to_string(),
        external_id: product_id,
        title,
        release_date,
        developer,
        publisher,
        description,
        genres,
        platforms: vec!["Xbox Series X|S".to_string(), "Xbox".to_string()],
        rating,
        metacritic_score: None,
        cover_url,
        background_url,
        logo_url: None,
        steam_app_id: None,
    })
}

fn looks_like_xbox_product_id(s: &str) -> bool {
    let t = s.trim();
    t.len() == 12 && t.chars().all(|c| c.is_ascii_alphanumeric()) && t.starts_with('9')
}

pub async fn fetch_xbox_products(big_ids: &[String]) -> Result<Vec<UniversalMetadataItem>> {
    if big_ids.is_empty() {
        return Ok(Vec::new());
    }
    let client = http_client()?;
    let joined = big_ids.join(",");
    let res = client
        .get("https://displaycatalog.mp.microsoft.com/v7.0/products")
        .query(&[
            ("bigIds", joined.as_str()),
            ("market", "US"),
            ("languages", "en-us"),
            ("MS-CV", "DGU1mcuYo0WMMp"),
        ])
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(anyhow!("Xbox Display Catalog failed ({})", res.status()));
    }
    let json: serde_json::Value = res.json().await?;
    let products = json["Products"].as_array().cloned().unwrap_or_default();
    Ok(products.iter().filter_map(parse_xbox_product).collect())
}

pub async fn search_xbox(query: &str) -> Result<Vec<UniversalMetadataItem>> {
    let trimmed = query.trim();
    if looks_like_xbox_product_id(trimmed) {
        return fetch_xbox_products(&[trimmed.to_uppercase()]).await;
    }

    let client = http_client()?;
    let res = client
        .get("https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest")
        .query(&[
            ("market", "US"),
            ("languages", "en-us"),
            ("query", trimmed),
            ("productFamilyNames", "Games"),
            ("MS-CV", "DGU1mcuYo0WMMp"),
        ])
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(anyhow!("Xbox Store search failed ({})", res.status()));
    }
    let json: serde_json::Value = res.json().await?;
    let mut ids: Vec<String> = Vec::new();
    if let Some(results) = json["Results"].as_array() {
        for group in results {
            if let Some(prods) = group["Products"].as_array() {
                for p in prods {
                    if let Some(pid) = p["ProductId"].as_str() {
                        if !ids.contains(&pid.to_string()) {
                            ids.push(pid.to_string());
                            if ids.len() >= 6 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    fetch_xbox_products(&ids).await
}

// ── Steam Store Search (Zero-Key) ───────────────────────────────────────────

pub async fn search_steam_store(query: &str) -> Result<Vec<UniversalMetadataItem>> {
    let trimmed = query.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
        return Ok(vec![fetch_steam_by_id(trimmed).await?]);
    }

    let client = http_client()?;
    let res = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", trimmed), ("l", "english"), ("cc", "US")])
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(anyhow!("Steam search failed ({})", res.status()));
    }
    let json: serde_json::Value = res.json().await?;
    let items = json["items"].as_array().cloned().unwrap_or_default();

    let found: Vec<(i64, &serde_json::Value)> = items
        .iter()
        .take(6)
        .filter_map(|it| Some((it["id"].as_i64()?, it)))
        .collect();
    let ids: Vec<i64> = found.iter().map(|(id, _)| *id).collect();
    let mut artwork = steam_assets::lookup(&client, &ids).await;

    Ok(found
        .into_iter()
        .filter_map(|(id, it)| {
            let title = it["name"].as_str()?.to_string();
            let art = artwork.remove(&id).unwrap_or_else(|| steam_assets::classic(id));
            Some(UniversalMetadataItem {
                provider: "steam".to_string(),
                external_id: id.to_string(),
                title,
                release_date: None,
                developer: None,
                publisher: None,
                description: None,
                genres: Vec::new(),
                platforms: vec!["PC".to_string()],
                rating: None,
                metacritic_score: it["metascore"].as_str().and_then(|s| s.parse::<i32>().ok()),
                cover_url: Some(art.cover),
                background_url: Some(art.background),
                logo_url: Some(art.logo),
                steam_app_id: Some(id),
            })
        })
        .collect())
}

pub async fn fetch_steam_by_id(app_id: &str) -> Result<UniversalMetadataItem> {
    let id_str = app_id.trim();
    let num_id: i64 = id_str.parse().map_err(|_| anyhow!("Invalid Steam App ID"))?;
    let client = http_client()?;
    let res = client
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[("appids", id_str)])
        .send()
        .await?;
    let json: serde_json::Value = res.json().await?;
    let entry = &json[id_str];
    if !entry["success"].as_bool().unwrap_or(false) {
        return Err(anyhow!("Steam App ID {} not found", id_str));
    }
    let d = &entry["data"];
    let title = d["name"].as_str().unwrap_or("Unknown").to_string();
    let art = steam_assets::lookup(&client, &[num_id])
        .await
        .remove(&num_id)
        .unwrap_or_else(|| steam_assets::classic(num_id));
    let genres = d["genres"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|g| g["description"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();

    Ok(UniversalMetadataItem {
        provider: "steam".to_string(),
        external_id: id_str.to_string(),
        title,
        release_date: d["release_date"]["date"].as_str().map(str::to_string),
        developer: d["developers"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).map(str::to_string),
        publisher: d["publishers"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).map(str::to_string),
        description: d["about_the_game"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| d["detailed_description"].as_str())
            .or_else(|| d["short_description"].as_str())
            .map(str::to_string),
        genres,
        platforms: vec!["PC".to_string()],
        rating: None,
        metacritic_score: d["metacritic"]["score"].as_i64().map(|v| v as i32),
        cover_url: Some(art.cover),
        background_url: Some(art.background),
        logo_url: Some(art.logo),
        steam_app_id: Some(num_id),
    })
}

// ── SteamGridDB (High-Res Vertical Covers, Heroes, Transparent Logos) ───────

pub async fn fetch_steamgriddb_artwork(title: &str, settings: &AppSettings) -> Result<SteamGridDbArtwork> {
    let key = settings.steamgriddb_api_key.trim();
    if key.is_empty() {
        return Err(anyhow!("SteamGridDB API key is not configured in Settings → Metadata & APIs."));
    }
    let client = http_client()?;
    let encoded = urlencoding::encode(title.trim());
    let search_url = format!("https://www.steamgriddb.com/api/v2/search/autocomplete/{}", encoded);
    let res = client
        .get(&search_url)
        .header("Authorization", format!("Bearer {}", key))
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(anyhow!("SteamGridDB search failed ({})", res.status()));
    }
    let json: serde_json::Value = res.json().await?;
    let first = json["data"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("No SteamGridDB match found for '{}'", title))?;
    let game_id = first["id"].as_i64().ok_or_else(|| anyhow!("Invalid SteamGridDB game id"))?;
    let game_name = first["name"].as_str().unwrap_or(title).to_string();

    let auth = format!("Bearer {}", key);
    let grids_fut = client
        .get(format!("https://www.steamgriddb.com/api/v2/grids/game/{}?dimensions=600x900&limit=1", game_id))
        .header("Authorization", &auth)
        .send();
    let heroes_fut = client
        .get(format!("https://www.steamgriddb.com/api/v2/heroes/game/{}?limit=1", game_id))
        .header("Authorization", &auth)
        .send();
    let logos_fut = client
        .get(format!("https://www.steamgriddb.com/api/v2/logos/game/{}?limit=1", game_id))
        .header("Authorization", &auth)
        .send();

    let (g_res, h_res, l_res) = tokio::join!(grids_fut, heroes_fut, logos_fut);

    let extract_first = |val: Option<serde_json::Value>| -> Option<String> {
        val?["data"]
            .as_array()?
            .first()?["url"]
            .as_str()
            .map(str::to_string)
    };

    let cover_url = match g_res {
        Ok(r) => extract_first(r.json().await.ok()),
        Err(_) => None,
    };
    let background_url = match h_res {
        Ok(r) => extract_first(r.json().await.ok()),
        Err(_) => None,
    };
    let logo_url = match l_res {
        Ok(r) => extract_first(r.json().await.ok()),
        Err(_) => None,
    };

    Ok(SteamGridDbArtwork {
        game_id,
        game_name,
        cover_url,
        background_url,
        logo_url,
    })
}

// ── Unified Search & Detail Orchestrator ────────────────────────────────────

pub async fn search_universal(
    query: &str,
    provider: &str,
    settings: &AppSettings,
) -> Result<Vec<UniversalMetadataItem>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }

    match provider {
        "igdb" => search_igdb(q, settings).await,
        "rawg" => search_rawg(q, settings).await,
        "xbox" => search_xbox(q).await,
        "steam" => search_steam_store(q).await,
        _ => {
            // Auto mode: run configured providers + zero-key Steam & Xbox in parallel
            let has_igdb = resolve_igdb_creds(settings).is_some();
            let has_rawg = !settings.rawg_api_key.trim().is_empty();

            let igdb_fut = async {
                if has_igdb { search_igdb(q, settings).await.unwrap_or_default() } else { Vec::new() }
            };
            let rawg_fut = async {
                if has_rawg { search_rawg(q, settings).await.unwrap_or_default() } else { Vec::new() }
            };
            let steam_fut = async { search_steam_store(q).await.unwrap_or_default() };
            let xbox_fut = async { search_xbox(q).await.unwrap_or_default() };

            let (igdb_res, rawg_res, steam_res, xbox_res) = tokio::join!(igdb_fut, rawg_fut, steam_fut, xbox_fut);
            let mut combined = Vec::new();
            combined.extend(igdb_res.into_iter().take(4));
            combined.extend(steam_res.into_iter().take(4));
            combined.extend(xbox_res.into_iter().take(4));
            combined.extend(rawg_res.into_iter().take(4));
            Ok(combined)
        }
    }
}

pub async fn fetch_universal_details(
    provider: &str,
    external_id: &str,
    settings: &AppSettings,
) -> Result<UniversalMetadataItem> {
    let mut item = match provider {
        "igdb" => fetch_igdb_by_id(external_id, settings).await?,
        "rawg" => fetch_rawg_by_id(external_id, settings).await?,
        "xbox" => fetch_xbox_products(&[external_id.trim().to_string()])
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("Xbox product {} not found", external_id))?,
        "steam" => fetch_steam_by_id(external_id).await?,
        other => return Err(anyhow!("Unknown metadata provider '{}'", other)),
    };

    // Enrich missing artwork (especially transparent logos & vertical 600x900 covers) via SteamGridDB if configured
    if !settings.steamgriddb_api_key.trim().is_empty()
        && (item.logo_url.is_none() || item.cover_url.is_none() || item.background_url.is_none())
    {
        if let Ok(art) = fetch_steamgriddb_artwork(&item.title, settings).await {
            if item.cover_url.is_none() || item.provider == "rawg" {
                if art.cover_url.is_some() {
                    item.cover_url = art.cover_url;
                }
            }
            if item.background_url.is_none() {
                item.background_url = art.background_url;
            }
            if item.logo_url.is_none() {
                item.logo_url = art.logo_url;
            }
        }
    }

    Ok(item)
}
