//! Window, menu-bar and system commands (logging, block screen, context menu, links).

use crate::state::AppState;
use crate::{app, R};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use std::sync::Mutex;
use std::time::Instant;
use tauri_plugin_opener::OpenerExt;

/// (goalId, appName) of the open app-label context menu.
pub static APP_MENU: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Debug log from the page (append-only, in the app's data folder).
#[tauri::command]
pub fn lk_log(app: AppHandle, line: String) {
    use std::io::Write;
    if let Ok(dir) = app.path().app_log_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("page.log")) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%H:%M:%S%.3f"), line.chars().take(4000).collect::<String>());
        }
    }
}

/// GUI scale: native page zoom of the main window (the whole UI scales and
/// reflows, text stays sharp). 0.5–2.0; the page decides the value
/// (ui/js/features/gui-scale.js).
#[tauri::command]
pub fn lk_set_zoom(app: AppHandle, zoom: f64) {
    if !zoom.is_finite() {
        return;
    }
    if let Some(w) = app.get_webview_window(app::MAIN) {
        let _ = w.set_zoom(zoom.clamp(0.5, 2.0));
    }
}

/// Shift+F: fill the whole screen the window is on. Returns the new state.
#[tauri::command]
pub fn lk_fill_screen(app: AppHandle, on: Option<bool>) -> bool {
    let on = on.unwrap_or(!app::fill_screen(&app));
    app::set_fill_screen(&app, on);
    on
}

#[tauri::command]
pub fn lk_block_fullscreen(app: AppHandle, on: bool) {
    app::set_block_fullscreen(&app, on);
}

#[tauri::command]
pub fn lk_snooze_block(state: State<AppState>, seconds: u64) {
    state.rt.lock().unwrap().block_snooze_until = Some(Instant::now() + std::time::Duration::from_secs(seconds.min(3600)));
}

#[tauri::command]
pub fn lk_window_action(app: AppHandle, action: String) -> Value {
    let Some(w) = app.get_webview_window(app::MAIN) else {
        return json!({"isMaximized": false, "isMinimized": false, "isVisible": false});
    };
    match action.trim() {
        "minimize" => {
            let _ = w.minimize();
        }
        "toggle-maximize" => {
            if w.is_maximized().unwrap_or(false) {
                let _ = w.unmaximize();
            } else {
                let _ = w.maximize();
            }
        }
        "close" => {
            app::close_main(&app);
            return json!({"isMaximized": false, "isMinimized": false, "isVisible": false});
        }
        _ => {}
    }
    json!({
        "isMaximized": w.is_maximized().unwrap_or(false),
        "isMinimized": w.is_minimized().unwrap_or(false),
        "isVisible": w.is_visible().unwrap_or(false)
    })
}

#[tauri::command]
pub fn lk_reveal(app: AppHandle, view: Option<String>) {
    app::show_main(&app);
    let _ = app.emit("lk-navigate", json!({"view": view.unwrap_or_else(|| "lockin".into())}));
}

#[tauri::command]
pub fn lk_app_menu(app: AppHandle, goal_id: String, app_name: String, status: String, x: Option<f64>, y: Option<f64>) -> R<()> {
    use tauri::menu::{CheckMenuItem, Menu};
    let w = app.get_webview_window(app::MAIN).ok_or("No window")?;
    let item = |id: &str, label: &str, on: bool| CheckMenuItem::with_id(&app, id, label, true, on, None::<&str>);
    let menu = Menu::with_items(
        &app,
        &[
            &item("rule:productive", "Mark productive", status == "productive").map_err(|e| e.to_string())?,
            &item("rule:unproductive", "Mark unproductive", status == "unproductive").map_err(|e| e.to_string())?,
            &item("rule:neutral", "Clear label", status != "productive" && status != "unproductive").map_err(|e| e.to_string())?,
        ],
    )
    .map_err(|e| e.to_string())?;
    *APP_MENU.lock().unwrap() = Some((goal_id, app_name));
    match (x, y) {
        (Some(x), Some(y)) => w.popup_menu_at(&menu, tauri::LogicalPosition::new(x, y)),
        _ => w.popup_menu(&menu),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn lk_open_external(app: AppHandle, url: String) -> R<()> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Only http and https links are allowed.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn lk_documents_path(app: AppHandle, name: String) -> String {
    app.path()
        .document_dir()
        .map(|d| d.join(name).to_string_lossy().to_string())
        .unwrap_or_default()
}
