//! "Paste a YouTube link" import and yt-dlp maintenance.

use crate::state::AppState;
use crate::R;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use crate::services::youtube as ytdl;

#[tauri::command]
pub async fn lk_youtube_status() -> Value {
    tauri::async_runtime::spawn_blocking(ytdl::status).await.unwrap_or(Value::Null)
}

/// Downloads a YouTube link: the song (`assets/audio/<id>.m4a` + cover in
/// `assets/thumbs/`) and/or its video (`assets/videos/<id>.mp4`).
#[tauri::command]
pub async fn lk_youtube_audio(app: AppHandle, state: State<'_, AppState>, job: String, url: String, id: String, audio: Option<bool>, video: Option<bool>) -> R<Value> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("Invalid track id.".into());
    }
    let want = ytdl::Want { audio: audio.unwrap_or(true), video: video.unwrap_or(false) };
    if !want.audio && !want.video {
        return Err("Nothing to download.".into());
    }
    let assets = state.store.lock().unwrap().assets_dir();
    tauri::async_runtime::spawn_blocking(move || ytdl::download(|v| { let _ = app.emit("lk-ytdl", v); }, &job, &url, &assets, &id, want))
        .await
        .map_err(|e| e.to_string())?
}

/// Base URL of the local song server (services::media_server), or null.
#[tauri::command]
pub fn lk_media_base() -> Option<String> {
    crate::services::media_server::base()
}

/// Merge a song's audio into its video (see services::youtube::merge_av).
#[tauri::command]
pub async fn lk_merge_av(state: State<'_, AppState>, video: String, audio: String) -> R<String> {
    let assets = state.store.lock().unwrap().assets_dir();
    tauri::async_runtime::spawn_blocking(move || ytdl::merge_av(&assets, &video, &audio))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn lk_ytdlp_check() -> Value {
    tauri::async_runtime::spawn_blocking(ytdl::check_update).await.unwrap_or(Value::Null)
}

#[tauri::command]
pub async fn lk_ytdlp_update(app: AppHandle) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || ytdl::update(|v| { let _ = app.emit("lk-ytdlp-update", v); }))
        .await
        .map_err(|e| e.to_string())?
}

/// Saves a YouTube cover (`https://i.ytimg.com/…`) as `rel` (songs added
/// before covers were downloaded with them). Only that host is allowed.
#[tauri::command]
pub async fn lk_fetch_cover(state: State<'_, AppState>, url: String, rel: String) -> R<()> {
    if !url.starts_with("https://i.ytimg.com/") || url.chars().any(|c| c.is_whitespace()) {
        return Err("Only YouTube covers can be fetched.".into());
    }
    let dst = super::resolve(&state, &rel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let tmp = dst.with_extension("part");
        if let Some(dir) = dst.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let ok = std::process::Command::new("/usr/bin/curl")
            .args(["-fsSL", "-m", "12", "--max-filesize", "5000000", "-o"]).arg(&tmp).arg(&url)
            .status().map(|s| s.success()).unwrap_or(false);
        let size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if !ok || size < 1000 {
            let _ = std::fs::remove_file(&tmp);
            return Err("Could not download the cover.".to_string());
        }
        std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn lk_youtube_cancel(job: String) {
    ytdl::cancel(&job);
}
