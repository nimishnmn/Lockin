//! Files inside the storage folder: images, audio, wallpapers.

use crate::state::AppState;
use crate::R;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::State;
use crate::services::files;
use super::resolve;

#[tauri::command]
pub fn lk_write_data_url(state: State<AppState>, rel: String, data_url: String) -> R<()> {
    files::write_data_url(&resolve(&state, &rel)?, &data_url)
}

#[tauri::command]
pub fn lk_remove_asset(state: State<AppState>, rel: String) -> R<()> {
    let p = resolve(&state, &rel)?;
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn lk_import_file(state: State<AppState>, src: String, rel: String) -> R<()> {
    files::copy_file(Path::new(&src), &resolve(&state, &rel)?)
}

/// Any image the user picked or dropped, as a data URL (for the ring-image
/// cropper). Images only, at most 40 MB; nothing is written.
#[tauri::command]
pub async fn lk_read_image(src: String) -> R<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&src);
        let ext = files::ext_of(path);
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => return Err("That file isn't a PNG, JPG, WebP, GIF or BMP image.".to_string()),
        };
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.len() > 40 * 1024 * 1024 {
            return Err("That image is too large (over 40 MB).".to_string());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        use base64::Engine;
        Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn lk_square_image(src: String) -> R<String> {
    // Returns a data URL like the original picker (crop happens off the UI thread).
    tauri::async_runtime::spawn_blocking(move || {
        let tmp = std::env::temp_dir().join(format!("lockin-crop-{}.png", std::process::id()));
        files::square_image(Path::new(&src), &tmp)?;
        let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
        use base64::Engine;
        Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Image → resized PNG, video → copied as-is (live wallpaper).
#[tauri::command]
pub async fn lk_import_wallpaper(state: State<'_, AppState>, src: String, mode: String) -> R<Value> {
    let mode = if mode == "lockin" { "lockin".to_string() } else { "normal".to_string() };
    let assets = state.store.lock().unwrap().assets_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&src);
        let ext = files::ext_of(&src);
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        files::remove_wallpapers(&assets, &mode);
        if files::VIDEO_EXTS.contains(&ext.as_str()) {
            files::copy_file(&src, &assets.join(format!("wallpaper-{mode}.{ext}")))?;
            Ok(json!({"rel": format!("assets/wallpaper-{mode}.{ext}"), "name": name, "kind": "video"}))
        } else {
            files::wallpaper_image(&src, &assets.join(format!("wallpaper-{mode}.png")))?;
            Ok(json!({"rel": format!("assets/wallpaper-{mode}.png"), "name": name, "kind": "image"}))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
