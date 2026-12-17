//! Shortcut icons: a custom image converted to `.ico`, or the game's own exe icon.

use anyhow::{anyhow, Result};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{imageops, DynamicImage, ExtendedColorType, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};

fn icon_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("CiraLaunch").join("Icons"))
}

/// Custom icons get a fresh name each time, otherwise Explorer keeps showing the cached one.
fn custom_icons(dir: &Path, game_id: &str) -> Vec<PathBuf> {
    let prefix = format!("{}.custom-", game_id);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .collect();
    found.sort();
    found
}

/// The `.ico` to use for a game: the custom one, else the exe's icon, else an `.ico` in its folder.
pub fn for_game(exe_path: &str, install_dir: &str, game_id: &str) -> Option<String> {
    let dir = icon_dir()?;
    let as_string = |p: PathBuf| p.to_string_lossy().to_string();
    if let Some(custom) = custom_icons(&dir, game_id).pop() {
        return Some(as_string(custom));
    }

    let cached = dir.join(format!("{}.ico", game_id));
    if cached.exists() {
        return Some(as_string(cached));
    }
    if let Ok(image) = from_exe(exe_path) {
        if fs::create_dir_all(&dir).is_ok() && write_ico(&image, &cached).is_ok() {
            return Some(as_string(cached));
        }
    }

    fs::read_dir(install_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ico")))
        .map(as_string)
}

pub fn set_custom(game_id: &str, source: Option<&Path>) -> Result<()> {
    let dir = icon_dir().ok_or_else(|| anyhow!("No local data folder"))?;
    fs::create_dir_all(&dir)?;
    let previous = custom_icons(&dir, game_id);

    if let Some(source) = source {
        let image = image::ImageReader::open(source)?
            .with_guessed_format()?
            .decode()
            .map_err(|e| anyhow!("That file isn't a supported image: {}", e))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        write_ico(&image, &dir.join(format!("{}.custom-{}.ico", game_id, stamp)))?;
    }

    for old in previous {
        fs::remove_file(old).ok();
    }
    Ok(())
}

pub fn remove_all(game_id: &str) {
    if let Some(dir) = icon_dir() {
        for custom in custom_icons(&dir, game_id) {
            fs::remove_file(custom).ok();
        }
        fs::remove_file(dir.join(format!("{}.ico", game_id))).ok();
    }
}

/// PNG data URL of an icon file, for showing it in the UI.
pub fn preview(ico_path: &str) -> Option<String> {
    use base64::Engine;
    let image = image::ImageReader::open(ico_path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png.into_inner())
    ))
}

/// Writes a multi-size `.ico`. Non-square images are centred on a transparent square.
pub fn write_ico(source: &DynamicImage, out: &Path) -> Result<()> {
    let rgba = source.to_rgba8();
    let side = rgba.width().max(rgba.height());
    let mut square = RgbaImage::new(side, side);
    imageops::overlay(
        &mut square,
        &rgba,
        ((side - rgba.width()) / 2) as i64,
        ((side - rgba.height()) / 2) as i64,
    );

    let frames = [256u32, 128, 64, 48, 32, 24, 16]
        .into_iter()
        .filter(|&size| size <= side.max(48))
        .map(|size| {
            let scaled = imageops::resize(&square, size, size, imageops::FilterType::Lanczos3);
            IcoFrame::as_png(scaled.as_raw(), size, size, ExtendedColorType::Rgba8)
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;

    IcoEncoder::new(fs::File::create(out)?).encode_images(&frames)?;
    Ok(())
}

/// The largest icon (up to 256px) embedded in an exe.
#[cfg(windows)]
fn from_exe(exe_path: &str) -> Result<DynamicImage> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO,
    };

    /// 32-bit top-down BGRA pixels of a bitmap.
    unsafe fn pixels(hdc: HDC, bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        let mut info: BITMAP = std::mem::zeroed();
        if GetObjectW(bitmap as _, std::mem::size_of::<BITMAP>() as i32, &mut info as *mut _ as *mut _) == 0 {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight);
        let mut request: BITMAPINFO = std::mem::zeroed();
        request.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        request.bmiHeader.biWidth = width;
        request.bmiHeader.biHeight = -height;
        request.bmiHeader.biPlanes = 1;
        request.bmiHeader.biBitCount = 32;
        request.bmiHeader.biCompression = BI_RGB as u32;
        let mut buffer = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(hdc, bitmap, 0, height as u32, buffer.as_mut_ptr() as *mut _, &mut request, DIB_RGB_COLORS);
        (lines != 0).then_some((width as u32, height as u32, buffer))
    }

    let wide: Vec<u16> = std::ffi::OsStr::new(exe_path).encode_wide().chain(std::iter::once(0)).collect();

    unsafe {
        let mut icon: HICON = 0;
        let mut id = 0u32;
        let count = PrivateExtractIconsW(wide.as_ptr(), 0, 256, 256, &mut icon, &mut id, 1, 0);
        if count == 0 || count == u32::MAX || icon == 0 {
            return Err(anyhow!("No icon in {}", exe_path));
        }

        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            DestroyIcon(icon);
            return Err(anyhow!("Couldn't read the icon"));
        }
        let hdc = CreateCompatibleDC(0);
        let color = pixels(hdc, info.hbmColor);
        let mask = pixels(hdc, info.hbmMask);
        DeleteDC(hdc);
        DeleteObject(info.hbmColor as _);
        DeleteObject(info.hbmMask as _);
        DestroyIcon(icon);

        let (width, height, mut data) = color.ok_or_else(|| anyhow!("Couldn't read the icon pixels"))?;
        // Old icons have no alpha channel; their transparency is in the mask.
        if data.chunks_exact(4).all(|p| p[3] == 0) {
            if let Some((_, _, mask)) = mask {
                for (pixel, bit) in data.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                    pixel[3] = if bit[0] == 0 { 255 } else { 0 };
                }
            }
        }
        for pixel in data.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        RgbaImage::from_raw(width, height, data)
            .map(DynamicImage::ImageRgba8)
            .ok_or_else(|| anyhow!("Unexpected icon size"))
    }
}

#[cfg(not(windows))]
fn from_exe(_exe_path: &str) -> Result<DynamicImage> {
    Err(anyhow!("Exe icons are only read on Windows"))
}

/// Tells Explorer that icons changed.
pub fn notify_shell() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_wide_image_to_a_square_multi_size_ico() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("x.ico");
        write_ico(&DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 150, image::Rgba([255, 0, 0, 255]))), &out).unwrap();

        let bytes = fs::read(&out).unwrap();
        assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 7);
        let decoded = image::open(&out).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (256, 256));
        assert_eq!(decoded.get_pixel(128, 10)[3], 0, "letterbox is transparent");
        assert_eq!(decoded.get_pixel(128, 128)[3], 255);
    }

    #[cfg(windows)]
    #[test]
    fn reads_the_icon_of_a_system_exe() {
        let windir = std::env::var("WINDIR").unwrap();
        let image = from_exe(&format!("{windir}\\explorer.exe")).unwrap();
        assert!(image.width() >= 32);
    }
}
