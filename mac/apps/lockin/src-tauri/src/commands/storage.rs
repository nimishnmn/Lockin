//! Storage folder, backups (manual and automatic) and theme presets.

use crate::state::AppState;
use crate::store;
use crate::{app, R};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use crate::services::{self, files};
use super::allow_assets;

#[tauri::command]
pub fn lk_set_storage_dir(app: AppHandle, state: State<AppState>, path: String) -> R<Value> {
    let new_dir = PathBuf::from(&path);
    std::fs::create_dir_all(new_dir.join(store::ASSETS_DIR)).map_err(|e| e.to_string())?;
    let _ = state.save_now();
    let loaded = {
        let mut s = state.store.lock().unwrap();
        let old_dir = s.storage_dir.clone();
        s.config["storageDirectory"] = json!(path);
        s.storage_dir = new_dir.clone();
        s.save_config();
        if let Some((_, mut data)) = store::find_latest_snapshot(&new_dir) {
            store::prepare_loaded(&mut data);
            s.data = data;
            true
        } else {
            let rels = files::referenced_assets(&s.data);
            files::migrate_assets(&old_dir, &new_dir, &rels);
            false
        }
    };
    allow_assets(&app, &new_dir);
    state.save_now()?;
    state.wake_tracker.notify_one();
    app::refresh_tray(&app);
    Ok(json!({"storageDirectory": path, "loadedExistingData": loaded}))
}

#[tauri::command]
pub fn lk_refresh_storage(app: AppHandle, state: State<AppState>) -> R<Value> {
    let (dir, name) = {
        let mut s = state.store.lock().unwrap();
        let (name, mut data) = store::find_latest_snapshot(&s.storage_dir)
            .ok_or("No valid saved lockin data was found in the current storage folder.")?;
        store::prepare_loaded(&mut data);
        s.data = data;
        (s.storage_dir.to_string_lossy().to_string(), name)
    };
    state.save_now()?;
    state.wake_tracker.notify_one();
    app::refresh_tray(&app);
    Ok(json!({"loaded": true, "storageDirectory": dir, "loadedFrom": name}))
}

// ───────────────────────── backups / presets ─────────────────────────

#[tauri::command]
pub async fn lk_write_backup(state: State<'_, AppState>, path: String, include_assets: bool, data: Value) -> R<Value> {
    let _ = state.save_now();
    let assets = state.store.lock().unwrap().assets_dir();
    let out = files::ensure_zip(&path);
    let out2 = out.clone();
    tauri::async_runtime::spawn_blocking(move || {
        files::write_backup(&out2, if include_assets { "full" } else { "data" }, &data, include_assets.then_some(assets.as_path()))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(json!({"savedPath": out.to_string_lossy()}))
}

#[tauri::command]
pub async fn lk_read_backup(state: State<'_, AppState>, path: String) -> R<Value> {
    let assets = state.store.lock().unwrap().assets_dir();
    let data = tauri::async_runtime::spawn_blocking(move || files::read_backup(Path::new(&path), &assets))
        .await
        .map_err(|e| e.to_string())??;
    Ok(json!({"data": data}))
}

#[tauri::command]
pub async fn lk_write_preset(state: State<'_, AppState>, path: String, mode: String, payload: Value, wallpaper_rel: Option<String>) -> R<Value> {
    let wallpaper = wallpaper_rel.filter(|r| !r.is_empty()).and_then(|r| state.store.lock().unwrap().resolve(&r));
    let out = files::ensure_zip(&path);
    let out2 = out.clone();
    tauri::async_runtime::spawn_blocking(move || files::write_preset(&out2, &mode, &payload, wallpaper.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    Ok(json!({"savedPath": out.to_string_lossy()}))
}

#[tauri::command]
pub async fn lk_read_preset(state: State<'_, AppState>, path: String, mode: String) -> R<Value> {
    let mode = if mode == "lockin" { "lockin".to_string() } else { "normal".to_string() };
    let assets = state.store.lock().unwrap().assets_dir();
    let (payload, rel, name) = tauri::async_runtime::spawn_blocking(move || files::read_preset(Path::new(&path), &assets, &mode))
        .await
        .map_err(|e| e.to_string())??;
    Ok(json!({"payload": payload, "wallpaperRel": rel, "wallpaperName": name}))
}

// ───────────────────────── automatic daily backups ─────────────────────────

/// Folder used when the user has not picked one: `~/Documents/Lockin Backups`.
#[tauri::command]
pub fn lk_backup_default_dir(app: AppHandle) -> String {
    app.path()
        .document_dir()
        .map(|d| services::backup::default_dir(&d).to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Writes today's backup into `folder` and keeps the newest `keep`.
/// `data` is the snapshot the UI prepares (same as a manual backup).
#[tauri::command]
pub async fn lk_auto_backup(state: State<'_, AppState>, folder: String, keep: u32, include_assets: bool, data: Value) -> R<Value> {
    if folder.trim().is_empty() {
        return Err("Choose a backup folder first.".into());
    }
    let _ = state.save_now();
    let assets = state.store.lock().unwrap().assets_dir();
    let keep = keep.clamp(1, 60) as usize;
    tauri::async_runtime::spawn_blocking(move || {
        services::backup::write_daily(Path::new(&folder), keep, &data, include_assets.then_some(assets.as_path()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn lk_backup_list(folder: String) -> Value {
    json!(services::backup::list(Path::new(&folder)))
}

/// Shows a backup (or its folder) in Finder.
#[tauri::command]
pub fn lk_reveal_path(app: AppHandle, path: String) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err("That file or folder no longer exists.".into());
    }
    if p.is_dir() {
        app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
    } else {
        app.opener().reveal_item_in_dir(p).map_err(|e| e.to_string())
    }
}
