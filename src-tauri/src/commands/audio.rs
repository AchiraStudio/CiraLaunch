//! Tag details of a music file, for the now-playing island.

use base64::Engine;
use lofty::prelude::*;
use serde::Serialize;

#[derive(Serialize, Default, Debug)]
pub struct TrackInfo {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    /// Embedded cover, scaled down, as a data URL.
    pub art: Option<String>,
}

fn thumbnail(data: &[u8]) -> Option<String> {
    let small = image::load_from_memory(data).ok()?.thumbnail(192, 192).to_rgb8();
    let mut jpeg = std::io::Cursor::new(Vec::new());
    small.write_to(&mut jpeg, image::ImageFormat::Jpeg).ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg.into_inner())
    ))
}

fn read(path: &str) -> Result<TrackInfo, lofty::error::LoftyError> {
    let file = lofty::read_from_path(path)?;
    let properties = file.properties();
    let mut info = TrackInfo {
        bitrate_kbps: properties.audio_bitrate(),
        sample_rate: properties.sample_rate(),
        ..Default::default()
    };

    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        let text = |v: Option<std::borrow::Cow<'_, str>>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        info.title = text(tag.title());
        info.artist = text(tag.artist());
        info.album = text(tag.album());
        info.year = tag.year();
        info.art = tag.pictures().first().and_then(|p| thumbnail(p.data()));
    }
    Ok(info)
}

#[tauri::command]
pub async fn get_track_info(path: String) -> Result<TrackInfo, String> {
    tauri::async_runtime::spawn_blocking(move || read(&path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with CIRA_TEST_TRACK=<file.mp3> to check tag reading against a real file.
    #[test]
    fn reads_a_real_track() {
        let Ok(path) = std::env::var("CIRA_TEST_TRACK") else { return };
        let info = read(&path).unwrap();
        println!(
            "title={:?} artist={:?} album={:?} year={:?} kbps={:?} hz={:?} art={}",
            info.title, info.artist, info.album, info.year, info.bitrate_kbps, info.sample_rate,
            info.art.map(|a| a.len()).unwrap_or(0)
        );
    }
}
