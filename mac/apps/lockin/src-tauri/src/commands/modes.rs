//! Normal / Lock-in mode and the delayed mode-switch timer.

use crate::app;
use tauri::AppHandle;

#[tauri::command]
pub fn lk_set_mode(app: AppHandle, enabled: bool) {
    app::set_lockin_mode(&app, enabled);
}

#[tauri::command]
pub fn lk_start_mode_timer(app: AppHandle, target: String, seconds: f64) {
    app::start_mode_timer(&app, &target, seconds);
}

#[tauri::command]
pub fn lk_cancel_mode_timer(app: AppHandle) {
    app::cancel_mode_timer(&app);
}
