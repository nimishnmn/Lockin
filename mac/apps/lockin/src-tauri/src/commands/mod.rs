//! Tauri commands called by the webview (`invoke("lk_…")`), grouped by area.
//! Each file is a thin layer: validate input, lock state, call into `app` /
//! `services`, return JSON.

pub mod assets;
pub mod audio;
pub mod document;
pub mod media;
pub mod modes;
pub mod storage;
pub mod window;

use crate::state::AppState;
use crate::R;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt as _;

/// Let the webview load files from the storage folder (asset protocol).
pub fn allow_assets(app: &AppHandle, dir: &Path) {
    let _ = app.asset_protocol_scope().allow_directory(dir, true);
}

/// A storage-relative path (`assets/…`) → absolute path, refusing escapes.
pub fn resolve(state: &AppState, rel: &str) -> R<PathBuf> {
    state.store.lock().unwrap().resolve(rel).ok_or_else(|| "Invalid asset path.".to_string())
}

/// Keep the macOS login item in step with `settings.launchAtLogin`.
pub fn apply_launch_at_login(app: &AppHandle, state: &AppState) {
    let want = state.store.lock().unwrap().data["settings"]["launchAtLogin"].as_bool() == Some(true);
    let auto = app.autolaunch();
    let is = auto.is_enabled().unwrap_or(false);
    if want && !is {
        let _ = auto.enable();
    } else if !want && is {
        let _ = auto.disable();
    }
}
